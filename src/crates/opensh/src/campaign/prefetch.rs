//! The unit classes a patrol may spawn, read ahead on a worker
//! (`documentation/game/threads.md`, "Data on the simulation thread"): the simulation
//! thread reads no data once the patrol runs. After every streaming update the
//! [`super::PatrolStreamer`] asks for the classes of the campaign's groups near enough
//! to enter at the next update, the anti-submarine aircraft the air cover can send that
//! day, the last report scan's friendly boats (the pack boats) and the player's own; a
//! worker reads each class's files (its unit folder's data files into a [`Preread`], its
//! model, damage zones and simulation file parsed as the units' readers share them,
//! [`opensh_assets::shared::unit_scene`]). Every class's `.cfg` is read at the start (the
//! other boats' kills anywhere in the radio reach read a class's tonnage). The next update
//! first waits for the worker, so its spawns find everything in memory.
//!
//! Deterministic: the bytes and the parsed files are the data's, so a reader gets the
//! same result whether a class was read ahead or (missed, flagged) read on the thread;
//! the wait only moves where the read happens.

use std::collections::HashMap;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;

use opensh_sim::data::UnitCatalog;
use opensh_vfs::{Preread, Vfs};

/// Streaming updates a class stays read ahead after it was last asked for (one game
/// hour at one update a game minute). *Our choice*: the classes near the boat are asked
/// for at every update, so only classes left behind go.
const KEEP_UPDATES: u64 = 60;

/// File extensions of a unit folder not read ahead per class: the model (`.dat`, parsed
/// instead, except a submarine's: her class reads the whole model), the pictures and
/// logs, and the `.cfg` (every class's is held from the start).
const SKIPPED: [&str; 5] = ["dat", "tga", "dds", "log", "cfg"];

/// One class read ahead.
struct Class {
    /// Read by the worker.
    done: bool,
    /// The update it was last asked for at.
    last: u64,
    /// The files held in the [`Preread`].
    files: Vec<String>,
    /// The parsed unit files the readers share (kept alive for them).
    kept: Vec<Arc<opensh_formats::scene::Scene>>,
}

#[derive(Default)]
struct Status {
    classes: HashMap<String, Class>,
    /// Classes asked for and not read yet.
    pending: usize,
    /// Streaming updates so far.
    update: u64,
}

struct Inner {
    preread: Arc<Preread>,
    status: Mutex<Status>,
    done: Condvar,
}

impl Inner {
    fn lock(&self) -> MutexGuard<'_, Status> {
        self.status.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The patrol's read-ahead worker (module docs).
pub struct ClassPrefetch {
    inner: Arc<Inner>,
    /// The view the simulation's readers use: reads of held files come from memory.
    vfs: Vfs,
    tx: Option<Sender<(String, bool)>>,
    handle: Option<JoinHandle<()>>,
}

impl std::fmt::Debug for ClassPrefetch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = self.inner.lock();
        f.debug_struct("ClassPrefetch")
            .field("classes", &s.classes.len())
            .field("pending", &s.pending)
            .finish()
    }
}

impl ClassPrefetch {
    /// A worker reading `vfs`'s data set, finding classes in `catalog`.
    pub fn new(vfs: &Vfs, catalog: &UnitCatalog) -> Self {
        let preread = Arc::new(Preread::default());
        let inner = Arc::new(Inner {
            preread: Arc::clone(&preread),
            // The `.cfg`s (below).
            status: Mutex::new(Status {
                pending: 1,
                ..Status::default()
            }),
            done: Condvar::new(),
        });
        let (tx, rx) = mpsc::channel::<(String, bool)>();
        let worker = Arc::clone(&inner);
        let (disk, catalog) = (vfs.clone(), catalog.clone());
        let handle = std::thread::Builder::new()
            .name("class read-ahead".into())
            .spawn(move || {
                let _tag = crate::memory::scope(crate::memory::Tag::SIM);
                // Every class's `.cfg` first, held for the patrol (the other boats'
                // reports and kills read the tonnage of classes anywhere in their reach).
                for e in catalog.entries() {
                    worker.preread.read(&disk, &e.cfg);
                }
                // The damage zones table every land site's strength reads
                // (`opensh_sim::land::add_sites`), and the land classes' models.
                worker
                    .preread
                    .read(&disk, opensh_sim::damage::equipment::ZONES_CFG);
                let land = opensh_sim::land::LandCatalog::build(&disk);
                worker.lock().pending -= 1;
                worker.done.notify_all();
                for (name, model) in rx {
                    let (files, kept) =
                        read_class(&disk, &catalog, &land, &worker.preread, &name, model);
                    let mut s = worker.lock();
                    if let Some(c) = s.classes.get_mut(&name) {
                        c.done = true;
                        c.files = files;
                        c.kept = kept;
                    }
                    s.pending = s.pending.saturating_sub(1);
                    drop(s);
                    worker.done.notify_all();
                }
            })
            .ok();
        if handle.is_none() {
            tracing::warn!(
                "no class read-ahead thread: the patrol's spawns read on the simulation thread"
            );
        }
        Self {
            vfs: vfs.with_preread(preread),
            inner,
            tx: handle.is_some().then_some(tx),
            handle,
        }
    }

    /// The data view whose reads of the held files come from memory.
    pub fn vfs(&self) -> &Vfs {
        &self.vfs
    }

    /// Asks for `classes` ([`Requests::request`]).
    pub fn request<'a>(&self, classes: impl IntoIterator<Item = (&'a str, bool)>) {
        self.requests().request(classes);
    }

    /// A handle that asks for classes from another thread ([`super::ahead`]).
    pub fn requests(&self) -> Requests {
        Requests {
            inner: Arc::clone(&self.inner),
            tx: self.tx.clone(),
        }
    }

    /// Waits until every class asked for is read.
    pub fn wait(&self) {
        let mut s = self.inner.lock();
        while s.pending > 0 && self.tx.is_some() {
            s = self
                .inner
                .done
                .wait(s)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// Classes held and the bytes of their held files (tests, the benchmark).
    pub fn held(&self) -> (usize, usize) {
        (self.inner.lock().classes.len(), self.inner.preread.size().1)
    }
}

/// Asks the read-ahead worker for classes ([`ClassPrefetch::requests`]).
#[derive(Clone)]
pub struct Requests {
    inner: Arc<Inner>,
    tx: Option<Sender<(String, bool)>>,
}

impl std::fmt::Debug for Requests {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Requests").finish_non_exhaustive()
    }
}

impl Requests {
    /// Asks for `classes` (class ids as the campaign and the cover name them, each with
    /// whether its class may still be loaded: a submarine's whole model is then read
    /// too); a class already read ahead stays. Classes not asked for in [`KEEP_UPDATES`]
    /// updates go.
    pub fn request<'a>(&self, classes: impl IntoIterator<Item = (&'a str, bool)>) {
        let Some(tx) = &self.tx else { return };
        let gone: Vec<Class> = {
            let mut s = self.inner.lock();
            s.update += 1;
            let update = s.update;
            for (name, model) in classes {
                let key = name.trim().to_ascii_lowercase();
                if let Some(c) = s.classes.get_mut(&key) {
                    c.last = update;
                    continue;
                }
                if tx.send((key.clone(), model)).is_ok() {
                    s.pending += 1;
                    s.classes.insert(
                        key,
                        Class {
                            done: false,
                            last: update,
                            files: Vec::new(),
                            kept: Vec::new(),
                        },
                    );
                }
            }
            let old: Vec<String> = s
                .classes
                .iter()
                .filter(|(_, c)| c.done && c.last + KEEP_UPDATES < update)
                .map(|(k, _)| k.clone())
                .collect();
            old.iter().filter_map(|k| s.classes.remove(k)).collect()
        };
        for c in gone {
            for f in &c.files {
                self.inner.preread.forget(f);
            }
        }
    }
}

impl Drop for ClassPrefetch {
    fn drop(&mut self) {
        // The worker ends when the channel closes (after the class it reads).
        self.tx = None;
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

/// Reads class `name`'s files ahead: the data files of its unit folder into `preread`
/// (a submarine's model too), its model, damage zones and simulation file parsed for the
/// readers. A land class (a coast defence's site: `land` knows its model) reads the same
/// files of its `data/Land` folder; nothing for a class neither catalog has.
fn read_class(
    vfs: &Vfs,
    catalog: &UnitCatalog,
    land: &opensh_sim::land::LandCatalog,
    preread: &Preread,
    name: &str,
    model: bool,
) -> (Vec<String>, Vec<Arc<opensh_formats::scene::Scene>>) {
    let (dir, whole_model) = if let Some(entry) = catalog.resolve(vfs, name) {
        let dir = entry.cfg.rsplit_once('/').map_or("", |(d, _)| d);
        (
            dir,
            model && entry.kind == opensh_sim::state::UnitKind::Submarine,
        )
    } else if let Some(m) = land.model(name) {
        // A site's strength reads its model's bytes too.
        (m.rsplit_once('/').map_or("", |(d, _)| d), true)
    } else {
        return (Vec::new(), Vec::new());
    };
    let mut files = Vec::new();
    let mut kept = Vec::new();
    for e in vfs.files_in(dir) {
        let ext = e.extension();
        // Only the folder's own files (not a sub-folder's).
        if e.path.len() <= dir.len() + 1 || e.path[dir.len() + 1..].contains('/') {
            continue;
        }
        if matches!(ext.as_str(), "dat" | "zon" | "sim")
            && let Ok(scene) = opensh_assets::shared::unit_scene(vfs, &e.path)
        {
            kept.push(scene);
        }
        let wanted = if ext == "dat" {
            whole_model
        } else {
            !SKIPPED.contains(&ext.as_str())
        };
        if wanted && preread.read(vfs, &e.path) {
            files.push(e.path.clone());
        }
    }
    (files, kept)
}
