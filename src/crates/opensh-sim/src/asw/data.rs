//! Anti-submarine equipment from the original data (owner: asw).
//!
//! - Depth charges: `amun_DepthCharge` of `data/Library/DepthCharges.sim` (`fall_speed`,
//!   `detonate_depth`, `depth_precision`, `explosion_range`, `explosion_impulse`;
//!   `notes/formats/sim/README.md`).
//! - Launchers: `wpn_DCRack` and `wpn_KGun` of `data/Library/DC_R_KG.sim` (ammunition
//!   per launcher, throw `ranges`, `reload_time`); names from the paired `.dat` nodes,
//!   which the units' `.eqp` `W` mounts link by name (`notes/formats/eqp.md`).
//! - Hedgehog: `wpn_Hedgehog` of the library `.sim` holding it (stock `guns.sim`:
//!   `ammo_storage.launches` salvos, `max_range`, `diameter` of the ring the bombs land in,
//!   `reload_time`; `ammo_storage.bomb` links the contact-fused bomb of `DC_X_H.sim`).
//! - Escort radars: `obj_Sensor` `Type` 1 of `AI_Sensors.dat` (`MaxRange`, `MinSurface`),
//!   linked by a ship's dated `.sns` `R` nodes.
//! - Acoustic sets: `obj_Sensor` of `data/Library/AI_Sensors.dat` (AI ships) and
//!   `SensorData` of `data/Library/Sensors.dat` (the boats); a unit's `.sns` `H`/`N` nodes
//!   link them by name with date windows (`notes/formats/sns.md`).

use std::collections::BTreeMap;
use std::sync::Arc;

use opensh_assets::library_scan::{LibraryScan, Mark};
use opensh_assets::unit::{UnitOptions, select_equipment};
use opensh_formats::container::ObjectId;
use opensh_formats::controllers::{self, PropertyTree, Value};
use opensh_formats::scene::Scene;
use opensh_vfs::Vfs;

use crate::air::RadarSet;
use crate::guns::data::{AmmoDamage, ammo_damage};
use crate::sensors::acoustic::{AcousticKind, AcousticSet, bow_arc};
use crate::state::{ClassParams, UnitClass};

/// AI sensor library (`obj_Sensor` bodies).
pub const AI_SENSORS_DAT: &str = "data/Library/AI_Sensors.dat";
/// The AI sensor libraries a unit's `.sns` may link a visual record from (the packs add
/// two to the stock one; twoteam/ai_escorts_spec_two_team.md 2.13 (A)). The packs' wolfpack
/// library holds the wolfpack visual record ([`AiEye::is_pack_record`]).
pub const AI_SENSOR_LIBRARIES: [&str; 3] = [
    AI_SENSORS_DAT,
    "data/Library/AI_Sensors_WP.dat",
    "data/Library/AI_Sensors_SB.dat",
];

/// An AI visual record (`obj_Sensor` `Type` 0): a class's own eyes when its `.sns` links
/// it (twoteam/ai_escorts_spec_two_team.md 2.13 (A)).
#[derive(Debug, Clone, PartialEq)]
pub struct AiEye {
    /// Record name.
    pub name: String,
    /// `MinRange` and `MaxRange` (m): the eye's band.
    pub band: (f64, f64),
    /// `MinHeight` (m): the lowest target top it sees, and the lower edge of the band
    /// whose parts count (2.4 "The seen area" (A)).
    pub min_height: f64,
    /// `MinSurface` (m²): only the seen area beyond it counts (0 in every visual record
    /// of the three sets, as read; answers_round5_detect AI 2.14 (A)).
    pub min_surface: f64,
    /// `Sensitivity` (0: `Sim.cfg`'s applies).
    pub sensitivity: f64,
    /// `MinBearing` and `MaxBearing` (radians off the bow, the same on both sides, read by
    /// [`bow_arc`]; the navigation map's shapes, twoteam/behaviour_spec_two_team.md 8.9 (A)).
    pub bearings: (f64, f64),
}

impl AiEye {
    /// Whether this is the packs' wolfpack record, known by its `MaxRange`
    /// (`sensors::pack_eye::is_pack_record`): it sees by the wolfpack eye's rule where the
    /// data set's profile gives one (`Tuning::pack_eye`).
    pub fn is_pack_record(&self) -> bool {
        crate::sensors::pack_eye::is_pack_record(self.band.1)
    }

    /// The default eyes of a unit left without a visual record (twoteam/
    /// ai_escorts_spec_two_team.md 2.13 (A)): range 0–10 000 m, height band from the
    /// surface, full arcs, no minimum area, the `Sim.cfg` visual sensitivity.
    pub fn default_eyes() -> Self {
        Self {
            name: "default".into(),
            band: (0.0, DEFAULT_EYE_RANGE),
            min_height: 0.0,
            min_surface: 0.0,
            sensitivity: 0.0,
            bearings: (0.0, std::f64::consts::PI),
        }
    }
}

/// The default eyes' range (m; 2.13 (A)).
pub const DEFAULT_EYE_RANGE: f64 = 10_000.0;

/// Which eyes a unit has (twoteam/ai_escorts_spec_two_team.md 2.13 (A)).
#[derive(Debug, Clone, PartialEq, Default)]
pub enum EyeFit {
    /// No data read: the `AI_Visual` values of the visual configuration.
    #[default]
    Config,
    /// The visual record its `.sns` links on the date, or the default eyes
    /// ([`AiEye::default_eyes`]) when none of its links finds one.
    Own(AiEye),
}
/// The boats' sensor library (`SensorData` bodies).
pub const BOAT_SENSORS_DAT: &str = "data/Library/Sensors.dat";
/// Depth-charge racks and throwers.
pub const LAUNCHERS_SIM: &str = "data/Library/DC_R_KG.sim";
/// Their models (node names = `.eqp` link names).
pub const LAUNCHERS_DAT: &str = "data/Library/DC_R_KG.dat";
/// The ship-launched depth charge.
pub const DEPTH_CHARGES_SIM: &str = "data/Library/DepthCharges.sim";
/// Its model.
pub const DEPTH_CHARGES_DAT: &str = "data/Library/DepthCharges.dat";

/// One kind of depth charge (SI units).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct DepthChargeParams {
    /// Library node name.
    pub name: String,
    /// Sink rate (m/s; `fall_speed`).
    pub fall_speed: f64,
    /// Default detonation depth (m; `detonate_depth`; reading Likely).
    pub default_depth: f64,
    /// Spread of the actual detonation depth around the setting (± m; `depth_precision`;
    /// reading Likely).
    pub depth_precision: f64,
    /// Radius of effect (m; `explosion_range`).
    pub explosion_range: f64,
    /// Push of the blast (`explosion_impulse`; the torpedo warhead is 2000 on the same
    /// scale): only the jolt it gives a boat nearby, never damage (the observer, 2026-12-12).
    pub impulse: f64,
    /// Damage record (`AmmoDamageInfo` of the library's damage-zone file: effect
    /// `MinEF`..`MaxEF`, full-effect radius `MinRadius`, outer radius `MaxRadius`); the
    /// damage a charge does comes from this alone.
    pub damage: AmmoDamage,
}

/// The stock ship depth charge's damage record (*data*: effect 170–230, `MinRadius` 4.5 m,
/// `MaxRadius` 40 m).
pub const STOCK_DEPTH_CHARGE_DAMAGE: AmmoDamage = AmmoDamage {
    min_effect: 170.0,
    max_effect: 230.0,
    penetration: 0.0,
    min_radius: 4.5,
    max_radius: 40.0,
};

impl Default for DepthChargeParams {
    /// The stock ship depth charge (`Depth_charge` node).
    fn default() -> Self {
        Self {
            name: "Depth_charge".into(),
            fall_speed: 3.0,
            default_depth: 25.0,
            depth_precision: 5.0,
            explosion_range: 40.0,
            impulse: 1000.0,
            damage: STOCK_DEPTH_CHARGE_DAMAGE,
        }
    }
}

/// How a launcher puts charges in the water.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum LauncherKind {
    /// Stern rack: rolls charges off the stern one after another.
    Rack,
    /// Thrower (K-gun, Y-gun): throws one charge to the side.
    Thrower,
    /// Forward-throwing mortar (hedgehog): a salvo of contact-fused bombs lands in a ring
    /// ahead of the ship.
    Hedgehog,
}

/// One depth-charge launcher of a ship.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default = "Launcher::stock_rack")]
pub struct Launcher {
    /// Library node name (`DCRack`, `KGun`, `YGun`...).
    pub name: String,
    /// Rack or thrower.
    pub kind: LauncherKind,
    /// Throw distances (m; `ranges`; empty for racks).
    pub ranges: Vec<f64>,
    /// Reload time of a thrower (s; `reload_time`).
    pub reload: f64,
    /// Charges carried (`ammo_storage[].amount`); salvos for a hedgehog
    /// (`ammo_storage.launches`).
    pub ammo: u32,
    /// The charge (the hedgehog's bomb).
    pub charge: DepthChargeParams,
    /// Diameter of the ring a hedgehog salvo lands in (m; `diameter`); 0 for others.
    pub spread: f64,
}

impl Launcher {
    /// The stock stern rack (`DCRack`: 40 charges).
    pub fn stock_rack() -> Self {
        Self {
            name: "DCRack".into(),
            kind: LauncherKind::Rack,
            ranges: Vec::new(),
            reload: 0.0,
            ammo: 40,
            charge: DepthChargeParams::default(),
            spread: 0.0,
        }
    }

    /// The stock K-gun (`KGun`: 40 charges, 50/75/120 m, 15 s reload).
    pub fn stock_thrower() -> Self {
        Self {
            name: "KGun".into(),
            kind: LauncherKind::Thrower,
            ranges: vec![50.0, 75.0, 120.0],
            reload: 15.0,
            ammo: 40,
            charge: DepthChargeParams::default(),
            spread: 0.0,
        }
    }

    /// The stock hedgehog (`guns.sim` `wpn_Hedgehog`: 10 salvos, 172 m, ring 61 m, 180 s
    /// reload; bomb of `DC_X_H.sim`: 7.3 m/s, contact fused, range 30 m, impulse 1000).
    pub fn stock_hedgehog() -> Self {
        Self {
            name: "Hhog".into(),
            kind: LauncherKind::Hedgehog,
            ranges: vec![172.0],
            reload: 180.0,
            ammo: 10,
            charge: DepthChargeParams {
                name: "DC_X_H".into(),
                fall_speed: 7.3,
                default_depth: 2500.0,
                depth_precision: 0.0,
                explosion_range: 30.0,
                impulse: 1000.0,
                damage: STOCK_DEPTH_CHARGE_DAMAGE,
            },
            spread: 61.0,
        }
    }

    /// The throw distance used in a pattern: the middle setting (m).
    pub fn throw_range(&self) -> f64 {
        if self.ranges.is_empty() {
            0.0
        } else {
            self.ranges[self.ranges.len() / 2]
        }
    }
}

/// What a unit carries against submarines.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AswFit {
    /// Passive set.
    pub hydrophone: Option<AcousticSet>,
    /// Active set.
    pub sonar: Option<AcousticSet>,
    /// Depth-charge launchers (throwers alternate port, starboard in this order) and
    /// hedgehogs.
    pub launchers: Vec<Launcher>,
    /// Surface-search radar (ships; dated `.sns` `R` link).
    pub radar: Option<RadarSet>,
    /// The eyes (dated `.sns` link to a visual record).
    pub eye: EyeFit,
}

impl AswFit {
    /// The fit a class gets without its data files: escort types (`UnitType` 0–4) the
    /// generic AI sets, two stock racks and two stock K-guns *(guess of the mounts; the
    /// launcher values are the stock data)*; submarines the boat hydrophone; others none.
    pub fn default_for(class: &UnitClass) -> Self {
        let (hydrophone, sonar) = crate::sensors::acoustic::default_sets(class);
        let launchers = match &class.params {
            ClassParams::Ship(p) if (0..=4).contains(&p.unit_type) => vec![
                Launcher::stock_rack(),
                Launcher::stock_rack(),
                Launcher::stock_thrower(),
                Launcher::stock_thrower(),
            ],
            _ => Vec::new(),
        };
        Self {
            hydrophone,
            sonar,
            launchers,
            radar: None,
            eye: EyeFit::Config,
        }
    }
}

/// The libraries, read once per data set.
#[derive(Debug, Clone, Default)]
pub struct AswLibrary {
    /// Acoustic sets by lower-case node name.
    pub sets: BTreeMap<String, AcousticSet>,
    /// Launchers by lower-case node name.
    pub launchers: BTreeMap<String, Launcher>,
    /// Depth charges by node id.
    pub charges: BTreeMap<u64, DepthChargeParams>,
    /// Radars (`obj_Sensor` `Type` 1) by lower-case node name.
    pub radars: BTreeMap<String, RadarSet>,
    /// The radars' `MinHeight` (m, at least 0): the lower edge of the band their seen area
    /// counts in (answers_round7_weapons_detect r5detect AI 2.14 (A)), by lower-case node
    /// name.
    pub radar_low: BTreeMap<String, f64>,
    /// Visual records (`obj_Sensor` `Type` 0) of every AI sensor library by lower-case
    /// node name ([`AI_SENSOR_LIBRARIES`]; the first library holding a name wins).
    pub eyes: BTreeMap<String, AiEye>,
}

impl AswLibrary {
    /// [`Self::load`], shared by the users of one data set ([`opensh_assets::shared`]).
    pub fn shared(vfs: &Vfs) -> std::sync::Arc<Self> {
        static SHARED: opensh_assets::shared::Shared<AswLibrary> =
            opensh_assets::shared::Shared::new();
        SHARED.get_or_build(vfs, || Self::load(vfs))
    }

    /// Reads the libraries; a missing or broken file is logged and leaves its part empty.
    pub fn load(vfs: &Vfs) -> Self {
        let mut lib = Self::default();
        // Mods keep their charges and launchers in other library files: read every
        // library `.sim` (the stock files first), charges before launchers.
        let files = vfs.files_in("data/Library");
        let has_sim = |dat: &str| {
            let sim = opensh_vfs::sibling(dat, "sim");
            files.iter().any(|e| e.path.eq_ignore_ascii_case(&sim))
        };
        // `.sim` files, and the `.dat` files without one whose name says depth charges
        // (GWX keeps its charge and launcher controllers in such a `.dat`).
        let mut sims: Vec<String> = files
            .iter()
            .filter(|e| {
                let name = e.path.to_ascii_lowercase();
                e.extension() == "sim"
                    || (e.extension() == "dat"
                        && (name.contains("depthcharge") || name.contains("/dc_"))
                        && !has_sim(&e.path))
            })
            .map(|e| e.path.clone())
            .collect();
        sims.sort_by_key(|p| {
            !(p.eq_ignore_ascii_case(DEPTH_CHARGES_SIM) || p.eq_ignore_ascii_case(LAUNCHERS_SIM))
        });
        // One read of the library for all its readers (`opensh_assets::library_scan`).
        let scan = LibraryScan::shared(vfs);
        let charges = [Mark::DepthCharge, Mark::DcRack, Mark::KGun, Mark::Hedgehog];
        let loaded: Vec<(Arc<Scene>, Option<Arc<Scene>>)> = sims
            .iter()
            .filter(|sim| scan.may_hold(sim, &charges))
            .filter_map(|sim| {
                let bytes = vfs.read(sim).ok()?;
                // Only files that hold anti-submarine controllers.
                let text = opensh_formats::text::decode_cp1252(&bytes);
                if !(text.contains("amun_DepthCharge")
                    || text.contains("wpn_DCRack")
                    || text.contains("wpn_KGun")
                    || text.contains("wpn_Hedgehog"))
                {
                    return None;
                }
                match opensh_vfs::sibling_of(sim, "sim", "dat") {
                    Some(dat) => scenes(vfs, sim, &dat),
                    None => scenes(vfs, sim, sim),
                }
            })
            .collect();
        lib.read_charges(&loaded);
        lib.read_charge_damage(vfs, &files, &scan);
        lib.read_launchers(&loaded);
        lib.read_sensors(vfs);
        lib
    }

    /// The depth charges of the library files `loaded` (step of [`Self::load`]).
    fn read_charges(&mut self, loaded: &[(Arc<Scene>, Option<Arc<Scene>>)]) {
        let lib = self;
        for (sim, dat) in loaded {
            for c in sim
                .controllers
                .iter()
                .filter(|c| c.class == "amun_DepthCharge")
            {
                let Some(t) = tree(c) else { continue };
                let f = |k: &str| t.number(k);
                let d = DepthChargeParams::default();
                lib.charges.entry(c.target.0).or_insert(DepthChargeParams {
                    name: dat
                        .as_ref()
                        .unwrap_or(sim)
                        .name(c.target)
                        .unwrap_or("depth charge")
                        .to_string(),
                    fall_speed: f("fall_speed").unwrap_or(d.fall_speed),
                    default_depth: f("detonate_depth").unwrap_or(d.default_depth),
                    depth_precision: f("depth_precision").unwrap_or(d.depth_precision),
                    explosion_range: f("explosion_range").unwrap_or(d.explosion_range),
                    impulse: f("explosion_impulse").unwrap_or(d.impulse),
                    damage: d.damage,
                });
            }
        }
    }

    /// The charges' damage records from the damage-zone files among `files` (step of
    /// [`Self::load`]).
    fn read_charge_damage(&mut self, vfs: &Vfs, files: &[&opensh_vfs::Entry], scan: &LibraryScan) {
        let lib = self;
        // Their damage records (`AmmoDamageInfo`, kept in the library's damage-zone files
        // under the same node ids); a charge without one keeps the stock record.
        if !lib.charges.is_empty() {
            for e in files
                .iter()
                .filter(|e| e.extension() == "zon" && scan.may_hold(&e.path, &[Mark::AmmoDamage]))
            {
                let Ok(bytes) = vfs.read(&e.path) else {
                    continue;
                };
                if !opensh_formats::search::contains(&bytes, b"AmmoDamageInfo") {
                    continue;
                }
                let Ok(zon) = Scene::parse(&bytes) else {
                    continue;
                };
                for c in zon
                    .controllers
                    .iter()
                    .filter(|c| c.class == "AmmoDamageInfo")
                {
                    let Some(charge) = lib.charges.get_mut(&c.target.0) else {
                        continue;
                    };
                    if let Some(t) = tree(c) {
                        let d = ammo_damage(&t, "");
                        if d.max_effect > 0.0 {
                            charge.damage = d;
                        }
                    }
                }
            }
        }
    }

    /// The launchers of the library files `loaded` (step of [`Self::load`]).
    fn read_launchers(&mut self, loaded: &[(Arc<Scene>, Option<Arc<Scene>>)]) {
        let lib = self;
        for (sim, dat) in loaded {
            for c in &sim.controllers {
                let kind = match c.class.as_str() {
                    "wpn_DCRack" => LauncherKind::Rack,
                    "wpn_KGun" => LauncherKind::Thrower,
                    "wpn_Hedgehog" => LauncherKind::Hedgehog,
                    _ => continue,
                };
                let Some(t) = tree(c) else { continue };
                let Some(name) = dat.as_ref().unwrap_or(sim).name(c.target) else {
                    continue;
                };
                if kind == LauncherKind::Hedgehog {
                    let h = Launcher::stock_hedgehog();
                    let storage = t.get("ammo_storage");
                    let field = |k: &str| {
                        storage.and_then(|s| {
                            s.get(k)
                                .or_else(|| s.as_array()?.iter().find_map(|e| e.get(k)))
                        })
                    };
                    lib.launchers
                        .entry(name.to_ascii_lowercase())
                        .or_insert(Launcher {
                            name: name.to_string(),
                            ranges: t.number("max_range").map_or(h.ranges.clone(), |r| vec![r]),
                            reload: t.number("reload_time").unwrap_or(h.reload),
                            ammo: field("launches")
                                .and_then(Value::as_i32)
                                .map_or(h.ammo, |a| a.max(0) as u32),
                            charge: field("bomb")
                                .and_then(Value::as_id)
                                .and_then(|id: ObjectId| lib.charges.get(&id.0).cloned())
                                .unwrap_or(h.charge.clone()),
                            spread: t.number("diameter").unwrap_or(h.spread),
                            ..h
                        });
                    continue;
                }
                let storage = t
                    .get("ammo_storage")
                    .and_then(Value::as_array)
                    .unwrap_or(&[]);
                let ammo = storage
                    .iter()
                    .filter_map(|s| s.get("amount")?.as_i32())
                    .map(|a| a.max(0) as u32)
                    .sum();
                let charge = storage
                    .iter()
                    .filter_map(|s| s.get("type")?.as_id())
                    .find_map(|id: ObjectId| lib.charges.get(&id.0).cloned())
                    .unwrap_or_default();
                let ranges = t
                    .get("ranges")
                    .and_then(|v| match v {
                        Value::Array(a) => {
                            Some(a.iter().filter_map(Value::as_number).collect::<Vec<_>>())
                        }
                        other => other
                            .as_floats()
                            .map(|v| v.into_iter().map(f64::from).collect()),
                    })
                    .unwrap_or_default();
                lib.launchers
                    .entry(name.to_ascii_lowercase())
                    .or_insert(Launcher {
                        name: name.to_string(),
                        kind,
                        ranges,
                        reload: t.number("reload_time").unwrap_or(0.0),
                        ammo,
                        charge,
                        spread: 0.0,
                    });
            }
        }
    }

    /// The AI's and the boats' acoustic sets and the AI's radars (step of [`Self::load`]).
    fn read_sensors(&mut self, vfs: &Vfs) {
        let lib = self;
        if let Some((dat, _)) = scenes(vfs, AI_SENSORS_DAT, AI_SENSORS_DAT) {
            for c in dat.controllers.iter().filter(|c| c.class == "obj_Sensor") {
                let (Some(t), Some(name)) = (tree(c), dat.name(c.target)) else {
                    continue;
                };
                if let Some(set) = ai_set(&t, name) {
                    lib.sets.insert(name.to_ascii_lowercase(), set);
                } else if t.get("Type").and_then(Value::as_i32) == Some(1)
                    && let Some(max_range) = t.number("MaxRange").filter(|r| *r > 0.0)
                {
                    lib.radar_low.insert(
                        name.to_ascii_lowercase(),
                        t.number("MinHeight").unwrap_or(0.0).max(0.0),
                    );
                    lib.radars.insert(
                        name.to_ascii_lowercase(),
                        RadarSet {
                            name: name.into(),
                            max_range,
                            min_surface: t.number("MinSurface").unwrap_or(0.0),
                        },
                    );
                }
            }
        }
        for path in AI_SENSOR_LIBRARIES {
            if !vfs.exists(path) {
                continue;
            }
            let Some((dat, _)) = scenes(vfs, path, path) else {
                continue;
            };
            for c in dat.controllers.iter().filter(|c| c.class == "obj_Sensor") {
                let (Some(t), Some(name)) = (tree(c), dat.name(c.target)) else {
                    continue;
                };
                if t.get("Type").and_then(Value::as_i32) != Some(0) {
                    continue;
                }
                let Some(max_range) = t.number("MaxRange").filter(|r| *r > 0.0) else {
                    continue;
                };
                let name = name.trim();
                lib.eyes.entry(name.to_ascii_lowercase()).or_insert(AiEye {
                    name: name.into(),
                    band: (t.number("MinRange").unwrap_or(0.0).max(0.0), max_range),
                    min_height: t.number("MinHeight").unwrap_or(0.0).max(0.0),
                    min_surface: t.number("MinSurface").unwrap_or(0.0).max(0.0),
                    sensitivity: t.number("Sensitivity").unwrap_or(0.0).max(0.0),
                    bearings: bow_arc(
                        name,
                        t.number("MinBearing").unwrap_or(0.0),
                        t.number("MaxBearing").unwrap_or(180.0),
                    ),
                });
            }
        }
        if let Some((dat, _)) = scenes(vfs, BOAT_SENSORS_DAT, BOAT_SENSORS_DAT) {
            for c in dat.controllers.iter().filter(|c| c.class == "SensorData") {
                if let (Some(t), Some(name)) = (tree(c), dat.name(c.target))
                    && let Some(set) = boat_set(&t, name)
                {
                    lib.sets.insert(name.to_ascii_lowercase(), set);
                }
            }
        }
    }

    /// The fit of a unit class on `date` (`YYYYMMDD`) from its `.sns` and `.eqp` (next to
    /// its model). Missing files or unknown links fall back to [`AswFit::default_for`]
    /// part by part.
    pub fn fit(&self, vfs: &Vfs, class: &UnitClass, date: u32) -> AswFit {
        let default = AswFit::default_for(class);
        let model = &class.model;
        if !opensh_vfs::extension_of(model).eq_ignore_ascii_case("dat") {
            return default;
        }
        let options = UnitOptions {
            date: Some(date),
            ..UnitOptions::default()
        };
        let mut fit = default.clone();
        if let Ok(bytes) = vfs.read(&opensh_vfs::sibling(model, "sns")) {
            fit.hydrophone = None;
            fit.sonar = None;
            // The eyes: the last visual record linked on the date, in the `.sns` order (each
            // takes its kind's one place as it is set up, so the last wins; A? the order);
            // a class none of whose links finds a record (none linked, or a name no library
            // holds, as OAE's `M_Visual`) gets the default eyes (2.13 (A; A? for links that
            // find nothing); answers_round4_detect.md AI 2.13). Ships and AI boats only;
            // aircraft keep theirs.
            if matches!(
                class.params,
                ClassParams::Ship(_) | ClassParams::Submarine(_)
            ) {
                let eye = select_equipment(&bytes, &options)
                    .iter()
                    .rev()
                    .find_map(|e| self.eyes.get(&e.link.trim().to_ascii_lowercase()))
                    .cloned()
                    .unwrap_or_else(AiEye::default_eyes);
                fit.eye = EyeFit::Own(eye);
            }
            for e in select_equipment(&bytes, &options) {
                let link = e.link.to_ascii_lowercase();
                if e.node.to_ascii_uppercase().starts_with('R') {
                    fit.radar = self
                        .radars
                        .get(&link)
                        .cloned()
                        .or_else(|| crate::air::data::stock_radar(&link));
                    continue;
                }
                let Some(set) = self.sets.get(&link) else {
                    continue;
                };
                match set.kind {
                    AcousticKind::Hydrophone => fit.hydrophone = Some(set.clone()),
                    AcousticKind::Sonar => fit.sonar = Some(set.clone()),
                }
            }
            if matches!(class.params, ClassParams::Submarine(_)) && fit.hydrophone.is_none() {
                fit.hydrophone = default.hydrophone;
            }
        }
        if !matches!(class.params, ClassParams::Ship(_)) {
            return fit;
        }
        if let Ok(bytes) = vfs.read(&opensh_vfs::sibling(model, "eqp")) {
            // One launcher per mount point of the entry's name in the model: the packs give
            // a group of throwers or racks one name (`opensh_assets::unit::mount_count`), at
            // least one (an entry with no node of its own in the model).
            let scene = opensh_assets::shared::unit_scene(vfs, model).ok();
            fit.launchers = select_equipment(&bytes, &options)
                .into_iter()
                .filter(|e| e.node.to_ascii_uppercase().starts_with('W'))
                .flat_map(|e| {
                    let l = self.launchers.get(&e.link.to_ascii_lowercase()).cloned();
                    if l.is_none() {
                        tracing::debug!(link = e.link, "anti-submarine mount not simulated");
                    }
                    let n = scene
                        .as_deref()
                        .map_or(1, |s| opensh_assets::unit::mount_count(s, &e.node).max(1));
                    std::iter::repeat_n(l, n).flatten()
                })
                .collect();
        }
        fit
    }
}

/// The scene files `sim` and `dat` (`None` when the same), each parsed once for every
/// reader of the library (`opensh_assets::shared::scene`).
fn scenes(vfs: &Vfs, sim: &str, dat: &str) -> Option<(Arc<Scene>, Option<Arc<Scene>>)> {
    let parse = |path: &str| {
        opensh_assets::shared::scene(vfs, path)
            .map_err(|e| tracing::warn!("{path}: {e}; anti-submarine defaults used"))
            .ok()
    };
    let s = parse(sim)?;
    let d = if dat == sim { None } else { parse(dat) };
    Some((s, d))
}

fn tree(c: &opensh_formats::scene::Controller) -> Option<PropertyTree> {
    match controllers::decode(c) {
        Ok(body) => body.tree().cloned(),
        Err(e) => {
            tracing::warn!("{}: {e}", c.class);
            None
        }
    }
}

/// An `obj_Sensor` (AI): `Type` 2 hydrophone, 3 sonar.
fn ai_set(t: &PropertyTree, name: &str) -> Option<AcousticSet> {
    let kind = match t.get("Type").and_then(Value::as_i32)? {
        2 => AcousticKind::Hydrophone,
        3 => AcousticKind::Sonar,
        _ => return None,
    };
    Some(AcousticSet {
        name: name.to_string(),
        kind,
        min_range: t.number("MinRange").unwrap_or(0.0),
        max_range: t.number("MaxRange")?,
        target_heights: (
            t.number("MinHeight").unwrap_or(-300.0),
            t.number("MaxHeight").unwrap_or(0.0),
        ),
        sensor_heights: None,
        bearings: bow_arc(
            name,
            t.number("MinBearing").unwrap_or(0.0),
            t.number("MaxBearing").unwrap_or(180.0),
        ),
        elevations: (
            t.number("MinElevation").unwrap_or(0.0).to_radians(),
            t.number("MaxElevation").unwrap_or(180.0).to_radians(),
        ),
        beam: 0.0,
        raw_sensitivity: t.number("Sensitivity").unwrap_or(0.0),
        sweep_period: 0.0,
        prob_in_beam: 0.0,
        precise_range: 0.0,
        surface: 0.0,
        rpm_level: 0.0,
    })
}

/// A `SensorData` (boats): `SensorType` 3 hydrophone, 2 sonar.
fn boat_set(t: &PropertyTree, name: &str) -> Option<AcousticSet> {
    let kind = match t.get("SensorType").and_then(Value::as_i32)? {
        3 => AcousticKind::Hydrophone,
        2 => AcousticKind::Sonar,
        _ => return None,
    };
    let first = |array: &str, lo: &str, hi: &str, default: (f64, f64)| {
        t.get(array)
            .and_then(Value::as_array)
            .and_then(|a| a.first())
            .map_or(default, |v| {
                let g = |k: &str| match v.get(k) {
                    Some(Value::Float(f)) => Some(f64::from(*f)),
                    Some(Value::Int(i)) => Some(f64::from(*i)),
                    _ => None,
                };
                (g(lo).unwrap_or(default.0), g(hi).unwrap_or(default.1))
            })
    };
    // The first window, read either side of the bow ([`bow_arc`]).
    let bearings = first("Bearing", "BearingMin", "BearingMax", (0.0, 180.0));
    let elevations = first("Elevation", "ElevationMin", "ElevationMax", (0.0, 360.0));
    Some(AcousticSet {
        name: name.to_string(),
        kind,
        min_range: 0.0,
        max_range: t.number("MaxRange")?,
        target_heights: (
            t.number("MinHeight").unwrap_or(-300.0),
            t.number("MaxHeight").unwrap_or(0.0),
        ),
        sensor_heights: Some((
            t.number("MinSensorHeight").unwrap_or(-500.0),
            t.number("MaxSensorHeight").unwrap_or(0.0),
        )),
        bearings: bow_arc(name, bearings.0, bearings.1),
        elevations: (elevations.0.to_radians(), elevations.1.to_radians()),
        beam: t.number("SweepArc").unwrap_or(0.0).to_radians(),
        raw_sensitivity: 0.0,
        sweep_period: t.number("SweepPeriod").unwrap_or(0.0),
        prob_in_beam: t.number("ProbInsideArc").unwrap_or(0.0),
        precise_range: t.number("PreciseRange").unwrap_or(0.0),
        surface: t.number("Surface").unwrap_or(0.0),
        rpm_level: t.number("RPMDetLevel").unwrap_or(0.0),
    })
}
