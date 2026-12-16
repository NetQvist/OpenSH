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
/// Distance from the target at which a torpedo is dropped (m; *historical*: about
/// 1000 yards).
pub const AIR_TORPEDO_DROP: f64 = 1000.0;

/// An aircraft torpedo (`T` pylon of the `.eqp`): what it does in the water.
#[derive(Debug, Clone, Copy, PartialEq)]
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
    /// Aircraft torpedoes by lower-case link (the `T` pylons of the sets' aircraft).
    pub torpedoes: BTreeMap<String, AirTorpedo>,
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
                        torpedo: None,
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
        lib.torpedoes = load_torpedoes(vfs, guns, &scan);
        lib
    }

    /// The torpedo store of a `T` pylon's link (`loadout`: the loadout's name, which may
    /// name a homing torpedo); an unknown link a straight-running torpedo with the stock
    /// air depth charge's damage record (logged).
    pub fn torpedo_store(&self, link: &str, loadout: &str) -> StoreParams {
        let link = clean_link(link);
        let mut torpedo = self
            .torpedoes
            .get(&link.to_ascii_lowercase())
            .copied()
            .unwrap_or_else(|| {
                tracing::debug!(link, "aircraft torpedo not in the library; a stand-in used");
                AirTorpedo {
                    damage: STOCK_AIR_DEPTH_CHARGE_DAMAGE,
                    homing: false,
                    range: AIR_TORPEDO_RANGE,
                }
            });
        torpedo.homing |= names_homing(&link) || names_homing(loadout);
        StoreParams {
            name: link,
            contact_fuse: false,
            damage: Some(torpedo.damage),
            torpedo: Some(torpedo),
            ..StoreParams::stock_air_depth_charge()
        }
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

/// The aircraft torpedoes of a data set: every `T` pylon link of the `data/Air` `.eqp`
/// files, resolved in the library. A link that is a library root whose nodes hold guns
/// (`wpn_Cannon`, in a library `.dat` the gun library does not read: GWX's torpedo racks)
/// takes the strongest damage record of its guns' shells and their longest `Range.range`;
/// one with a damage record of its own (GWX `AirTorpedo`) takes that and
/// [`AIR_TORPEDO_RANGE`]. Links that resolve to neither are left out.
fn load_torpedoes(
    vfs: &Vfs,
    guns: &GunLibrary,
    scan: &LibraryScan,
) -> BTreeMap<String, AirTorpedo> {
    let mut links: Vec<String> = Vec::new();
    for e in vfs.files_in("data/Air") {
        if e.extension() != "eqp" {
            continue;
        }
        let Ok(bytes) = vfs.read(&e.path) else {
            continue;
        };
        let ini = Ini::parse(&bytes, Comments::Inline);
        for s in &ini.sections {
            let (Some(node), Some(link)) = (s.get("NodeName"), s.get("LinkName")) else {
                continue;
            };
            let link = clean_link(link);
            if node.trim().to_ascii_uppercase().starts_with('T')
                && real_link(&link)
                && names_torpedo(&link)
                && !links.iter().any(|l| l.eq_ignore_ascii_case(&link))
            {
                links.push(link);
            }
        }
    }
    let mut out = BTreeMap::new();
    if links.is_empty() {
        return out;
    }
    let racks = torpedo_racks(vfs, guns, scan);
    for link in links {
        let key = link.to_ascii_lowercase();
        let torpedo = racks.get(&key).copied().or_else(|| {
            guns.damage_by_name(&link)
                .filter(|d| d.max_effect > 0.0)
                .map(|damage| AirTorpedo {
                    damage,
                    homing: names_homing(&link),
                    range: AIR_TORPEDO_RANGE,
                })
        });
        match torpedo {
            Some(t) => {
                out.insert(key, t);
            }
            None => tracing::debug!(link, "aircraft torpedo link not found in the library"),
        }
    }
    out
}

/// The library roots whose nodes hold guns in a `.dat` beside a `.sim` (the gun library
/// reads such a `.dat` only without a `.sim`): per lower-case root name, the strongest
/// damage record of the guns' shells, the longest gun range, and whether a node names an
/// acoustic torpedo.
fn torpedo_racks(vfs: &Vfs, guns: &GunLibrary, scan: &LibraryScan) -> BTreeMap<String, AirTorpedo> {
    let mut out = BTreeMap::new();
    let entries = vfs.files_in("data/Library");
    for e in &entries {
        if e.extension() != "dat" || !scan.may_hold(&e.path, &[Mark::Cannon]) {
            continue;
        }
        let Some((stem, _)) = e.path.rsplit_once('.') else {
            continue;
        };
        if !entries
            .iter()
            .any(|o| o.path.eq_ignore_ascii_case(&format!("{stem}.sim")))
        {
            continue;
        }
        let Ok(bytes) = vfs.read(&e.path) else {
            continue;
        };
        let Ok(scene) = Scene::parse(&bytes) else {
            continue;
        };
        let parent: std::collections::HashMap<_, _> =
            scene.nodes.iter().map(|n| (n.id, n.parent)).collect();
        let root_of = |mut id| {
            while let Some(&p) = parent.get(&id) {
                if p == opensh_formats::container::ObjectId::NONE {
                    break;
                }
                id = p;
            }
            id
        };
        // Damage records the rack's `.dat` holds itself (GWX: the homing rack's shell).
        let own: std::collections::HashMap<u64, AmmoDamage> = scene
            .controllers
            .iter()
            .filter(|c| c.class == "AmmoDamageInfo")
            .filter_map(|c| Some((c.target.0, crate::guns::data::ammo_damage(&tree(c)?, ""))))
            .collect();
        let mut acc: BTreeMap<String, AirTorpedo> = BTreeMap::new();
        for c in scene.controllers.iter().filter(|c| c.class == "wpn_Cannon") {
            let Some(t) = tree(c) else { continue };
            let Some(root) = scene.name(root_of(c.target)) else {
                continue;
            };
            // The shells' damage records by node id (the rack's `.dat`, or the library's
            // `.sim` files).
            let strongest = crate::guns::data::AmmoKind::ALL
                .iter()
                .filter_map(|k| {
                    t.get(&format!("ammo_storage.{}.shell", k.slot()))
                        .and_then(Value::as_id)
                })
                .filter_map(|id| {
                    own.get(&id.0)
                        .copied()
                        .filter(|d| d.max_effect > 0.0)
                        .or_else(|| guns.damage.get(&id.0).map(|d| d.1))
                })
                .filter(|d| d.max_effect > 0.0)
                .max_by(|a, b| a.max_effect.total_cmp(&b.max_effect));
            let range = t.number("Range.range").unwrap_or(0.0);
            // The data's node names carry the links' control characters too (GWX).
            let entry = acc.entry(root.to_string()).or_insert(AirTorpedo {
                damage: AmmoDamage {
                    min_effect: 0.0,
                    max_effect: 0.0,
                    penetration: 0.0,
                    min_radius: 0.0,
                    max_radius: 0.0,
                },
                homing: names_homing(root),
                range: 0.0,
            });
            if let Some(d) = strongest
                && d.max_effect > entry.damage.max_effect
            {
                entry.damage = d;
            }
            entry.range = entry.range.max(range);
        }
        for (root, mut t) in acc {
            if t.damage.max_effect <= 0.0 {
                continue;
            }
            // A node under the rack named for an acoustic torpedo makes it a homing one.
            t.homing |= scene.nodes.iter().any(|n| {
                scene
                    .name(root_of(n.id))
                    .is_some_and(|r| r.eq_ignore_ascii_case(&root))
                    && scene.name(n.id).is_some_and(names_homing)
            });
            if t.range <= 0.0 {
                t.range = AIR_TORPEDO_RANGE;
            }
            out.insert(clean_link(&root).to_ascii_lowercase(), t);
        }
    }
    out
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
