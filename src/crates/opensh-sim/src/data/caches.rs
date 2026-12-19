//! The catalogue's caches for the loads of many missions: the submarines' torpedo fits,
//! the data set's tables every load reads, and reading a mission's classes side by side
//! (`documentation/simulation/performance.md`, "Mission loading").

use opensh_vfs::Vfs;

use super::{UnitCatalog, UnitEntry, boat_model_with, load_entry, model_path};
use crate::state::{UnitClass, UnitKind};

/// The tables of a data set every mission's load reads, held by a catalogue
/// ([`UnitCatalog::hold_set_tables`]) so that the loads of many missions share them
/// ([`opensh_assets::shared`]: a value lives while someone holds it).
#[derive(Debug, Clone)]
pub(super) struct SetTables {
    _asw: std::sync::Arc<crate::asw::AswLibrary>,
    _lamps: std::sync::Arc<crate::searchlight::LampLibrary>,
    _hazards: std::sync::Arc<crate::hazards::HazardConfig>,
    _scan: std::sync::Arc<opensh_assets::library_scan::LibraryScan>,
}

/// Submarine classes' torpedo fits by class name and year ([`UnitCatalog::submarine_fit`]).
#[derive(Debug, Default)]
pub(super) struct FitCache(std::sync::Mutex<FitsByYear>);

/// The fits of [`FitCache`] (`None`: the class's fit did not load).
type FitsByYear = std::collections::HashMap<(String, i32), Option<crate::weapons::SubmarineFit>>;

impl FitCache {
    fn lock(&self) -> std::sync::MutexGuard<'_, FitsByYear> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

impl Clone for FitCache {
    fn clone(&self) -> Self {
        Self(std::sync::Mutex::new(self.lock().clone()))
    }
}

impl UnitCatalog {
    /// The torpedo fit of submarine class `name` in `year`
    /// ([`crate::mission::submarine_fit`]), read once per catalogue: the loads of many
    /// missions read each class's fit once.
    pub fn submarine_fit(
        &self,
        vfs: &Vfs,
        name: &str,
        year: i32,
    ) -> Option<crate::weapons::SubmarineFit> {
        let key = (name.to_string(), year);
        if let Some(fit) = self.fits.lock().get(&key) {
            return fit.clone();
        }
        let fit = crate::mission::submarine_fit(vfs, name, year);
        self.fits.lock().insert(key, fit.clone());
        fit
    }

    /// Reads, once per catalogue, the data set's tables every mission's load reads (the
    /// anti-submarine library, the lamps, the hazards' sizes, the library scan) and holds
    /// them: the loads of many missions with one catalogue share them, and a load reads
    /// them on another thread while its units are built (`mission::load_mission_bytes`).
    pub(crate) fn hold_set_tables(&self, vfs: &Vfs) {
        self.tables.get_or_init(|| SetTables {
            _scan: opensh_assets::library_scan::LibraryScan::shared(vfs),
            _asw: crate::asw::AswLibrary::shared(vfs),
            _lamps: crate::searchlight::LampLibrary::shared(vfs),
            _hazards: crate::hazards::HazardConfig::shared(vfs),
        });
    }

    /// Loads the classes `names` name ([`Self::load`]) side by side on several threads, and
    /// for each submarine its boat model with the `SNK` equipment, which its class reads
    /// when its own model has no snorkel (most boats; [`boat_model_with`]): a mission's
    /// load reads its classes this way before it spawns the units, which then find them
    /// read. Call it under a hold ([`opensh_assets::shared::hold`]), which keeps those
    /// models until the class reads them. What fails to load is left for the spawn (its
    /// warning and its count).
    pub(crate) fn preload(&self, vfs: &Vfs, names: &[&str]) {
        enum Task<'a> {
            Class(&'a UnitEntry, &'a std::sync::OnceLock<UnitClass>),
            Snorkel(String),
        }
        let mut seen = std::collections::HashSet::new();
        let mut tasks = Vec::new();
        for name in names {
            let Some(entry) = self.resolve(vfs, name) else {
                continue;
            };
            let Some(i) = self.index_of(entry).filter(|i| seen.insert(*i)) else {
                continue;
            };
            let Some(cell) = self.classes.get(i).filter(|c| c.get().is_none()) else {
                continue;
            };
            if entry.kind == UnitKind::Submarine {
                tasks.push(Task::Snorkel(model_path(vfs, entry)));
            }
            tasks.push(Task::Class(entry, cell));
        }
        let workers = std::thread::available_parallelism()
            .map_or(4, std::num::NonZero::get)
            .min(8)
            .min(tasks.len());
        if workers < 2 {
            return;
        }
        let next = std::sync::atomic::AtomicUsize::new(0);
        std::thread::scope(|s| {
            for _ in 0..workers {
                let work = || {
                    while let Some(task) =
                        tasks.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
                    {
                        match task {
                            Task::Class(entry, cell) => {
                                if let Ok(class) = load_entry(vfs, entry) {
                                    let _ = cell.set(class);
                                }
                            }
                            Task::Snorkel(model) => {
                                boat_model_with(vfs, model, true);
                            }
                        }
                    }
                };
                if let Err(e) = std::thread::Builder::new()
                    .name("unit classes".into())
                    .spawn_scoped(s, work)
                {
                    tracing::debug!("unit classes read in turn: {e}");
                }
            }
        });
    }
}
