//! Aircraft classes and their stores and radars from the original data (owner: air).
//!
//! - Class: the unit cfg `[Unit]` of `data/Air/<Folder>/` (`notes/content/units/README.md`, "Air"):
//!   `UnitType` 300..306, `MaxSpeed`/`MinSpeed` (read as knots like the ships' key of the
//!   same name; Likely: the stock values lie within about 15 % of the historical maximum
//!   and cruising speeds in knots, e.g. the torpedo biplane 120 against 124 kt, and the
//!   missions' aircraft speeds, 90..240, are cruising speeds in knots), `MaxRadius`
//!   (radius of action, km; Likely), `Length`/`Width` (fuselage length, wing span),
//!   `[Loadout N] Name`.
//! - `.sim`: `cmdr_AIAirplane` `min_height` (m; lowest flying height, used as the attack
//!   height) and `level_bomber` (`notes/formats/sim/README.md`).
//! - `.zon`: the largest `ColisionableObject` `Hit_Points` (the fuselage; stock patrol
//!   aircraft 50) on the scale of the shells' `AmmoDamageInfo` effects
//!   (`notes/formats/zon.md`).
//! - `.eqp`: per loadout the `B` pylons' links (`Bomb250Kg`, `AirDepthCharge`...; node
//!   names with `Dummy` are placeholders) (`notes/formats/eqp.md`).
//! - `.sns`: dated `R` (radar) links (`ASVMarkI`...) (`notes/formats/sns.md`).
//! - Library: stores are `amun_Bomb` (an embedded `amun_DepthCharge`: `fall_speed`,
//!   `detonate_depth`, `depth_precision`, `explosion_range`, `explosion_impulse`) of the
//!   library `.sim` files; radars are `obj_Sensor` `Type` 1 of `AI_Sensors.dat` (`MaxRange`,
//!   `MinSurface`).

use std::collections::BTreeMap;
use std::sync::Arc;

use opensh_assets::library_scan::{LibraryScan, Mark};
use opensh_formats::controllers::Value;
use opensh_formats::ini::{Comments, Ini, Section};
use opensh_formats::scene::Scene;
use opensh_vfs::Vfs;

use crate::asw::DepthChargeParams;
use crate::guns::data::{AmmoDamage, GunLibrary, tree};
use crate::physics::KNOT;

/// Cruising speed as a share of the maximum speed (*historical*: patrol aircraft cruised
/// at about 0.65–0.85 of their top speed; the data has no cruising speed).
pub const CRUISE_SHARE: f64 = 0.7;
/// Presented area of an aircraft as a share of length × span (for sighting and flak):
/// between the side view (fuselage) and the planform. *Guess.*
pub const AREA_SHARE: f64 = 0.3;

/// A dated equipment link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DatedLink {
    /// First day `YYYYMMDD` (inclusive).
    pub start: u32,
    /// Last day (exclusive; the data's windows meet on the same day).
    pub end: u32,
    /// Library node name.
    pub link: String,
}

/// One loadout of an aircraft class.
#[derive(Debug, Clone, PartialEq)]
pub struct Loadout {
    /// Name as the cfg and `.mis` files give it (`6xDepth Charge`).
    pub name: String,
    /// Store link per loaded pylon.
    pub stores: Vec<String>,
}

/// Static parameters of an aircraft class (SI units).
#[derive(Debug, Clone, PartialEq)]
pub struct AircraftParams {
    /// Cfg `UnitType` (300 fighter, 301 bomber, 302 dive bomber, 303 torpedo bomber,
    /// 304 patrol; loose role groups in the mods).
    pub unit_type: i32,
    /// Top speed (m/s).
    pub max_speed: f64,
    /// Slowest flying speed (m/s).
    pub min_speed: f64,
    /// Cruising speed (m/s; [`CRUISE_SHARE`] of the top speed, at least the slowest).
    pub cruise_speed: f64,
    /// Radius of action (m).
    pub radius: f64,
    /// Fuselage length (m).
    pub length: f64,
    /// Wing span (m).
    pub span: f64,
    /// Structural hit points (effect units of the shells' damage records).
    pub hit_points: f64,
    /// Lowest flying height (m).
    pub min_height: f64,
    /// Level bomber: attacks from its patrol height.
    pub level_bomber: bool,
    /// Loadouts in cfg order.
    pub loadouts: Vec<Loadout>,
    /// Radars by date.
    pub radars: Vec<DatedLink>,
}

/// An aircraft's role, from the cfg `UnitType` (*data*: 300 fighter, 301 bomber, 302 dive
/// bomber, 303 torpedo bomber, 304 patrol; the mods' other codes count as patrol).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AirRole {
    /// 300: goes for hostile aircraft first.
    Fighter,
    /// 301..=303: goes for ships first.
    Bomber,
    /// 304 and the rest: goes for submarines first.
    Patrol,
}

impl AirRole {
    /// The role of a cfg `UnitType`.
    pub fn of(unit_type: i32) -> Self {
        match unit_type {
            300 => Self::Fighter,
            301..=303 => Self::Bomber,
            _ => Self::Patrol,
        }
    }
}

/// Whether a store link names a depth charge (the data's `AirDepthCharge`...), not a bomb.
pub fn is_depth_charge_link(link: &str) -> bool {
    link.to_ascii_lowercase().contains("depthcharge")
}

impl AircraftParams {
    /// Presented area for sighting and flak (m²).
    pub fn presented_area(&self) -> f64 {
        AREA_SHARE * self.length * self.span
    }

    /// The aircraft's role ([`AirRole::of`] its `UnitType`).
    pub fn role(&self) -> AirRole {
        AirRole::of(self.unit_type)
    }

    /// The loadout against ships: the one with the most bombs (stores that are not depth
    /// charges; the first of equals), none if no loadout carries a bomb.
    pub fn anti_ship_loadout(&self) -> Option<&Loadout> {
        let bombs = |l: &Loadout| l.stores.iter().filter(|s| !is_depth_charge_link(s)).count();
        self.loadouts
            .iter()
            .rev()
            .filter(|l| bombs(l) > 0)
            .max_by_key(|l| bombs(l))
    }

    /// The loadout against submarines: the first with depth charges, else the one with
    /// the most stores, else none.
    pub fn asw_loadout(&self) -> Option<&Loadout> {
        self.loadouts
            .iter()
            .find(|l| l.stores.iter().any(|s| is_depth_charge_link(s)))
            .or_else(|| self.loadouts.iter().max_by_key(|l| l.stores.len()))
    }

    /// The loadout a mission names (`Loadout`, case-insensitive, surrounding blanks
    /// ignored), if the class has it.
    pub fn loadout_named(&self, name: &str) -> Option<&Loadout> {
        let name = name.trim();
        self.loadouts
            .iter()
            .find(|l| l.name.trim().eq_ignore_ascii_case(name))
    }

    /// The loadout an aircraft carries: the one the mission names if the class has it
    /// (also an empty one such as `No Bombs`), else [`AircraftParams::asw_loadout`].
    pub fn loadout_for(&self, wanted: Option<&str>) -> Option<&Loadout> {
        wanted
            .and_then(|w| self.loadout_named(w))
            .or_else(|| self.asw_loadout())
    }

    /// The radar link fitted on `date`, if any.
    pub fn radar_on(&self, date: u32) -> Option<&str> {
        self.radars
            .iter()
            .find(|r| r.start <= date && date < r.end)
            .map(|r| r.link.as_str())
    }

    /// A stand-in patrol flying boat: the stock twin-engined patrol flying boat's data
    /// (190/60 kt, 1700 km, 19.5 × 31.7 m, 50 hit points, 100 m lowest height, six air
    /// depth charges; ASV radar from 1941).
    pub fn stand_in_patrol() -> Self {
        Self {
            unit_type: 304,
            max_speed: 190.0 * KNOT,
            min_speed: 60.0 * KNOT,
            cruise_speed: CRUISE_SHARE * 190.0 * KNOT,
            radius: 1_700_000.0,
            length: 19.5,
            span: 31.7,
            hit_points: 50.0,
            min_height: 100.0,
            level_bomber: false,
            loadouts: vec![Loadout {
                name: "6xDepth Charge".into(),
                stores: vec!["AirDepthCharge".into(); 6],
            }],
            radars: vec![
                DatedLink {
                    start: 19410101,
                    end: 19430601,
                    link: "ASVMarkI".into(),
                },
                DatedLink {
                    start: 19430601,
                    end: 19451231,
                    link: "ASVMarkIII".into(),
                },
            ],
        }
    }
}

/// Loads an aircraft class from its cfg (`ini`, `[Unit]` section `unit`) and the companion
/// files `<stem>.sim/.zon/.eqp/.sns`. Missing values fall back to the stand-in's.
pub fn load(vfs: &Vfs, ini: &Ini, unit: &Section, stem: &str) -> AircraftParams {
    let d = AircraftParams::stand_in_patrol();
    let cfg = |k: &str| {
        unit.get(k)
            .and_then(opensh_formats::ini::parse_f64_comma)
            .filter(|x| x.is_finite() && *x > 0.0)
    };
    let max_speed = cfg("MaxSpeed").map_or(d.max_speed, |v| v * KNOT);
    let min_speed = cfg("MinSpeed")
        .map_or(d.min_speed, |v| v * KNOT)
        .min(max_speed);
    let mut p = AircraftParams {
        unit_type: unit
            .get("UnitType")
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(304),
        max_speed,
        min_speed,
        cruise_speed: (CRUISE_SHARE * max_speed).max(min_speed),
        radius: cfg("MaxRadius").map_or(d.radius, |km| km * 1000.0),
        length: cfg("Length").unwrap_or(d.length),
        span: cfg("Width").unwrap_or(d.span),
        hit_points: d.hit_points,
        min_height: d.min_height,
        level_bomber: false,
        loadouts: Vec::new(),
        radars: Vec::new(),
    };
    if let Ok(bytes) = vfs.read(&format!("{stem}.sim"))
        && let Ok(scene) = Scene::parse(&bytes)
        && let Some(t) = scene
            .controllers
            .iter()
            .filter(|c| c.class == "cmdr_AIAirplane")
            .find_map(tree)
    {
        if let Some(h) = t.number("min_height").filter(|h| *h > 0.0) {
            p.min_height = h;
        }
        p.level_bomber = t
            .get("level_bomber")
            .and_then(Value::as_bool)
            .unwrap_or(false);
    }
    if let Ok(bytes) = vfs.read(&format!("{stem}.zon"))
        && let Ok(scene) = Scene::parse(&bytes)
    {
        let hp = scene
            .controllers
            .iter()
            .filter(|c| c.class == "ColisionableObject")
            .filter_map(tree)
            .filter_map(|t| t.number("Hit_Points"))
            .fold(0.0, f64::max);
        if hp > 0.0 {
            p.hit_points = hp;
        }
    }
    let names: Vec<String> = ini
        .sections
        .iter()
        .filter(|s| s.name.to_ascii_lowercase().starts_with("loadout"))
        .filter_map(|s| s.get("Name").map(|n| n.trim().to_string()))
        .collect();
    if let Ok(bytes) = vfs.read(&format!("{stem}.eqp")) {
        for name in names {
            let options = opensh_assets::unit::UnitOptions {
                loadout: Some(name.clone()),
                ..Default::default()
            };
            let stores = opensh_assets::unit::select_equipment(&bytes, &options)
                .into_iter()
                .filter(|e| e.node.to_ascii_uppercase().starts_with('B'))
                .filter(|e| !e.link.to_ascii_lowercase().contains("dummy"))
                .map(|e| e.link)
                .collect();
            p.loadouts.push(Loadout { name, stores });
        }
    }
    if let Ok(bytes) = vfs.read(&format!("{stem}.sns")) {
        let ini = Ini::parse(&bytes, Comments::Inline);
        for s in ini.sections.iter() {
            let (Some(node), Some(link)) = (s.get("NodeName"), s.get("LinkName")) else {
                continue;
            };
            let link = link.trim();
            if !node.trim().to_ascii_uppercase().starts_with('R')
                || link.is_empty()
                || link.eq_ignore_ascii_case("NULL")
            {
                continue;
            }
            let date = |k: &str| s.get(k).and_then(|v| v.trim().parse::<u32>().ok());
            p.radars.push(DatedLink {
                start: date("StartDate").unwrap_or(0),
                end: date("EndDate").unwrap_or(u32::MAX),
                link: link.to_string(),
            });
        }
    }
    p
}

/// One store (bomb or air depth charge).
#[derive(Debug, Clone, PartialEq)]
pub struct StoreParams {
    /// Library node name.
    pub name: String,
    /// How it sinks and explodes in the water (the embedded `amun_DepthCharge`).
    pub charge: DepthChargeParams,
    /// Explodes on contact with a hull (bombs) or only at its depth (depth charges).
    pub contact_fuse: bool,
    /// Damage record (`AmmoDamageInfo` of the library `.zon`), if any.
    pub damage: Option<AmmoDamage>,
}

/// The stock air depth charge's damage record (*data*: effect 100–200, `MinRadius` 1 m,
/// `MaxRadius` 25 m).
pub const STOCK_AIR_DEPTH_CHARGE_DAMAGE: AmmoDamage = AmmoDamage {
    min_effect: 100.0,
    max_effect: 200.0,
    penetration: 0.0,
    min_radius: 1.0,
    max_radius: 25.0,
};

impl StoreParams {
    /// The stock air depth charge (`AirDepthCharge`: falls 5 m/s, 10 ± 5 m, 30 m, 1000).
    pub fn stock_air_depth_charge() -> Self {
        Self {
            name: "AirDepthCharge".into(),
            charge: DepthChargeParams {
                name: "AirDepthCharge".into(),
                fall_speed: 5.0,
                default_depth: 10.0,
                depth_precision: 5.0,
                explosion_range: 30.0,
                impulse: 1000.0,
                damage: STOCK_AIR_DEPTH_CHARGE_DAMAGE,
            },
            contact_fuse: false,
            damage: None,
        }
    }
}

/// A radar set (`obj_Sensor` `Type` 1).
#[derive(Debug, Clone, PartialEq)]
pub struct RadarSet {
    /// Node name.
    pub name: Arc<str>,
    /// Maximum range (m; `MaxRange`).
    pub max_range: f64,
    /// Smallest echoing area it can see (m²; `MinSurface`; reading Likely: Mark I/II 1.5,
    /// Mark III/VI 0.3, Mark VII 0.03, the manual's "late war even a snorkel head").
    pub min_surface: f64,
}

/// Stores and radars of a data set.
#[derive(Debug, Clone, Default)]
pub struct AirLibrary {
    /// Stores by lower-case node name.
    pub stores: BTreeMap<String, StoreParams>,
    /// Radars by lower-case node name.
    pub radars: BTreeMap<String, RadarSet>,
}

impl AirLibrary {
    /// [`Self::load`], shared by the users of one data set ([`opensh_assets::shared`]).
    pub fn shared(vfs: &Vfs, guns: &GunLibrary) -> std::sync::Arc<Self> {
        static SHARED: opensh_assets::shared::Shared<AirLibrary> =
            opensh_assets::shared::Shared::new();
        SHARED.get_or_build(vfs, || Self::load(vfs, guns))
    }

    /// Reads the libraries (`guns` gives the damage records by node id).
    pub fn load(vfs: &Vfs, guns: &GunLibrary) -> Self {
        let mut lib = Self::default();
        // One read of the library for all its readers (`opensh_assets::library_scan`).
        let scan = LibraryScan::shared(vfs);
        for e in vfs.files_in("data/Library") {
            if e.extension() != "sim" || !scan.may_hold(&e.path, &[Mark::Bomb]) {
                continue;
            }
            let Ok(bytes) = vfs.read(&e.path) else {
                continue;
            };
            if !opensh_formats::search::contains(&bytes, b"amun_Bomb") {
                continue;
            }
            let Ok(sim) = Scene::parse(&bytes) else {
                continue;
            };
            let dat = e
                .path
                .rsplit_once('.')
                .and_then(|(s, _)| vfs.read(&format!("{s}.dat")).ok())
                .and_then(|b| Scene::parse_names(&b).ok());
            for c in sim.controllers.iter().filter(|c| c.class == "amun_Bomb") {
                let Some(t) = tree(c) else { continue };
                let Some(name) = dat.as_ref().unwrap_or(&sim).name(c.target) else {
                    continue;
                };
                let d = StoreParams::stock_air_depth_charge().charge;
                let g = |k: &str| t.number(&format!("amun_DepthCharge.{k}"));
                let charge = DepthChargeParams {
                    name: name.to_string(),
                    fall_speed: g("fall_speed").filter(|v| *v > 0.0).unwrap_or(d.fall_speed),
                    default_depth: g("detonate_depth").unwrap_or(d.default_depth),
                    depth_precision: g("depth_precision").unwrap_or(d.depth_precision),
                    explosion_range: g("explosion_range").unwrap_or(d.explosion_range),
                    impulse: g("explosion_impulse").unwrap_or(d.impulse),
                    // The damage record by node id; bombs that become charges (no record of
                    // their own) keep the stock air depth charge's.
                    damage: guns
                        .damage
                        .get(&c.target.0)
                        .map(|d| d.1)
                        .filter(|d| d.max_effect > 0.0)
                        .unwrap_or(d.damage),
                };
                lib.stores
                    .entry(name.to_ascii_lowercase())
                    .or_insert(StoreParams {
                        name: name.to_string(),
                        contact_fuse: !name.to_ascii_lowercase().contains("depthcharge"),
                        damage: guns.damage.get(&c.target.0).map(|d| d.1),
                        charge,
                    });
            }
        }
        if let Ok(bytes) = vfs.read(crate::asw::data::AI_SENSORS_DAT)
            && let Ok(dat) = Scene::parse(&bytes)
        {
            for c in dat.controllers.iter().filter(|c| c.class == "obj_Sensor") {
                let (Some(t), Some(name)) = (tree(c), dat.name(c.target)) else {
                    continue;
                };
                if t.get("Type").and_then(Value::as_i32) != Some(1) {
                    continue;
                }
                let Some(max_range) = t.number("MaxRange").filter(|r| *r > 0.0) else {
                    continue;
                };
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
        lib
    }

    /// The store of a link; unknown bombs take the smallest known bomb (logged), unknown
    /// depth charges the stock air depth charge.
    pub fn store(&self, link: &str) -> StoreParams {
        if let Some(s) = self.stores.get(&link.to_ascii_lowercase()) {
            return s.clone();
        }
        let lower = link.to_ascii_lowercase();
        if !lower.contains("depthcharge")
            && let Some(s) = self
                .stores
                .values()
                .filter(|s| s.contact_fuse)
                .min_by(|a, b| a.charge.impulse.total_cmp(&b.charge.impulse))
        {
            tracing::debug!(link, "store not in the library; smallest bomb used");
            return StoreParams {
                name: link.to_string(),
                ..s.clone()
            };
        }
        StoreParams {
            name: link.to_string(),
            contact_fuse: !lower.contains("depthcharge"),
            ..StoreParams::stock_air_depth_charge()
        }
    }

    /// A radar by link name.
    pub fn radar(&self, link: &str) -> Option<RadarSet> {
        self.radars.get(&link.to_ascii_lowercase()).cloned()
    }
}

/// The stock radars by name (fallback without data: `AI_Sensors.dat` values).
pub fn stock_radar(link: &str) -> Option<RadarSet> {
    let (max_range, min_surface) = match link.to_ascii_lowercase().as_str() {
        "asvmarki" => (8000.0, 1.5),
        "asvmarkii" => (10_000.0, 1.5),
        "asvmarkiii" => (12_000.0, 0.3),
        "asvmarkvi" => (14_000.0, 0.3),
        "asvmarkvii" => (16_000.0, 0.03),
        _ => return None,
    };
    Some(RadarSet {
        name: link.into(),
        max_range,
        min_surface,
    })
}
