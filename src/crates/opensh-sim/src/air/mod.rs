//! Aircraft (owner: air): patrols, search, detection of surfaced boats by eye and radar,
//! attack runs with depth charges or bombs, return to base, damage from flak. Model,
//! numbers and sources: `documentation/simulation/aircraft.md`, "Aircraft".
//!
//! Aircraft are units (`UnitKind::Aircraft`) moved by this module, not by physics
//! ([`flight`]); `Body::position.y` is the height above the sea. Every second (staggered by
//! unit) an aircraft thinks: radar sweep, target choice, fuel and damage checks; every tick
//! it flies towards its goal and, in an attack run, releases its stick. Stores fall under
//! gravity; on the water a bomb that strikes a hull explodes there, everything else goes
//! into the water as a charge of `asw` (sinks at its `fall_speed`, explodes at its depth
//! ± precision: `DepthChargeLaunched`, `DepthChargeDetonated`, `Explosion`), so the
//! damage model's shock path applies. A torpedo (`T` pylon, [`data::AirTorpedo`]) is
//! dropped low on its own run and enters the water: a straight one runs at the ship or
//! surfaced boat it was aimed at ([`torpedo`]), a homing one hunts its boat ([`homing`]).

pub mod data;
pub mod flight;
pub mod homing;
mod save;
pub mod torpedo;

use std::sync::Arc;

use glam::DVec3;
use opensh_core::angle::{heading_vector, horizontal};
use opensh_vfs::Vfs;

pub use data::{AirLibrary, AirRole, AirTorpedo, AircraftParams, Loadout, RadarSet, StoreParams};
use flight::{ATTACK_BANK, Goal, PATROL_BANK};

use crate::ai::Jump;
use crate::event::{SimEvent, SimEventKind};
use crate::physics::SubmarineParams;
use crate::rng::{Stream, unit_random};
use crate::sensors::acoustic::hostile;
use crate::state::{Body, ClassParams, Side, SimState, UnitClass, UnitId, UnitKind};
use crate::time::{DT, TICKS_PER_SECOND, Tick};

/// Gravity (m/s²).
const G: f64 = 9.81;
/// Detection and attack range for choosing a target (m): beyond, an aircraft keeps its
/// patrol. *Guess* (about the radar range of the early sets).
pub const ENGAGE_RANGE: f64 = 20_000.0;
/// Distance from the target at which the attack run starts (m). *Guess* (a straight
/// run-in of half a minute).
pub const RUN_IN: f64 = 3000.0;
/// Stores in one stick (*historical*: patrol aircraft dropped sticks of 4–6 depth charges
/// and kept some for a second run).
pub const STICK: usize = 4;
/// Spacing of the stick on the water (m; *historical*: about 60 ft, 18 m).
pub const STICK_SPACING: f64 = 18.0;
/// Largest cross-track miss at which the stick is still dropped (m); otherwise the run is
/// broken off and flown again. *Guess.*
pub const CROSS_LIMIT: f64 = 60.0;
/// Release error along the track: σ = this + `ALONG_ERROR_PER_M` × height (m). *Guess*
/// (low-level attacks by eye).
pub const ALONG_ERROR: f64 = 30.0;
/// Along-track error per metre of height.
pub const ALONG_ERROR_PER_M: f64 = 0.2;
/// Release error across the track (m; σ). *Guess.*
pub const CROSS_ERROR: f64 = 20.0;
/// Seconds after a boat dives during which an aircraft still attacks the swirl
/// (*historical*: aircraft attacked boats still visible or dived less than about half a
/// minute).
pub const DIVED_WINDOW: f64 = 30.0;
/// An aircraft holding no contact on its target this long gives up (s). *Guess.*
pub const LOST_TIME: f64 = 120.0;
/// Damage share at which an aircraft breaks off and returns (*guess*: damaged aircraft
/// usually broke off their attack).
pub const ABORT_DAMAGE: f64 = 0.5;
/// Fuel kept in hand beyond the distance home (m of cruise range). *Guess.*
pub const FUEL_RESERVE: f64 = 50_000.0;
/// The distance home is counted with this margin. *Guess.*
pub const FUEL_MARGIN: f64 = 1.15;
/// Without a known base, the base lies this share of the radius of action back along the
/// spawn heading, and the aircraft has flown out that far. *Guess.*
pub const UNKNOWN_BASE_SHARE: f64 = 0.5;
/// Landing: within this distance of the base (m). *Guess.*
pub const LANDING_RADIUS: f64 = 1500.0;
/// Waypoint arrival (m). *Guess.*
pub const ARRIVAL: f64 = 1000.0;
/// First leg of the expanding-square search (m). *Guess* (two visual sweep widths).
pub const SEARCH_LEG: f64 = 10_000.0;
/// Patrol height when the mission gives none (m). *Guess.*
pub const DEFAULT_HEIGHT: f64 = 300.0;
/// Radar detection time at zero range (s); grows with range like the visual time. *Guess.*
pub const RADAR_TIME: f64 = 5.0;
/// Radar range factor: full range against echoes this many times the set's
/// `MinSurface`, falling with the fourth root of the area below (radar equation). *Guess.*
pub const RADAR_FULL_ECHO: f64 = 16.0;
/// Radar horizon per square root of height (m per √m, 4/3 earth radius).
const RADAR_HORIZON: f64 = 4120.0;
/// Echo area of a snorkel head (m²). *Guess.*
pub const SNORKEL_ECHO: f64 = 0.5;
/// Echo area of a periscope head (m²). *Guess.*
pub const PERISCOPE_ECHO: f64 = 0.1;
/// Visible height of a surfaced boat for the radar horizon and echo (m; as `sensors`).
const BOAT_HEIGHT: f64 = 2.5;
/// Range out to which an aircraft's guns strafe the target during the run (m). *Guess.*
pub const STRAFE_RANGE: f64 = 1200.0;
/// Height of a ship's radar echo above the water (m): its echo area is length × this.
/// *Guess* (hull and superstructure of a merchant or escort; a surfaced boat is
/// [`BOAT_HEIGHT`]).
const SHIP_ECHO_HEIGHT: f64 = 8.0;
/// An aircraft holding a hostile submarine calls its side's escorts within this range to
/// the sighting (m). *Our choice* (voice radio between aircraft and ships of a group).
pub const SPOT_CALL_RANGE: f64 = 30_000.0;
/// A carrier's aircraft on patrol flies to the datum of an escort of its side hunting
/// within this range of the carrier (m). *Our choice* (the hunter-killer group's screen).
pub const GROUP_RANGE: f64 = 30_000.0;

/// A patrol waypoint.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AirWaypoint {
    /// Position (mission frame; `y` = height above the sea).
    pub position: DVec3,
    /// Speed from here on (m/s), `None` = keep.
    pub speed: Option<f64>,
    /// Conditional jump on arrival (the mission's `Loop`).
    pub jump: Option<Jump>,
}

/// A patrol route.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AirRoute {
    /// Waypoints (may be empty: search around the spawn point).
    pub waypoints: Vec<AirWaypoint>,
    /// Land (leave the scenario) at the last waypoint (`DeleteOnLastWaypoint`); otherwise
    /// search around it.
    pub remove_at_end: bool,
}

/// What an aircraft is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum AirMode {
    /// Flying its route or searching.
    #[default]
    Patrol,
    /// Attacking a boat.
    Attack,
    /// Flying home (out of fuel, stores or damaged).
    Return,
    /// Landed (removed from the scenario).
    Landed,
    /// Shot down (falling or in the sea).
    Down,
}

/// Phase of an attack.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum AttackPhase {
    /// Flying to the target.
    #[default]
    Approach,
    /// On the straight run, releasing.
    Run,
    /// Flying on to open out for another run.
    Breakaway,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct RadarTrack {
    target: UnitId,
    progress: f64,
    held: bool,
    last_seen: Tick,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Run {
    /// Stores of this stick already released.
    released: usize,
    /// Stores in this stick.
    stick: usize,
    along_error: f64,
    cross_error: f64,
    /// Seconds to the next release of the stick.
    next: f64,
}

#[derive(Debug, Clone, Default)]
struct Row {
    aircraft: bool,
    started: bool,
    mode: AirMode,
    phase: AttackPhase,
    route: AirRoute,
    next: usize,
    /// Expanding-square search: origin, leg number, heading of the first leg.
    search: Option<(DVec3, u32, f64)>,
    height: f64,
    speed: f64,
    fuel: f64,
    damage: f64,
    hit_points: f64,
    stores: Vec<StoreParams>,
    radar: Option<RadarSet>,
    radar_tracks: Vec<RadarTrack>,
    base: Option<DVec3>,
    /// The carrier it flies from (unit number): its base follows her and it lands on her.
    carrier: Option<u32>,
    target: Option<UnitId>,
    datum: DVec3,
    datum_velocity: DVec3,
    datum_at: Tick,
    /// Last tick the target was at or above periscope depth.
    shallow_at: Tick,
    /// `AircraftAttacking` sent for the current attack (only once the boat could know).
    announced: bool,
    run: Run,
    attacks: u32,
    params: Option<Arc<AircraftParams>>,
}

/// A store falling through the air.
#[derive(Debug, Clone, PartialEq)]
pub struct FallingStore {
    /// The aircraft that dropped it.
    pub aircraft: UnitId,
    /// Position (mission frame).
    pub position: DVec3,
    /// Velocity (m/s).
    pub velocity: DVec3,
    /// What it is.
    pub params: StoreParams,
    /// The unit it was dropped on (a torpedo runs at it or hunts it).
    pub target: Option<UnitId>,
    /// A straight torpedo's running course (radians, compass), set at the drop.
    pub aim: f64,
}

/// What the game sees of an aircraft (besides its `UnitView`).
#[derive(Debug, Clone, PartialEq)]
pub struct AircraftView {
    /// The aircraft.
    pub id: UnitId,
    /// What it does.
    pub mode: AirMode,
    /// Attack phase (meaningful in `Attack`).
    pub phase: AttackPhase,
    /// The boat it attacks.
    pub target: Option<UnitId>,
    /// Stores left.
    pub stores: usize,
    /// Fuel left as a share of the full range.
    pub fuel: f64,
    /// Health 0..1.
    pub health: f64,
    /// Radar fitted (its name).
    pub radar: Option<Arc<str>>,
}

/// Aircraft table: one row per unit, the stores in the air and the air bases.
#[derive(Debug, Clone, Default)]
pub struct AirState {
    rows: Vec<Row>,
    stores: Vec<FallingStore>,
    /// Libraries (stores, radars), set by [`equip`].
    pub library: Option<Arc<AirLibrary>>,
    /// Scenario date `YYYYMMDD` for dated radars (set by [`equip`]; 0 = not set: the
    /// class's first radar).
    pub date: u32,
    /// Air bases of the scenario (side, position), set by the mission loader.
    pub bases: Vec<(Side, DVec3)>,
    /// Homing torpedoes in the water (`homing`).
    homing: Vec<homing::HomingRun>,
    /// Straight-running aircraft torpedoes in the water (`torpedo`).
    torpedoes: Vec<torpedo::TorpedoRun>,
}

impl AirState {
    /// Adds the row of a new unit (aircraft get their class's anti-submarine loadout with
    /// the library's or the stock stores).
    pub fn on_spawn(&mut self, _id: UnitId, class: &UnitClass, body: &Body) {
        let mut row = Row::default();
        if let ClassParams::Aircraft(p) = &class.params {
            row.aircraft = true;
            row.hit_points = p.hit_points.max(1.0);
            row.height = if body.position.y > 20.0 {
                body.position.y
            } else {
                DEFAULT_HEIGHT.max(p.min_height)
            };
            row.speed = if body.speed > 0.0 {
                body.speed.clamp(p.min_speed, p.max_speed)
            } else {
                p.cruise_speed
            };
            row.stores = stores_of(p, self.library.as_deref(), None);
            row.radar = radar_of(p, self.library.as_deref(), self.date);
            row.params = Some(Arc::new(p.clone()));
        }
        self.rows.push(row);
    }

    /// An aircraft taken out of the scenario (landed or streamed out): its stores, route
    /// and radar tracks are freed, the row stays (`SimState::release_unit`).
    pub fn release(&mut self, id: UnitId) {
        if let Some(r) = self.rows.get_mut(id.index()) {
            r.stores = Vec::new();
            r.route.waypoints = Vec::new();
            r.radar_tracks = Vec::new();
            r.radar = None;
        }
    }

    /// The view of an aircraft.
    pub fn view(&self, id: UnitId) -> Option<AircraftView> {
        let r = self.rows.get(id.index()).filter(|r| r.aircraft)?;
        let full = r.params.as_ref().map_or(1.0, |p| 2.0 * p.radius).max(1.0);
        Some(AircraftView {
            id,
            mode: r.mode,
            phase: r.phase,
            target: r.target,
            stores: r.stores.len(),
            fuel: (r.fuel / full).clamp(0.0, 1.0),
            health: (1.0 - r.damage / r.hit_points).clamp(0.0, 1.0),
            radar: r.radar.as_ref().map(|s| s.name.clone()),
        })
    }

    /// Views of every aircraft, in id order.
    pub fn views(&self) -> Vec<AircraftView> {
        (0..self.rows.len() as u32)
            .filter_map(|i| self.view(UnitId(i)))
            .collect()
    }

    /// Health 0..1 of an aircraft (1 for other units).
    pub fn health(&self, id: UnitId) -> f64 {
        self.rows
            .get(id.index())
            .filter(|r| r.aircraft)
            .map_or(1.0, |r| (1.0 - r.damage / r.hit_points).clamp(0.0, 1.0))
    }

    /// The homing torpedoes in the water (`homing`).
    pub fn homing_runs(&self) -> &[homing::HomingRun] {
        &self.homing
    }

    /// The straight-running aircraft torpedoes in the water (`torpedo`).
    pub fn torpedo_runs(&self) -> &[torpedo::TorpedoRun] {
        &self.torpedoes
    }

    /// The stores falling through the air.
    pub fn stores_in_air(&self) -> &[FallingStore] {
        &self.stores
    }

    /// The unit an aircraft is attacking now with its guns (a boat or ship in its run, an
    /// aircraft a fighter chases; fired at within [`STRAFE_RANGE`], `guns`).
    pub fn strafing(&self, id: UnitId) -> Option<UnitId> {
        let r = self.rows.get(id.index())?;
        (r.aircraft && r.mode == AirMode::Attack && r.phase != AttackPhase::Breakaway)
            .then_some(r.target?)
    }

    /// The stores an aircraft still carries (its fit, [`equip`]).
    pub fn stores(&self, id: UnitId) -> &[StoreParams] {
        self.rows
            .get(id.index())
            .filter(|r| r.aircraft)
            .map_or(&[], |r| &r.stores)
    }

    /// The patrol route of an aircraft (the mission's, [`AirState::set_route`]).
    pub fn route(&self, id: UnitId) -> Option<&AirRoute> {
        self.rows
            .get(id.index())
            .filter(|r| r.aircraft)
            .map(|r| &r.route)
    }

    /// Replaces the route of an aircraft (mission loader).
    pub fn set_route(&mut self, id: UnitId, route: AirRoute) {
        if let Some(r) = self.rows.get_mut(id.index()) {
            r.route = route;
            r.next = 0;
            r.search = None;
        }
    }

    /// Sets an aircraft's base (and refuels it for the distance flown out, at the next
    /// tick).
    pub fn set_base(&mut self, id: UnitId, base: DVec3) {
        if let Some(r) = self.rows.get_mut(id.index()) {
            r.base = Some(base);
            r.started = false;
        }
    }

    /// Makes carrier `carrier` an aircraft's home: its base is wherever she is (while she
    /// is afloat), and it lands on her (within [`LANDING_RADIUS`]) as at a land base.
    pub fn set_carrier(&mut self, id: UnitId, carrier: UnitId) {
        if let Some(r) = self.rows.get_mut(id.index()) {
            r.carrier = Some(carrier.0);
            r.started = false;
        }
    }

    /// The carrier an aircraft flies from, if any.
    pub fn carrier(&self, id: UnitId) -> Option<UnitId> {
        self.rows
            .get(id.index())
            .and_then(|r| r.carrier)
            .map(UnitId)
    }

    /// Replaces an aircraft's stores (tests, mission loadouts).
    pub fn set_stores(&mut self, id: UnitId, stores: Vec<StoreParams>) {
        if let Some(r) = self.rows.get_mut(id.index()) {
            r.stores = stores;
        }
    }

    /// Removes an aircraft's radar (tests) or fits one.
    pub fn set_radar(&mut self, id: UnitId, radar: Option<RadarSet>) {
        if let Some(r) = self.rows.get_mut(id.index()) {
            r.radar = radar;
        }
    }

    /// The maximum range of an aircraft's radar (m; 0 without one), for the detail levels'
    /// reach (`detail`).
    pub(crate) fn radar_range_of(&self, id: UnitId) -> f64 {
        self.rows
            .get(id.index())
            .and_then(|r| r.radar.as_ref())
            .map_or(0.0, |s| s.max_range)
    }

    /// Whether `aircraft` holds `target` on its radar.
    pub fn radar_holds(&self, aircraft: UnitId, target: UnitId) -> bool {
        self.rows
            .get(aircraft.index())
            .is_some_and(|r| r.radar_tracks.iter().any(|t| t.target == target && t.held))
    }
}

/// The stores of the loadout `wanted` (the mission's `Loadout`), else of the class's
/// anti-submarine loadout.
fn stores_of(
    p: &AircraftParams,
    lib: Option<&AirLibrary>,
    wanted: Option<&str>,
) -> Vec<StoreParams> {
    if let Some(w) = wanted
        && p.loadout_named(w).is_none()
    {
        tracing::debug!(
            loadout = w,
            "mission loadout not in the class; anti-submarine loadout used"
        );
    }
    p.loadout_for(wanted).map_or_else(Vec::new, |l| {
        l.stores
            .iter()
            .map(|s| match lib {
                Some(lib) => lib.store(s),
                None => StoreParams {
                    name: s.clone(),
                    contact_fuse: !s.to_ascii_lowercase().contains("depthcharge"),
                    ..StoreParams::stock_air_depth_charge()
                },
            })
            .collect()
    })
}

fn radar_of(p: &AircraftParams, lib: Option<&AirLibrary>, date: u32) -> Option<RadarSet> {
    let link = if date == 0 {
        p.radars.first().map(|r| r.link.as_str())
    } else {
        p.radar_on(date)
    }?;
    lib.and_then(|l| l.radar(link))
        .or_else(|| data::stock_radar(link))
}

/// Loads the store and radar libraries and fits every aircraft for `date` (`YYYYMMDD`):
/// the stores of the mission's `Loadout` ([`crate::state::UnitInfo::loadout`]) when the
/// class has that loadout, else of its anti-submarine loadout.
pub fn equip(vfs: &Vfs, state: &mut SimState, date: u32) {
    let ids: Vec<UnitId> = state.ids().collect();
    equip_units(vfs, state, date, &ids);
}

/// [`equip`] for some units (groups added later); the libraries are loaded once.
pub fn equip_units(vfs: &Vfs, state: &mut SimState, date: u32, ids: &[UnitId]) {
    if state.air.library.is_none() {
        let guns = state
            .guns
            .library
            .clone()
            .unwrap_or_else(|| crate::guns::data::GunLibrary::shared(vfs));
        state.air.library = Some(AirLibrary::shared(vfs, &guns));
    }
    state.air.date = date;
    let lib = state.air.library.clone();
    let guns = state.guns.library.clone();
    for &id in ids {
        let ClassParams::Aircraft(p) = &state.class_of(id).params else {
            continue;
        };
        let fit_date = state.fit_date(id, date);
        let wanted = state.units[id.index()].loadout.as_deref();
        let eqp = state
            .class_of(id)
            .model
            .strip_suffix(".dat")
            .and_then(|stem| vfs.read(&format!("{stem}.eqp")).ok());
        let mut stores = match (p.loadout_for(wanted), lib.as_deref(), eqp.as_deref()) {
            // The loadout's bombs and charges on the fit's date, from the bomb and the
            // underwing pylons (OAE dates both; its rockets fire as guns, `guns`).
            (Some(l), Some(lib), Some(eqp)) => {
                let is_gun = |link: &str| guns.as_deref().is_some_and(|g| g.is_gun(link));
                data::store_links(eqp, &l.name, Some(fit_date))
                    .iter()
                    .filter(|link| data::is_store_link(link, lib, is_gun))
                    .map(|link| lib.store(link))
                    .collect()
            }
            _ => stores_of(p, lib.as_deref(), wanted),
        };
        // The loadout's torpedoes on the fit's date (`T` pylons; GWX's racks are dated).
        if let (Some(l), Some(lib)) = (p.loadout_for(wanted), lib.as_deref())
            && !l.torpedoes.is_empty()
        {
            let links = eqp.as_deref().map_or_else(
                || l.torpedoes.clone(),
                |b| data::torpedo_links(b, &l.name, Some(fit_date)),
            );
            stores.extend(links.iter().map(|t| lib.torpedo_store(t, &l.name)));
        }
        let radar = radar_of(p, lib.as_deref(), fit_date);
        if let Some(r) = state.air.rows.get_mut(id.index()) {
            r.stores = stores;
            r.radar = radar;
        }
    }
}

/// Damage to an aircraft from a shell (`guns`; `effect` on the `AmmoDamageInfo` scale).
pub(crate) fn hit(
    state: &mut SimState,
    id: UnitId,
    effect: f64,
    by: Option<UnitId>,
    events: &mut Vec<SimEvent>,
) {
    let tick = state.tick;
    let alive = state.units[id.index()].alive;
    let Some(r) = state.air.rows.get_mut(id.index()).filter(|r| r.aircraft) else {
        return;
    };
    if !alive || effect <= 0.0 {
        return;
    }
    r.damage += effect;
    let health = (1.0 - r.damage / r.hit_points).clamp(0.0, 1.0);
    events.push(SimEvent {
        tick,
        kind: SimEventKind::AircraftDamaged { unit: id, health },
    });
    if health <= 0.0 {
        r.mode = AirMode::Down;
        state.units[id.index()].alive = false;
        events.push(SimEvent {
            tick,
            kind: SimEventKind::AircraftDestroyed { unit: id, by },
        });
    } else if health <= 1.0 - ABORT_DAMAGE && r.mode == AirMode::Attack {
        r.mode = AirMode::Return;
    }
}

/// Keel depth of a submarine unit (m), its periscope keel depth and whether it snorkels.
fn boat_depth(state: &SimState, id: UnitId) -> Option<(f64, f64, bool)> {
    let ClassParams::Submarine(p) = &state.class_of(id).params else {
        return None;
    };
    let body = &state.bodies[id.index()];
    Some((
        p.keel_depth(body),
        p.depths.periscope + 0.5,
        state.physics.snorkelling(id),
    ))
}

/// Whether an aircraft may attack `target` now: a live submarine surfaced or at periscope
/// depth, or (with `last_shallow`, the last tick it was) dived less than [`DIVED_WINDOW`]
/// ago.
fn attackable(state: &SimState, target: UnitId, last_shallow: Option<Tick>) -> bool {
    let info = &state.units[target.index()];
    if !info.alive || info.kind != UnitKind::Submarine {
        return false;
    }
    let Some((keel, periscope, _)) = boat_depth(state, target) else {
        return false;
    };
    keel <= periscope
        || last_shallow
            .is_some_and(|t| state.tick.0.saturating_sub(t.0) as f64 * DT <= DIVED_WINDOW)
}

/// What an aircraft attacks, by the target's kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Prey {
    /// A submarine (depth charges or bombs).
    Boat,
    /// A surface ship (bombs: contact-fused stores).
    Ship,
    /// An aircraft (a fighter's guns).
    Aircraft,
}

fn prey_of(state: &SimState, t: UnitId) -> Option<Prey> {
    match state.units[t.index()].kind {
        UnitKind::Submarine => Some(Prey::Boat),
        UnitKind::Ship => Some(Prey::Ship),
        UnitKind::Aircraft => Some(Prey::Aircraft),
        UnitKind::Torpedo => None,
    }
}

/// Whether the unit's guns can fire: a mount with a shell link and rounds left.
fn has_guns(state: &SimState, id: UnitId) -> bool {
    state
        .guns
        .mounts(id)
        .iter()
        .any(|m| m.gun.fires() && m.ammo.iter().any(|&n| n > 0))
}

/// Whether the aircraft can attack prey of this kind with what it carries: a submarine
/// with any store, a ship with a bomb (a contact-fused store; depth charges only go
/// deep), an aircraft only as a fighter with its guns (*our choice*: the data gives the
/// roles, `UnitType`, not the rules of engagement; bombers' gunners only defend, `guns`).
fn can_attack(stores: &[StoreParams], role: AirRole, guns: bool, prey: Prey) -> bool {
    match prey {
        Prey::Boat => !stores.is_empty(),
        Prey::Ship => stores.iter().any(against_ships),
        Prey::Aircraft => role == AirRole::Fighter && guns,
    }
}

/// Whether a store can hurt a ship: a bomb (contact-fused) or a torpedo that runs
/// straight (a homing one hunts boats: the data's acoustic torpedoes, *historical*: the
/// aircraft's homing torpedoes were for submarines).
fn against_ships(s: &StoreParams) -> bool {
    s.contact_fuse || s.torpedo.is_some_and(|t| !t.homing)
}

/// Stores usable against prey of this kind.
fn usable_stores(stores: &[StoreParams], prey: Prey) -> usize {
    match prey {
        Prey::Boat => stores.len(),
        Prey::Ship => stores.iter().filter(|s| against_ships(s)).count(),
        Prey::Aircraft => 0,
    }
}

/// The store an aircraft drops next on prey of this kind: on a ship the last bomb or
/// straight torpedo, on a boat the last store.
fn next_store(stores: &[StoreParams], prey: Prey) -> Option<usize> {
    match prey {
        Prey::Ship => stores.iter().rposition(against_ships),
        Prey::Boat => stores.len().checked_sub(1),
        Prey::Aircraft => None,
    }
}

/// Whether the aircraft's next drop on its target is a straight-running torpedo (flown
/// low and released at range, [`torpedo`]).
fn torpedo_next(state: &SimState, id: UnitId) -> bool {
    let r = &state.air.rows[id.index()];
    r.target
        .and_then(|t| prey_of(state, t))
        .and_then(|prey| next_store(&r.stores, prey))
        .and_then(|k| r.stores[k].torpedo)
        .is_some_and(|t| !t.homing)
}

/// Order of preference of the prey by the aircraft's role (lower first; *our choice*
/// after the roles the data names): fighters hostile aircraft (bombers and patrol aircraft
/// before fighters), then ships, then boats; bombers ships, then boats; patrol aircraft
/// boats, then ships.
fn preference(role: AirRole, prey: Prey, prey_role: Option<AirRole>) -> u8 {
    match (role, prey) {
        (AirRole::Fighter, Prey::Aircraft) => u8::from(prey_role == Some(AirRole::Fighter)),
        (AirRole::Fighter, Prey::Ship) => 2,
        (AirRole::Fighter, Prey::Boat) => 3,
        (AirRole::Bomber, Prey::Ship) => 0,
        (AirRole::Bomber, Prey::Boat) => 1,
        (AirRole::Patrol, Prey::Boat) => 0,
        (AirRole::Patrol, Prey::Ship) => 1,
        (_, Prey::Aircraft) => 9,
    }
}

/// The role of an aircraft unit, `None` for other units.
fn role_of(state: &SimState, id: UnitId) -> Option<AirRole> {
    match &state.class_of(id).params {
        ClassParams::Aircraft(p) => Some(p.role()),
        _ => None,
    }
}

/// Whether `target` is still worth attacking as `prey`: a boat by [`attackable`], a ship
/// afloat, an aircraft flying (not landed, not going down).
fn prey_alive(state: &SimState, target: UnitId, prey: Prey, last_shallow: Option<Tick>) -> bool {
    let info = &state.units[target.index()];
    if !info.alive || info.removed {
        return false;
    }
    match prey {
        Prey::Boat => attackable(state, target, last_shallow),
        Prey::Ship => true,
        Prey::Aircraft => state.air.rows.get(target.index()).is_some_and(|r| {
            r.aircraft && matches!(r.mode, AirMode::Patrol | AirMode::Attack | AirMode::Return)
        }),
    }
}

/// Echo area of a boat or ship for the radar (m²), `None` if it shows nothing above the
/// water.
fn echo_area(state: &SimState, id: UnitId) -> Option<f64> {
    if state.units[id.index()].kind == UnitKind::Ship {
        let (l, _) = state.class_of(id).length_beam();
        return Some(l * SHIP_ECHO_HEIGHT);
    }
    let body = &state.bodies[id.index()];
    let (keel, periscope, snorkel) = boat_depth(state, id)?;
    if SubmarineParams::surfaced(body) {
        let (l, _) = state.class_of(id).length_beam();
        Some(l * BOAT_HEIGHT)
    } else if snorkel {
        Some(SNORKEL_ECHO)
    } else if keel <= periscope && crate::sensors::periscope::head_exposed(state, id) {
        Some(PERISCOPE_ECHO)
    } else {
        None
    }
}

/// Radar range against an echo of `area` m² (m; 0 = not seen).
pub fn radar_range(set: &RadarSet, area: f64) -> f64 {
    let min = set.min_surface.max(0.01);
    if area < min {
        return 0.0;
    }
    set.max_range * (area / (RADAR_FULL_ECHO * min)).powf(0.25).min(1.0)
}

/// Runs every aircraft and the falling stores (after physics, before weapons).
pub fn update(state: &mut SimState, events: &mut Vec<SimEvent>) {
    let n = state.units.len();
    for i in 0..n {
        if !state.air.rows.get(i).is_some_and(|r| r.aircraft) {
            continue;
        }
        let id = UnitId(i as u32);
        if state.air.rows[i].mode == AirMode::Landed {
            continue;
        }
        if state.air.rows[i].mode == AirMode::Down {
            fall(state, id, events);
            continue;
        }
        if !state.units[i].alive {
            continue;
        }
        follow_carrier(state, i);
        if !state.air.rows[i].started {
            start(state, id);
        }
        if (state.tick.0 + i as u64).is_multiple_of(u64::from(TICKS_PER_SECOND)) {
            radar_sweep(state, id);
            think(state, id, events);
        }
        if state.air.rows[i].mode == AirMode::Landed {
            continue;
        }
        let goal = goal(state, id, events);
        let p = state.air.rows[i].params.clone().expect("aircraft row");
        let body = &mut state.bodies[i];
        let before = body.position;
        flight::fly(body, &goal, p.min_speed, p.max_speed, DT);
        let flown = (body.position - before).length();
        let burn = (body.speed / p.cruise_speed.max(1.0)).powi(2).max(1.0);
        let r = &mut state.air.rows[i];
        r.fuel -= flown * burn;
        if r.mode == AirMode::Attack && r.phase == AttackPhase::Run {
            release(state, id, events);
        }
        if state.air.rows[i].fuel <= 0.0 {
            land(state, id, events, true);
        }
    }
    drop_stores(state, events);
    homing::update(state, events);
    torpedo::update(state, events);
}

/// A carrier's aircraft: its base is where the carrier is now (kept where she was last
/// afloat once she is gone).
fn follow_carrier(state: &mut SimState, i: usize) {
    let Some(c) = state.air.rows[i].carrier.map(|c| c as usize) else {
        return;
    };
    if state.units.get(c).is_some_and(|u| u.alive && !u.removed) {
        let p = state.bodies[c].position;
        state.air.rows[i].base = Some(DVec3::new(p.x, 0.0, p.z));
    }
}

/// Base and fuel at the first tick.
fn start(state: &mut SimState, id: UnitId) {
    let i = id.index();
    let body = state.bodies[i];
    let side = state.units[i].side;
    let p = state.air.rows[i].params.clone().expect("aircraft row");
    let full = 2.0 * p.radius;
    let base = state.air.rows[i].base.or_else(|| {
        state
            .air
            .bases
            .iter()
            .filter(|(s, _)| *s == side)
            .map(|(_, b)| *b)
            .min_by(|a, b| {
                a.distance(body.position)
                    .total_cmp(&b.distance(body.position))
            })
    });
    let base = base.unwrap_or_else(|| {
        let back = -body.forward() * UNKNOWN_BASE_SHARE * p.radius;
        DVec3::new(body.position.x + back.x, 0.0, body.position.z + back.z)
    });
    let r = &mut state.air.rows[i];
    r.base = Some(base);
    let out = horizontal(base - body.position);
    r.fuel = (full - out).max(0.2 * full);
    r.started = true;
    if state.bodies[i].speed <= 0.0 {
        state.bodies[i].speed = r.speed;
    }
}

/// One radar sweep a second: build, hold and drop tracks on hostile boats.
fn radar_sweep(state: &mut SimState, id: UnitId) {
    let i = id.index();
    let Some(set) = state.air.rows[i].radar.clone() else {
        return;
    };
    let tick = state.tick;
    let me = state.bodies[i].position;
    let side = state.units[i].side;
    // The weather's clutter under the aircraft (`sensors::clutter`).
    let clutter = crate::sensors::clutter::at_unit(state, id, me);
    let band = crate::sensors::warning::Band::of_enemy_set(&set);
    let mut scratch = std::mem::take(&mut state.scratch.air);
    let seen = &mut scratch.seen;
    seen.clear();
    for t in state.live_ids() {
        let info = &state.units[t.index()];
        if !info.alive
            || !matches!(info.kind, UnitKind::Submarine | UnitKind::Ship)
            || !hostile(side, info.side)
        {
            continue;
        }
        let Some(area) = echo_area(state, t) else {
            continue;
        };
        let tp = state.bodies[t.index()].position;
        let range = horizontal(tp - me);
        let target_height = if info.kind == UnitKind::Ship {
            SHIP_ECHO_HEIGHT
        } else if area > 1.0 {
            BOAT_HEIGHT
        } else {
            1.0
        };
        let horizon = RADAR_HORIZON * (me.y.max(0.0).sqrt() + target_height.sqrt());
        let area = clutter.through(band, area, range, me.y.max(1.0));
        let r_eff = (radar_range(&set, area) * clutter.range_factor(band)).min(horizon);
        if range <= r_eff && r_eff > 0.0 {
            seen.push((t, RADAR_TIME * (1.0 + range / r_eff)));
        }
    }
    let row = &mut state.air.rows[i];
    for (t, time) in seen.iter() {
        match row.radar_tracks.iter_mut().find(|k| k.target == *t) {
            Some(k) => {
                k.progress = (k.progress + 1.0 / time).min(1.0);
                k.held |= k.progress >= 1.0;
                k.last_seen = tick;
            }
            None => row.radar_tracks.push(RadarTrack {
                target: *t,
                progress: 1.0 / time,
                held: 1.0 / time >= 1.0,
                last_seen: tick,
            }),
        }
    }
    row.radar_tracks
        .retain(|k| (tick.0 - k.last_seen.0) as f64 * DT <= LOST_TIME / 4.0);
    state.scratch.air = scratch;
}

/// The aircraft's per-tick buffer (`scratch`): one radar sweep's echoes (boat, time to
/// hold it).
#[derive(Default)]
pub(crate) struct AirScratch {
    seen: Vec<(UnitId, f64)>,
}

/// Whether the aircraft has its target in sight or on radar now.
fn holds(state: &SimState, id: UnitId, target: UnitId) -> bool {
    state.sensors.holds(id, target) || state.air.radar_holds(id, target)
}

/// Decisions once a second.
fn think(state: &mut SimState, id: UnitId, events: &mut Vec<SimEvent>) {
    let i = id.index();
    let tick = state.tick;
    let me = state.bodies[i].position;
    let side = state.units[i].side;
    let row = &state.air.rows[i];
    let p = row.params.clone().expect("aircraft row");
    let role = p.role();
    let guns = has_guns(state, id);
    // Guns alone do not make an attack, but for a fighter's on aircraft: an aircraft
    // without stores goes home (*guess*: patrol aircraft out of depth charges shadowed or
    // left; strafing went with the run).
    let armed = !row.stores.is_empty() || (role == AirRole::Fighter && guns);
    // Keep the datum of the target fresh.
    if let Some(t) = row.target {
        let shallow = boat_depth(state, t).is_some_and(|(k, per, _)| k <= per);
        let held = holds(state, id, t);
        let tb = state.bodies[t.index()];
        let r = &mut state.air.rows[i];
        if shallow {
            r.shallow_at = tick;
        }
        if held {
            r.datum = tb.position;
            r.datum_velocity = tb.forward() * tb.speed;
            r.datum_at = tick;
        }
    }
    report_boats(state, id);
    let row = &state.air.rows[i];
    match row.mode {
        AirMode::Patrol if armed => {
            let stores = &row.stores;
            let best = state
                .ids()
                .filter_map(|t| {
                    let u = &state.units[t.index()];
                    if t == id || !u.alive || u.removed || !hostile(side, u.side) {
                        return None;
                    }
                    let prey = prey_of(state, t)?;
                    if !can_attack(stores, role, guns, prey)
                        || !prey_alive(state, t, prey, None)
                        || !holds(state, id, t)
                    {
                        return None;
                    }
                    let to = state.bodies[t.index()].position - me;
                    let d = if prey == Prey::Aircraft {
                        to.length()
                    } else {
                        horizontal(to)
                    };
                    let rank = preference(role, prey, role_of(state, t));
                    (d <= ENGAGE_RANGE).then_some((t, rank, d))
                })
                .min_by(|a, b| a.1.cmp(&b.1).then(a.2.total_cmp(&b.2)));
            if let Some((t, _, _)) = best {
                let tb = state.bodies[t.index()];
                let r = &mut state.air.rows[i];
                r.mode = AirMode::Attack;
                r.phase = AttackPhase::Approach;
                r.target = Some(t);
                r.datum = tb.position;
                r.datum_velocity = tb.forward() * tb.speed;
                r.datum_at = tick;
                r.shallow_at = tick;
                r.announced = false;
                announce(state, id, t, false, events);
            }
        }
        AirMode::Attack => {
            let t = row.target;
            if let Some(t) = t {
                announce(state, id, t, false, events);
            }
            let row = &state.air.rows[i];
            let prey = t.and_then(|t| prey_of(state, t));
            let lost = t.zip(prey).is_none_or(|(t, prey)| {
                !prey_alive(state, t, prey, Some(row.shallow_at))
                    || (!holds(state, id, t) && (tick.0 - row.datum_at.0) as f64 * DT > LOST_TIME)
            });
            let spent = prey.is_none_or(|prey| !can_attack(&row.stores, role, guns, prey));
            if lost || spent {
                let r = &mut state.air.rows[i];
                r.target = None;
                r.phase = AttackPhase::Approach;
                r.mode = if armed {
                    AirMode::Patrol
                } else {
                    AirMode::Return
                };
            }
        }
        _ => {}
    }
    // Fuel for the way home.
    let row = &state.air.rows[i];
    if matches!(row.mode, AirMode::Patrol | AirMode::Attack)
        && let Some(base) = row.base
    {
        let home = horizontal(base - me);
        if row.fuel <= home * FUEL_MARGIN + FUEL_RESERVE.min(0.05 * 2.0 * p.radius) {
            let r = &mut state.air.rows[i];
            r.mode = AirMode::Return;
            r.target = None;
        }
    }
}

/// An aircraft holding hostile submarines (surfaced or at periscope depth: what it can
/// see) passes the nearest to its side's escorts within [`SPOT_CALL_RANGE`]: those on
/// patrol run to it (`asw::escort::report_sighting`). Its own attack goes on as before.
fn report_boats(state: &mut SimState, id: UnitId) {
    let i = id.index();
    let me = state.bodies[i].position;
    let side = state.units[i].side;
    let nearest = state
        .ids()
        .filter(|&t| {
            let u = &state.units[t.index()];
            u.alive && u.kind == UnitKind::Submarine && hostile(side, u.side)
        })
        .filter(|&t| holds(state, id, t))
        .map(|t| {
            (
                state.bodies[t.index()].position,
                horizontal(state.bodies[t.index()].position - me),
            )
        })
        .min_by(|a, b| a.1.total_cmp(&b.1));
    if let Some((at, _)) = nearest {
        crate::asw::escort::report_sighting(state, side, at, SPOT_CALL_RANGE);
    }
}

/// Sends `AircraftAttacking` for the current attack once the boat could know of it: its
/// crew holds the aircraft by eye (or any sensor of `sensors`), or `observable` (stores
/// falling). Before that the attack runs unannounced.
fn announce(
    state: &mut SimState,
    id: UnitId,
    target: UnitId,
    observable: bool,
    events: &mut Vec<SimEvent>,
) {
    let i = id.index();
    if state.air.rows[i].announced || !(observable || state.sensors.holds(target, id)) {
        return;
    }
    state.air.rows[i].announced = true;
    events.push(SimEvent {
        tick: state.tick,
        kind: SimEventKind::AircraftAttacking {
            aircraft: id,
            target,
        },
    });
}

/// Where the aircraft flies this tick.
fn goal(state: &mut SimState, id: UnitId, events: &mut Vec<SimEvent>) -> Goal {
    let i = id.index();
    let body = state.bodies[i];
    let p = state.air.rows[i].params.clone().expect("aircraft row");
    let attack_height = if torpedo_next(state, id) {
        torpedo::DROP_HEIGHT
    } else if p.level_bomber {
        state.air.rows[i].height.max(p.min_height)
    } else {
        p.min_height.max(15.0)
    };
    let cruise_height = state.air.rows[i].height;
    match state.air.rows[i].mode {
        AirMode::Patrol => patrol_goal(state, id),
        AirMode::Return => {
            let base = state.air.rows[i].base.unwrap_or(body.position);
            if horizontal(base - body.position) <= LANDING_RADIUS {
                land(state, id, events, false);
            }
            Goal {
                heading: flight::bearing(body.position, base),
                height: cruise_height,
                speed: p.cruise_speed,
                bank: PATROL_BANK,
            }
        }
        AirMode::Attack => {
            let r = &state.air.rows[i];
            let t = r.target;
            let (tp, tv) = match t {
                Some(t) if holds(state, id, t) => {
                    let tb = state.bodies[t.index()];
                    (tb.position, tb.forward() * tb.speed)
                }
                _ => {
                    let age = (state.tick.0 - r.datum_at.0) as f64 * DT;
                    (r.datum + r.datum_velocity * age, r.datum_velocity)
                }
            };
            let to = tp - body.position;
            let dist = horizontal(to);
            let lead = tp + tv * (dist / body.speed.max(1.0));
            let heading_to = flight::bearing(body.position, lead);
            if t.is_some_and(|t| state.units[t.index()].kind == UnitKind::Aircraft) {
                // A fighter on an aircraft: lead pursuit at its height, flat out; its guns
                // fire within reach (`guns`). No run, no stores.
                return Goal {
                    heading: heading_to,
                    height: tp.y.max(p.min_height),
                    speed: p.max_speed,
                    bank: ATTACK_BANK,
                };
            }
            let error = flight::angle_to(body.heading, heading_to).abs();
            let phase = r.phase;
            let attack = Goal {
                heading: heading_to,
                height: attack_height,
                speed: p.max_speed,
                bank: ATTACK_BANK,
            };
            match phase {
                AttackPhase::Approach => {
                    let usable = t
                        .and_then(|t| prey_of(state, t))
                        .is_some_and(|prey| usable_stores(&r.stores, prey) > 0);
                    if dist <= RUN_IN {
                        if error <= 30f64.to_radians() && usable {
                            start_run(state, id);
                        } else if error > 60f64.to_radians() {
                            state.air.rows[i].phase = AttackPhase::Breakaway;
                        }
                    }
                    attack
                }
                AttackPhase::Run => attack,
                AttackPhase::Breakaway => {
                    if dist >= RUN_IN {
                        state.air.rows[i].phase = AttackPhase::Approach;
                    }
                    Goal {
                        heading: body.heading,
                        height: attack_height + 50.0,
                        ..attack
                    }
                }
            }
        }
        AirMode::Landed | AirMode::Down => Goal {
            heading: body.heading,
            height: body.position.y,
            speed: body.speed,
            bank: 0.0,
        },
    }
}

/// Patrol: the route's next waypoint, else an expanding-square search.
fn patrol_goal(state: &mut SimState, id: UnitId) -> Goal {
    let i = id.index();
    let body = state.bodies[i];
    let seed = state.seed;
    let tick = state.tick;
    // A boat's radar heard (`sensors::intercept`), else, for a carrier's aircraft, the
    // datum its group's escorts hunt: fly to it.
    if let Some(p) = state
        .sensors
        .intercept
        .heading_point(id)
        .or_else(|| group_datum(state, id))
    {
        let r = &state.air.rows[i];
        return Goal {
            heading: flight::bearing(body.position, p),
            height: r.height,
            speed: r.speed,
            bank: PATROL_BANK,
        };
    }
    let r = &mut state.air.rows[i];
    let speed_default = r.speed;
    if r.next < r.route.waypoints.len() {
        let wp = r.route.waypoints[r.next];
        if horizontal(wp.position - body.position) <= ARRIVAL {
            if let Some(s) = wp.speed {
                r.speed = s;
            }
            r.height = wp.position.y.max(20.0);
            let jump = wp.jump.filter(|j| {
                j.to < r.route.waypoints.len()
                    && ((unit_random(seed, tick, id, Stream::AircraftJump.salt() + r.next as u64)
                        * 100.0) as u8)
                        < j.probability
            });
            r.next = jump.map_or(r.next + 1, |j| j.to);
            if r.next >= r.route.waypoints.len() && r.route.remove_at_end {
                r.mode = AirMode::Return;
                r.base = Some(DVec3::new(body.position.x, 0.0, body.position.z));
            }
        }
        if let Some(wp) = r.route.waypoints.get(r.next) {
            return Goal {
                heading: flight::bearing(body.position, wp.position),
                height: if wp.position.y > 20.0 {
                    wp.position.y
                } else {
                    r.height
                },
                speed: wp.speed.unwrap_or(r.speed),
                bank: PATROL_BANK,
            };
        }
    }
    // Expanding square: legs L, L, 2L, 2L, 3L... turning 90° to starboard, 16 legs, then
    // again from where it ends.
    let (origin, leg, first) = *r.search.get_or_insert((
        DVec3::new(body.position.x, 0.0, body.position.z),
        0,
        body.heading,
    ));
    let mut corner = origin;
    let mut point = origin;
    for k in 0..=leg {
        let h = first + k as f64 * std::f64::consts::FRAC_PI_2;
        let len = SEARCH_LEG * (k / 2 + 1) as f64;
        corner = point;
        point = corner + heading_vector(h) * len;
    }
    let _ = corner;
    if horizontal(point - body.position) <= ARRIVAL {
        r.search = Some(if leg >= 15 {
            (point, 0, body.heading)
        } else {
            (origin, leg + 1, first)
        });
    }
    Goal {
        heading: flight::bearing(body.position, point),
        height: r.height,
        speed: speed_default,
        bank: PATROL_BANK,
    }
}

/// A carrier's aircraft (its carrier afloat): the datum of the nearest escort of its side
/// hunting (not on patrol) within [`GROUP_RANGE`] of the carrier, so the aircraft searches
/// where the escorts hunt (it attacks what it then finds as on any patrol).
fn group_datum(state: &SimState, id: UnitId) -> Option<DVec3> {
    let c = state.air.carrier(id)?;
    let carrier = state.units.get(c.index())?;
    if !carrier.alive || carrier.removed {
        return None;
    }
    let side = state.units[id.index()].side;
    let at = state.bodies[c.index()].position;
    state
        .ids()
        .filter(|&e| state.units[e.index()].side == side && e != c)
        .filter_map(|e| state.asw.escort(e))
        .filter(|v| v.mode != crate::asw::EscortMode::Patrol)
        .map(|v| (v.datum, horizontal(v.datum - at)))
        .filter(|(_, d)| *d <= GROUP_RANGE)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(p, _)| p)
}

/// Starts a run: the stick size and this run's aiming errors.
fn start_run(state: &mut SimState, id: UnitId) {
    let i = id.index();
    let h = state.bodies[i].position.y.max(1.0);
    let usable = state.air.rows[i]
        .target
        .and_then(|t| prey_of(state, t))
        .map_or(0, |prey| usable_stores(&state.air.rows[i].stores, prey));
    let seed = state.seed;
    let tick = state.tick;
    let u = |salt: u64| unit_random(seed, tick, id, Stream::BombRun.salt() + salt);
    let along = crate::guns::ballistics::normal(u(1), u(2)) * (ALONG_ERROR + ALONG_ERROR_PER_M * h);
    let cross = crate::guns::ballistics::normal(u(3), u(4)) * CROSS_ERROR;
    // A torpedo goes alone.
    let stick = if torpedo_next(state, id) { 1 } else { STICK };
    let r = &mut state.air.rows[i];
    r.phase = AttackPhase::Run;
    r.run = Run {
        released: 0,
        stick: usable.min(stick),
        along_error: along,
        cross_error: cross,
        next: 0.0,
    };
}

/// In the run: release the stick when the impact point reaches the target.
fn release(state: &mut SimState, id: UnitId, events: &mut Vec<SimEvent>) {
    let i = id.index();
    let body = state.bodies[i];
    let r = &state.air.rows[i];
    let Some(t) = r.target else { return };
    let tb = state.bodies[t.index()];
    let (tp, tv) = if holds(state, id, t) {
        (tb.position, tb.forward() * tb.speed)
    } else {
        let age = (state.tick.0 - r.datum_at.0) as f64 * DT;
        (r.datum + r.datum_velocity * age, r.datum_velocity)
    };
    let h = body.position.y.max(0.0);
    let fall = (2.0 * h / G).sqrt();
    let fwd = body.forward();
    let right = DVec3::new(body.heading.cos(), 0.0, body.heading.sin());
    let impact = body.position + fwd * body.speed * fall;
    let future = tp + tv * fall;
    let d = future - impact;
    let ahead = d.x * fwd.x + d.z * fwd.z;
    let across = d.x * right.x + d.z * right.z;
    let run = r.run;
    let half_stick = (run.stick.saturating_sub(1)) as f64 * STICK_SPACING / 2.0;
    let mut released_now = false;
    let mut aim = body.heading;
    if run.released == 0 && torpedo_next(state, id) {
        // A torpedo: dropped when its point of entry is within its dropping range of the
        // target, the aircraft headed within the limit of the torpedo's course to it.
        match torpedo::drop_course(impact, tp + tv * fall, tv, run.along_error) {
            torpedo::Drop::Wait => return,
            torpedo::Drop::Missed => {
                state.air.rows[i].phase = AttackPhase::Breakaway;
                return;
            }
            torpedo::Drop::Release { course, range } => {
                if flight::angle_to(body.heading, course).abs() > torpedo::AIM_LIMIT {
                    state.air.rows[i].phase = AttackPhase::Breakaway;
                    return;
                }
                // The across error of the run, as an angle at the dropping range.
                aim = course + run.cross_error / range.max(1.0);
                released_now = true;
            }
        }
    } else if run.released == 0 {
        if ahead <= half_stick + run.along_error {
            if across.abs() > CROSS_LIMIT {
                // Not lined up: fly on and come round again.
                state.air.rows[i].phase = AttackPhase::Breakaway;
                return;
            }
            released_now = true;
        } else if ahead < -200.0 {
            state.air.rows[i].phase = AttackPhase::Breakaway;
            return;
        }
    } else {
        let r = &mut state.air.rows[i];
        r.run.next -= DT;
        released_now = r.run.next <= 0.0;
    }
    if !released_now {
        return;
    }
    // A ship takes bombs and straight torpedoes only (depth charges stay aboard for a
    // boat).
    let pick = prey_of(state, t).and_then(|prey| next_store(&state.air.rows[i].stores, prey));
    let r = &mut state.air.rows[i];
    let Some(store) = pick.map(|k| r.stores.remove(k)) else {
        r.phase = AttackPhase::Breakaway;
        return;
    };
    r.run.released += 1;
    r.run.next = STICK_SPACING / body.speed.max(1.0);
    if let Some(t) = r.target {
        // The stick falling makes the attack plain even to a boat that never saw the
        // aircraft.
        announce(state, id, t, true, events);
    }
    let r = &mut state.air.rows[i];
    let position = body.position + right * r.run.cross_error;
    let velocity = fwd * body.speed + DVec3::Y * body.vertical_speed;
    // The first stick of depth charges of an aircraft brings a homing torpedo along
    // where the data set has them (`homing`).
    let homing =
        (r.run.released == 1 && r.attacks == 0 && !store.contact_fuse && store.torpedo.is_none())
            .then_some(r.target)
            .flatten();
    if r.run.released >= r.run.stick || r.stores.is_empty() {
        r.phase = AttackPhase::Breakaway;
        r.attacks += 1;
    }
    events.push(SimEvent {
        tick: state.tick,
        kind: SimEventKind::StoreReleased {
            aircraft: id,
            position,
        },
    });
    state.air.stores.push(FallingStore {
        aircraft: id,
        position,
        velocity,
        params: store,
        target: Some(t),
        aim,
    });
    if let Some(t) = homing {
        homing::drop(state, id, t, impact, events);
    }
}

/// Moves the falling stores; on the water they strike a hull or enter the sea.
fn drop_stores(state: &mut SimState, events: &mut Vec<SimEvent>) {
    let mut landed = Vec::new();
    for s in &mut state.air.stores {
        s.velocity.y -= G * DT;
        s.position += s.velocity * DT;
        if s.position.y <= 0.0 {
            landed.push(s.clone());
        }
    }
    state.air.stores.retain(|s| s.position.y > 0.0);
    for (k, s) in landed.into_iter().enumerate() {
        let point = DVec3::new(s.position.x, 0.0, s.position.z);
        if let Some(t) = s.params.torpedo {
            torpedo::enter(state, &s, t, point, events);
            continue;
        }
        let struck = if s.params.contact_fuse {
            struck_hull(state, point)
        } else {
            None
        };
        if let Some(target) = struck {
            let position = DVec3::new(point.x, 0.5, point.z);
            events.push(SimEvent {
                tick: state.tick,
                kind: SimEventKind::StoreHit {
                    aircraft: s.aircraft,
                    target,
                    position,
                },
            });
            events.push(SimEvent {
                tick: state.tick,
                kind: SimEventKind::Explosion {
                    position,
                    strength: s.params.charge.impulse,
                },
            });
        } else {
            crate::asw::launch(
                state,
                s.aircraft,
                point,
                s.params.charge.default_depth,
                &s.params.charge,
                Stream::AircraftCharge.salt() + k as u64,
                events,
            );
        }
    }
}

/// The live ship or surfaced boat whose hull (waterline box) contains `point`.
pub(crate) fn struck_hull(state: &SimState, point: DVec3) -> Option<UnitId> {
    state.live_ids().find(|&id| {
        let info = &state.units[id.index()];
        if !info.alive || !matches!(info.kind, UnitKind::Ship | UnitKind::Submarine) {
            return false;
        }
        let body = &state.bodies[id.index()];
        if info.kind == UnitKind::Submarine && !SubmarineParams::surfaced(body) {
            return false;
        }
        let (l, b) = state.class_of(id).length_beam();
        let rel = point - body.position;
        let fwd = body.forward();
        let right = DVec3::new(body.heading.cos(), 0.0, body.heading.sin());
        (rel.x * fwd.x + rel.z * fwd.z).abs() <= l / 2.0
            && (rel.x * right.x + rel.z * right.z).abs() <= b / 2.0
    })
}

/// Landing (or ditching without fuel): the aircraft leaves the scenario.
fn land(state: &mut SimState, id: UnitId, events: &mut Vec<SimEvent>, ditched: bool) {
    let i = id.index();
    state.air.rows[i].mode = AirMode::Landed;
    state.units[i].alive = false;
    state.units[i].removed = true;
    state.release_unit(id);
    events.push(SimEvent {
        tick: state.tick,
        kind: SimEventKind::AircraftLanded { unit: id, ditched },
    });
}

/// A shot-down aircraft falls into the sea.
fn fall(state: &mut SimState, id: UnitId, events: &mut Vec<SimEvent>) {
    let i = id.index();
    let body = &mut state.bodies[i];
    if body.position.y <= 0.0 {
        return;
    }
    body.vertical_speed = (body.vertical_speed - G * DT).max(-60.0);
    body.speed = (body.speed - 2.0 * DT).max(0.0);
    body.roll = (body.roll + 0.3 * DT).min(1.2);
    body.pitch = body.vertical_speed.atan2(body.speed.max(1.0));
    let fwd = body.forward();
    body.position += fwd * body.speed * DT;
    body.position.y += body.vertical_speed * DT;
    if body.position.y <= 0.0 {
        body.position.y = 0.0;
        body.speed = 0.0;
        body.vertical_speed = 0.0;
        let position = body.position;
        events.push(SimEvent {
            tick: state.tick,
            kind: SimEventKind::AircraftCrashed { unit: id, position },
        });
    }
}

#[cfg(test)]
mod release_tests {
    use super::*;

    #[test]
    fn a_released_aircraft_row_drops_its_stores_route_and_radar_tracks() {
        let mut air = AirState::default();
        let mut row = Row {
            aircraft: true,
            mode: AirMode::Landed,
            ..Row::default()
        };
        row.stores = vec![StoreParams::stock_air_depth_charge(); 4];
        row.route.waypoints = vec![
            AirWaypoint {
                position: DVec3::ZERO,
                speed: None,
                jump: None
            };
            8
        ];
        row.radar_tracks = vec![RadarTrack {
            target: UnitId(1),
            progress: 1.0,
            held: true,
            last_seen: Tick(0),
        }];
        air.rows.push(row);
        air.release(UnitId(0));
        let r = &air.rows[0];
        assert!(r.aircraft && r.mode == AirMode::Landed);
        assert_eq!(r.stores.capacity() + r.radar_tracks.capacity(), 0);
        assert_eq!(r.route.waypoints.capacity(), 0);
        // A row that does not exist: nothing happens.
        air.release(UnitId(5));
    }
}
