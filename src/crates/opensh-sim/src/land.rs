//! Land defences (`documentation/simulation/land-defences.md`, "Land defences"): coastal batteries, flak
//! sites and searchlights of the campaign's land layer, standing at fixed places and
//! opening fire on a surfaced enemy boat in range (the observer, 2026-12-13: "harbours and
//! coasts have shore batteries and flak that open up on a surfaced boat in range";
//! `notes/observed/career/campaign-world.md`).
//!
//! A site is not a unit: it has no hull, no motion and no sensors of its own, so it is kept
//! in its own table ([`LandState`]) rather than in the unit registry. The game adds the
//! sites of the land groups it streams in ([`add_sites`], from [`LandSiteSpec`]s) and takes
//! them out again ([`remove_group`]).
//!
//! - **Guns** come from the data: the site class's unit folder under `data/Land`
//!   (`ClassName` in its cfg, *data*), its `.eqp` and `.sim` through the gun library
//!   ([`crate::guns::GunLibrary::unit_guns`], the mission's `Loadout` choosing among the
//!   platform's loadouts as for ships). A class without guns is not a defence, except a
//!   searchlight (class name, *data*): it is a [`SiteKind::Structure`] (houses, a village,
//!   lighthouses, memorials; the packs' `UnitType` 408 environment units), drawn and
//!   hittable but silent. Air and naval bases are left out by the caller (their models
//!   are empty).
//! - **Heading**: the layer unit's `Heading` (*data*), turning the model and nothing else
//!   (the footprint is a circle).
//! - **Opening fire**: a battery or flak site fires on the nearest surfaced submarine of a
//!   hostile side within the shorter of the gun's `Range` and the data's AI open-fire
//!   range (`Sim.cfg` `[AI Cannons]` / `[AI AA guns]` `Max fire range`, *data*), if it can
//!   see it. Every land unit's `.sns` links the AI's visual set (`AI_Visual`, *data*), so a
//!   site sees as far as that set's `MaxRange` (`AI_Sensors.dat`) within the weather's
//!   visibility; in the dark (daylight below the visual model's
//!   [`crate::sensors::SILHOUETTE_NIGHT_LIGHT`]) only a hull's silhouette out to
//!   [`crate::sensors::SILHOUETTE_NIGHT_RANGE`] (the visual model's night rule, fitted to an
//!   observation). A searchlight does not help them see (the observer, 2026-12-13): it comes on
//!   once a boat is spotted ([`crate::searchlight`]).
//! - **Height**: the guns stand on the ground under the site (the world relief through the
//!   simulation's sea-floor source); without one, [`SITE_HEIGHT_M`].
//! - **Rate**: one round per gun every `(recoil_time × (clip − 1) + reload) / clip`
//!   seconds (*data*: the gun's clip and reload) / barrels, plus the AI's pause before each
//!   volley as for ships: uniform up to `Max fire wait` (`Sim.cfg`, *data*) × the crew's
//!   [`crate::guns::skill_pause_factor`], a volley being the clip (at most
//!   [`crate::guns::VOLLEY_MAX`] rounds); spread over the volley's rounds here.
//! - **Accuracy**: the data's AI bearing error (`Max error angle`, scaled by the crew's
//!   [`crate::guns::skill_error_factor`], *data*) gives the lateral miss, uniformly; the
//!   range error is twice that (ours). A round hits when it falls on the boat's outline as
//!   seen from the site (length and beam by the aspect) plus [`FALL_BAND_M`] along the line
//!   of fire (ours).
//! - **A hit** strikes the hull like a ship's shell (`damage::shell_hit`, the round's
//!   `MinEF`..`MaxEF` effect and hole). A miss is a splash (`ShellBurst`).
//!
//! - **Being shot** ([`hits`]): a site has hit points from its own damage zones (the
//!   class's `.zon`, *data*) and stands on a footprint of its cfg `Length` × `Width`. A
//!   round from a unit's guns that falls on it is a hit (`LandSiteHit`); past its hit points
//!   it is destroyed (`LandSiteDestroyed`): its guns and light go out, its model stays.

mod hits;
mod save;

pub use hits::{
    SITE_HIT_POINTS, SiteStrength, near_miss, near_miss_share, shell_on_site, site_at,
    site_strength,
};

use std::collections::HashMap;
use std::sync::Arc;

use glam::DVec3;
use opensh_core::angle::horizontal;
use opensh_formats::ini::{Comments, Ini};
use opensh_vfs::Vfs;

use crate::event::{SimEvent, SimEventKind};
use crate::guns::{AmmoKind, GunLibrary, GunParams, GunRole};
use crate::physics::SubmarineParams;
use crate::rng::{Stream, unit_random};
use crate::state::{Side, SimState, UnitId, UnitKind};
use crate::time::{TICKS_PER_SECOND, Tick};

/// Height of a site's guns above the sea when the simulation has no relief (m). *Guess*
/// (cliff and quay batteries); with the world relief the ground height is used.
pub const SITE_HEIGHT_M: f64 = 15.0;
/// Extra depth of the target area along the line of fire (m): a round falling short
/// within it still strikes the hull side or the tower. *Guess*.
pub const FALL_BAND_M: f64 = 10.0;
/// Shortest time between two rounds of one gun (s), whatever its data says.
const MIN_INTERVAL_S: f64 = 1.0;

/// What a land site is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SiteKind {
    /// Coastal guns (surface guns).
    #[default]
    Battery,
    /// Anti-aircraft guns only; they fire on a surfaced boat too (the observer, 2026-12-13).
    Flak,
    /// A searchlight: lights a boat at night for the guns of its side.
    Searchlight,
    /// Not a defence: a building or other land unit without guns (houses, a village,
    /// lighthouses). Drawn and hit like a site; it never fires and is never chosen by
    /// guns firing at will (only an ordered target, `GunCommand::TargetSite`).
    Structure,
}

impl SiteKind {
    /// A defence (battery, flak or searchlight), not a [`SiteKind::Structure`].
    pub fn is_defence(self) -> bool {
        self != SiteKind::Structure
    }
}

/// One gun of a site, with what the fire model needs (from the gun library at spawn).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SiteGun {
    /// Library name of the mount.
    pub name: String,
    /// An anti-aircraft mount (`GunRole::AntiAircraft`).
    pub anti_aircraft: bool,
    /// Longest range (m).
    pub max_range: f64,
    /// Seconds between two rounds of the mount (all barrels).
    pub interval: f64,
    /// Muzzle speed (m/s), for the shell's flight time.
    pub muzzle_speed: f64,
    /// Bore (m), if known.
    pub calibre: Option<f64>,
    /// The round's damage record (its high-explosive or first shell): `MinEF`, `MaxEF`,
    /// penetration, `MinRadius`, `MaxRadius`.
    pub damage: [f64; 5],
    /// Rounds in a volley (the clip, at most [`crate::guns::VOLLEY_MAX`]).
    pub volley: u32,
    /// When it may fire next.
    pub next: Tick,
    /// Rounds fired (its volleys: this ÷ `volley`, each with its own aim point).
    pub fired: u32,
}

impl SiteGun {
    /// The fire values of a library gun.
    pub fn of(gun: &GunParams) -> Self {
        let clip = gun.clip.max(1);
        let per_round = (gun.round_interval * f64::from(clip - 1) + gun.reload) / f64::from(clip);
        let shell = gun
            .ammo
            .iter()
            .find(|a| a.kind == AmmoKind::HighExplosive && a.shell.is_some())
            .or_else(|| gun.ammo.iter().find(|a| a.shell.is_some()))
            .and_then(|a| a.shell.as_ref());
        SiteGun {
            name: gun.name.clone(),
            anti_aircraft: gun.role == GunRole::AntiAircraft,
            max_range: gun.max_range,
            interval: (per_round / f64::from(gun.barrels.max(1))).max(MIN_INTERVAL_S),
            muzzle_speed: gun.muzzle_speed.max(1.0),
            calibre: gun.calibre(),
            damage: damage_values(&shell.map_or(crate::guns::AmmoDamage::SMALL, |s| s.damage)),
            volley: clip.clamp(1, crate::guns::VOLLEY_MAX),
            next: Tick(0),
            fired: 0,
        }
    }

    /// The damage record.
    pub fn damage(&self) -> crate::guns::AmmoDamage {
        let [min_effect, max_effect, penetration, min_radius, max_radius] = self.damage;
        crate::guns::AmmoDamage {
            min_effect,
            max_effect,
            penetration,
            min_radius,
            max_radius,
        }
    }

    fn role(&self) -> GunRole {
        if self.anti_aircraft {
            GunRole::AntiAircraft
        } else {
            GunRole::Surface
        }
    }
}

fn damage_values(d: &crate::guns::AmmoDamage) -> [f64; 5] {
    [
        d.min_effect,
        d.max_effect,
        d.penetration,
        d.min_radius,
        d.max_radius,
    ]
}

/// A site to add (the game builds these from the campaign's land units).
#[derive(Debug, Clone, PartialEq)]
pub struct LandSiteSpec {
    /// Instance name.
    pub name: String,
    /// Class (`ClassName`).
    pub class: String,
    /// Side.
    pub side: Side,
    /// Mission-frame position (metres; `y` ignored).
    pub position: DVec3,
    /// Heading: compass radians (the layer unit's `Heading`, *data*).
    pub heading: f64,
    /// `CrewRating` 0..4.
    pub crew_rating: i64,
    /// The mission's `Loadout` label, if any (the AA platform's guns).
    pub loadout: Option<String>,
    /// The caller's tag (a campaign group), for [`remove_group`].
    pub group: u64,
}

/// A land site in play.
#[derive(Debug, Clone, PartialEq)]
pub struct LandSite {
    /// Instance name.
    pub name: String,
    /// Class.
    pub class: String,
    /// Kind.
    pub kind: SiteKind,
    /// Side.
    pub side: Side,
    /// Mission-frame position of the guns (metres).
    pub position: DVec3,
    /// Heading of the model: compass radians (the layer's `Heading`, *data*).
    pub heading: f64,
    /// Crew skill (`asw::Skill` of its `CrewRating`).
    pub skill: f64,
    /// Guns.
    pub guns: Vec<SiteGun>,
    /// The caller's tag.
    pub group: u64,
    /// Still in play.
    pub active: bool,
    /// Rounds fired.
    pub fired: u32,
    /// Rounds that hit.
    pub hits: u32,
    /// The boat it lights or fires at now (unit number).
    pub target: Option<u32>,
    /// How far it sees by day (m): the `AI_Visual` set's `MaxRange`.
    pub sight: f64,
    /// The class's model (`data/Land/<F>/<F>.dat`), for drawing.
    pub model: String,
    /// Footprint: the class cfg's `Length` and `Width` (m).
    pub size: [f64; 2],
    /// What it takes: hit points, armour, damage multiplier ([`site_strength`]).
    pub strength: SiteStrength,
    /// Damage taken (effect units, against `strength.hit_points`).
    pub damage: f64,
    /// Out of hit points: silent and dark, drawn as it stands.
    pub destroyed: bool,
    /// The mission's `Loadout` label it was added with (picks its equipment, as for its
    /// guns; the model is drawn with the same).
    pub loadout: Option<String>,
}

impl LandSite {
    /// In play and not destroyed: its guns fire and its light burns.
    pub fn in_action(&self) -> bool {
        self.active && !self.destroyed
    }

    /// Radius of its footprint (m): half the longer side of `size`.
    pub fn radius(&self) -> f64 {
        0.5 * self.size[0].max(self.size[1])
    }

    /// Health 0..1 (1 untouched).
    pub fn health(&self) -> f64 {
        (1.0 - self.damage / self.strength.hit_points.max(1e-9)).clamp(0.0, 1.0)
    }
}

impl Default for LandSite {
    fn default() -> Self {
        LandSite {
            name: String::new(),
            class: String::new(),
            kind: SiteKind::Battery,
            side: Side::Neutral,
            position: DVec3::ZERO,
            heading: 0.0,
            skill: 0.0,
            guns: Vec::new(),
            group: 0,
            active: false,
            fired: 0,
            hits: 0,
            target: None,
            sight: crate::sensors::AIRCRAFT_VISUAL_RANGE,
            model: String::new(),
            size: [0.0; 2],
            strength: SiteStrength::default(),
            damage: 0.0,
            destroyed: false,
            loadout: None,
        }
    }
}

/// A round from a site in flight.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LandShell {
    /// Index of the firing site.
    pub site: u32,
    /// The site's gun that fired (index in `LandSite::guns`).
    pub gun: u8,
    /// When it was fired.
    pub fired: Tick,
    /// The boat aimed at (unit number).
    pub target: Option<u32>,
    /// Arrives.
    pub impact: Tick,
    /// It strikes the boat (else it falls at `end`).
    pub hit: bool,
    /// Where a miss falls (mission frame).
    pub end: DVec3,
    /// Effect if it hits.
    pub effect: f64,
    /// Hole area (m²) if it hits.
    pub area: f64,
    /// The round's penetration (`AP`).
    pub penetration: f64,
    /// Where a hit strikes, in the boat's frame: m forward of midships, height above the
    /// waterline (m), across (m, to starboard).
    pub local: DVec3,
}

/// The land sites and their rounds in flight.
#[derive(Debug, Clone, Default)]
pub struct LandState {
    /// Sites (indices stay stable: removed sites are kept, inactive).
    pub sites: Vec<LandSite>,
    /// Rounds in flight.
    pub shells: Vec<LandShell>,
}

impl LandState {
    /// Sites in play.
    pub fn active(&self) -> impl Iterator<Item = (usize, &LandSite)> {
        self.sites.iter().enumerate().filter(|(_, s)| s.active)
    }
}

/// A land site for the renderer (in the snapshot): its model where it stands.
#[derive(Debug, Clone, PartialEq)]
pub struct LandSiteView {
    /// Index in `LandState::sites`.
    pub site: u32,
    /// The class's model (`.dat` path).
    pub model: String,
    /// Where it stands (mission frame; `y` the ground).
    pub position: DVec3,
    /// Heading of the model: compass radians.
    pub heading: f64,
    /// What it is (a structure is not a defence).
    pub kind: SiteKind,
    /// Side.
    pub side: Side,
    /// Destroyed.
    pub destroyed: bool,
    /// Health 0..1.
    pub health: f64,
    /// The `Loadout` label its equipment was chosen by (the model's guns).
    pub loadout: Option<String>,
}

impl Default for LandSiteView {
    fn default() -> Self {
        Self {
            site: 0,
            model: String::new(),
            position: DVec3::ZERO,
            heading: 0.0,
            kind: SiteKind::Battery,
            side: Side::Neutral,
            destroyed: false,
            health: 1.0,
            loadout: None,
        }
    }
}

impl LandSiteView {
    /// The sites in play that have a model.
    pub fn capture(state: &SimState) -> Vec<Self> {
        state
            .land
            .active()
            .filter(|(_, s)| !s.model.is_empty())
            .map(|(i, s)| LandSiteView {
                site: i as u32,
                model: s.model.clone(),
                position: s.position,
                heading: s.heading,
                kind: s.kind,
                side: s.side,
                destroyed: s.destroyed,
                health: s.health(),
                loadout: s.loadout.clone(),
            })
            .collect()
    }
}

/// Folder of every class under `data/Land` (`[Unit] ClassName` of the cfg, case-insensitive)
/// and the class's `.dat` path.
#[derive(Debug, Clone, Default)]
pub struct LandCatalog {
    models: HashMap<String, String>,
    /// The class cfg's `Length` and `Width` (m) by class (lower case).
    sizes: HashMap<String, [f64; 2]>,
    /// The AI's visual range (m): `AI_Sensors.dat` `AI_Visual` `MaxRange`.
    sight: f64,
}

impl LandCatalog {
    /// Scans `data/Land/<folder>/<folder>.cfg`.
    pub fn build(vfs: &Vfs) -> Self {
        let mut models = HashMap::new();
        let mut sizes = HashMap::new();
        for e in vfs.files_in("data/Land") {
            let parts: Vec<&str> = e.path.split('/').collect();
            if parts.len() != 4 || e.extension() != "cfg" {
                continue;
            }
            let Ok(bytes) = vfs.read(&e.path) else {
                continue;
            };
            let ini = Ini::parse(&bytes, Comments::for_extension("cfg"));
            let Some(class) = ini.get("Unit", "ClassName") else {
                continue;
            };
            let stem = e.path.rsplit_once('.').map_or(e.path.as_str(), |(s, _)| s);
            let key = class.trim().to_ascii_lowercase();
            let dim = |k: &str| {
                ini.section("Unit")
                    .and_then(|s| s.get_f64(k))
                    .filter(|v| v.is_finite() && *v > 0.0)
                    .unwrap_or(0.0)
            };
            sizes
                .entry(key.clone())
                .or_insert([dim("Length"), dim("Width")]);
            models.entry(key).or_insert_with(|| format!("{stem}.dat"));
        }
        let sight = crate::sensors::sensor_set_value(
            vfs,
            crate::sensors::AI_SENSORS,
            "obj_Sensor",
            "AI_Visual",
            "MaxRange",
        )
        .filter(|r| *r > 0.0)
        .unwrap_or(crate::sensors::AIRCRAFT_VISUAL_RANGE);
        LandCatalog {
            models,
            sizes,
            sight,
        }
    }

    /// The class cfg's `Length` and `Width` (m; 0 where the cfg has none).
    pub fn size(&self, class: &str) -> [f64; 2] {
        self.sizes
            .get(&class.trim().to_ascii_lowercase())
            .copied()
            .unwrap_or_default()
    }

    /// The AI's visual range (m).
    pub fn sight(&self) -> f64 {
        self.sight
    }

    /// The `.dat` path of class `class`.
    pub fn model(&self, class: &str) -> Option<&str> {
        self.models
            .get(&class.trim().to_ascii_lowercase())
            .map(String::as_str)
    }

    /// Number of classes.
    pub fn len(&self) -> usize {
        self.models.len()
    }

    /// No classes.
    pub fn is_empty(&self) -> bool {
        self.models.is_empty()
    }
}

/// True for an air or naval base class by its name (*data*: `NavalBase`, `*AirBase*`):
/// these have empty models and no guns. The campaign also leaves out every unit of
/// `Type` 406 and 407 (the packs name some air bases otherwise).
pub fn is_base_class(class: &str) -> bool {
    let c = class.to_ascii_lowercase();
    c.contains("navalbase") || c.contains("airbase")
}

/// True for a searchlight class (by its name, *data*: `CDSearchLight`).
pub fn is_searchlight(class: &str) -> bool {
    class.to_ascii_lowercase().contains("searchlight")
}

/// Builds a site from its spec and guns: a [`SiteKind::Structure`] when it has no guns and
/// is no searchlight. `None` for a class with nothing to draw (the empty models of the
/// air and naval bases: [`is_base_class`]).
pub fn site_of(spec: &LandSiteSpec, guns: &[Arc<GunParams>]) -> Option<LandSite> {
    let guns: Vec<SiteGun> = guns.iter().map(|g| SiteGun::of(g)).collect();
    let kind = if is_searchlight(&spec.class) {
        SiteKind::Searchlight
    } else if guns.is_empty() {
        if is_base_class(&spec.class) {
            return None;
        }
        SiteKind::Structure
    } else if guns.iter().all(|g| g.anti_aircraft) {
        SiteKind::Flak
    } else {
        SiteKind::Battery
    };
    Some(LandSite {
        name: spec.name.clone(),
        class: spec.class.clone(),
        kind,
        side: spec.side,
        position: DVec3::new(spec.position.x, SITE_HEIGHT_M, spec.position.z),
        heading: spec.heading,
        skill: crate::asw::Skill::from_rating(spec.crew_rating).0,
        guns,
        group: spec.group,
        active: true,
        fired: 0,
        hits: 0,
        target: None,
        sight: crate::sensors::AIRCRAFT_VISUAL_RANGE,
        loadout: spec.loadout.clone(),
        ..LandSite::default()
    })
}

/// Adds the sites of `specs` (guns from the data for `date`, `YYYYMMDD`): defences and
/// structures; returns the indices of the sites added (classes not in the data and bases
/// are skipped).
pub fn add_sites(
    state: &mut SimState,
    vfs: &Vfs,
    catalog: &LandCatalog,
    date: u32,
    specs: &[LandSiteSpec],
) -> Vec<usize> {
    if state.guns.library.is_none() {
        state.guns.ai = crate::guns::AiGunnery::load(vfs);
    }
    let lib = state
        .guns
        .library
        .get_or_insert_with(|| GunLibrary::shared(vfs))
        .clone();
    let mut out = Vec::new();
    let zones = crate::fire::data::ZoneTable::load(vfs);
    let penetration = vfs
        .read(crate::damage::equipment::ZONES_CFG)
        .map(|b| crate::damage::equipment::Penetration::from_ini(&Ini::parse(&b, Comments::Inline)))
        .unwrap_or_default();
    for spec in specs {
        let Some(model) = catalog.model(&spec.class) else {
            tracing::debug!(class = %spec.class, "land class not in data/Land; skipped");
            continue;
        };
        let guns = lib.unit_guns(vfs, model, date, spec.loadout.as_deref());
        if let Some(mut site) = site_of(spec, &guns) {
            site.sight = catalog.sight();
            site.model = model.to_string();
            site.size = catalog.size(&spec.class);
            site.strength = site_strength(vfs, &zones, penetration, model);
            // On the ground under it (depth negative on land).
            if let Some(d) = state.seabed.depth_at(site.position.x, site.position.z) {
                site.position.y = (-d).max(0.0);
            }
            let index = state.land.sites.len();
            let light = site.kind == SiteKind::Searchlight;
            out.push(index);
            state.land.sites.push(site);
            if light {
                crate::searchlight::add_site(state, index);
            }
        }
    }
    out
}

/// Takes the sites tagged `group` out of play (their rounds in flight still land).
pub fn remove_group(state: &mut SimState, group: u64) -> usize {
    let mut n = 0;
    for s in state
        .land
        .sites
        .iter_mut()
        .filter(|s| s.group == group && s.active)
    {
        s.active = false;
        s.target = None;
        n += 1;
    }
    n
}

/// In the dark for the eyes: below the visual model's night light.
pub(crate) fn dark(state: &SimState) -> bool {
    state.sensors.environment.daylight < crate::sensors::SILHOUETTE_NIGHT_LIGHT
}

/// Can `site` see a surfaced boat at `distance` now?
pub(crate) fn site_sees(state: &SimState, site: &LandSite, distance: f64) -> bool {
    let env = &state.sensors.environment;
    let day = site.sight.min(env.visibility);
    let reach = if !dark(state) {
        day
    } else {
        crate::sensors::SILHOUETTE_NIGHT_RANGE.min(day)
    };
    distance <= reach
}

/// The surfaced hostile boats (id, position).
fn boats(state: &SimState) -> Vec<(UnitId, Side, DVec3)> {
    state
        .ids()
        .filter_map(|id| {
            let u = &state.units[id.index()];
            let b = &state.bodies[id.index()];
            (u.alive && u.kind == UnitKind::Submarine && SubmarineParams::surfaced(b))
                .then_some((id, u.side, b.position))
        })
        .collect()
}

fn hostile(site: Side, boat: Side) -> bool {
    crate::sensors::acoustic::hostile(site, boat)
}

/// Per tick, after the guns: searchlights pick up boats, batteries and flak fire, rounds
/// land.
pub fn update(state: &mut SimState, events: &mut Vec<SimEvent>) {
    land_shells(state, events);
    if !state.land.sites.iter().any(LandSite::in_action) {
        return;
    }
    let boats = boats(state);
    let tick = state.tick;
    for si in 0..state.land.sites.len() {
        let site = &state.land.sites[si];
        if !site.in_action() || !matches!(site.kind, SiteKind::Battery | SiteKind::Flak) {
            continue;
        }
        let target = boats
            .iter()
            .filter(|(_, side, p)| {
                hostile(site.side, *side) && site_sees(state, site, horizontal(*p - site.position))
            })
            .min_by(|a, b| {
                horizontal(a.2 - site.position).total_cmp(&horizontal(b.2 - site.position))
            })
            .copied();
        state.land.sites[si].target = target.map(|t| t.0.0);
        let Some((tid, _, tpos)) = target else {
            continue;
        };
        let range = horizontal(tpos - state.land.sites[si].position);
        for gi in 0..state.land.sites[si].guns.len() {
            let gun = &state.land.sites[si].guns[gi];
            let ai = *state.guns.ai.class(gun.role());
            if tick.0 < gun.next.0 || range > gun.max_range.min(ai.max_fire_range) {
                continue;
            }
            fire(state, si, gi, tid, range, &ai, events);
        }
    }
}

/// One round from gun `gi` of site `si` at boat `t`, `range` metres away.
fn fire(
    state: &mut SimState,
    si: usize,
    gi: usize,
    t: UnitId,
    range: f64,
    ai: &crate::guns::AiGunClass,
    events: &mut Vec<SimEvent>,
) {
    let max_error_deg = ai.max_error_deg;
    let tick = state.tick;
    let site = &state.land.sites[si];
    let gun = &site.guns[gi];
    let salt =
        Stream::BatteryShot.salt() + (si as u64) * 4096 + u64::from(site.fired) * 8 + gi as u64;
    let r = |k: u64| unit_random(state.seed, tick, t, salt * 8 + k);
    let tb = state.bodies[t.index()];
    let to = tb.position - site.position;
    let los = DVec3::new(to.x, 0.0, to.z).normalize_or_zero();
    let perp = DVec3::new(-los.z, 0.0, los.x);
    // The boat's outline seen from the site: length and beam by the aspect.
    let dims = state.damage.hull(t);
    let (length, beam) = dims.map_or((65.0, 6.0), |d| (d.length, d.beam));
    let fwd = tb.forward();
    let along_cos = fwd.dot(los).abs();
    let along_sin = fwd.dot(perp).abs();
    let half_width = 0.5 * (along_sin * length + along_cos * beam);
    let half_depth = 0.5 * (along_cos * length + along_sin * beam) + FALL_BAND_M;
    // The volley's aim point: a random point of what the boat shows above the water (the
    // observer, 2026-12-13, as for ships' guns), the rounds scattered round it.
    let tower_height = match &state.class_of(t).params {
        crate::state::ClassParams::Submarine(p) => p.tower_height(),
        _ => crate::physics::params::TOWER_HEIGHT,
    };
    let volley = gun.fired / gun.volley.max(1);
    let v = |k: u64| {
        unit_random(
            state.seed,
            Tick(u64::from(volley)),
            t,
            Stream::BatteryBoatAim.salt() + (si as u64) * 4096 + gi as u64 * 8 + k,
        )
    };
    let (aim_along, height) = crate::guns::silhouette_aim(length, tower_height, v(0), v(1), v(2));
    let k = fwd.dot(perp);
    let angle = (max_error_deg * crate::guns::skill_error_factor(site.skill)).to_radians();
    let spread = angle.tan() * range;
    let lateral = aim_along * k + (2.0 * r(0) - 1.0) * spread;
    let along = (2.0 * r(1) - 1.0) * 2.0 * spread;
    let on_tower = lateral.abs() <= crate::guns::tower_half_span(k).min(half_width);
    let top = if on_tower {
        tower_height
    } else {
        crate::guns::BOAT_DECK
    };
    let hit = lateral.abs() <= half_width && along.abs() <= half_depth && height <= top;
    // Where along the hull it strikes: the point under the round's line across the fire
    // (bow- or stern-on, the aim point's).
    let reach = if height > crate::guns::BOAT_DECK {
        crate::guns::TOWER_HALF
    } else {
        0.5 * length
    };
    let along_hull = if k.abs() > 0.2 {
        lateral / k
    } else {
        aim_along
    }
    .clamp(-reach, reach);
    let local = DVec3::new(along_hull, height, 0.0);
    let flight = range / gun.muzzle_speed;
    let impact = Tick(tick.0 + (flight * f64::from(TICKS_PER_SECOND)).ceil().max(1.0) as u64);
    let damage = gun.damage();
    let effect = damage.min_effect + r(2) * (damage.max_effect - damage.min_effect);
    let diameter = crate::guns::hole_diameter(gun.calibre, AmmoKind::HighExplosive, &damage);
    let end = tb.position + tb.forward() * tb.speed * flight + perp * lateral + los * along;
    // The volley's pause, a share per round.
    let pause = r(3) * ai.max_fire_wait * crate::guns::skill_pause_factor(site.skill)
        / f64::from(gun.volley.max(1));
    let next = Tick(
        tick.0
            + ((gun.interval + pause) * f64::from(TICKS_PER_SECOND))
                .ceil()
                .max(1.0) as u64,
    );
    let position = site.position;
    let site = &mut state.land.sites[si];
    site.guns[gi].next = next;
    site.guns[gi].fired += 1;
    site.fired += 1;
    if hit {
        site.hits += 1;
    }
    state.land.shells.push(LandShell {
        site: si as u32,
        gun: gi as u8,
        fired: tick,
        target: Some(t.0),
        impact,
        hit,
        end: DVec3::new(end.x, 0.0, end.z),
        effect,
        area: std::f64::consts::PI * diameter * diameter / 4.0,
        penetration: damage.penetration,
        local,
    });
    events.push(SimEvent {
        tick,
        kind: SimEventKind::LandGunFired {
            site: si as u32,
            gun: gi as u8,
            position,
            target: t,
        },
    });
}

/// Rounds arriving this tick: hits on the hull, splashes.
fn land_shells(state: &mut SimState, events: &mut Vec<SimEvent>) {
    if state.land.shells.is_empty() {
        return;
    }
    let tick = state.tick;
    let (now, later): (Vec<LandShell>, Vec<LandShell>) = std::mem::take(&mut state.land.shells)
        .into_iter()
        .partition(|s| s.impact.0 <= tick.0);
    state.land.shells = later;
    for s in now {
        match s.target.map(UnitId) {
            Some(t) if s.hit && state.units.get(t.index()).is_some_and(|u| u.alive) => {
                let tb = state.bodies[t.index()];
                let point = tb.position + tb.forward() * s.local.x + DVec3::Y * s.local.y;
                events.push(SimEvent {
                    tick,
                    kind: SimEventKind::LandShellHit {
                        site: s.site,
                        target: t,
                        position: point,
                    },
                });
                let charge = state.damage.scale.charge(s.effect);
                let struck = crate::damage::shell_hit(
                    state,
                    t,
                    point,
                    charge,
                    s.penetration,
                    s.area,
                    events,
                );
                // The men where it struck, as under a ship's guns.
                crate::guns::wound_crew(state, t, struck, s.effect, s.site as u64);
            }
            _ => events.push(SimEvent {
                tick,
                kind: SimEventKind::ShellBurst {
                    position: s.end,
                    air: false,
                },
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::guns::AmmoDamage;
    use crate::guns::data::{AmmoSlot, ShellParams};
    use crate::physics::{HullDims, ShipParams};
    use crate::state::{Body, ClassParams, UnitClass};

    fn gun(name: &str, role: GunRole) -> GunParams {
        GunParams {
            name: name.into(),
            role,
            muzzle_speed: 800.0,
            round_interval: 2.0,
            clip: 1,
            reload: 6.0,
            max_range: 15_000.0,
            traverse: (0.0, 360.0),
            traverse_speed: 10.0,
            elevation: (0.0, 45.0),
            barrels: 2,
            ammo: vec![AmmoSlot {
                kind: AmmoKind::HighExplosive,
                shell: Some(ShellParams {
                    name: "x".into(),
                    damage: AmmoDamage {
                        min_effect: 100.0,
                        max_effect: 200.0,
                        ..AmmoDamage::SMALL
                    },
                    fuse_range: 50_000.0,
                }),
                amount: 100,
            }],
            table: crate::guns::ballistics::RangeTable::new(800.0, 15_000.0, 45.0, 45.0),
            muzzle_effect: None,
        }
    }

    fn spec(class: &str, side: Side, x: f64) -> LandSiteSpec {
        LandSiteSpec {
            name: class.into(),
            class: class.into(),
            side,
            position: DVec3::new(x, 0.0, 0.0),
            heading: 0.0,
            crew_rating: 4,
            loadout: None,
            group: 7,
        }
    }

    #[test]
    fn site_kinds_follow_guns_and_class() {
        let cannon = Arc::new(gun("8InchDoubleT", GunRole::Surface));
        let flak = Arc::new(gun("20mmGBDouble", GunRole::AntiAircraft));
        let s = site_of(
            &spec("CDBunkerMedium", Side::Allies, 0.0),
            std::slice::from_ref(&cannon),
        )
        .unwrap();
        assert_eq!(s.kind, SiteKind::Battery);
        assert_eq!(s.guns[0].interval, 3.0);
        assert_eq!(s.position.y, SITE_HEIGHT_M);
        let s = site_of(&spec("CDAAPlatform", Side::Allies, 0.0), &[flak]).unwrap();
        assert_eq!(s.kind, SiteKind::Flak);
        let s = site_of(&spec("CDSearchLight", Side::Allies, 0.0), &[]).unwrap();
        assert_eq!(s.kind, SiteKind::Searchlight);
        assert!(site_of(&spec("NavalBase", Side::Allies, 0.0), &[]).is_none());
        let mut house = spec("Light_House1", Side::Allies, 0.0);
        house.heading = 1.25;
        let s = site_of(&house, &[]).unwrap();
        assert_eq!(s.kind, SiteKind::Structure);
        assert!(!s.kind.is_defence());
        assert_eq!(s.heading, 1.25);
        assert!(is_searchlight("CDSearchLight") && !is_searchlight("CDBunkerLarge"));
    }

    /// A state with one surfaced boat at the origin and one battery `x` metres east.
    fn scene(x: f64, daylight: f64, side: Side) -> SimState {
        let mut state = SimState::new(3);
        let class = state.add_class(UnitClass {
            name: "boat".into(),
            model: String::new(),
            params: ClassParams::Submarine(SubmarineParams {
                ship: ShipParams {
                    hull: HullDims {
                        length: 67.1,
                        beam: 6.2,
                        draught: 4.8,
                    },
                    mass: 761.0e3,
                    ..ShipParams::default()
                },
                submerged_mass: 865.0e3,
                ..SubmarineParams::default()
            }),
        });
        state.spawn(
            "boat",
            UnitKind::Submarine,
            Side::Axis,
            class,
            true,
            Body::default(),
        );
        state.sensors.environment.daylight = daylight;
        state.sensors.environment.visibility = 20_000.0;
        let g = Arc::new(gun("8InchDoubleT", GunRole::Surface));
        let s = site_of(&spec("CDBunkerMedium", side, x), &[g]).unwrap();
        state.land.sites.push(s);
        state
    }

    fn run(state: &mut SimState, seconds: u32) -> Vec<SimEvent> {
        let mut events = Vec::new();
        for _ in 0..seconds * TICKS_PER_SECOND {
            update(state, &mut events);
            state.tick = state.tick.next();
        }
        events
    }

    #[test]
    fn a_battery_fires_on_a_surfaced_enemy_boat_by_day() {
        let mut state = scene(3000.0, 1.0, Side::Allies);
        let events = run(&mut state, 120);
        let fired = events
            .iter()
            .filter(|e| matches!(e.kind, SimEventKind::LandGunFired { .. }))
            .count();
        // 120 s at one round per 3 s plus the pause, up to stock's 12 s `Max fire wait`
        // x the elite crew's 0.2 (a one-round volley): about 4.2 s a round, 28 rounds.
        assert!((22..=36).contains(&fired), "{fired}");
        let s = &state.land.sites[0];
        assert_eq!(s.fired as usize, fired);
        assert!(s.hits > 0, "no hit at 3 km from an elite crew");
        assert!(state.damage.integrity(UnitId(0)) < 1.0);
    }

    #[test]
    fn no_fire_on_friends_at_night_or_out_of_range() {
        let mut state = scene(3000.0, 1.0, Side::Axis);
        assert!(run(&mut state, 30).is_empty());
        // The night silhouette carries 3 km (the visual model's rule).
        let mut state = scene(3500.0, 0.0, Side::Allies);
        assert!(run(&mut state, 30).is_empty(), "dark, unlit, 3.5 km");
        let mut state = scene(30_000.0, 1.0, Side::Allies);
        assert!(run(&mut state, 30).is_empty(), "beyond the gun's range");
    }

    #[test]
    fn a_searchlight_does_not_let_the_battery_see_at_night() {
        // The observer, 2026-12-13: the light comes on after the spotting, it does not help.
        let mut state = scene(3500.0, 0.0, Side::Allies);
        let light = site_of(&spec("CDSearchLight", Side::Allies, 1500.0), &[]).unwrap();
        state.land.sites.push(light);
        crate::searchlight::add_site(&mut state, 1);
        // 1.5 km from the light, but its battery (3.5 km) cannot see her: no fire.
        crate::searchlight::update(&mut state);
        assert_eq!(
            state.searchlights.lights[0].target,
            Some(0),
            "the light's site sees her"
        );
        assert!(run(&mut state, 30).is_empty(), "dark, 3.5 km, lit or not");
    }

    #[test]
    fn removed_groups_stop_firing() {
        let mut state = scene(3000.0, 1.0, Side::Allies);
        assert_eq!(remove_group(&mut state, 7), 1);
        assert_eq!(remove_group(&mut state, 7), 0);
        assert!(run(&mut state, 30).is_empty());
        assert_eq!(state.land.active().count(), 0);
    }
}
