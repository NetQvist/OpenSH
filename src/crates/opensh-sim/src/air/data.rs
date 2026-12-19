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
//!   height) and `level_bomber` (`notes/formats/sim/README.md`); `unit_Airplane`'s propulsion
//!   `max_speed` (knots), the top speed it flies at, before the cfg's `MaxSpeed`.
//! - `.zon`: the largest `ColisionableObject` `Hit_Points` (the fuselage; stock patrol
//!   aircraft 50) on the scale of the shells' `AmmoDamageInfo` effects
//!   (`notes/formats/zon.md`), the damage pool of a class without crash parts; the damage
//!   boxes with their `Zones.cfg` zones, the parts the aircraft is damaged by ([`super::parts`]).
//! - `.eqp`: per loadout the `B` pylons' links (`Bomb250Kg`, `AirDepthCharge`...; node
//!   names with `Dummy` are placeholders) and the `T` pylons' links: torpedoes when the
//!   link names one ([`names_torpedo`]; GWX: `AirTorpedo`, the racks `AiR_torp_rack`...),
//!   else other underwing stores (OAE: dated bombs and rockets; not carried); a class
//!   without cfg loadouts carries the `.eqp`'s basic set (entries without `Loadout`)
//!   (`notes/formats/eqp.md`).
//! - `.sns`: dated `R` (radar) links (`ASVMarkI`...) (`notes/formats/sns.md`).
//! - Library: stores are `amun_Bomb` (an embedded `amun_DepthCharge`: `fall_speed`,
//!   `detonate_depth`, `depth_precision`, `explosion_range`, `explosion_impulse`) of the
//!   library `.sim` files; radars are `obj_Sensor` `Type` 1 of `AI_Sensors.dat` (`MaxRange`,
//!   `MinSurface`); aircraft torpedoes ([`AirTorpedo`]) are the `T` pylons' links: a library
//!   node with a damage record of its own, or a rack whose guns' shells carry it
//!   (`notes/content/units/air-torpedoes.md`).

use std::collections::BTreeMap;
use std::sync::Arc;

use opensh_assets::library_scan::{LibraryScan, Mark};
use opensh_formats::controllers::Value;
use opensh_formats::ini::{Comments, Ini, Section};
use opensh_formats::scene::Scene;
use opensh_vfs::Vfs;

use super::parts::AirPart;
use crate::asw::DepthChargeParams;
use crate::damage::equipment::Penetration;
use crate::guns::data::{AmmoDamage, GunLibrary, tree};
use crate::physics::KNOT;

mod library;

pub use library::*;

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
    /// Name as the cfg and `.mis` files give it (`6xDepth Charge`); empty for the `.eqp`'s
    /// basic set of a class without cfg loadouts.
    pub name: String,
    /// Store link per loaded pylon.
    pub stores: Vec<String>,
    /// Torpedo link per loaded `T` pylon (any date; the fit picks the dated ones,
    /// [`torpedo_links`]).
    pub torpedoes: Vec<String>,
}

/// Running speed of an aircraft torpedo (m/s; *historical*: the aerial torpedoes of the
/// war ran at about 33–40 kn; the data gives none).
pub const AIR_TORPEDO_SPEED: f64 = 18.0;
/// How far an aircraft torpedo runs when the data gives no range (m; *historical*: about
/// 2–6 km for the aerial torpedoes of the war).
pub const AIR_TORPEDO_RANGE: f64 = 4000.0;
/// Depth an aircraft torpedo runs at (m; *historical*: set shallow, 2–4 m, against
/// merchants and escorts).
pub const AIR_TORPEDO_DEPTH: f64 = 3.0;

/// An aircraft torpedo (`T` pylon of the `.eqp`): what it does in the water.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct AirTorpedo {
    /// Damage record (`AmmoDamageInfo`, *data*): the node's own (GWX `AirTorpedo`
    /// 100–200, AP 15), or a rack's strongest shell (GWX `AiR_torp_rack` 120–180, AP 100).
    pub damage: AmmoDamage,
    /// An acoustic homing torpedo (the data names it: `FIDO` in the link or the loadout,
    /// `Acoustic` in the rack's nodes): it hunts a boat (`homing`), else it runs straight.
    pub homing: bool,
    /// How far it runs (m): a rack's guns' `Range.range` (*data*: 4389 m), else
    /// [`AIR_TORPEDO_RANGE`].
    pub range: f64,
}

/// Whether a link or loadout name names an acoustic homing torpedo (the data's `FIDO`,
/// the historical Mk 24 "Fido", and `Acoustic`).
pub fn names_homing(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.contains("fido") || n.contains("acoustic") || n.contains("acustic")
}

/// Whether a `T` pylon's link is a torpedo: its name says so (`torp`, or a homing name,
/// [`names_homing`]). The data has no other mark: OAE hangs bombs and rockets on `T`
/// pylons too (`notes/content/units/air-torpedoes.md`).
pub fn names_torpedo(link: &str) -> bool {
    link.to_ascii_lowercase().contains("torp") || names_homing(link)
}

/// A link name without the control characters the data sometimes carries (GWX: a `0x1F`
/// inside one rack link).
pub fn clean_link(link: &str) -> String {
    link.chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .trim()
        .to_string()
}

/// Whether an `.eqp` entry is a real store or torpedo (not `NULL`, empty or a `Dummy`).
fn real_link(link: &str) -> bool {
    let l = link.trim().to_ascii_lowercase();
    !l.is_empty() && l != "null" && !l.contains("dummy")
}

/// The torpedo links (`T` pylons) of a class's `.eqp` for a loadout (`""`: the basic set)
/// on `date` (`None`: any date, the last entry per pylon).
pub fn torpedo_links(eqp: &[u8], loadout: &str, date: Option<u32>) -> Vec<String> {
    let options = opensh_assets::unit::UnitOptions {
        loadout: (!loadout.is_empty()).then(|| loadout.to_string()),
        date,
        ..Default::default()
    };
    opensh_assets::unit::select_equipment(eqp, &options)
        .into_iter()
        .filter(|e| e.node.to_ascii_uppercase().starts_with('T') && real_link(&e.link))
        .map(|e| clean_link(&e.link))
        .filter(|l| names_torpedo(l))
        .collect()
}

/// The store links of a class's `.eqp` for a loadout (`""`: the basic set) on `date`
/// (`None`: any date, the last entry per pylon): the bomb pylons (`B`) and the underwing
/// pylons (`T`, where OAE hangs dated bombs and rockets), real links only, torpedoes left
/// to [`torpedo_links`]. Which of them are stores is the caller's ([`is_store_link`]).
pub fn store_links(eqp: &[u8], loadout: &str, date: Option<u32>) -> Vec<String> {
    let options = opensh_assets::unit::UnitOptions {
        loadout: (!loadout.is_empty()).then(|| loadout.to_string()),
        date,
        ..Default::default()
    };
    opensh_assets::unit::select_equipment(eqp, &options)
        .into_iter()
        .filter(|e| matches!(e.node.chars().next(), Some('B' | 'b' | 'T' | 't')))
        .filter(|e| real_link(&e.link))
        .map(|e| clean_link(&e.link))
        .filter(|l| !names_torpedo(l))
        .collect()
}

/// Whether a pylon link is a store an aircraft drops: one of the air library's stores, or
/// a name that says bomb or depth charge (an unknown one takes a stand-in,
/// [`AirLibrary::store`]). Not a gun of the gun library (`is_gun`: OAE's rocket rails,
/// which fire as the aircraft's guns) nor a bare mesh (OAE's `Rocket_rack1`: no weapon in
/// the data).
pub fn is_store_link(link: &str, lib: &AirLibrary, is_gun: impl Fn(&str) -> bool) -> bool {
    let lower = link.to_ascii_lowercase();
    !is_gun(link)
        && (lib.stores.contains_key(&lower) || lower.contains("bomb") || lower.contains("charge"))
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
    /// Structural hit points (effect units of the shells' damage records): the damage pool
    /// of a class without crash parts ([`AircraftParams::parts`]).
    pub hit_points: f64,
    /// The damage boxes of its model with their zones (`parts`; empty: one pool of
    /// [`AircraftParams::hit_points`]).
    pub parts: Vec<AirPart>,
    /// The armour rule of `Zones.cfg` `[Global Params]` its parts take hits by.
    pub penetration: Penetration,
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
            parts: Vec::new(),
            penetration: Penetration::default(),
            min_height: 100.0,
            level_bomber: false,
            loadouts: vec![Loadout {
                name: "6xDepth Charge".into(),
                stores: vec!["AirDepthCharge".into(); 6],
                torpedoes: Vec::new(),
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

/// The top speed (knots) of the flight model in `<stem>.sim`: the `unit_Airplane` record's
/// propulsion `max_speed` (the record nests the ship record it builds on), if positive.
fn sim_top_speed(vfs: &Vfs, stem: &str) -> Option<f64> {
    let bytes = vfs.read(&format!("{stem}.sim")).ok()?;
    let scene = Scene::parse(&bytes).ok()?;
    scene
        .controllers
        .iter()
        .filter(|c| c.class == "unit_Airplane")
        .find_map(tree)
        .and_then(|t| {
            t.number("unit_Ship.Propulsion.max_speed")
                .or_else(|| t.number("Propulsion.max_speed"))
        })
        .filter(|v| v.is_finite() && *v > 0.0)
}

/// The top speed (m/s) from the flight model's figure (`sim`, knots), else the unit list's
/// (`listed`, knots), else `stand_in` (m/s).
fn top_speed(sim: Option<f64>, listed: Option<f64>, stand_in: f64) -> f64 {
    sim.or(listed).map_or(stand_in, |kn| kn * KNOT)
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
    // The top speed the aircraft flies at is its flight model's (the `.sim`'s `unit_Airplane`
    // propulsion `max_speed`, knots); the cfg's `MaxSpeed` is the unit list's figure and only
    // stands in without one. The two agree in most data sets, but a mod may rewrite the cfg
    // figure alone (a patrol flying boat listed at 350 against the 190 it flies).
    let max_speed = top_speed(sim_top_speed(vfs, stem), cfg("MaxSpeed"), d.max_speed);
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
        parts: Vec::new(),
        penetration: Penetration::default(),
        // 50 m when the `.sim` gives none (twoteam/behaviour_spec_two_team.md 11.5 (A)).
        min_height: super::ATTACK_HEIGHT_FLOOR,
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
    // Its parts: the model's damage boxes with their zones (`parts`).
    let zones = super::parts::zones_of(vfs);
    p.parts = super::parts::load_parts(vfs, &format!("{stem}.dat"), &zones.0);
    p.penetration = zones.1;
    let names: Vec<String> = ini
        .sections
        .iter()
        .filter(|s| s.name.to_ascii_lowercase().starts_with("loadout"))
        .filter_map(|s| s.get("Name").map(|n| n.trim().to_string()))
        .collect();
    if let Ok(bytes) = vfs.read(&format!("{stem}.eqp")) {
        // A class without cfg loadouts carries the `.eqp`'s basic set (*data*: the GWX
        // torpedo bombers' racks, an OAE fighter's two bombs), if it holds anything.
        let basic = names.is_empty();
        let names = if basic { vec![String::new()] } else { names };
        for name in names {
            let options = opensh_assets::unit::UnitOptions {
                loadout: (!name.is_empty()).then(|| name.clone()),
                ..Default::default()
            };
            let stores: Vec<String> = opensh_assets::unit::select_equipment(&bytes, &options)
                .into_iter()
                .filter(|e| e.node.to_ascii_uppercase().starts_with('B'))
                .filter(|e| !e.link.to_ascii_lowercase().contains("dummy"))
                .map(|e| e.link)
                .collect();
            let torpedoes = torpedo_links(&bytes, &name, None);
            if basic && stores.is_empty() && torpedoes.is_empty() {
                continue;
            }
            p.loadouts.push(Loadout {
                name,
                stores,
                torpedoes,
            });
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
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct StoreParams {
    /// Library node name.
    pub name: String,
    /// How it sinks and explodes in the water (the embedded `amun_DepthCharge`).
    pub charge: DepthChargeParams,
    /// Explodes on contact with a hull (bombs) or only at its depth (depth charges).
    pub contact_fuse: bool,
    /// Damage record (`AmmoDamageInfo` of the library `.zon`), if any.
    pub damage: Option<AmmoDamage>,
    /// A torpedo: it enters the water and runs (or hunts) instead of exploding there.
    pub torpedo: Option<AirTorpedo>,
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
            torpedo: None,
        }
    }
}

/// A radar set (`obj_Sensor` `Type` 1).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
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
    /// Aircraft torpedoes by lower-case link (the `T` pylons of the sets' aircraft).
    pub torpedoes: BTreeMap<String, AirTorpedo>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_flight_models_top_speed_wins_over_the_listed_one() {
        let stand_in = 50.0;
        assert_eq!(top_speed(Some(190.0), Some(350.0), stand_in), 190.0 * KNOT);
        assert_eq!(top_speed(None, Some(350.0), stand_in), 350.0 * KNOT);
        assert_eq!(top_speed(None, None, stand_in), stand_in);
    }

    #[test]
    fn an_aircraft_without_a_flight_model_flies_at_its_listed_speed() {
        // No `.sim` in an empty file system: the cfg's figure stands.
        let vfs = Vfs::new(Vec::<std::path::PathBuf>::new()).expect("empty vfs");
        assert_eq!(sim_top_speed(&vfs, "Air/Nothing/Nothing"), None);
        let ini = Ini::parse_str("[Unit]\nMaxSpeed=150\nMinSpeed=80\n", Comments::Inline);
        let unit = ini.section("Unit").expect("unit");
        let p = load(&vfs, &ini, unit, "Air/Nothing/Nothing");
        assert!((p.max_speed - 150.0 * KNOT).abs() < 1e-9);
        assert!((p.min_speed - 80.0 * KNOT).abs() < 1e-9);
    }
}
