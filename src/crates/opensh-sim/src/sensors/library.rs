//! The boats' electronic sets and decoys from the data, and which boat carries which on a
//! date (`documentation/simulation/sensors.md`, "Radar, warning receivers and decoys").
//!
//! - Sets: `SensorData` controllers of `data/Library/Sensors.dat` (`SensorType` 1 radar, 4
//!   radar warning receiver). A set is named by the root node of the controller's node (the
//!   packs put the controller on a child: the rotating aerial `<fmo_ant>`, a `...Part1`
//!   mesh). Names the file does not hold are looked up in the other library `.dat` files
//!   that contain the name.
//! - Decoys: `data/Library/Sensors.sim`, one node per decoy type carrying `amun_Bold`
//!   (`life_time` in minutes: the data's own descriptions say "3-5 minutes" for 5, "12-15"
//!   for 15; `surface`) and `wpn_BoldsLauncher` (`bolds_count`, `eject_speed`).
//! - Fitting: the boat's [`BoatFit`] (`crate::fit`, shared with the career: the default
//!   fit per year of `Basic.cfg` `[SUBMARINE_AMMO<n>]`, changed by purchases) holds a
//!   string id per slot; `[EQUIP4]` radars, `[EQUIP5]` warning receivers and `[EQUIP6]`
//!   decoys turn it into the set's node name (`Name<k>`, radars one per boat:
//!   `Name<k><j>` for `Sub<k><j>`). The player boats' `.sns` radar and warning nodes are
//!   `NULL` in every set: the fit comes from these tables only.

use std::collections::BTreeMap;

use opensh_formats::controllers::{self, PropertyTree, Value};
use opensh_formats::ini::Ini;
use opensh_formats::scene::Scene;
use opensh_vfs::Vfs;

use crate::air::RadarSet;
use crate::fit::{BoatFit, Slot};
use crate::state::{ClassParams, SimState, UnitId};

/// The boats' sensor library.
pub const BOAT_SENSORS_DAT: &str = "data/Library/Sensors.dat";
/// The decoys' simulation file.
pub const BOAT_SENSORS_SIM: &str = "data/Library/Sensors.sim";
/// The AI units' sensor library (enemy radars).
pub const AI_SENSORS_DAT: &str = "data/Library/AI_Sensors.dat";
/// The career's equipment tables.
pub use crate::weapons::load::BASIC_CFG;
use crate::weapons::load::read_basic;
/// The library folder searched for sets missing from [`BOAT_SENSORS_DAT`].
const LIBRARY_DIR: &str = "data/Library";

/// What an electronic set does (`SensorData` `SensorType`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SetKind {
    /// `SensorType` 1: a search radar.
    Radar,
    /// `SensorType` 4: a radar warning receiver.
    Warning,
}

/// One radar or warning receiver of the boats' library (SI units, angles in radians).
#[derive(Debug, Clone, PartialEq)]
pub struct ElectronicSet {
    /// The set's node name (`FuMO29GEMA`, `FuMB1Metox`, ...), as the tables name it.
    pub name: String,
    /// Radar or warning receiver.
    pub kind: SetKind,
    /// Range against the reference target (m; `MaxRange`).
    pub max_range: f64,
    /// `PreciseRange` (m; warning receivers: equal to `MaxRange`; radars 0). Recorded.
    pub precise_range: f64,
    /// Reference echo area (m²; `Surface`; radars 40 or 20, the better sets 20; reading
    /// Likely: the echo that is seen at the full range).
    pub surface: f64,
    /// One search of the whole window (s; `SweepPeriod`).
    pub sweep_period: f64,
    /// Beam width (`SweepArc`, radians).
    pub beam: f64,
    /// Chance that a target in range is seen when the beam passes it (`ProbInsideArc`).
    pub prob_in_beam: f64,
    /// The aerial turns (`Revolving`; the packs' rotating sets).
    pub revolving: bool,
    /// Relative bearings covered, clockwise from the bow (`Bearing[]`, merged across
    /// north: `0..20` and `340..360` give one window `-20..20`), as (start, length).
    pub windows: Vec<(f64, f64)>,
    /// Aerial heights at which it works (m above the sea; `MinSensorHeight`,
    /// `MaxSensorHeight`).
    pub sensor_heights: (f64, f64),
}

impl ElectronicSet {
    /// Whether the set sees the whole horizon.
    pub fn all_round(&self) -> bool {
        self.windows.iter().map(|w| w.1).sum::<f64>() >= std::f64::consts::TAU - 1e-6
    }

    /// Whether a relative bearing (radians, clockwise from the bow) lies in a window.
    pub fn covers(&self, rel: f64) -> bool {
        let rel = rel.rem_euclid(std::f64::consts::TAU);
        self.windows
            .iter()
            .any(|&(start, len)| (rel - start).rem_euclid(std::f64::consts::TAU) <= len + 1e-9)
    }

    /// The stock FuMO 29 (`FuMO29GEMA`, stock `Sensors.dat`), for tests.
    pub fn stock_gema() -> Self {
        Self {
            name: "FuMO29GEMA".into(),
            kind: SetKind::Radar,
            max_range: 7500.0,
            precise_range: 0.0,
            surface: 40.0,
            sweep_period: 5.0,
            beam: 5f64.to_radians(),
            prob_in_beam: 0.95,
            revolving: false,
            windows: merge_windows(&[(0.0, 20.0), (340.0, 360.0)]),
            sensor_heights: (1.0, 20_000.0),
        }
    }

    /// The stock Metox (`FuMB1Metox`, stock `Sensors.dat`), for tests.
    pub fn stock_metox() -> Self {
        Self {
            name: "FuMB1Metox".into(),
            kind: SetKind::Warning,
            max_range: 4000.0,
            precise_range: 4000.0,
            surface: 0.0,
            sweep_period: 15.0,
            beam: 0.0,
            prob_in_beam: 0.0,
            revolving: false,
            windows: vec![(0.0, std::f64::consts::TAU)],
            sensor_heights: (1.0, 25_000.0),
        }
    }
}

/// Merges bearing windows given in degrees (min, max) into (start, length) radians;
/// windows touching across north become one.
pub fn merge_windows(degrees: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let mut w: Vec<(f64, f64)> = degrees
        .iter()
        .filter(|(a, b)| b > a)
        .map(|&(a, b)| (a.rem_euclid(360.0), (b - a).min(360.0)))
        .collect();
    w.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out: Vec<(f64, f64)> = Vec::new();
    for (s, l) in w {
        match out.last_mut() {
            Some(last) if s <= last.0 + last.1 + 1e-9 => {
                last.1 = (s + l - last.0).max(last.1);
            }
            _ => out.push((s, l)),
        }
    }
    // Join the last window with the first across 360°.
    if out.len() > 1 {
        let first = out[0];
        let last = *out.last().unwrap_or(&first);
        if first.0 <= 1e-9 && last.0 + last.1 >= 360.0 - 1e-9 {
            out.pop();
            out[0] = (last.0, last.1 + first.1);
        }
    }
    out.into_iter()
        .map(|(s, l)| (s.to_radians(), l.min(360.0).to_radians()))
        .collect()
}

/// One decoy type (`amun_Bold` and `wpn_BoldsLauncher` of one node).
#[derive(Debug, Clone, PartialEq)]
pub struct DecoyType {
    /// Node name (`BoldType1`..`BoldType5`).
    pub name: String,
    /// How long the decoy works (s; `life_time` minutes × 60).
    pub life: f64,
    /// Its echo for active sonar (m²; `surface`; reading Likely: sonar's echo areas use the
    /// same unit).
    pub surface: f64,
    /// Its noise for hydrophones (`noise`; 0 in every set: the decoy is silent).
    pub noise: f64,
    /// Decoys carried (`bolds_count`).
    pub count: u32,
    /// Speed it leaves the launcher at (m/s; `eject_speed`).
    pub eject_speed: f64,
}

impl DecoyType {
    /// The stock first decoy (`BoldType1`), for tests.
    pub fn stock_first() -> Self {
        Self {
            name: "BoldType1".into(),
            life: 300.0,
            surface: 250.0,
            noise: 0.0,
            count: 10,
            eject_speed: 5.0,
        }
    }
}

/// The boats' electronic sets, the decoy types and the enemy radar sets of a data set.
#[derive(Debug, Clone, Default)]
pub struct ElectronicsLibrary {
    sets: BTreeMap<String, ElectronicSet>,
    decoys: BTreeMap<String, DecoyType>,
    enemy_radars: BTreeMap<String, RadarSet>,
}

impl ElectronicsLibrary {
    /// Reads the libraries (missing files leave their part empty, logged).
    pub fn load(vfs: &Vfs) -> Self {
        let mut lib = Self::default();
        let dat = scene(vfs, BOAT_SENSORS_DAT);
        if let Some(dat) = &dat {
            lib.add_sets(dat);
        }
        if let Some(sim) = scene(vfs, BOAT_SENSORS_SIM) {
            let name_of = |id| {
                dat.as_ref()
                    .and_then(|d| d.name(id))
                    .or_else(|| sim.name(id))
                    .map(|s| s.trim().to_string())
            };
            let mut found: BTreeMap<String, DecoyType> = BTreeMap::new();
            for c in &sim.controllers {
                let (Some(t), Some(name)) = (tree(c), name_of(c.target)) else {
                    continue;
                };
                let d = found.entry(name.to_ascii_lowercase()).or_insert(DecoyType {
                    name: name.clone(),
                    life: 0.0,
                    surface: 0.0,
                    noise: 0.0,
                    count: 0,
                    eject_speed: 0.0,
                });
                match c.class.as_str() {
                    "amun_Bold" => {
                        d.life = t.number("life_time").unwrap_or(0.0) * 60.0;
                        d.surface = t.number("surface").unwrap_or(0.0);
                        d.noise = t
                            .get("noise")
                            .and_then(|v| match v {
                                Value::Int(i) => Some(f64::from(*i)),
                                Value::Float(f) => Some(f64::from(*f)),
                                _ => None,
                            })
                            .unwrap_or(0.0);
                    }
                    "wpn_BoldsLauncher" => {
                        d.count = t
                            .get("bolds_count")
                            .and_then(Value::as_i32)
                            .unwrap_or(0)
                            .max(0) as u32;
                        d.eject_speed = t.number("eject_speed").unwrap_or(0.0);
                    }
                    _ => {}
                }
            }
            lib.decoys = found.into_iter().filter(|(_, d)| d.life > 0.0).collect();
        }
        if let Some(dat) = scene(vfs, AI_SENSORS_DAT) {
            for c in dat.controllers.iter().filter(|c| c.class == "obj_Sensor") {
                let (Some(t), Some(name)) = (tree(c), dat.name(c.target)) else {
                    continue;
                };
                if t.get("Type").and_then(Value::as_i32) == Some(1)
                    && let Some(max_range) = t.number("MaxRange").filter(|r| *r > 0.0)
                {
                    lib.enemy_radars.insert(
                        name.trim().to_ascii_lowercase(),
                        RadarSet {
                            name: name.trim().into(),
                            max_range,
                            min_surface: t.number("MinSurface").unwrap_or(0.0),
                        },
                    );
                }
            }
        }
        lib
    }

    fn add_sets(&mut self, dat: &Scene) {
        self.add_sets_named(dat, &[]);
    }

    /// [`Self::add_sets`]; a controller whose node chain (its node up to the root) holds
    /// one of `wanted` is also filed under that name (the packs' FuMB 37 sets hang below
    /// another root in their files).
    fn add_sets_named(&mut self, dat: &Scene, wanted: &[String]) {
        for c in dat.controllers.iter().filter(|c| c.class == "SensorData") {
            let Some(t) = tree(c) else { continue };
            // The set's name is its root node's.
            let mut id = c.target;
            let mut name = dat.name(id).map(str::to_string);
            let mut chain: Vec<String> = name.iter().cloned().collect();
            while let Some(n) = dat.node(id) {
                if dat.node(n.parent).is_none() {
                    break;
                }
                id = n.parent;
                name = dat.name(id).map(str::to_string);
                chain.extend(name.iter().cloned());
            }
            let Some(name) = name.map(|n| n.trim().to_string()) else {
                continue;
            };
            let alias = chain.iter().map(|n| n.trim()).find(|n| {
                !n.eq_ignore_ascii_case(&name) && wanted.iter().any(|w| w.eq_ignore_ascii_case(n))
            });
            if let Some(alias) = alias
                && let Some(set) = parse_set(&t, alias)
            {
                self.sets.entry(alias.to_ascii_lowercase()).or_insert(set);
            }
            if let Some(set) = parse_set(&t, &name) {
                self.sets.entry(name.to_ascii_lowercase()).or_insert(set);
            }
        }
    }

    /// Looks for sets the tables name but [`BOAT_SENSORS_DAT`] lacks in the other library
    /// `.dat` files that contain the name (the packs keep snorkel receivers elsewhere).
    pub fn resolve_missing(&mut self, vfs: &Vfs, names: &[String]) {
        // The decoys (`BoldType…`) are in the tables too but are no sets.
        let mut missing: Vec<&String> = names
            .iter()
            .filter(|n| {
                let key = n.to_ascii_lowercase();
                !self.sets.contains_key(&key) && !self.decoys.contains_key(&key)
            })
            .collect();
        if missing.is_empty() {
            return;
        }
        let mut files: Vec<String> = vfs
            .files_in(LIBRARY_DIR)
            .into_iter()
            .map(|e| e.path.clone())
            .filter(|p| p.to_ascii_lowercase().ends_with(".dat"))
            .filter(|p| !p.eq_ignore_ascii_case(BOAT_SENSORS_DAT))
            .collect();
        files.sort();
        // One read of the library for all its readers (`opensh_assets::library_scan`): a
        // file without sets adds none.
        let scan = opensh_assets::library_scan::LibraryScan::shared(vfs);
        for path in files {
            missing.retain(|n| !self.sets.contains_key(&n.to_ascii_lowercase()));
            if missing.is_empty() {
                break;
            }
            if !scan.may_hold(&path, &[opensh_assets::library_scan::Mark::SensorData]) {
                continue;
            }
            let Ok(bytes) = vfs.read(&path) else { continue };
            let hit = missing
                .iter()
                .any(|n| opensh_formats::search::contains_ignore_case(&bytes, n.as_bytes()));
            if !hit {
                continue;
            }
            match Scene::parse(&bytes) {
                Ok(dat) => {
                    let before = self.sets.len();
                    let wanted: Vec<String> = missing.iter().map(|n| n.to_string()).collect();
                    self.add_sets_named(&dat, &wanted);
                    tracing::debug!(path, added = self.sets.len() - before, "sets read");
                }
                Err(e) => tracing::debug!("{path}: {e}"),
            }
        }
    }

    /// A set by name (case-insensitive).
    pub fn set(&self, name: &str) -> Option<&ElectronicSet> {
        self.sets.get(&name.trim().to_ascii_lowercase())
    }

    /// Every set, by lower-case name.
    pub fn sets(&self) -> impl Iterator<Item = &ElectronicSet> {
        self.sets.values()
    }

    /// A decoy type by name.
    pub fn decoy(&self, name: &str) -> Option<&DecoyType> {
        self.decoys.get(&name.trim().to_ascii_lowercase())
    }

    /// Every decoy type.
    pub fn decoys(&self) -> impl Iterator<Item = &DecoyType> {
        self.decoys.values()
    }

    /// An enemy radar (`AI_Sensors.dat` `obj_Sensor` `Type` 1) by name.
    pub fn enemy_radar(&self, name: &str) -> Option<&RadarSet> {
        self.enemy_radars.get(&name.trim().to_ascii_lowercase())
    }

    /// Adds or replaces a set (tests, synthetic data).
    pub fn insert_set(&mut self, set: ElectronicSet) {
        self.sets.insert(set.name.to_ascii_lowercase(), set);
    }

    /// Adds or replaces a decoy type (tests).
    pub fn insert_decoy(&mut self, decoy: DecoyType) {
        self.decoys.insert(decoy.name.to_ascii_lowercase(), decoy);
    }
}

fn parse_set(t: &PropertyTree, name: &str) -> Option<ElectronicSet> {
    let kind = match t.get("SensorType").and_then(Value::as_i32)? {
        1 => SetKind::Radar,
        4 => SetKind::Warning,
        _ => return None,
    };
    let windows: Vec<(f64, f64)> = t
        .get("Bearing")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|v| {
                    let g = |k: &str| match v.get(k) {
                        Some(Value::Float(f)) => Some(f64::from(*f)),
                        Some(Value::Int(i)) => Some(f64::from(*i)),
                        _ => None,
                    };
                    Some((g("BearingMin")?, g("BearingMax")?))
                })
                .collect()
        })
        .unwrap_or_default();
    let windows = if windows.is_empty() {
        vec![(0.0, std::f64::consts::TAU)]
    } else {
        merge_windows(&windows)
    };
    Some(ElectronicSet {
        name: name.to_string(),
        kind,
        max_range: t.number("MaxRange").filter(|r| *r > 0.0)?,
        precise_range: t.number("PreciseRange").unwrap_or(0.0),
        surface: t.number("Surface").unwrap_or(0.0),
        sweep_period: t.number("SweepPeriod").unwrap_or(0.0),
        beam: t.number("SweepArc").unwrap_or(0.0).to_radians(),
        prob_in_beam: t.number("ProbInsideArc").unwrap_or(0.0),
        revolving: t
            .get("Revolving")
            .and_then(|v| match v {
                Value::Bool(b) => Some(*b),
                _ => None,
            })
            .unwrap_or(false),
        windows,
        sensor_heights: (
            t.number("MinSensorHeight").unwrap_or(0.0),
            t.number("MaxSensorHeight").unwrap_or(f64::INFINITY),
        ),
    })
}

/// The library file at `path`, parsed once for every reader (`opensh_assets::shared::scene`).
fn scene(vfs: &Vfs, path: &str) -> Option<std::sync::Arc<Scene>> {
    opensh_assets::shared::scene(vfs, path)
        .map_err(|e| tracing::warn!("{path}: {e}; no electronic sets"))
        .ok()
}

fn tree(c: &opensh_formats::scene::Controller) -> Option<PropertyTree> {
    match controllers::decode(c) {
        Ok(body) => body.tree().cloned(),
        Err(e) => {
            tracing::debug!("{}: {e}", c.class);
            None
        }
    }
}

/// An equipment category of the career's tables.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Category {
    /// `[EQUIP4]` radars.
    Radar,
    /// `[EQUIP5]` radar warning receivers.
    Warning,
    /// `[EQUIP6]` sonar decoys.
    Decoy,
}

impl Category {
    /// Every category.
    pub const ALL: [Category; 3] = [Category::Radar, Category::Warning, Category::Decoy];

    /// The `Basic.cfg` section.
    pub fn section(self) -> &'static str {
        match self {
            Category::Radar => "EQUIP4",
            Category::Warning => "EQUIP5",
            Category::Decoy => "EQUIP6",
        }
    }

    /// The boat-fit slot holding it (`crate::fit`).
    pub fn slot(self) -> Slot {
        match self {
            Category::Radar => Slot::Radar,
            Category::Warning => Slot::RadarWarningReceiver,
            Category::Decoy => Slot::DecoyLauncher,
        }
    }
}

/// A boat: type and version index of `Basic.cfg` `[SUBMARINE<type>]` `Name<version>`.
pub type Boat = (usize, usize);

/// One item of an equipment table: which set a fitted string id stands for.
#[derive(Debug, Clone, PartialEq)]
pub struct EquipItem {
    /// Category.
    pub category: Category,
    /// String id of its name in the menu strings (`NameIdx<k>`; the value a
    /// [`BoatFit`] holds).
    pub name_id: u32,
    /// First available (year, month).
    pub available: (i32, u32),
    /// Boats that can fit it: type, version (`None` = every version), set name.
    pub boats: Vec<(usize, Option<usize>, String)>,
    /// The set's name when the table gives one for no boat (`Name<k>` or `Name<k>0`).
    pub fallback_name: Option<String>,
}

impl EquipItem {
    /// The set's node name on `boat`, if the boat can fit it.
    pub fn name_for(&self, boat: Boat) -> Option<&str> {
        self.boats
            .iter()
            .find(|(t, v, _)| *t == boat.0 && v.is_none_or(|v| v == boat.1))
            .map(|(_, _, n)| n.as_str())
    }
}

/// The names of the sets a boat carries.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ElectronicsFit {
    /// Radar (`Sensors.dat` node name).
    pub radar: Option<String>,
    /// Radar warning receiver.
    pub warning: Option<String>,
    /// Decoy type (`Sensors.sim` node name).
    pub decoy: Option<String>,
}

/// The `[EQUIP4..6]` tables of `Basic.cfg`, read for one purpose: turning the string ids
/// of a [`BoatFit`] (`crate::fit`, the career's description of the boat) into set names.
/// Prices, dates and purchases are the career's (`opensh_campaign::refit`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct EquipmentTable {
    /// Every item of the three categories.
    pub items: Vec<EquipItem>,
    /// Boat version names (`[SUBMARINE<t>]` `Name<v>`).
    pub boats: Vec<Vec<String>>,
}

impl EquipmentTable {
    /// Reads `Basic.cfg` (empty when missing, logged).
    pub fn load(vfs: &Vfs) -> Self {
        Self::parse(&basic_or_default(vfs))
    }

    /// From a parsed `Basic.cfg`.
    pub fn parse(basic: &Ini) -> Self {
        let mut t = Self::default();
        for cat in Category::ALL {
            let Some(s) = basic.section(cat.section()) else {
                continue;
            };
            let nb = s.num("Nb").unwrap_or(0.0) as usize;
            for k in 0..nb.min(16) {
                let Some(name_id) = s.num(&format!("NameIdx{k}")) else {
                    continue;
                };
                let year = s.num(&format!("Year{k}")).unwrap_or(1939.0) as i32;
                let month = s.num(&format!("Month{k}")).unwrap_or(1.0) as u32;
                let subs = s.num(&format!("NbSub{k}")).unwrap_or(0.0) as usize;
                let common = s.value(&format!("Name{k}")).map(str::to_string);
                let mut boats = Vec::new();
                for j in 0..subs.min(16) {
                    let Some(ty) = s.num(&format!("Sub{k}{j}")) else {
                        continue;
                    };
                    let vers = s.num(&format!("Vers{k}{j}")).map(|v| v as usize);
                    let name = s
                        .value(&format!("Name{k}{j}"))
                        .map(str::to_string)
                        .or_else(|| common.clone());
                    if let Some(name) = name {
                        boats.push((ty as usize, vers, name));
                    }
                }
                t.items.push(EquipItem {
                    category: cat,
                    name_id: name_id as u32,
                    available: (year, month),
                    boats,
                    fallback_name: common
                        .or_else(|| s.value(&format!("Name{k}0")).map(str::to_string)),
                });
            }
        }
        t.boats = (0..16)
            .map_while(|n| basic.section(&format!("SUBMARINE{n}")))
            .map(|s| {
                (0..16)
                    .map_while(|v| s.value(&format!("Name{v}")).map(str::to_string))
                    .collect()
            })
            .collect();
        t
    }

    /// The item of `category` with string id `name_id`.
    pub fn item(&self, category: Category, name_id: u32) -> Option<&EquipItem> {
        self.items
            .iter()
            .find(|i| i.category == category && i.name_id == name_id)
    }

    /// The set names of a boat's fit: each slot's string id → its item → the set for this
    /// boat (else the item's only name).
    pub fn resolve(&self, fit: &BoatFit, boat: Boat) -> ElectronicsFit {
        let name = |cat: Category| {
            let item = self.item(cat, fit.get(cat.slot())?)?;
            item.name_for(boat)
                .or(item.fallback_name.as_deref())
                .or_else(|| item.boats.first().map(|b| b.2.as_str()))
                .map(str::to_string)
        };
        ElectronicsFit {
            radar: name(Category::Radar),
            warning: name(Category::Warning),
            decoy: name(Category::Decoy),
        }
    }

    /// The snorkel head's warning receiver a boat gets with its snorkel on `date`
    /// (`YYYYMMDD`): the latest `[EQUIP5]` item available by then whose set for this boat
    /// works on the snorkel (`warning::on_snorkel`: the packs' FuMB 37 sets, from October
    /// 1944). Stock's tables have none.
    pub fn snorkel_receiver(&self, boat: Boat, date: u32) -> Option<&str> {
        let now = ((date / 10_000) as i32, date / 100 % 100);
        self.items
            .iter()
            .filter(|i| i.category == Category::Warning && date > 0 && i.available <= now)
            .filter_map(|i| Some((i.available, i.name_for(boat)?)))
            .filter(|(_, n)| super::warning::on_snorkel(n))
            .max_by_key(|(when, _)| *when)
            .map(|(_, n)| n)
    }

    /// The fixed forward radars a boat could carry on `date`: `[EQUIP4]` items available
    /// by then, newest first, as set names for this boat.
    pub fn radars_by_date(&self, boat: Boat, date: u32) -> Vec<&str> {
        let now = ((date / 10_000) as i32, date / 100 % 100);
        let mut v: Vec<((i32, u32), &str)> = self
            .items
            .iter()
            .filter(|i| i.category == Category::Radar && (date == 0 || i.available <= now))
            .filter_map(|i| Some((i.available, i.name_for(boat)?)))
            .collect();
        v.sort_by_key(|(when, _)| std::cmp::Reverse(*when));
        v.into_iter().map(|(_, n)| n).collect()
    }

    /// The boat of a unit class name (`SSTypeVIIC`): the first version whose name, up to
    /// a `/`, the class names (`VIIC/41` shares the VIIC's class: the first wins).
    pub fn boat_of_class(&self, class: &str) -> Option<Boat> {
        let class = class.trim().to_ascii_lowercase();
        self.boats.iter().enumerate().find_map(|(t, versions)| {
            versions
                .iter()
                .position(|v| {
                    let stem = v.split('/').next().unwrap_or(v).trim().to_ascii_lowercase();
                    class == format!("sstype{stem}")
                })
                .map(|v| (t, v))
        })
    }

    /// Every set name the tables mention.
    pub fn names(&self) -> Vec<String> {
        let mut out: Vec<String> = self
            .items
            .iter()
            .flat_map(|i| {
                i.boats
                    .iter()
                    .map(|b| b.2.clone())
                    .chain(i.fallback_name.clone())
            })
            .collect();
        out.sort();
        out.dedup();
        out
    }
}

/// The parsed `Basic.cfg` (the shared reader), empty with a warning if unreadable.
fn basic_or_default(vfs: &Vfs) -> Ini {
    read_basic(vfs)
        .map_err(|e| tracing::warn!("{e}; no equipment tables"))
        .unwrap_or_default()
}

/// The data's equipment tables (`Basic.cfg`) and electronics library, which do not depend
/// on the mission: read on another thread while a mission's units are built
/// (`mission::load_mission_with`), then handed to [`equip_with`].
#[derive(Debug, Clone, Default)]
pub struct Equipment {
    basic: Ini,
    table: EquipmentTable,
    lib: ElectronicsLibrary,
}

impl Equipment {
    /// Reads the tables and the library (the sets the tables name but the library lacks
    /// resolved too).
    pub fn read(vfs: &Vfs) -> Self {
        let basic = basic_or_default(vfs);
        let table = EquipmentTable::parse(&basic);
        let mut lib = ElectronicsLibrary::load(vfs);
        lib.resolve_missing(vfs, &table.names());
        Self { basic, table, lib }
    }

    /// `Basic.cfg` as read.
    pub fn basic(&self) -> &Ini {
        &self.basic
    }

    /// [`Self::read`], shared by the users of one data set ([`opensh_assets::shared`]):
    /// the mission's loader and the scenario's finish each read it before.
    pub fn shared(vfs: &Vfs) -> Self {
        static SHARED: opensh_assets::shared::Shared<Equipment> =
            opensh_assets::shared::Shared::new();
        (*SHARED.get_or_build(vfs, || Self::read(vfs))).clone()
    }
}

/// Loads the libraries and fits the player's boat for `date` (`YYYYMMDD`) from its boat
/// fit: [`SimState::fit`] when the game set one (a career patrol: the purchases), else the
/// boat's default for the year (`BoatFit::year_default`), which then becomes
/// [`SimState::fit`]. Also reads the data set's radar
/// and warning constants. A boat the tables do not know gets nothing. Call once after
/// building a scenario (`mission::finish_scenario`); after the fit changes call
/// [`refit`].
pub fn equip(vfs: &Vfs, state: &mut SimState, date: u32) {
    equip_with(vfs, state, date, Equipment::shared(vfs));
}

/// [`equip`] with the tables and library read already.
pub fn equip_with(vfs: &Vfs, state: &mut SimState, date: u32, equipment: Equipment) {
    let Equipment { basic, table, lib } = equipment;
    state.sensors.warning.date = date;
    state.sensors.radar.family = super::radar::RadarFamily::load(vfs);
    state.sensors.warning.family = super::warning::WarningFamily::load(vfs, &lib);
    let year = (date / 10_000) as i32;
    for id in state.ids() {
        if !state.units[id.index()].player {
            continue;
        }
        let class = state.class_of(id);
        if !matches!(class.params, ClassParams::Submarine(_)) {
            continue;
        }
        let Some(boat) = table.boat_of_class(&class.name) else {
            tracing::debug!(class = class.name, "no equipment table for the boat");
            continue;
        };
        let fit = match &state.fit {
            Some(f) => f.clone(),
            None => match BoatFit::year_default(&basic, boat, year) {
                // The year's default becomes the boat's fit, so every reader of
                // fitted equipment (the snorkel's orders) follows the data's dates.
                Some(f) => {
                    state.fit = Some(f.clone());
                    f
                }
                None => BoatFit::default(),
            },
        };
        let names = table.resolve(&fit, boat);
        fit_unit(state, id, &lib, &names);
        fit_with_tower(state, id, &lib, &table, boat);
    }
    state.sensors.electronics = Some(std::sync::Arc::new(lib));
    state.sensors.equipment = Some(std::sync::Arc::new(table));
}

/// Fits the player's boat again from [`SimState::fit`] (after a purchase or a load), with
/// the libraries [`equip`] read; nothing before [`equip`].
pub fn refit(state: &mut SimState) {
    let (Some(lib), Some(table), Some(fit)) = (
        state.sensors.electronics.clone(),
        state.sensors.equipment.clone(),
        state.fit.clone(),
    ) else {
        return;
    };
    for id in state.ids() {
        if !state.units[id.index()].player {
            continue;
        }
        let Some(boat) = table.boat_of_class(&state.class_of(id).name) else {
            continue;
        };
        let names = table.resolve(&fit, boat);
        fit_unit(state, id, &lib, &names);
        fit_with_tower(state, id, &lib, &table, boat);
    }
}

/// What comes with the boat's tower and snorkel beside the bought sets: the snorkel
/// head's warning receiver when the boat has a snorkel and its table offers one by the
/// date ([`EquipmentTable::snorkel_receiver`]), and, where the data set keeps a fixed
/// forward radar beside a rotating one (`Tuning::fixed_front_radar`), the newest fixed
/// forward set of the boat's table by the date (not revolving, not all round).
pub fn fit_with_tower(
    state: &mut SimState,
    id: UnitId,
    lib: &ElectronicsLibrary,
    table: &EquipmentTable,
    boat: Boat,
) {
    let date = state.sensors.warning.date;
    let snorkel = state
        .snorkel_fitted(id)
        .then(|| table.snorkel_receiver(boat, date))
        .flatten()
        .and_then(|n| lib.set(n))
        .filter(|s| s.kind == SetKind::Warning)
        .cloned();
    state.sensors.warning.set_snorkel_receiver(id, snorkel);
    let rotating = state.sensors.radar.radar(id).is_some_and(|s| s.revolving);
    let front = (state.tuning.fixed_front_radar && rotating)
        .then(|| {
            table
                .radars_by_date(boat, date)
                .into_iter()
                .filter_map(|n| lib.set(n))
                .find(|s| s.kind == SetKind::Radar && !s.revolving && !s.all_round())
                .cloned()
        })
        .flatten();
    state.sensors.radar.set_front_radar(id, front);
}

/// Fits a unit with the named sets (unknown names fit nothing, logged); the radar is
/// switched off, the warning receiver on, the decoys fully stocked.
pub fn fit_unit(state: &mut SimState, id: UnitId, lib: &ElectronicsLibrary, fit: &ElectronicsFit) {
    let find = |name: &Option<String>, kind: SetKind| {
        let n = name.as_deref()?;
        match lib.set(n) {
            Some(s) if s.kind == kind => Some(s.clone()),
            Some(s) => {
                // GWX lists its FuMO 391 (a warning receiver by `SensorType`) under both.
                tracing::debug!(set = n, kind = ?s.kind, "set of another kind; fitted as it is");
                None
            }
            None => {
                tracing::debug!(set = n, "set not in the library");
                None
            }
        }
    };
    let radar = find(&fit.radar, SetKind::Radar);
    // A set listed as a radar that the data makes a warning receiver works as one.
    let warning = find(&fit.warning, SetKind::Warning).or_else(|| {
        fit.radar
            .as_deref()
            .and_then(|n| lib.set(n))
            .filter(|s| s.kind == SetKind::Warning)
            .cloned()
    });
    let decoy = fit.decoy.as_deref().and_then(|n| lib.decoy(n)).cloned();
    state.sensors.radar.set_radar(id, radar);
    state.sensors.warning.set_receiver(id, warning);
    state.sensors.decoys.set_launcher(id, decoy);
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_formats::ini::Comments;

    const BASIC: &str = "\
[SUBMARINE0]\r\nName0=IIA\r\n[SUBMARINE1]\r\nName0=VIIB\r\nName1=VIIC\r\nName2=VIIC/41\r\n\
[EQUIP4]\r\nDaysSpent=1\r\nNb=2\r\n\
NameIdx0=1275\r\nYear0=1942\r\nMonth0=2\r\nNbSub0=2\r\nSub00=1;VII\r\nSub01=2\r\nName00=SetA\r\nName01=SetA_9\r\n\
NameIdx1=1279\r\nYear1=1944\r\nMonth1=8\r\nNbSub1=0\r\nName10=SetB\r\n\
[EQUIP5]\r\nNb=1\r\nNameIdx0=1280\r\nYear0=1942\r\nMonth0=8\r\nNbSub0=1\r\nSub00=1\r\nName0=Warn\r\n\
[EQUIP6]\r\nNb=1\r\nNameIdx0=1284\r\nYear0=1942\r\nMonth0=3\r\nNbSub0=1\r\nSub00=1\r\nVers00=1\r\nName0=Pill\r\n";

    fn table() -> EquipmentTable {
        EquipmentTable::parse(&Ini::parse_str(BASIC, Comments::Inline))
    }

    #[test]
    fn fit_ids_resolve_to_set_names() {
        let t = table();
        assert_eq!(t.items.len(), 4);
        assert_eq!(t.boat_of_class("SSTypeVIIC"), Some((1, 1)));
        assert_eq!(t.boat_of_class("SSTypeXXI"), None);
        let mut fit = BoatFit::default();
        assert_eq!(t.resolve(&fit, (1, 1)), ElectronicsFit::default());
        fit.set(Slot::Radar, Some(1275));
        fit.set(Slot::RadarWarningReceiver, Some(1280));
        fit.set(Slot::DecoyLauncher, Some(1284));
        let names = t.resolve(&fit, (1, 1));
        assert_eq!(names.radar.as_deref(), Some("SetA"));
        assert_eq!(names.warning.as_deref(), Some("Warn"));
        assert_eq!(names.decoy.as_deref(), Some("Pill"));
        // The radar's name per boat type; an item for no boat keeps its only name.
        assert_eq!(t.resolve(&fit, (2, 0)).radar.as_deref(), Some("SetA_9"));
        fit.set(Slot::Radar, Some(1279));
        assert_eq!(t.resolve(&fit, (1, 1)).radar.as_deref(), Some("SetB"));
        assert_eq!(t.names(), vec!["Pill", "SetA", "SetA_9", "SetB", "Warn"]);
    }

    #[test]
    fn windows_merge_across_north() {
        let w = merge_windows(&[(0.0, 20.0), (340.0, 360.0)]);
        assert_eq!(w.len(), 1);
        assert!((w[0].0 - 340f64.to_radians()).abs() < 1e-9);
        assert!((w[0].1 - 40f64.to_radians()).abs() < 1e-9);
        let gema = ElectronicSet::stock_gema();
        assert!(gema.covers(0.0));
        assert!(gema.covers(15f64.to_radians()));
        assert!(gema.covers(-15f64.to_radians()));
        assert!(!gema.covers(30f64.to_radians()));
        assert!(!gema.all_round());
        let side = merge_windows(&[(10.0, 150.0), (210.0, 350.0)]);
        assert_eq!(side.len(), 2);
        assert!(ElectronicSet::stock_metox().all_round());
    }
}
