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
//! damage model's shock path applies. An aerial torpedo (`T` pylon) is a bomb-type store
//! when it is a store (GWX's `AirTorpedo`) and a gun when the gun library mounts it (GWX's
//! racks); none runs in the water ([`torpedo`] keeps saved runs). A data set's homing rule
//! drops a homing torpedo with the first stick on a boat ([`homing`]).

mod attack;
pub mod data;
pub mod flight;
pub mod homing;
mod loadout;
pub mod parts;
mod save;
mod targets;
mod think;
mod tick;
pub mod torpedo;

pub(crate) use attack::*;
pub use loadout::*;
pub use targets::*;
pub(crate) use think::take_contact;
use think::*;
pub use tick::*;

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
/// Flight time out from the target at which the attack run starts (s): the reach is this
/// times the aircraft's top speed (twoteam/behaviour_spec_two_team.md 11.5 (A)).
pub const APPROACH_TIME: f64 = 25.0;
/// Beyond half the reach the aircraft flies at the target at the reach × tan of this angle
/// (rad; twoteam/behaviour_spec_two_team.md 11.5 (A): about 0.27 × the reach, tan 15°), not
/// its cruise height.
pub const APPROACH_HEIGHT_ANGLE: f64 = 15.0 * std::f64::consts::PI / 180.0;
/// Within half the reach it dives at a point this angle × distance below the target's top
/// (rad; twoteam/behaviour_spec_two_team.md 11.5 (A): 1.5°, about 2.6 % of the distance).
pub const DIVE_AIM_ANGLE: f64 = 1.5 * std::f64::consts::PI / 180.0;
/// In the dive the aircraft points ahead of a moving target by a lead time of this many
/// seconds per metre of its height, scaled by the crew's skill plus
/// [`DIVE_LEAD_SKILL_OFFSET`]: a veteran crew (0.8) at 100 m leads by 5 s, about a store's
/// fall time from there, a green one (0.2) by 2 s. Farther out than half the reach it flies
/// at the target itself, without lead.
pub const DIVE_LEAD_PER_HEIGHT: f64 = 0.05;
/// Added to the crew's skill for the dive lead (a crew without skill still leads a little).
pub const DIVE_LEAD_SKILL_OFFSET: f64 = 0.2;
/// After a pass the aircraft climbs out to this many reaches before it turns in again
/// (twoteam/behaviour_spec_two_team.md 11.5 (A): 1.1).
pub const BREAKAWAY_REACHES: f64 = 1.1;
/// Climb angle of the pull-out after a pass (rad; twoteam/behaviour_spec_two_team.md 11.5 (A):
/// about 15 degrees).
pub const PULL_OUT_ANGLE: f64 = 15.0 * std::f64::consts::PI / 180.0;
/// Lowest height held in an attack (m; twoteam/behaviour_spec_two_team.md 11.5 (A)); the
/// data's `min_height` is kept where it is higher. It acts on the aircraft (its pull-up,
/// `tick`), never on the dive's aim point; once the last store has gone the floor is
/// `min_height` alone. No aircraft is a torpedo bomber.
pub const ATTACK_HEIGHT_FLOOR: f64 = 50.0;
/// Half-width of the release window (m) is this minus [`RELEASE_WINDOW_PER_SKILL`] times the
/// crew's skill (`asw::Skill`: 0.2 green .. 1 elite): 410 m green to 50 m elite
/// (twoteam/behaviour_spec_two_team.md 11.5 (A), corrected).
pub const RELEASE_WINDOW_BASE: f64 = 500.0;
/// See [`RELEASE_WINDOW_BASE`].
pub const RELEASE_WINDOW_PER_SKILL: f64 = 450.0;
/// A level bomber's window grows by this per extra bomb of the stick (m;
/// twoteam/behaviour_spec_two_team.md 11.5 (A)).
pub const RELEASE_WINDOW_PER_EXTRA_BOMB: f64 = 40.0;
/// A bomb is let go only with the target at least this far below the aircraft (m;
/// twoteam/behaviour_spec_two_team.md 11.5 (A)).
pub const RELEASE_MIN_ABOVE_TARGET: f64 = 20.0;
/// Cross-track miss under which a bomb is let go: this plus (1 - skill) times
/// [`CROSS_HEIGHT_SHARE`] of the height (m; twoteam/behaviour_spec_two_team.md 11.5 (A)).
pub const CROSS_LIMIT_BASE: f64 = 50.0;
/// Share of the height added to the cross-track limit for a crew without skill
/// (twoteam/behaviour_spec_two_team.md 11.5 (A): a tenth).
pub const CROSS_HEIGHT_SHARE: f64 = 0.1;
/// Spacing of a level bomber's stick on the water (m): one store about every 40 m of travel
/// (twoteam/behaviour_spec_two_team.md 2.10 (A); no data key holds it).
pub const LEVEL_STICK_SPACING: f64 = 40.0;
/// Aircraft other than level bombers release only with the target within the larger of
/// this much flight at their present speed (s) and [`RELEASE_GATE_MIN`]
/// (twoteam/behaviour_spec_two_team.md 11.5 (A)).
pub const RELEASE_GATE_TIME: f64 = 3.0;
/// See [`RELEASE_GATE_TIME`] (m).
pub const RELEASE_GATE_MIN: f64 = 250.0;
/// The release rate inside the window is at most this (per s; twoteam/behaviour_spec_two_team.md
/// 11.5 (A): for the aircraft that are not level bombers; a level bomber's stick has no cap).
pub const RELEASE_RATE_MAX: f64 = 4.0;
/// An aircraft's radar keeps a track it no longer paints this long (s) before the track's
/// progress is forgotten. *Guess.* (Its attack keeps the target the data's `Lost contact
/// time` after the last detection, dived or not, as the ships keep a contact: it makes its
/// passes over the dead-reckoned datum while it has stores.)
pub const RADAR_TRACK_MEMORY: f64 = 30.0;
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
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct AirWaypoint {
    /// Position (mission frame; `y` = height above the sea).
    pub position: DVec3,
    /// Speed from here on (m/s), `None` = keep.
    pub speed: Option<f64>,
    /// Conditional jump on arrival (the mission's `Loop`).
    pub jump: Option<Jump>,
}

/// A patrol route.
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct AirRoute {
    /// Waypoints (may be empty: search around the spawn point).
    pub waypoints: Vec<AirWaypoint>,
    /// Land (leave the scenario) at the last waypoint (`DeleteOnLastWaypoint`); otherwise
    /// search around it.
    pub remove_at_end: bool,
}

/// What an aircraft is doing.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Default, serde::Serialize, serde::Deserialize,
)]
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
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Default, serde::Serialize, serde::Deserialize,
)]
pub enum AttackPhase {
    /// Flying to the target.
    #[default]
    Approach,
    /// On the straight run, releasing.
    Run,
    /// Flying on to open out for another run.
    Breakaway,
}

#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct RadarTrack {
    target: UnitId,
    progress: f64,
    held: bool,
    last_seen: Tick,
}

#[derive(Debug, Clone, Copy, PartialEq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Run {
    /// Stores of this stick already released.
    released: usize,
    /// Stores in this stick.
    stick: usize,
    /// How early a level bomber's stick goes (m ahead of the ideal point).
    along_error: f64,
    /// Seconds to the next release of the stick.
    next: f64,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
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
    /// Height an aircraft returning to its base flies at; its cruise height when `None`.
    leave_height: Option<f64>,
    speed: f64,
    fuel: f64,
    /// Damage taken by a class without crash parts (its one pool of `hit_points`).
    damage: f64,
    hit_points: f64,
    /// Damage taken per part (`AircraftParams::parts`, the same order; `parts`).
    parts: Vec<f64>,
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
    #[serde(skip)]
    params: Option<Arc<AircraftParams>>,
    /// The elevator's deflection in an attack dive (rad; `flight::fly_with`).
    elevator: f64,
}

impl Row {
    /// Health 0..1: how far its parts' damage is from bringing it down
    /// ([`parts::crash_progress`]), or for a class without crash parts its pool of hit
    /// points left; 0 once down.
    fn health(&self) -> f64 {
        if self.mode == AirMode::Down {
            return 0.0;
        }
        match self
            .params
            .as_ref()
            .and_then(|p| parts::crash_progress(&p.parts, &self.parts))
        {
            Some(c) => 1.0 - c,
            None => (1.0 - self.damage / self.hit_points.max(1e-9)).clamp(0.0, 1.0),
        }
    }
}

/// A store falling through the air.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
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
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct AirState {
    rows: Vec<Row>,
    stores: Vec<FallingStore>,
    /// Libraries (stores, radars), set by [`equip`].
    #[serde(skip)]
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
    /// The number of per-unit rows (`crate::save` checks a load kept it).
    pub(crate) fn row_count(&self) -> usize {
        self.rows.len()
    }

    /// Adds the row of a new unit (aircraft get their class's anti-submarine loadout with
    /// the library's or the stock stores).
    pub fn on_spawn(&mut self, _id: UnitId, class: &UnitClass, body: &Body) {
        let mut row = Row::default();
        if let ClassParams::Aircraft(p) = &class.params {
            row.aircraft = true;
            row.hit_points = p.hit_points.max(1.0);
            row.parts = vec![0.0; p.parts.len()];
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
            health: r.health(),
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
            .map_or(1.0, Row::health)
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
        self.set_route_at(id, route, 0);
    }

    /// [`Self::set_route`] flying for waypoint `next` first (an aircraft already under way
    /// along its route).
    pub fn set_route_at(&mut self, id: UnitId, route: AirRoute, next: usize) {
        if let Some(r) = self.rows.get_mut(id.index()) {
            r.next = next.min(route.waypoints.len());
            r.route = route;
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

    /// Sets the height an aircraft flies at when it leaves (returns to its base), in metres.
    pub fn set_leave_height(&mut self, id: UnitId, h: f64) {
        if let Some(r) = self.rows.get_mut(id.index()) {
            r.leave_height = Some(h);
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

    /// Whether `aircraft` is attacking (it has a target contact, held or remembered).
    pub fn attacking(&self, aircraft: UnitId) -> bool {
        self.rows
            .get(aircraft.index())
            .is_some_and(|r| r.aircraft && r.mode == AirMode::Attack)
    }

    /// Whether `aircraft` holds `target` on its radar.
    pub fn radar_holds(&self, aircraft: UnitId, target: UnitId) -> bool {
        self.rows
            .get(aircraft.index())
            .is_some_and(|r| r.radar_tracks.iter().any(|t| t.target == target && t.held))
    }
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

/// The aircraft's per-tick buffer (`scratch`): one radar sweep's echoes (boat, time to
/// hold it).
#[derive(Default)]
pub(crate) struct AirScratch {
    seen: Vec<(UnitId, f64)>,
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
