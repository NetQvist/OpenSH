//! Unit classes from the original data (owner: physics; torpedo classes: weapons).
//!
//! A ship or submarine unit is a folder `data/Sea/<Folder>/` or `data/Submarine/<Folder>/`
//! with `<Folder>.cfg` (identity, speeds, hull size, boat depths and telegraph table),
//! `<Folder>.sim` (`unit_Ship` / `unit_Submarine` property trees: masses, power, drag) and
//! `<Folder>.dat` (model). `.mis` files name units by class id (`Class=`), which is the
//! cfg's `[Unit] ClassName`, not the folder name (`notes/content/units/README.md`); a few mod
//! roster files use an alias stem whose `[UnitClass] ClassName` gives the id
//! (`notes/content/units/roster.md`). [`UnitCatalog`] maps all three spellings to folders.

use opensh_formats::controllers::{self, PropertyTree};
use opensh_formats::ini::{Comments, Ini, Section};
use opensh_formats::scene::Scene;
use opensh_vfs::Vfs;

use crate::physics::{
    Depths, Endurance, HullDims, HydroDrag, KNOT, NAUTICAL_MILE, Propulsion, ShipParams,
    SubmarineParams, Telegraph,
    handling::SubmarineHandling,
    params::{HORSEPOWER, LONG_TON},
};
use crate::state::{ClassParams, UnitClass, UnitKind};

mod caches;
use caches::{FitCache, SetTables};

/// Errors while loading unit classes.
#[derive(Debug, thiserror::Error)]
pub enum DataError {
    /// The unit or one of its files is missing.
    #[error("unit `{0}` not found")]
    NotFound(String),
    /// A file is malformed or lacks a required value.
    #[error("{path}: {message}")]
    Invalid {
        /// Virtual path.
        path: String,
        /// What is wrong.
        message: String,
    },
}

/// `UnitType` of the packs' environmental "submarines" (wreck, dolphin, whale; roster
/// "Environmental"): `notes/content/units/unit-folders.md`.
const ENVIRONMENTAL_SUBMARINE: i32 = 203;

/// The unit category folders that hold ships, submarines and aircraft.
const CATEGORIES: [(&str, UnitKind); 3] = [
    ("data/Sea", UnitKind::Ship),
    ("data/Submarine", UnitKind::Submarine),
    ("data/Air", UnitKind::Aircraft),
];

/// One ship, submarine or aircraft unit folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitEntry {
    /// Class id (`[Unit] ClassName`), as `.mis` files use it.
    pub class_name: String,
    /// Folder name.
    pub folder: String,
    /// Virtual path of the unit cfg.
    pub cfg: String,
    /// Ship, submarine or aircraft (from the category folder).
    pub kind: UnitKind,
}

impl UnitEntry {
    /// Virtual path of a companion file with extension `ext` (same stem as the cfg).
    fn companion(&self, ext: &str) -> String {
        opensh_vfs::sibling(&self.cfg, ext)
    }

    /// Virtual path of the unit's recognition-manual picture, `<folder>/<Folder>_sil.tga`
    /// (it may not exist).
    pub fn silhouette(&self) -> String {
        let dir = self.cfg.rsplit_once('/').map_or("", |(d, _)| d);
        format!("{dir}/{}_sil.tga", self.folder)
    }

    /// True if the unit is a ship of the recognition manual: a Sea unit whose folder holds
    /// its silhouette (`<Folder>_sil.tga`). In all three data sets exactly the props lack
    /// one (stock: the 7 icebergs; the packs add buoys, barriers, a drifting mine and a
    /// seaplane): `notes/content/units/unit-folders.md`, "Recognition manual".
    pub fn in_recognition_manual(&self, vfs: &Vfs) -> bool {
        self.kind == UnitKind::Ship && vfs.exists(&self.silhouette())
    }
}

/// The gun library and the air library (stores, radars) of a data set.
pub type CombatLibraries = (
    std::sync::Arc<crate::guns::GunLibrary>,
    std::sync::Arc<crate::air::AirLibrary>,
);

/// Index of every ship, submarine and aircraft unit of a data set, sorted by class id.
#[derive(Debug, Clone, Default)]
pub struct UnitCatalog {
    entries: Vec<UnitEntry>,
    /// Gun and air libraries of the data set, loaded on first use
    /// ([`UnitCatalog::combat_libraries`]).
    combat: std::sync::OnceLock<CombatLibraries>,
    /// The torpedo library's classes, read on first use ([`UnitCatalog::torpedo_class`]).
    torpedoes: std::sync::OnceLock<Vec<UnitClass>>,
    /// The deck cargo table (`Sea/CargoDef.cfg`), read on first use
    /// ([`UnitCatalog::cargo_def`]).
    cargo: std::sync::OnceLock<std::sync::Arc<opensh_assets::cargo::CargoDef>>,
    /// Submarine fits read ([`Self::submarine_fit`]).
    fits: FitCache,
    /// The data set's tables a mission's load reads, held ([`Self::hold_set_tables`]).
    tables: std::sync::OnceLock<SetTables>,
    /// Each entry's class, loaded on first use ([`UnitCatalog::load`]): loaders of many
    /// missions, and a patrol's groups streaming in, read a class's files once.
    classes: Box<[std::sync::OnceLock<UnitClass>]>,
}

impl UnitCatalog {
    /// Scans `data/Sea`, `data/Submarine` and `data/Air` (one cfg per unit folder).
    pub fn build(vfs: &Vfs) -> Self {
        let mut entries = Vec::new();
        for (dir, kind) in CATEGORIES {
            let mut cfgs: Vec<(String, String)> = Vec::new();
            for e in vfs.files_in(dir) {
                let parts: Vec<&str> = e.path.split('/').collect();
                if parts.len() == 4 && e.extension() == "cfg" {
                    cfgs.push((parts[2].to_string(), e.path.clone()));
                }
            }
            let mut folders: Vec<&str> = cfgs.iter().map(|(f, _)| f.as_str()).collect();
            folders.dedup();
            for folder in folders {
                let in_folder = cfgs.iter().filter(|(f, _)| f == folder);
                // Prefer `<Folder>.cfg`; else the first cfg with a `[Unit]` section.
                let named = in_folder
                    .clone()
                    .find(|(_, p)| stem_of(p).eq_ignore_ascii_case(folder));
                let candidates = named.into_iter().chain(in_folder);
                for (_, path) in candidates {
                    let Ok(bytes) = vfs.read(path) else { continue };
                    let ini = Ini::parse(&bytes, Comments::for_extension("cfg"));
                    let Some(class) = ini.get("Unit", "ClassName") else {
                        continue;
                    };
                    entries.push(UnitEntry {
                        class_name: class.trim().to_string(),
                        folder: folder.to_string(),
                        cfg: path.clone(),
                        kind,
                    });
                    break;
                }
            }
        }
        entries.sort_by(|a, b| {
            a.class_name
                .to_lowercase()
                .cmp(&b.class_name.to_lowercase())
                .then(a.cfg.cmp(&b.cfg))
        });
        Self {
            classes: entries.iter().map(|_| std::sync::OnceLock::new()).collect(),
            entries,
            combat: std::sync::OnceLock::new(),
            torpedoes: std::sync::OnceLock::new(),
            cargo: std::sync::OnceLock::new(),
            tables: std::sync::OnceLock::new(),
            fits: FitCache::default(),
        }
    }

    /// The data set's deck cargo table, read once per catalogue: a patrol reads it at
    /// its start, so the ships streaming in later read nothing on the ticking thread.
    pub fn cargo_def(&self, vfs: &Vfs) -> std::sync::Arc<opensh_assets::cargo::CargoDef> {
        self.cargo
            .get_or_init(|| std::sync::Arc::new(opensh_assets::cargo::CargoDef::load(vfs)))
            .clone()
    }

    /// A torpedo class by name or type index (as [`load_torpedo_class`]), the torpedo
    /// library read once per catalogue (a restore asks once per torpedo in the water).
    pub fn torpedo_class(&self, vfs: &Vfs, name: &str) -> Result<UnitClass, DataError> {
        let classes = self.torpedoes.get_or_init(|| {
            crate::weapons::load_torpedo_classes(vfs).unwrap_or_else(|e| {
                tracing::warn!("torpedo library: {e}");
                Vec::new()
            })
        });
        crate::weapons::load::find_torpedo_class(classes, name)
            .cloned()
            .ok_or_else(|| DataError::NotFound(name.to_string()))
    }

    /// The data set's gun and air libraries, loaded once per catalogue (loaders of many
    /// missions share them).
    pub fn combat_libraries(&self, vfs: &Vfs) -> CombatLibraries {
        self.combat
            .get_or_init(|| {
                let guns = crate::guns::GunLibrary::shared(vfs);
                let air = crate::air::AirLibrary::shared(vfs, &guns);
                (guns, air)
            })
            .clone()
    }

    /// All units, sorted by class id.
    pub fn entries(&self) -> &[UnitEntry] {
        &self.entries
    }

    /// The unit with class id or folder name `name` (case-insensitive; class ids first).
    pub fn find(&self, name: &str) -> Option<&UnitEntry> {
        let name = name.trim();
        self.entries
            .iter()
            .find(|e| e.class_name.eq_ignore_ascii_case(name))
            .or_else(|| {
                self.entries
                    .iter()
                    .find(|e| e.folder.eq_ignore_ascii_case(name))
            })
    }

    /// Like [`find`](Self::find), falling back to a roster file named `name`
    /// (`data/Roster/<Country>/<Category>/<name>.cfg`) whose `ClassName` is the id.
    pub fn resolve(&self, vfs: &Vfs, name: &str) -> Option<&UnitEntry> {
        if let Some(e) = self.find(name) {
            return Some(e);
        }
        let wanted = format!("{}.cfg", name.trim().to_lowercase());
        for e in vfs.files_in("data/Roster") {
            let file = e.path.rsplit('/').next().unwrap_or("");
            if file.to_lowercase() != wanted {
                continue;
            }
            let Ok(bytes) = vfs.read(&e.path) else {
                continue;
            };
            let ini = Ini::parse(&bytes, Comments::for_extension("cfg"));
            if let Some(class) = ini.get("UnitClass", "ClassName")
                && let Some(found) = self.find(class)
            {
                return Some(found);
            }
        }
        None
    }

    /// Loads the class of unit `name` (class id, folder name or roster alias), once per
    /// catalogue (a class that fails to load is tried again).
    pub fn load(&self, vfs: &Vfs, name: &str) -> Result<UnitClass, DataError> {
        let entry = self
            .resolve(vfs, name)
            .ok_or_else(|| DataError::NotFound(name.to_string()))?;
        let cell = self.index_of(entry).and_then(|i| self.classes.get(i));
        if let Some(class) = cell.and_then(|c| c.get()) {
            return Ok(class.clone());
        }
        let class = load_entry(vfs, entry)?;
        if let Some(c) = cell {
            // A class loaded meanwhile on another thread is the same.
            let _ = c.set(class.clone());
        }
        Ok(class)
    }

    /// The index of `entry`, one of [`Self::entries`].
    fn index_of(&self, entry: &UnitEntry) -> Option<usize> {
        self.entries.iter().position(|e| std::ptr::eq(e, entry))
    }
}

/// The virtual path of a unit's model, `<stem>.dat` as the data spells it.
fn model_path(vfs: &Vfs, entry: &UnitEntry) -> String {
    let dat = entry.companion("dat");
    vfs.entry(&dat).map_or(dat, |e| e.path.clone())
}

/// Loads the class of a ship or submarine unit by its unit name as used in `.mis` files
/// (`Class=` values, i.e. the cfg `ClassName`; folder names and roster aliases work too).
/// The class's `name` is the class id and `model` the virtual path of its `.dat`.
///
/// Builds a [`UnitCatalog`] per call unless `name` is a folder name; loaders of many
/// classes should build one catalog and use [`UnitCatalog::load`].
pub fn load_unit_class(vfs: &Vfs, name: &str) -> Result<UnitClass, DataError> {
    for (dir, kind) in CATEGORIES {
        let cfg = format!("{dir}/{name}/{name}.cfg");
        if let Some(e) = vfs.entry(&cfg) {
            let ini = Ini::parse(
                &vfs.read(&e.path)
                    .map_err(|_| DataError::NotFound(name.into()))?,
                Comments::for_extension("cfg"),
            );
            if let Some(class) = ini.get("Unit", "ClassName") {
                let folder = e.path.split('/').nth(2).unwrap_or(name).to_string();
                let entry = UnitEntry {
                    class_name: class.trim().to_string(),
                    folder,
                    cfg: e.path.clone(),
                    kind,
                };
                return load_entry(vfs, &entry);
            }
        }
    }
    UnitCatalog::build(vfs).load(vfs, name)
}

/// Loads a torpedo class by its torpedo type name (owner: weapons; see `weapons.rs`).
pub fn load_torpedo_class(vfs: &Vfs, name: &str) -> Result<UnitClass, DataError> {
    crate::weapons::load_torpedo_class(vfs, name)
}

/// Loads one catalogued unit.
pub fn load_entry(vfs: &Vfs, entry: &UnitEntry) -> Result<UnitClass, DataError> {
    let cfg_bytes = vfs
        .read(&entry.cfg)
        .map_err(|_| DataError::NotFound(entry.cfg.clone()))?;
    let ini = Ini::parse(&cfg_bytes, Comments::for_extension("cfg"));
    let unit = ini.section("Unit").ok_or_else(|| DataError::Invalid {
        path: entry.cfg.clone(),
        message: "no [Unit] section".into(),
    })?;
    if entry.kind == UnitKind::Aircraft {
        let stem = opensh_vfs::without_extension(&entry.cfg);
        return Ok(UnitClass {
            name: entry.class_name.clone(),
            model: model_path(vfs, entry),
            params: ClassParams::Aircraft(crate::air::data::load(vfs, &ini, unit, stem)),
        });
    }
    let sim_path = entry.companion("sim");
    let tree = read_unit_tree(vfs, &sim_path);
    let model = model_path(vfs, entry);
    let params = match entry.kind {
        UnitKind::Submarine => {
            let museum = museum_dive_time(vfs, entry);
            let mut params = submarine_params(&ini, unit, tree.as_ref(), museum);
            if let Some(m) = boat_model(vfs, &model) {
                params.masts = Box::new(crate::sensors::periscope::masts_of(&m));
                // The gauge's datum stays the data's surfaced draught; the model's own
                // lowest point is kept for drawing (twoteam/diving_spec_two_team.md 4.1 (A),
                // round 6).
                params.model_keel = model_keel(&m, params.ship.hull.length);
                let [bow, stern, rudder] = plane_places(&m, tree.as_ref(), params.forward_share());
                params.plane_places = [bow, stern];
                params.rudder_place = rudder;
                params.hull_length =
                    hull_box(&m)
                        .map(|b| f64::from(b.max.z - b.min.z))
                        .filter(|l| {
                            *l >= 0.5 * params.ship.hull.length
                                && *l <= 2.0 * params.ship.hull.length
                        });
                params.tower_top = model_tower_top(&m, params.ship.hull.length);
                // The snorkel's mast entry: in the boat's own model, else on the equipment
                // her `.eqp` mounts on the `SNK` point (twoteam/answers_round9_boat.md confB
                // DIV 6.1 (A)).
                params.snorkel_head =
                    model_snorkel_head(&m, params.ship.hull.length).or_else(|| {
                        boat_model_with(vfs, &model, true)
                            .and_then(|e| equipment_snorkel_head(&e, params.ship.hull.length))
                    });
                if let Some((hub, reach)) = model_screws(&m) {
                    params.screws = Some(hub);
                    params.screw_radius = Some(reach);
                }
                params.fittings = fitting_rules(vfs, &m);
                params.tube_mouths = model_tube_mouths(vfs, &model, &m);
                shift_model_points(&mut params, &m);
            }
            // The hull's own crush depth and wear rate (`.zon` `ColisionableObject`
            // `CrashDepth`, `CrashSpeed`, `Hit_Points`; twoteam/diving_spec_two_team.md 8.2,
            // 8.3 (A)).
            params.hull_crush = crate::damage::equipment::colisionable_object(vfs, &model)
                .and_then(|t| {
                    let depth = t.number("CrashDepth").filter(|d| *d > 0.0)?;
                    let speed = t.number("CrashSpeed").filter(|v| *v > 0.0)?;
                    let hp = t.number("Hit_Points").filter(|h| *h > 0.0)?;
                    Some(crate::physics::HullCrush {
                        depth,
                        speed,
                        hit_points: hp,
                    })
                });
            // The packs' "Environmental" submarines (wreck, sea life) are no contacts.
            params.ship.contact = params.ship.unit_type != ENVIRONMENTAL_SUBMARINE;
            ClassParams::Submarine(params)
        }
        _ => {
            let mut ship = ship_params(
                unit,
                tree.as_ref().map(|t| UnitTree {
                    tree: t,
                    prefix: "",
                }),
            );
            ship.contact = entry.in_recognition_manual(vfs);
            // The hull's own record (`.zon` `ColisionableObject`: `Hit_Points`,
            // `ArmorLevel`, `CrashDepth`, `CrashSpeed`): her hit points, armour bar and
            // crush (`damage`).
            ship.hull_record = crate::damage::equipment::colisionable_object(vfs, &model)
                .map(|t| crate::physics::params::HullRecord::from_values(|k| t.number(k)));
            ClassParams::Ship(ship)
        }
    };
    Ok(UnitClass {
        name: entry.class_name.clone(),
        model,
        params,
    })
}

/// The `unit_Ship` or `unit_Submarine` tree of a `.sim`; `None` (logged) if the file is
/// missing, unreadable or has none.
pub(crate) fn read_unit_tree(vfs: &Vfs, path: &str) -> Option<PropertyTree> {
    let bytes = vfs.read(path).ok()?;
    let scene = match Scene::parse(&bytes) {
        Ok(s) => s,
        Err(e) => {
            tracing::warn!("{path}: {e}; using cfg values only");
            return None;
        }
    };
    let tree = scene.controllers.iter().find_map(|c| {
        if c.class != "unit_Submarine" && c.class != "unit_Ship" {
            return None;
        }
        controllers::decode(c).ok()?.tree().cloned()
    });
    if tree.is_none() {
        tracing::debug!("{path}: no unit_Ship/unit_Submarine controller");
    }
    tree
}

/// A `unit_Ship` property set, at the top of a tree or embedded under `unit_Ship.`.
#[derive(Clone, Copy)]
struct UnitTree<'a> {
    tree: &'a PropertyTree,
    prefix: &'static str,
}

impl UnitTree<'_> {
    /// A positive float at `path` below the prefix.
    fn f(&self, path: &str) -> Option<f64> {
        self.tree
            .number(&format!("{}{path}", self.prefix))
            .filter(|x| *x > 0.0)
    }
}

impl UnitTree<'_> {
    /// A finite float of either sign at `path` below the prefix (0 if missing).
    fn signed(&self, path: &str) -> f64 {
        signed_f(self.tree, &format!("{}{path}", self.prefix))
    }
}

/// A finite float of either sign at a tree path (0 if missing).
fn signed_f(tree: &PropertyTree, path: &str) -> f64 {
    tree.number(path).unwrap_or(0.0)
}

/// A positive float from a tree path (no prefix).
fn tree_f(tree: &PropertyTree, path: &str) -> Option<f64> {
    UnitTree { tree, prefix: "" }.f(path)
}

/// The fitting triggers of a boat's model (`fittings::FittingRules::of_model`): its state
/// graphs, the deck crew's figures included. The graphs are looked up only when the model
/// has a fitting's or a deck figure's graph (the packs).
fn fitting_rules(vfs: &Vfs, m: &opensh_assets::Model) -> crate::fittings::FittingRules {
    let has = m.graphs.iter().any(|(_, g)| {
        opensh_assets::fittings::FittingPart::of_graph(g).is_some()
            || g.to_ascii_lowercase()
                .starts_with(opensh_assets::deck_crew::DECK_FIGURE_GRAPH_PREFIX)
    });
    if !has {
        return crate::fittings::FittingRules::default();
    }
    let mut cache = opensh_assets::AssetCache::new();
    crate::fittings::FittingRules::of_model(vfs, &mut cache, m)
}

/// The geometry of a boat's assembled model (`None`: no model; the periscope fallbacks and
/// the data's draught apply).
pub(crate) fn boat_model(vfs: &Vfs, model: &str) -> Option<std::sync::Arc<opensh_assets::Model>> {
    boat_model_with(vfs, model, false)
}

/// The assembled boat models of [`boat_model_with`] by data set, path and `SNK` choice,
/// built once for their readers in a load (the class, the escorts' tower box, the
/// periscopes; [`opensh_assets::shared`]): each built its own before, a third of a
/// mission's load.
static BOAT_MODELS: opensh_assets::shared::Shared<opensh_assets::Model> =
    opensh_assets::shared::Shared::of_kind(opensh_assets::shared::Kind::Unit);

/// [`boat_model`], with `snk` also the equipment of the `.eqp`'s `SNK` mount point (the
/// stock VII and IX hang their snorkel there, the last dated entry winning; the assembly
/// skips the point by default as a damage mask).
fn boat_model_with(
    vfs: &Vfs,
    model: &str,
    snk: bool,
) -> Option<std::sync::Arc<opensh_assets::Model>> {
    let key = format!(
        "{}#{}",
        opensh_assets::shared::file_key(vfs, model),
        if snk { "snk" } else { "plain" }
    );
    BOAT_MODELS
        .get_or_try(&key, || {
            let mut cache = opensh_assets::AssetCache::new();
            let options = opensh_assets::UnitOptions {
                geometry_only: true,
                damage_masks: snk,
                ..opensh_assets::UnitOptions::default()
            };
            opensh_assets::load_unit(vfs, &mut cache, model, &options)
        })
        .inspect_err(|e| tracing::debug!("{model}: no model ({e}); periscope fallbacks"))
        .ok()
}

/// Keel depths of a hull's model below its waterline as a share of its length that are
/// believed (stock 0.060–0.093; beyond: a model without hull geometry). *Our bounds.*
const MODEL_KEEL_SHARE: (f64, f64) = (0.02, 0.15);

/// The surfaced draught from a boat's model (m): the lowest point of its hull, the longest
/// part (the model's origin is the surfaced waterline, `notes/formats/dat/README.md`). Stock VIIC
/// 4.53 (cfg `Draft` 4.8): the observer's "draws about 4½ m surfaced" (2026-12-13) and the
/// gauge's datum (`documentation/simulation/depth/datum-and-buoyancy.md`, "Depth datum"). `None` when the hull is
/// implausible against `length` ([`MODEL_KEEL_SHARE`]; OAE/GWX: a model without geometry).
fn model_keel(m: &opensh_assets::Model, length: f64) -> Option<f64> {
    let span = |p: &opensh_assets::model::Part| {
        let opensh_core::bounds::Aabb { min: a, max: b } = p.mesh.bounds;
        let (a, b) = (
            p.transform.transform_point3(a),
            p.transform.transform_point3(b),
        );
        ((a.z - b.z).abs(), a.y.min(b.y))
    };
    let (_, low) = m
        .parts
        .iter()
        .map(span)
        .max_by(|x, y| x.0.total_cmp(&y.0))?;
    let keel = -f64::from(low);
    (keel >= MODEL_KEEL_SHARE.0 * length && keel <= MODEL_KEEL_SHARE.1 * length).then_some(keel)
}

/// The screws' hub of a boat's model: metres aft of the origin and height above the
/// surfaced waterline, the mean over its propeller nodes (names containing `propeller`;
/// `aud_…` sound anchors and shaft brackets holding a propeller node left out), aft being
/// the side of the origin the screws lie on; and the blades' reach, half the nodes' mean
/// height.
fn model_screws(m: &opensh_assets::Model) -> Option<([f64; 2], f64)> {
    let name = |i: usize| m.nodes[i].name.trim().to_ascii_lowercase();
    let screw = |i: usize| name(i).contains("propeller") && !name(i).starts_with("aud_");
    let hubs: Vec<_> = (0..m.nodes.len())
        .filter(|&i| screw(i))
        .filter(|&i| !(0..m.nodes.len()).any(|j| j != i && screw(j) && m.is_descendant(j, i)))
        .filter_map(|i| m.subtree_bounds(i))
        .map(|b| (0.5 * (b.min + b.max), 0.5 * (b.max.y - b.min.y)))
        .collect();
    if hubs.is_empty() {
        return None;
    }
    let n = hubs.len() as f64;
    let along = hubs.iter().map(|(h, _)| f64::from(h.z)).sum::<f64>() / n;
    let height = hubs.iter().map(|(h, _)| f64::from(h.y)).sum::<f64>() / n;
    let reach = hubs.iter().map(|(_, r)| f64::from(*r)).sum::<f64>() / n;
    Some(([along.abs(), height], reach))
}

/// Where the model's torpedo tubes open (model space, tube order): the middle of each tube's
/// door from the model's tube doors (`opensh_assets::tube_doors`); `None` for a tube
/// without door nodes or tracks (and the list ends at the last tube the model has).
fn model_tube_mouths(vfs: &Vfs, path: &str, m: &opensh_assets::Model) -> Box<[Option<[f64; 3]>]> {
    let mut cache = opensh_assets::AssetCache::new();
    let system = opensh_assets::torpedo_system(vfs, &mut cache, path);
    let doors = opensh_assets::tube_doors(vfs, &mut cache, path, m, &system);
    let len = doors.iter().map(|d| d.tube + 1).max().unwrap_or(0);
    let mut out = vec![None; len];
    for d in doors {
        out[d.tube] = Some([d.mouth.x, d.mouth.y, d.mouth.z].map(f64::from));
    }
    out.into_boxed_slice()
}

/// Tower heights above the waterline as a share of the boat's length that are believed
/// (stock 0.05-0.12). *Our bounds.*
const MODEL_TOWER_SHARE: (f64, f64) = (0.03, 0.2);

/// Height of the conning tower's top above the surfaced waterline from a boat's model (m):
/// the highest point of the tower that carries the periscopes (the parent of the attack
/// tube, else the observation tube), the masts left out and the standards and rails
/// included (stock VIIC 5.72; the observer: about 6 m). `None` without periscope masts or
/// when implausible against `length` ([`MODEL_TOWER_SHARE`]).
fn model_tower_top(m: &opensh_assets::Model, length: f64) -> Option<f64> {
    let masts = opensh_assets::masts::periscope_masts(m);
    let tower = m.nodes.get(masts.first()?.node)?.parent?;
    let top = m
        .parts
        .iter()
        .filter(|p| {
            m.is_descendant(p.node, tower) && !masts.iter().any(|g| g.nodes.contains(&p.node))
        })
        .map(|p| {
            let opensh_core::bounds::Aabb { min: a, max: b } = p.mesh.bounds;
            p.transform
                .transform_point3(a)
                .y
                .max(p.transform.transform_point3(b).y)
        })
        .reduce(f32::max)?;
    let top = f64::from(top);
    (top >= MODEL_TOWER_SHARE.0 * length && top <= MODEL_TOWER_SHARE.1 * length).then_some(top)
}

/// Height of the raised snorkel's head above the surfaced waterline from a boat's model
/// (m): the highest point of the snorkel's extensible part (an `obj_Snorkel`, or an
/// extensible of the snorkel's kind 5) and its subtree, plus its full travel (twoteam/
/// diving_spec_two_team.md 6.1 (A): the head's height from the model and mast). `None`
/// without one in the model, or when implausible against `length`
/// ([`MODEL_TOWER_SHARE`]'s upper bound).
fn model_snorkel_head(m: &opensh_assets::Model, length: f64) -> Option<f64> {
    let e = m.extensibles.iter().find(|e| e.snorkel || e.kind == 5)?;
    let top = m
        .parts
        .iter()
        .filter(|p| p.node == e.node || m.is_descendant(p.node, e.node))
        .map(|p| {
            let opensh_core::bounds::Aabb { min: a, max: b } = p.mesh.bounds;
            p.transform
                .transform_point3(a)
                .y
                .max(p.transform.transform_point3(b).y)
        })
        .reduce(f32::max)?;
    let head = f64::from(top) + f64::from(e.max_height.max(0.0));
    (head > 0.0 && head <= MODEL_TOWER_SHARE.1 * length).then_some(head)
}

/// The surfaced displacement (long tons) of a `.sim` that carries none, which a `.sim`
/// `mass` of 0 then means too (twoteam/answers_round9_boat.md r7dive DIV 9.5 (A)).
pub const DEFAULT_DISPLACEMENT: f64 = 1000.0;

/// Height of the raised snorkel's head above the surfaced waterline (m) where the snorkel is
/// mounted equipment (the stock VII and IX, on their `SNK` point): the mounting place's
/// height plus the top of the equipment's own box in its own upright frame, plus its travel
/// (a folding mast, stowed along the deck by its mount, counts fully raised at its raised
/// height; twoteam/answers_round9_boat.md confB DIV 6.1 (A; A? for each boat's figure)).
/// Stock VIIC 7.79 m, IXC 9.87 m before the model's shift. `None` as
/// [`model_snorkel_head`].
fn equipment_snorkel_head(m: &opensh_assets::Model, length: f64) -> Option<f64> {
    let e = m.extensibles.iter().find(|e| e.snorkel || e.kind == 5)?;
    let head = m
        .parts
        .iter()
        .filter(|p| p.node == e.node)
        .map(|p| p.transform.w_axis.y + p.mesh.bounds.max.y)
        .reduce(f32::max)?;
    let head = f64::from(head) + f64::from(e.max_height.max(0.0));
    (head > 0.0 && head <= MODEL_TOWER_SHARE.1 * length).then_some(head)
}

/// A positive cfg float; tolerates a decimal comma (one mod cfg) and inline comments.
fn cfg_f(section: &Section, key: &str) -> Option<f64> {
    let x = opensh_formats::ini::parse_f64_comma(section.get(key)?)?;
    (x.is_finite() && x > 0.0).then_some(x)
}

fn ship_params(unit: &Section, sim: Option<UnitTree<'_>>) -> ShipParams {
    let f = |path: &str| sim.and_then(|s| s.f(path));
    let length = cfg_f(unit, "Length").unwrap_or(50.0);
    let beam = cfg_f(unit, "Width")
        .or_else(|| cfg_f(unit, "Beam"))
        .unwrap_or(length * 0.14);
    let draught = cfg_f(unit, "Draft")
        .or_else(|| f("obj_Hydro.Surfaced.draught"))
        .unwrap_or(length * 0.06);
    // Mass (kg): the `.sim`'s `obj_Hydro.mass`, else (also where it is 0) its surfaced
    // `displacement`, both long tons for every floating unit, ship or submarine
    // (twoteam/answers_round7_dive.md r6dive DIV 9.5 the ships' masses (A)); a `.sim` without
    // a surfaced displacement takes the default [`DEFAULT_DISPLACEMENT`]. The cfg's
    // `Displacement` is never the mass (it counts tonnage only;
    // twoteam/answers_round9_boat.md r7dive DIV 9.5 (A)). A record with both 0 leaves the
    // original's hull without mass (a broken unit); *ours*: the default too, as for a unit
    // without a `.sim`.
    let mass = f("obj_Hydro.mass")
        .or_else(|| f("obj_Hydro.Surfaced.displacement"))
        .unwrap_or(DEFAULT_DISPLACEMENT)
        * LONG_TON;
    let max_speed = f("Propulsion.max_speed")
        .or_else(|| cfg_f(unit, "MaxSpeed"))
        .unwrap_or(0.0);
    let drag = |state: &str| HydroDrag {
        lr: f(&format!("obj_Hydro.{state}.drag.LR")).unwrap_or(0.0),
        ud: f(&format!("obj_Hydro.{state}.drag.UD")).unwrap_or(0.0),
        fr: f(&format!("obj_Hydro.{state}.drag.FR")).unwrap_or(0.0),
    };
    ShipParams {
        hull: HullDims {
            length,
            beam,
            draught,
        },
        mast: cfg_f(unit, "Mast"),
        mass,
        propulsion: Propulsion {
            max_speed: max_speed * KNOT,
            power: f("Propulsion.eng_power").unwrap_or(0.0) * HORSEPOWER,
            rpm: f("Propulsion.eng_rpm").unwrap_or(0.0),
        },
        telegraph: Telegraph::STOCK,
        rudder_drag: f("Rudders.drag").unwrap_or(0.0),
        rudder_prop_fact: sim.map_or(0.0, |s| s.signed("Rudders.prop_fact")),
        drag_surfaced: drag("Surfaced"),
        drag_submerged: drag("Submerged"),
        gc_height: sim
            .and_then(|s| s.tree.number(&format!("{}obj_Hydro.gc_height", s.prefix)))
            .unwrap_or(0.0),
        max_force: f("Propulsion.max_force").unwrap_or(0.0),
        fr_ratio: f("obj_Hydro.fr_ratio").unwrap_or(0.0),
        unit_type: unit
            .get_i64("UnitType")
            .and_then(|t| i32::try_from(t).ok())
            .unwrap_or(-1),
        propellers: sim.map(
            |s| match s.tree.get(&format!("{}Propulsion.Propellers", s.prefix)) {
                Some(controllers::Value::Array(v)) => v.len() as u32,
                _ => 0,
            },
        ),
        ..ShipParams::default()
    }
}

/// A submarine's cfg speeds replace its `.sim`'s when they differ by more than this (m/s):
/// a copied `.sim` (stock IXD2). *Tuning* (the other stock boats differ by ≤ 0.3 kt, the
/// XXI's submerged speed).
const SPEED_MISMATCH: f64 = 0.5 * KNOT;

/// The museum's dive time of a boat (s): `Dive time: <n> sec` in the `Text` of the unit's
/// English museum log `<stem>_en.log` (`notes/formats/log.md`); `None` without one.
fn museum_dive_time(vfs: &Vfs, entry: &UnitEntry) -> Option<f64> {
    let path = entry.companion("log");
    let path = format!("{}_en.log", path.strip_suffix(".log").unwrap_or(&path));
    let bytes = vfs.read(&path).ok()?;
    let ini = Ini::parse(&bytes, Comments::for_extension("log"));
    museum_field(ini.get("MUSEUM", "Text")?, "Dive time")
}

/// The first number of the `Label: value` field `label` of a museum `Text` (fields
/// separated by `|`, label case-insensitive).
fn museum_field(text: &str, label: &str) -> Option<f64> {
    text.split('|').find_map(|field| {
        let (key, value) = field.split_once(':')?;
        if !key.trim().eq_ignore_ascii_case(label) {
            return None;
        }
        let number: String = value
            .trim()
            .chars()
            .take_while(|c| c.is_ascii_digit() || *c == '.')
            .collect();
        number.parse::<f64>().ok().filter(|x| *x > 0.0)
    })
}

fn submarine_params(
    ini: &Ini,
    unit: &Section,
    tree: Option<&PropertyTree>,
    museum_dive_time: Option<f64>,
) -> SubmarineParams {
    // A `unit_Submarine` tree embeds `unit_Ship`; a few mod boats carry a bare `unit_Ship`.
    let ship_tree = tree.map(|t| UnitTree {
        tree: t,
        prefix: if t.class == "unit_Submarine" {
            "unit_Ship."
        } else {
            ""
        },
    });
    let mut ship = ship_params(unit, ship_tree);
    if let Some(engine) = ini.section("EngineProperties") {
        for (slot, key) in ship.telegraph.fractions.iter_mut().zip(Telegraph::KEYS) {
            if let Some(x) = engine.get_f64(key) {
                *slot = x;
            }
        }
    }
    let sub = |path: &str| tree.and_then(|t| tree_f(t, path));
    let ship_f = |path: &str| ship_tree.and_then(|s| s.f(path));
    let electric_speed = sub("E_propulsion.max_speed")
        .or_else(|| cfg_f(unit, "MaxSpeedSubmerged"))
        .unwrap_or(0.0);
    let defaults = Depths::default();
    let props = ini.section("Properties");
    let depth = |key: &str, default: f64| props.and_then(|p| cfg_f(p, key)).unwrap_or(default);
    let endurance = |state: &str| Endurance {
        range: sub(&format!("Ranges.{state}.miles")).unwrap_or(0.0) * NAUTICAL_MILE,
        speed: sub(&format!("Ranges.{state}.knots")).unwrap_or(0.0) * KNOT,
    };
    // The `.sim`'s tonnes are long tons (twoteam/diving_spec_two_team.md 3.1, 9.5 (A), round
    // 6): its `mass`, else the surfaced displacement, is the boat's weight.
    let surfaced_tonnes = ship_f("obj_Hydro.Surfaced.displacement");
    if let Some(t) = ship_f("obj_Hydro.mass").or(surfaced_tonnes) {
        ship.mass = t * LONG_TON;
    }
    let surfaced_mass = surfaced_tonnes.map_or(ship.mass, |t| t * LONG_TON);
    let submerged_mass =
        ship_f("obj_Hydro.Submerged.displacement").map_or(surfaced_mass * 1.14, |t| t * LONG_TON);
    // Speeds: the `.sim`'s, unless the cfg differs by more than
    // [`SPEED_MISMATCH`] in either: then the cfg's (both), keeping the `.sim`'s power and
    // drag. Only the stock IXD2 differs: its `.sim` holds the IXC's 18.3 / 7.3 kt, its cfg
    // 19.3 / 6.9 kt, which matches the manual (`documentation/simulation/unit-data.md`, "Unit data").
    let cfg_speeds = match (cfg_f(unit, "MaxSpeed"), cfg_f(unit, "MaxSpeedSubmerged")) {
        (Some(s), Some(e)) => Some((s * KNOT, e * KNOT)),
        _ => None,
    };
    let mut electric_speed = electric_speed * KNOT;
    if let Some((s, e)) = cfg_speeds
        && ((s - ship.max_speed()).abs() > SPEED_MISMATCH
            || (e - electric_speed).abs() > SPEED_MISMATCH)
    {
        tracing::debug!(
            "{}: cfg speeds {:.1} / {:.1} kt replace the .sim's {:.1} / {:.1} kt",
            unit.get("ClassName").unwrap_or("?"),
            s / KNOT,
            e / KNOT,
            ship.max_speed() / KNOT,
            electric_speed / KNOT
        );
        ship.propulsion.max_speed = s;
        electric_speed = e;
    }
    let mut params = SubmarineParams {
        cfg_speeds,
        electric: Propulsion {
            max_speed: electric_speed,
            power: sub("E_propulsion.eng_power").unwrap_or(0.0) * HORSEPOWER,
            rpm: sub("E_propulsion.eng_rpm").unwrap_or(0.0),
        },
        submerged_mass,
        surfaced_mass,
        sim_surfaced_draught: ship_f("obj_Hydro.Surfaced.draught").unwrap_or(0.0),
        fr_ratio: ship_f("obj_Hydro.fr_ratio").unwrap_or(0.0),
        max_force: ship_f("Propulsion.max_force").unwrap_or(0.0),
        plane_places: [None; 2],
        rudder_place: None,
        hull_length: None,
        model_shift: [0.0; 2],
        model_keel: None,
        depths: Depths {
            surface: depth("SurfaceDepth", defaults.surface),
            keel: ship.hull.draught,
            periscope: depth("PeriscopeDepth", defaults.periscope),
            snorkel: depth("SnorkelDepth", defaults.snorkel),
            crash: depth("CrashDepth", defaults.crash),
            max: depth("MaxDepth", defaults.max),
            torpedo_launch: depth("TorpLaunchMaxDepth", defaults.torpedo_launch),
        },
        range_surfaced: endurance("Surfaced"),
        range_submerged: endurance("Submerged"),
        screw_count: ship_tree.map_or(0, |s| {
            match s.tree.get(&format!("{}Propulsion.Propellers", s.prefix)) {
                Some(controllers::Value::Array(v)) => v.len() as u32,
                _ => 0,
            }
        }),
        submerged_draught: ship_f("obj_Hydro.Submerged.draught").unwrap_or(0.0),
        hull_crush: None,
        ballast_flood_speed: sub("Ballast.ManBT_flood_speed").unwrap_or(0.0),
        dive_plane_drag: [
            sub("Front_diveplane.drag").unwrap_or(0.0),
            sub("Rear_diveplane.drag").unwrap_or(0.0),
        ],
        dive_plane_prop_fact: tree.map_or([0.0; 2], |t| {
            [
                signed_f(t, "Front_diveplane.prop_fact"),
                signed_f(t, "Rear_diveplane.prop_fact"),
            ]
        }),
        museum_dive_time,
        ship,
        handling: Box::default(),
        masts: Box::default(),
        tower_top: None,
        snorkel_head: None,
        screws: None,
        screw_radius: None,
        fittings: Default::default(),
        tube_mouths: Box::default(),
    };
    params.depths.keel = params.surfaced_draught();
    params.handling = Box::new(SubmarineHandling::derive(&params));
    params
}

/// Places the boat's model on her body (twoteam/diving_spec_two_team.md 4.1 (A), round 7;
/// twoteam/answers_round7_dive.md r6dive DIV 4.1 the model against the datum (A; A? which
/// box)): the hull part's lowest point at the gauge's datum and its centre of gravity (at
/// `fr_ratio` of the hull part's box from its aft end) on the reference point's line;
/// [`SubmarineParams::model_shift`] and every model point stored in the parameters moved by
/// it. Nothing moves without a believable hull ([`model_keel`]).
fn shift_model_points(params: &mut SubmarineParams, m: &opensh_assets::Model) {
    let Some(keel) = params.model_keel else {
        return;
    };
    let up = keel - params.depths.keel;
    let fr = params.forward_share();
    let cg = hull_part(m).map_or(0.0, |p| {
        let b = p.mesh.bounds;
        let z = b.max.z - fr as f32 * (b.max.z - b.min.z);
        f64::from(p.transform.transform_point3(glam::Vec3::new(0.0, 0.0, z)).z)
    });
    let along = -cg;
    params.model_shift = [along, up];
    let lift = |h: &mut Option<f64>| {
        if let Some(h) = h.as_mut() {
            *h += up;
        }
    };
    lift(&mut params.tower_top);
    lift(&mut params.snorkel_head);
    for mast in params.masts.iter_mut().flatten() {
        lift(&mut mast.housed_head);
    }
    if let Some([a, h]) = params.screws.as_mut() {
        *a = (*a + along).abs();
        *h += up;
    }
    for mouth in params.tube_mouths.iter_mut().flatten() {
        mouth[1] += up;
        mouth[2] += along;
    }
    for place in params
        .plane_places
        .iter_mut()
        .chain(std::iter::once(&mut params.rudder_place))
        .flatten()
    {
        place[1] += up;
    }
}

/// The hull part of a boat's model: its longest part.
fn hull_part(m: &opensh_assets::Model) -> Option<&opensh_assets::model::Part> {
    let span = |p: &opensh_assets::model::Part| {
        let (a, b) = (
            p.transform.transform_point3(p.mesh.bounds.min),
            p.transform.transform_point3(p.mesh.bounds.max),
        );
        (a.z - b.z).abs()
    };
    m.parts.iter().max_by(|x, y| span(x).total_cmp(&span(y)))
}

/// The hull part's own bounding box in its node's frame (the longest part, as
/// [`model_keel`]; not grown by its children): the box the centre of gravity is placed in
/// (twoteam/diving_spec_two_team.md 3.1 (A), round 7; A? which box).
fn hull_box(m: &opensh_assets::Model) -> Option<opensh_core::bounds::Aabb> {
    hull_part(m).map(|p| p.mesh.bounds)
}

/// Where each pair of a boat's planes sits ([m forward of the centre of gravity; m above
/// the model's origin]): along the hull the own offset of the pair's first node the `.sim`
/// names in `Front_diveplane.Objects` / `Rear_diveplane.Objects` (the `<marker>` entry left
/// out) within the node it hangs under, less the centre of gravity's place, which lies at
/// `forward` (`fr_ratio`) of the hull part's own box from its aft end
/// (twoteam/diving_spec_two_team.md 3.1 (A), rounds 6 and 7; twoteam/answers_round7_dive.md
/// r6dive DIV 3.1 the planes' place along the hull (A); a node nested under another than the
/// hull counts its offset there only, A?); the height is the node's model-space height.
/// `None` when the `.sim` names none the model has (the model's bow is −Z). The third is the
/// rudder's, from `Rudders.Objects` (a submarine's under `unit_Ship`) the same way
/// (twoteam/answers_round9_boat.md r7dive DIV 9.4 (A)).
fn plane_places(
    m: &opensh_assets::Model,
    tree: Option<&PropertyTree>,
    forward: f64,
) -> [Option<[f64; 2]>; 3] {
    let norm = |s: &str| {
        s.split_whitespace()
            .collect::<Vec<_>>()
            .join("_")
            .to_ascii_lowercase()
    };
    // The centre of gravity along the hull (node frame; the box's aft end is its +Z end).
    let cg = hull_box(m).map_or(0.0, |b| {
        f64::from(b.max.z) - forward * f64::from(b.max.z - b.min.z)
    });
    let place = |key: &str| -> Option<[f64; 2]> {
        let names = tree?.get(key).and_then(controllers::Value::as_strings)?;
        let first = names
            .map(str::trim)
            .filter(|s| !s.is_empty() && *s != "<marker>")
            .find_map(|name| {
                let want = norm(name);
                m.nodes.iter().position(|n| norm(&n.name) == want)
            })?;
        // The node's model-space origin (its chain of transforms from the root) for the
        // height; its own offset within its parent for the place along the hull.
        let mut at = Some(first);
        let mut world = glam::Mat4::IDENTITY;
        while let Some(i) = at {
            world = m.nodes[i].local * world;
            at = m.nodes[i].parent.filter(|&p| p < i);
        }
        let own = f64::from(m.nodes[first].local.w_axis.z);
        Some([cg - own, f64::from(world.w_axis.y)])
    };
    [
        place("Front_diveplane.Objects"),
        place("Rear_diveplane.Objects"),
        // A submarine's `.sim` holds the rudder under its ship part.
        place("unit_Ship.Rudders.Objects").or_else(|| place("Rudders.Objects")),
    ]
}

/// File stem of a virtual path.
fn stem_of(path: &str) -> &str {
    let file = path.rsplit('/').next().unwrap_or(path);
    opensh_vfs::without_extension(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn section(text: &str) -> Ini {
        Ini::parse_str(text, Comments::for_extension("cfg"))
    }

    #[test]
    fn cfg_values_and_telegraph() {
        let ini = section(
            "[Unit]\nClassName=SSTest\nMaxSpeed=17.0\nMaxSpeedSubmerged=7.6\nLength=67,4\n\
             Width=5.3\n[Properties]\nCrashDepth=70;meters\nSurfaceDepth=5.8;meters\n\
             [EngineProperties]\nAheadSlow=0.2\nBackFull=-0.5\n",
        );
        let p = submarine_params(&ini, ini.section("Unit").unwrap(), None, None);
        assert!((p.ship.max_speed() - 17.0 * KNOT).abs() < 1e-12);
        assert!((p.electric.max_speed - 7.6 * KNOT).abs() < 1e-12);
        assert_eq!(p.ship.hull.length, 67.4);
        assert_eq!(p.ship.hull.beam, 5.3);
        assert_eq!(p.depths.crash, 70.0);
        assert_eq!(p.depths.surface, 5.8);
        assert_eq!(p.depths.max, 300.0);
        assert_eq!(p.ship.telegraph.fractions[5], 0.2);
        assert_eq!(p.ship.telegraph.fractions[1], -0.5);
        assert_eq!(p.ship.telegraph.fractions[9], 1.0);
        assert!(p.ship.mass > 0.0 && p.submerged_mass > p.ship.mass);
    }

    /// The keel comes from the longest part (the hull), not a lower small one (a pack's
    /// tower emblem hangs 18 m down); an implausible hull gives none.
    #[test]
    fn model_keel_from_the_hull() {
        use glam::{Mat4, Vec3};
        use opensh_assets::model::{MeshAsset, Part};
        use std::sync::Arc;
        let part = |lo: Vec3, hi: Vec3| Part {
            name: String::new(),
            node: 0,
            transform: Mat4::IDENTITY,
            mesh: Arc::new(MeshAsset {
                bounds: opensh_core::bounds::Aabb::new(lo, hi),
                ..MeshAsset::default()
            }),
        };
        let mut m = opensh_assets::Model::default();
        m.parts.push(part(
            Vec3::new(-3.0, -4.53, -33.0),
            Vec3::new(3.0, 2.0, 34.0),
        ));
        m.parts.push(part(
            Vec3::new(0.0, -18.0, -3.0),
            Vec3::new(0.1, -17.0, -2.8),
        ));
        assert_eq!(model_keel(&m, 67.4), Some(f64::from(4.53f32)));
        assert_eq!(model_keel(&m, 400.0), None);
        assert_eq!(model_keel(&opensh_assets::Model::default(), 67.4), None);
    }

    /// The tower's top is the highest point under the periscopes' parent node, the masts
    /// left out (a raised-at-rest mast would stand far above it); none without masts.
    #[test]
    fn model_tower_top_leaves_out_the_masts() {
        use glam::{Mat4, Vec3};
        use opensh_assets::model::{Extensible, MeshAsset, ModelNode, Part};
        use std::sync::Arc;
        let node = |name: &str, parent| ModelNode {
            name: name.into(),
            parent,
            local: Mat4::IDENTITY,
        };
        let part = |node, lo: Vec3, hi: Vec3| Part {
            name: String::new(),
            node,
            transform: Mat4::IDENTITY,
            mesh: Arc::new(MeshAsset {
                bounds: opensh_core::bounds::Aabb::new(lo, hi),
                ..MeshAsset::default()
            }),
        };
        let mut m = opensh_assets::Model {
            nodes: vec![
                node("hull", None),
                node("tower", Some(0)),
                node("tube", Some(1)),
            ],
            ..opensh_assets::Model::default()
        };
        m.parts.push(part(
            0,
            Vec3::new(-3.0, -4.5, -33.0),
            Vec3::new(3.0, 2.0, 34.0),
        ));
        m.parts.push(part(
            1,
            Vec3::new(-1.0, 1.0, -4.0),
            Vec3::new(1.0, 5.72, 4.0),
        ));
        m.parts.push(part(
            2,
            Vec3::new(-0.1, 2.0, 0.0),
            Vec3::new(0.1, 10.0, 0.2),
        ));
        assert_eq!(model_tower_top(&m, 67.0), None, "no masts");
        m.extensibles.push(Extensible {
            node: 2,
            kind: 0,
            max_height: 5.0,
            ext_time: 10.0,
            snorkel: false,
        });
        assert_eq!(model_tower_top(&m, 67.0), Some(f64::from(5.72f32)));
        assert_eq!(model_tower_top(&m, 400.0), None, "implausible");
    }

    /// The planes' and the rudder's arms are measured from the centre of gravity, which
    /// lies at `fr_ratio` of the hull part's own box from its aft (+Z) end, not from the
    /// model's origin: a hull box reaching 33 m forward and 37 m aft of the origin puts the
    /// centre of gravity 2 m aft of it at ½.
    #[test]
    fn plane_arms_from_the_centre_of_gravity() {
        use glam::{Mat4, Vec3};
        use opensh_assets::model::{MeshAsset, ModelNode, Part};
        use opensh_formats::controllers::{Property, Value};
        use std::sync::Arc;
        let node = |name: &str, parent, at: Vec3| ModelNode {
            name: name.into(),
            parent,
            local: Mat4::from_translation(at),
        };
        let mut m = opensh_assets::Model {
            nodes: vec![
                node("hull", None, Vec3::new(0.0, 1.0, 0.0)),
                node("plane_F", Some(0), Vec3::new(0.0, -3.0, -22.5)),
                node("plane_B", Some(0), Vec3::new(0.0, -2.5, 30.0)),
                node("rudder", Some(0), Vec3::new(0.0, -2.0, 31.0)),
            ],
            ..opensh_assets::Model::default()
        };
        m.parts.push(Part {
            name: String::new(),
            node: 0,
            transform: Mat4::IDENTITY,
            mesh: Arc::new(MeshAsset {
                bounds: opensh_core::bounds::Aabb::new(
                    Vec3::new(-3.0, -4.5, -33.0),
                    Vec3::new(3.0, 2.0, 37.0),
                ),
                ..MeshAsset::default()
            }),
        });
        let objects = |names: &[&str]| Property {
            name: "Objects".into(),
            value: Value::Array(names.iter().map(|s| Value::Str((*s).into())).collect()),
        };
        let part = |name: &str, names: &[&str]| Property {
            name: name.into(),
            value: Value::Struct(vec![objects(names)]),
        };
        let tree = PropertyTree {
            class: String::new(),
            properties: vec![
                part("Front_diveplane", &["<marker>", "Plane F"]),
                part("Rear_diveplane", &["plane_B"]),
                Property {
                    name: "unit_Ship".into(),
                    value: Value::Struct(vec![part("Rudders", &["rudder"])]),
                },
            ],
            diagnostics: Vec::new(),
        };
        let near = |got: Option<[f64; 2]>, want: [f64; 2]| {
            let g = got.expect("a place");
            assert!(
                (g[0] - want[0]).abs() < 1e-9 && (g[1] - want[1]).abs() < 1e-9,
                "{g:?} {want:?}"
            );
        };
        let [bow, stern, rudder] = plane_places(&m, Some(&tree), 0.5);
        // 24.5 m forward and 28 m aft of the centre of gravity (22.5 and 30 from the origin);
        // the height is the node's model-space height.
        near(bow, [24.5, -2.0]);
        near(stern, [-28.0, -1.5]);
        near(rudder, [-29.0, -1.0]);
        // A centre of gravity farther aft (`fr_ratio` 0.4: 9 m aft of the origin) lengthens
        // the bow arm and shortens the stern one.
        let [bow, stern, _] = plane_places(&m, Some(&tree), 0.4);
        near(bow, [31.5, -2.0]);
        near(stern, [-21.0, -1.5]);
        // No `.sim` record: no place, so no moment.
        assert_eq!(plane_places(&m, None, 0.5), [None; 3]);
    }

    #[test]
    fn museum_dive_time_field() {
        let text = "Displacement (surfaced): 761 tons||Diving depth: 150 m|Dive time: 27 sec|";
        assert_eq!(museum_field(text, "Dive time"), Some(27.0));
        assert_eq!(museum_field(text, "diving depth"), Some(150.0));
        assert_eq!(museum_field(text, "Range"), None);
    }

    #[test]
    fn stem() {
        assert_eq!(stem_of("data/Sea/NX/NX.cfg"), "NX");
    }
}
