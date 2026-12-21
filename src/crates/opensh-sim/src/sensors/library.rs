//! The boats' electronic sets and decoys from the data, and which boat carries which on a
//! date (`documentation/simulation/sensors-radar.md`, "Radar, warning receivers and decoys").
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

mod fit;
mod sets;
mod table;

pub use fit::*;
use table::*;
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
    /// Relative bearings covered, clockwise from the bow (`Bearing[]`, [`merge_windows`]:
    /// merged across north, `0..20` and `340..360` give one window `-20..20`, as does a
    /// single `340..20`), as (start, length).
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

/// One bearing window given in degrees (min, max), clockwise from the bow, as (start,
/// length) degrees with the start in 0..360. A window whose max is below its min runs the
/// short way across north (`340..20` is 40° wide over the bow); equal ends are an empty
/// window (`None`); a window of 360° or more is the whole circle.
fn window_span(min: f64, max: f64) -> Option<(f64, f64)> {
    let len = if max >= min {
        (max - min).min(360.0)
    } else {
        (max - min).rem_euclid(360.0)
    };
    (len > 1e-9).then_some((min.rem_euclid(360.0), len))
}

/// How many of the bearing windows (degrees, min..max) are empty (equal ends).
pub fn empty_windows(degrees: &[(f64, f64)]) -> usize {
    degrees
        .iter()
        .filter(|&&(a, b)| window_span(a, b).is_none())
        .count()
}

/// Merges bearing windows given in degrees (min, max) into (start, length) radians: a
/// window whose max is below its min is read the short way across north, an empty window
/// (equal ends) covers nothing, overlapping or touching windows become one, also across
/// north (`0..20` and `340..360` give one window from 340°, 40° wide). The window joined
/// across north comes first, the rest in order of their start.
pub fn merge_windows(degrees: &[(f64, f64)]) -> Vec<(f64, f64)> {
    // Lay the windows out on 0..360, splitting those that run across north.
    let mut runs: Vec<(f64, f64)> = Vec::new();
    for &(a, b) in degrees {
        let Some((s, l)) = window_span(a, b) else {
            continue;
        };
        if l >= 360.0 - 1e-9 {
            return vec![(0.0, std::f64::consts::TAU)];
        }
        if s + l > 360.0 {
            runs.push((s, 360.0));
            runs.push((0.0, s + l - 360.0));
        } else {
            runs.push((s, s + l));
        }
    }
    runs.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out: Vec<(f64, f64)> = Vec::new();
    for (from, to) in runs {
        match out.last_mut() {
            Some(last) if from <= last.1 + 1e-9 => last.1 = last.1.max(to),
            _ => out.push((from, to)),
        }
    }
    // Join the last run with the first across north.
    if out.len() > 1 {
        let first = out[0];
        let last = out[out.len() - 1];
        if first.0 <= 1e-9 && last.1 >= 360.0 - 1e-9 {
            out.pop();
            out[0] = (last.0, 360.0 + first.1);
        }
    }
    out.into_iter()
        .map(|(from, to)| (from.to_radians(), (to - from).min(360.0).to_radians()))
        .collect()
}

/// [`merge_windows`] for the set `name` as read from the data: its empty windows (equal
/// ends; they cover nothing) are logged once for the set.
pub fn read_windows(name: &str, degrees: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let empty = empty_windows(degrees);
    if empty > 0 {
        tracing::warn!(
            set = name,
            empty,
            "bearing windows with equal ends cover nothing"
        );
    }
    merge_windows(degrees)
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

    fn set_with(degrees: &[(f64, f64)]) -> ElectronicSet {
        ElectronicSet {
            windows: read_windows("test", degrees),
            ..ElectronicSet::stock_gema()
        }
    }

    fn close(a: &[(f64, f64)], b: &[(f64, f64)]) -> bool {
        a.len() == b.len()
            && a.iter()
                .zip(b)
                .all(|(x, y)| (x.0 - y.0).abs() < 1e-9 && (x.1 - y.1).abs() < 1e-9)
    }

    #[test]
    fn a_window_written_across_north_runs_the_short_way() {
        let s = set_with(&[(340.0, 20.0)]);
        for d in [0.0, 350.0, 10.0, -10.0] {
            assert!(s.covers(f64::to_radians(d)), "{d}°");
        }
        assert!(!s.covers(180f64.to_radians()));
        assert!(!s.covers(30f64.to_radians()));
        assert!(!s.covers(330f64.to_radians()));
        assert!(!s.all_round());
        assert_eq!(s.windows.len(), 1);
        assert!((s.windows[0].1 - 40f64.to_radians()).abs() < 1e-9);
    }

    #[test]
    fn windows_touching_across_north_are_unchanged() {
        let w = merge_windows(&[(0.0, 20.0), (340.0, 360.0)]);
        assert!(close(&w, &[(340f64.to_radians(), 40f64.to_radians())]));
        // In either order.
        let w2 = merge_windows(&[(340.0, 360.0), (0.0, 20.0)]);
        assert!(close(&w, &w2));
    }

    #[test]
    fn one_window_across_north_equals_its_two_halves() {
        let one = merge_windows(&[(350.0, 10.0)]);
        let two = merge_windows(&[(0.0, 10.0), (350.0, 360.0)]);
        assert!(close(&one, &two), "{one:?} {two:?}");
        // Overlapping a window that starts at north: one window, never counted twice.
        let w = merge_windows(&[(350.0, 10.0), (0.0, 30.0)]);
        assert!(close(&w, &[(350f64.to_radians(), 40f64.to_radians())]));
        // The window across north comes first, the others after it in order.
        let w = merge_windows(&[(90.0, 120.0), (350.0, 10.0)]);
        let deg = |s: f64, l: f64| (s.to_radians(), l.to_radians());
        assert!(close(&w, &[deg(350.0, 20.0), deg(90.0, 30.0)]), "{w:?}");
        // A wrapped window joins the side windows it overlaps.
        let w = merge_windows(&[(300.0, 40.0), (10.0, 150.0), (210.0, 350.0)]);
        assert!(close(&w, &[deg(210.0, 300.0)]), "{w:?}");
        // A full turn written either way round is all round.
        assert!(set_with(&[(0.0, 360.0)]).all_round());
        assert!(set_with(&[(90.0, 450.0)]).all_round());
    }

    #[test]
    fn an_empty_window_is_logged_and_covers_nothing() {
        assert_eq!(empty_windows(&[(30.0, 30.0)]), 1);
        assert_eq!(
            empty_windows(&[(30.0, 30.0), (0.0, 20.0), (340.0, 20.0)]),
            1
        );
        let s = set_with(&[(30.0, 30.0)]);
        assert!(s.windows.is_empty());
        for d in (0..360).step_by(10) {
            assert!(!s.covers(f64::from(d).to_radians()), "{d}°");
        }
        assert!(!s.all_round());
        // Next to a real window it adds nothing.
        let s = set_with(&[(30.0, 30.0), (0.0, 20.0)]);
        assert!(close(&s.windows, &[(0.0, 20f64.to_radians())]));
    }
}
