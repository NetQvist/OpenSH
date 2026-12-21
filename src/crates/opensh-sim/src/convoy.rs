//! Convoys and other ship formations (owner: asw). Model, numbers and sources:
//! `documentation/simulation/convoys.md`, "Convoys".
//!
//! A mission or campaign group of ships whose members follow the command unit
//! (`mission::spawn_group`, `build_scenario`) becomes a [`Convoy`] ([`form`]): every
//! member keeps a station (metres to starboard and ahead) relative to a guide point that
//! runs the command unit's route at the convoy's speed of advance. Per tick ([`orders`],
//! after the helmsmen, before the escorts) the guide advances, wheels to a new leg, zig-zags
//! or turns away from an attack, and every member gets the course and speed that brings it
//! back to its station; screening escorts keep theirs and now and then sweep out from it
//! (the escort doctrine's screen row, `asw::doctrine::Screen`; Hard escorts weave). The
//! helmsman of a member is suspended while the convoy steers it (`ai`); the escort AI
//! (`asw`) takes an escort away to hunt and the convoy brings it back; a member dodging a
//! torpedo has the helm to herself while she does (`ai::dodge_orders`). Merchants that
//! cannot keep up fall out as stragglers on their own route, and so does any member at her
//! first damage or farther than [`LEAVE_DISTANCE`] from the leader ([`leave`], *reference*);
//! when the leader is lost or leaves, the lead passes on ([`ConvoyState::leader`]) and the
//! formation sails on. After the tick's weapons ([`update`]) a torpedoed convoy keeps its
//! course; with OpenSH's own switches it turns together away (`convoy_emergency_turns`), and
//! a convoy facing a surface raider (or left without escorts under heavy losses) scatters
//! (`convoy_scatter`).

mod drive;
mod reactions;
mod save;

use glam::{DVec2, DVec3};
use opensh_core::angle::{angle_diff, heading_vector};

use crate::ai::{PathEnd, Route, Waypoint, ZigLeg, ZigZag, bearing_of};
use crate::command::{Command, Order};
use crate::event::{SimEvent, SimEventKind};
use crate::physics::KNOT;
use crate::state::{ClassParams, SimState, UnitId, UnitKind};
use crate::time::{DT, Tick};

pub use drive::*;
pub use reactions::*;

/// Constants of the formation keeping. Every value is a guess unless marked.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct ConvoyConfig {
    /// Time in which a ship closes its station error (s).
    pub station_time: f64,
    /// Largest speed a ship adds to the convoy's velocity to regain its station (m/s).
    pub max_correction: f64,
    /// Farther than this from its station a ship runs straight for it (m).
    pub rejoin_distance: f64,
    /// The convoy's speed stays this much below its slowest merchant's (m/s).
    /// *Historical*: convoys were sorted by speed and made good less than nominal
    /// (`notes/history/ship-hydrodynamics.md`).
    pub speed_margin: f64,
    /// A new leg is taken in a wheel whose rate leaves the outermost merchant at most this
    /// much extra speed (m/s).
    pub wheel_extra: f64,
    /// Convoys this fast or faster zig-zag (m/s). *Historical*: zig-zagging was judged
    /// useless below about 12 kn (`ship-hydrodynamics.md`, \[ASW\]).
    pub zigzag_speed: f64,
    /// A merchant this far behind its station ... (m).
    pub straggle_distance: f64,
    /// ... that has not won back a tenth of it in this time falls out as a straggler (s).
    pub straggle_time: f64,
    /// Turn away from a torpedo hit (radians).
    pub emergency_turn: f64,
    /// How long the convoy holds the emergency turn (s).
    pub emergency_time: f64,
    /// Escorts weave on station at no less than this (m/s). *Historical*: at least 12 kn
    /// (\[ASW\]).
    pub escort_min_speed: f64,
    /// ... and at least this much faster than the convoy (m/s). *Historical*: convoy speed
    /// + 2 kn (\[ASW\]).
    pub escort_extra: f64,
    /// Length of one leg of an escort's weave (s). *Historical*: 15-17 course changes in a
    /// plan of about 57 minutes (\[ASW\]).
    pub weave_leg: f64,
    /// Escorts weave only this close to their station; farther off they steer straight
    /// for it (m).
    pub weave_distance: f64,
    /// Ships torpedoed within [`ConvoyConfig::loss_window`] that make a convoy without
    /// escorts scatter.
    pub scatter_losses: usize,
    /// See `scatter_losses` (s).
    pub loss_window: f64,
    /// A hostile surface warship seen this close makes the convoy scatter (m).
    /// *Historical*: convoys scattered from surface raiders (HX 84 in 1940, PQ 17 in 1942;
    /// `notes/history/capital-ships.md`, `campaign-timeline.md`).
    pub raider_range: f64,
    /// The guide slows when the merchants lag: at this mean lag it stops (m).
    pub catch_up: f64,
}

impl Default for ConvoyConfig {
    fn default() -> Self {
        Self {
            station_time: 180.0,
            max_correction: 2.0 * KNOT,
            rejoin_distance: 2500.0,
            speed_margin: 1.0 * KNOT,
            wheel_extra: 1.5 * KNOT,
            zigzag_speed: 12.0 * KNOT,
            straggle_distance: 1500.0,
            straggle_time: 600.0,
            emergency_turn: 45f64.to_radians(),
            emergency_time: 1800.0,
            escort_min_speed: 12.0 * KNOT,
            escort_extra: 2.0 * KNOT,
            weave_leg: 210.0,
            weave_distance: 1000.0,
            scatter_losses: 3,
            loss_window: 3600.0,
            raider_range: 15_000.0,
            catch_up: 3000.0,
        }
    }
}

/// Identity of a convoy (index in the convoy table).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
pub struct ConvoyId(pub u32);

/// Where a member is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum MemberState {
    /// Keeping (or regaining) its station; the convoy steers it.
    OnStation,
    /// Fell behind: on its own on the convoy's route (its helmsman steers).
    Straggling,
    /// The convoy scattered: on its own scatter course.
    Scattered,
    /// Sunk or removed.
    Lost,
}

/// What a convoy is doing.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Reaction {
    /// On its route (zig-zagging if fast enough).
    Steady,
    /// Turned together away from an attack until `until`.
    EmergencyTurn {
        /// The turn (radians, + = starboard).
        offset: f64,
        /// When it ends.
        until: Tick,
    },
    /// Scattered: every ship on its own.
    Scattered,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Member {
    unit: UnitId,
    /// Station: metres to starboard (x) and ahead (y) of the guide.
    station: DVec2,
    merchant: bool,
    state: MemberState,
    /// Since when and by how much it has been behind its station.
    behind: Option<(Tick, f64)>,
    last_course: Option<f64>,
    last_speed: Option<f64>,
    /// The escort AI had the unit last tick.
    hunted: bool,
}

/// A screen escort sweeping out from her station (`drive`, `asw::doctrine::Screen::Station`):
/// the point she runs to and since when.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(crate) struct Sweep {
    unit: UnitId,
    to: DVec3,
    since: Tick,
}

impl Default for Sweep {
    fn default() -> Self {
        Self {
            unit: UnitId(0),
            to: DVec3::ZERO,
            since: Tick(0),
        }
    }
}

/// One convoy (or formation).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Convoy {
    id: ConvoyId,
    leader: UnitId,
    members: Vec<Member>,
    route: Vec<Waypoint>,
    end: PathEnd,
    arrival_radius: f64,
    next: usize,
    finished: bool,
    leg_speed: f64,
    guide: DVec3,
    velocity: DVec3,
    axis: f64,
    zigzag: Option<ZigZag>,
    started: Tick,
    /// Seconds the formation had been under way when it formed (a campaign group that set
    /// out before it came into play): the zig-zag clock starts there ([`set_under_way`]).
    under_way: f64,
    reaction: Reaction,
    hits: Vec<Tick>,
    date: u32,
    /// Fastest speed of advance: the slowest ship's speed at forming less the margin
    /// (a ship slowed later by damage falls behind and straggles).
    pace_limit: f64,
}

/// Whether a ship behind its station by `along` metres (negative: ahead) at `tick`, with
/// `behind` its record (since when, by how much), is a straggler; returns the new record.
pub fn straggling(
    cfg: &ConvoyConfig,
    behind: Option<(Tick, f64)>,
    along: f64,
    tick: Tick,
) -> (Option<(Tick, f64)>, bool) {
    if along <= cfg.straggle_distance {
        return (None, false);
    }
    let (since, at) = behind.unwrap_or((tick, along));
    if (tick.0.saturating_sub(since.0)) as f64 * DT < cfg.straggle_time {
        return (Some((since, at)), false);
    }
    if along >= 0.9 * at {
        (Some((since, at)), true)
    } else {
        // Closing: watch again from here.
        (Some((tick, along)), false)
    }
}

/// A convoy for tests, the map and the HUD.
#[derive(Debug, Clone, PartialEq)]
pub struct ConvoyView {
    /// Identity.
    pub id: ConvoyId,
    /// Guide point (mission frame).
    pub position: DVec3,
    /// Formation axis: the base course (compass radians).
    pub course: f64,
    /// Course actually steered (base course + zig-zag or emergency turn).
    pub heading: f64,
    /// Speed of advance (m/s).
    pub speed: f64,
    /// What it is doing.
    pub reaction: Reaction,
    /// It zig-zags.
    pub zigzag: bool,
    /// Members keeping station (merchants, escorts).
    pub on_station: (usize, usize),
    /// Stragglers.
    pub stragglers: usize,
    /// Torpedo hits so far.
    pub hits: usize,
}

/// The convoy table (`SimState::convoy`).
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct ConvoyState {
    /// Constants.
    pub config: ConvoyConfig,
    convoys: Vec<Convoy>,
    /// (convoy, member) of every unit.
    member_of: Vec<Option<(u32, u32)>>,
    /// The screen escorts sweeping out from their stations (`drive`).
    sweeps: Vec<Sweep>,
}

impl ConvoyState {
    fn member(&self, id: UnitId) -> Option<(&Convoy, &Member)> {
        let (c, m) = (*self.member_of.get(id.index())?)?;
        let convoy = self.convoys.get(c as usize)?;
        Some((convoy, convoy.members.get(m as usize)?))
    }

    /// True while the convoy, not a helmsman, steers the unit (it keeps station).
    pub fn steers(&self, id: UnitId) -> bool {
        self.member(id).is_some_and(|(c, m)| {
            m.state == MemberState::OnStation && c.reaction != Reaction::Scattered
        })
    }

    /// The convoy a unit belongs (or belonged) to.
    pub fn convoy_of(&self, id: UnitId) -> Option<ConvoyId> {
        self.member(id).map(|(c, _)| c.id)
    }

    /// A member's state.
    pub fn member_state(&self, id: UnitId) -> Option<MemberState> {
        self.member(id).map(|(_, m)| m.state)
    }

    /// Where the unit's station is now (mission frame), while it keeps one.
    pub fn station_position(&self, id: UnitId) -> Option<DVec3> {
        self.member(id)
            .filter(|(c, m)| m.state == MemberState::OnStation && c.reaction != Reaction::Scattered)
            .map(|(c, m)| c.station_point(m.station))
    }

    /// Whether a convoy's route has ended (its last waypoint passed; `Hold` or `Stop`).
    pub fn route_finished(&self, id: ConvoyId) -> bool {
        self.convoys.get(id.0 as usize).is_some_and(|c| c.finished)
    }

    /// The units of a convoy keeping station.
    pub fn members(&self, id: ConvoyId) -> Vec<UnitId> {
        self.convoys.get(id.0 as usize).map_or(Vec::new(), |c| {
            c.members
                .iter()
                .filter(|m| m.state == MemberState::OnStation)
                .map(|m| m.unit)
                .collect()
        })
    }

    /// The point a screen escort is sweeping out to, while she is (`drive`; the debug view
    /// and tests).
    pub fn sweep_point(&self, id: UnitId) -> Option<DVec3> {
        self.sweeps.iter().find(|s| s.unit == id).map(|s| s.to)
    }

    /// The ship that leads a convoy (the escort AI's group leader): the ship it formed on,
    /// and once she is sunk or has left the formation the member the lead passed to
    /// ([`pass_lead`]).
    pub fn leader(&self, id: ConvoyId) -> Option<UnitId> {
        self.convoys.get(id.0 as usize).map(|c| c.leader)
    }

    /// Convoy `id`'s acting leader: its leader while she is `fit`, else the member who would
    /// take her lead ([`next_leader`], the same rule as the handover); `None` when no one
    /// may (the escorts' group leader, `asw::escort::share`).
    pub(crate) fn acting_leader(
        &self,
        id: ConvoyId,
        fit: impl Fn(UnitId) -> bool,
    ) -> Option<UnitId> {
        let c = self.convoys.get(id.0 as usize)?;
        if fit(c.leader) {
            return Some(c.leader);
        }
        next_leader(c, fit)
    }

    /// Makes the convoy give member `id` her course and speed again on its next orders
    /// (her helm was someone else's meanwhile: a torpedo dodge, `ai::dodge_orders`).
    pub(crate) fn reorder(&mut self, id: UnitId) {
        let Some((c, m)) = self.member_of.get(id.index()).copied().flatten() else {
            return;
        };
        if let Some(m) = self
            .convoys
            .get_mut(c as usize)
            .and_then(|c| c.members.get_mut(m as usize))
        {
            m.last_course = None;
            m.last_speed = None;
        }
    }

    /// How many convoys there are (formed so far; ids `0..count`).
    pub fn count(&self) -> usize {
        self.convoys.len()
    }

    /// True when every member keeping station is within `tolerance` metres of its
    /// station (horizontally).
    pub fn settled(&self, id: ConvoyId, tolerance: f64, bodies: &[crate::state::Body]) -> bool {
        self.convoys.get(id.0 as usize).is_some_and(|c| {
            c.members
                .iter()
                .filter(|m| m.state == MemberState::OnStation)
                .all(|m| {
                    let p = flat(bodies[m.unit.index()].position);
                    (c.station_point(m.station) - p).length() <= tolerance
                })
        })
    }

    /// Frees the formations whose every member `released` names (released for good,
    /// `SimState::release_spent`): their members, route, zig-zag and hit times go, and so
    /// does the members' index entry (no unit is a member of it any more). The convoy's id
    /// and its guide stay; nothing steers or reacts with it again (only live members keep
    /// station, are hit or count). A campaign patrol forms a convoy for every group that
    /// enters, so the table kept every route it ever had.
    pub(crate) fn release_done(&mut self, released: impl Fn(UnitId) -> bool) {
        for c in &mut self.convoys {
            if c.members.is_empty() || !c.members.iter().all(|m| released(m.unit)) {
                continue;
            }
            for m in &c.members {
                if let Some(slot) = self.member_of.get_mut(m.unit.index())
                    && slot.is_some_and(|(ci, _)| ci == c.id.0)
                {
                    *slot = None;
                }
            }
            c.members = Vec::new();
            c.route = Vec::new();
            c.zigzag = None;
            c.hits = Vec::new();
        }
        self.sweeps.retain(|s| !released(s.unit));
    }

    /// Every convoy.
    pub fn views(&self) -> Vec<ConvoyView> {
        self.convoys.iter().map(Convoy::view).collect()
    }

    /// The waypoints a convoy still has ahead, in order (the debug view's planned course,
    /// `crate::debug_view`; empty once its route has ended).
    pub fn route_ahead(&self, id: ConvoyId) -> Vec<DVec3> {
        self.convoys.get(id.0 as usize).map_or(Vec::new(), |c| {
            if c.finished {
                return Vec::new();
            }
            c.route.iter().skip(c.next).map(|w| w.position).collect()
        })
    }

    /// The number of waypoints of convoy `id`'s route and the index of the one it steers for
    /// (its length once the route has ended).
    pub fn route_progress(&self, id: ConvoyId) -> Option<(usize, usize)> {
        self.convoys.get(id.0 as usize).map(|c| {
            (
                c.route.len(),
                if c.finished { c.route.len() } else { c.next },
            )
        })
    }

    /// Settles the jump at waypoint `index` of convoy `id`'s route while the waypoint still
    /// lies ahead: taken for sure (`take`) or never, whatever the roll (a campaign convoy
    /// rerouted after an attack). False when it has no jump there or has passed it.
    pub fn settle_jump(&mut self, id: ConvoyId, index: usize, take: bool) -> bool {
        let Some(c) = self.convoys.get_mut(id.0 as usize) else {
            return false;
        };
        if c.finished || index < c.next {
            return false;
        }
        match c.route.get_mut(index).and_then(|w| w.jump.as_mut()) {
            Some(j) => {
                j.probability = if take { 100 } else { 0 };
                true
            }
            None => false,
        }
    }

    /// One convoy.
    pub fn view(&self, id: ConvoyId) -> Option<ConvoyView> {
        self.convoys.get(id.0 as usize).map(Convoy::view)
    }
}

fn right(course: f64) -> DVec3 {
    DVec3::new(course.cos(), 0.0, course.sin())
}

fn flat(d: DVec3) -> DVec3 {
    DVec3::new(d.x, 0.0, d.z)
}

impl Convoy {
    fn station_point(&self, station: DVec2) -> DVec3 {
        self.guide + right(self.axis) * station.x + heading_vector(self.axis) * station.y
    }

    fn offset(&self, tick: Tick) -> f64 {
        match self.reaction {
            Reaction::EmergencyTurn { offset, .. } => offset,
            Reaction::Scattered => 0.0,
            Reaction::Steady => self.zigzag.as_ref().map_or(0.0, |z| {
                z.offset_at(tick.0.saturating_sub(self.started.0) as f64 * DT + self.under_way)
            }),
        }
    }

    fn view(&self) -> ConvoyView {
        let count = |merchant: bool| {
            self.members
                .iter()
                .filter(|m| m.merchant == merchant && m.state == MemberState::OnStation)
                .count()
        };
        let speed = self.velocity.length();
        ConvoyView {
            id: self.id,
            position: self.guide,
            course: self.axis,
            heading: if speed > 0.0 {
                bearing_of(self.velocity)
            } else {
                self.axis
            },
            speed,
            reaction: self.reaction,
            zigzag: self.zigzag.is_some(),
            on_station: (count(true), count(false)),
            stragglers: self
                .members
                .iter()
                .filter(|m| m.state == MemberState::Straggling)
                .count(),
            hits: self.hits.len(),
        }
    }

    /// The rest of the route from the guide on, shifted by a station, for a ship leaving
    /// the formation.
    fn route_for(&self, station: DVec2, speed: f64) -> Route {
        let shift = right(self.axis) * station.x + heading_vector(self.axis) * station.y;
        let points: Vec<Waypoint> = if self.finished {
            Vec::new()
        } else {
            self.route[self.next.min(self.route.len())..]
                .iter()
                .map(|w| Waypoint {
                    position: w.position + shift,
                    speed: w.speed,
                    jump: None,
                })
                .collect()
        };
        let mut route = Route::new(points, speed);
        route.end = PathEnd::Hold;
        route
    }
}

/// The convoy zig-zag plan *(guess: ±25° legs of 10 minutes with 5 minutes on the base
/// course between them)*; only for convoys at [`ConvoyConfig::zigzag_speed`] or faster.
pub fn convoy_zigzag() -> ZigZag {
    let a = 25f64.to_radians();
    ZigZag {
        legs: vec![
            ZigLeg {
                offset: a,
                seconds: 600.0,
            },
            ZigLeg {
                offset: 0.0,
                seconds: 300.0,
            },
            ZigLeg {
                offset: -a,
                seconds: 600.0,
            },
            ZigLeg {
                offset: 0.0,
                seconds: 300.0,
            },
        ],
    }
}

fn max_speed(state: &SimState, id: UnitId) -> f64 {
    match &state.class_of(id).params {
        ClassParams::Ship(p) => p.max_speed(),
        ClassParams::Submarine(p) => p.ship.max_speed(),
        _ => 0.0,
    }
}

/// Share of its class's flank speed a member can make now: what flooding leaves
/// (`DamageState::speed_factor`, as the physics applies it to the engines). A speed order
/// is a share of the undamaged flank speed, so a ship at share `s` makes `s` times the
/// speed it is ordered. Planned with the class's flank speed and ordered as planned, a
/// flooded escort was given weave legs it could not make and sat at `rejoin_distance`
/// for ever.
fn speed_share(state: &SimState, id: UnitId) -> f64 {
    state.damage.speed_factor(id).clamp(0.05, 1.0)
}

fn is_merchant(state: &SimState, id: UnitId) -> bool {
    matches!(&state.class_of(id).params, ClassParams::Ship(p) if p.is_merchant())
}

/// True for members the escort AI may take away (they carry launchers or a sonar).
fn is_escort(state: &SimState, id: UnitId) -> bool {
    !state.asw.launchers(id).is_empty() || state.sensors.acoustic.sonar_set(id).is_some()
}

/// Makes a formation of `ids` (ships only; at least two) around `leader`, whose route
/// (its helmsman's) the convoy follows; stations are the members' present offsets from
/// the leader in its heading's frame. `date` (`YYYYMMDD`) is kept with the formation and
/// saved; no rule reads it.
/// Returns `None` (and changes nothing) for fewer than two ships.
pub fn form(state: &mut SimState, ids: &[UnitId], leader: UnitId, date: u32) -> Option<ConvoyId> {
    let ships: Vec<UnitId> = ids
        .iter()
        .copied()
        .filter(|&id| {
            state
                .units
                .get(id.index())
                .is_some_and(|u| u.alive && !u.player && u.kind == UnitKind::Ship)
        })
        .collect();
    if ships.len() < 2 || !ships.contains(&leader) {
        return None;
    }
    let lb = state.bodies[leader.index()];
    let (axis, origin) = (lb.heading, flat(lb.position));
    let (route, end, radius, speed) = match state.ai.helmsman(leader) {
        Some(h) => (
            h.route.waypoints[h.next.min(h.route.waypoints.len())..].to_vec(),
            h.route.end,
            h.route.arrival_radius,
            h.leg_speed,
        ),
        None => (
            Vec::new(),
            PathEnd::Hold,
            crate::ai::DEFAULT_ARRIVAL_RADIUS,
            lb.speed,
        ),
    };
    let id = ConvoyId(state.convoy.convoys.len() as u32);
    let any_merchant = ships.iter().any(|&u| is_merchant(state, u));
    let slowest = ships
        .iter()
        .filter(|&&u| is_merchant(state, u) || !any_merchant)
        .map(|&u| max_speed(state, u))
        .fold(f64::INFINITY, f64::min);
    let pace_limit = (slowest - state.convoy.config.speed_margin).max(0.0);
    let members: Vec<Member> = ships
        .iter()
        .map(|&u| {
            let d = flat(state.bodies[u.index()].position) - origin;
            Member {
                unit: u,
                station: DVec2::new(d.dot(right(axis)), d.dot(heading_vector(axis))),
                merchant: is_merchant(state, u),
                state: MemberState::OnStation,
                behind: None,
                last_course: None,
                last_speed: None,
                hunted: false,
            }
        })
        .collect();
    let n = state.units.len();
    let cs = &mut state.convoy;
    if cs.member_of.len() < n {
        cs.member_of.resize(n, None);
    }
    for (k, m) in members.iter().enumerate() {
        cs.member_of[m.unit.index()] = Some((id.0, k as u32));
    }
    cs.convoys.push(Convoy {
        id,
        leader,
        members,
        route,
        end,
        arrival_radius: radius.max(1.0),
        next: 0,
        finished: false,
        leg_speed: speed,
        guide: origin,
        velocity: heading_vector(axis) * speed,
        axis,
        zigzag: None,
        started: state.tick,
        under_way: 0.0,
        reaction: Reaction::Steady,
        hits: Vec::new(),
        date,
        pace_limit,
    });
    tracing::debug!(convoy = id.0, ships = ships.len(), "formation formed");
    Some(id)
}

/// A member farther than this from her convoy's leader leaves the formation (m).
/// *Reference.*
pub const LEAVE_DISTANCE: f64 = 25_000.0;

/// Takes ship `id` out of her formation for good (her first damage, `ai::alarm`; too far
/// from the leader, [`update`]): she drops her station and sails on alone on the rest of
/// the convoy's route, shifted by her station, at its leg speed, as a straggler does
/// (*reference*); the lead passes on if she led ([`pass_lead`]). Nothing happens to a
/// ship that is no member keeping station or whose convoy has scattered. Returns whether
/// she left.
pub fn leave(state: &mut SimState, id: UnitId, events: &mut Vec<SimEvent>) -> bool {
    let Some((ci, k)) = state.convoy.member_of.get(id.index()).copied().flatten() else {
        return false;
    };
    let keeps_station = state.convoy.convoys.get(ci as usize).is_some_and(|c| {
        c.reaction != Reaction::Scattered
            && c.members
                .get(k as usize)
                .is_some_and(|m| m.unit == id && m.state == MemberState::OnStation)
    });
    if !keeps_station {
        return false;
    }
    // On her own from here: a group comes back to full detail first.
    crate::detail::ungroup(state, ConvoyId(ci));
    let tick = state.tick;
    let (units, damage) = (&state.units, &state.damage);
    let c = &mut state.convoy.convoys[ci as usize];
    let m = &mut c.members[k as usize];
    m.state = MemberState::Straggling;
    m.behind = None;
    let station = m.station;
    let route = c.route_for(station, c.leg_speed);
    let convoy = c.id;
    pass_lead(c, |u| may_lead(units, damage, u));
    state.convoy.sweeps.retain(|s| s.unit != id);
    state.ai.set_route(id, route);
    tracing::debug!(convoy = convoy.0, unit = id.0, "left the formation");
    events.push(SimEvent {
        tick,
        kind: SimEventKind::ConvoyStraggler { convoy, unit: id },
    });
    true
}

/// Takes every live ship damaged this tick (the `Damaged` events from `events[first]` on,
/// after the damage) out of her formation ([`leave`], *reference*: her first damage; a
/// later one finds her gone already). Damage is real damage, the meaning the escort AI and
/// the lead share: water in her, a wrecked rudder, screw or engine room
/// (`DamageState::ship_damaged`), or hit points lost; a hit her armour stopped is none.
pub fn leave_damaged(state: &mut SimState, first: usize, events: &mut Vec<SimEvent>) {
    let mut k = first;
    while k < events.len() {
        if let SimEventKind::Damaged { unit, .. } = events[k].kind
            && state
                .units
                .get(unit.index())
                .is_some_and(|u| u.alive && u.kind == UnitKind::Ship)
            && (state.damage.ship_damaged(unit) || state.damage.integrity(unit) < 1.0)
        {
            leave(state, unit, events);
        }
        k += 1;
    }
}

/// Whether unit `u` may lead a convoy: alive and not damaged (`DamageState::ship_damaged`,
/// the meaning the escort AI's group leader shares, `asw::escort::share`).
pub(crate) fn may_lead(
    units: &[crate::state::UnitInfo],
    damage: &crate::damage::DamageState,
    u: UnitId,
) -> bool {
    units.get(u.index()).is_some_and(|i| i.alive) && !damage.ship_damaged(u)
}

/// Passes convoy `c`'s lead on when its leader is sunk, damaged (`fit` false) or no longer
/// keeps station: to [`next_leader`]. With no one to take it the lead stays.
fn pass_lead(c: &mut Convoy, fit: impl Fn(UnitId) -> bool) {
    let leads = c
        .members
        .iter()
        .any(|m| m.unit == c.leader && m.state == MemberState::OnStation)
        && fit(c.leader);
    if leads {
        return;
    }
    if let Some(next) = next_leader(c, fit) {
        tracing::debug!(convoy = c.id.0, leader = next.0, "the lead passes on");
        c.leader = next;
    }
}

/// Who takes convoy `c`'s lead: the first member on station that is `fit` and no merchant,
/// else the first fit merchant on station (*ours*: a warship leads the escorts' group while
/// one is left; the lead never goes to a ship outside the formation).
pub(crate) fn next_leader(c: &Convoy, fit: impl Fn(UnitId) -> bool) -> Option<UnitId> {
    let on = |m: &&Member| m.state == MemberState::OnStation && fit(m.unit);
    c.members
        .iter()
        .filter(on)
        .find(|m| !m.merchant)
        .or_else(|| c.members.iter().find(on))
        .map(|m| m.unit)
}

/// Whether convoy `id` is alerted (an escort hunts, or a torpedo hit within the alarm
/// window; `drive::alerted`).
pub fn is_alerted(state: &SimState, id: ConvoyId) -> bool {
    let ci = id.0 as usize;
    let Some(c) = state.convoy.convoys.get(ci) else {
        return false;
    };
    let live: Vec<(usize, UnitId, bool)> = c
        .members
        .iter()
        .enumerate()
        .filter(|(_, m)| m.state == MemberState::OnStation)
        .map(|(k, m)| (k, m.unit, m.merchant))
        .collect();
    alerted(state, ci, &live)
}

/// Sets how long convoy `id` has been under way (seconds) when it formed: a campaign group
/// that set out before it came into play keeps the zig-zag phase of its age
/// (`documentation/campaign/layers.md`, "Head start").
pub fn set_under_way(state: &mut SimState, id: ConvoyId, seconds: f64) {
    if let Some(c) = state.convoy.convoys.get_mut(id.0 as usize) {
        c.under_way = seconds.max(0.0);
    }
}

/// Whether convoy `id` may run as a group (`detail`): on its route (not scattered), not
/// alerted, no escort away hunting.
pub fn may_group(state: &SimState, id: ConvoyId) -> bool {
    state
        .convoy
        .convoys
        .get(id.0 as usize)
        .is_some_and(|c| c.reaction != Reaction::Scattered && !c.members.iter().any(|m| m.hunted))
        && !is_alerted(state, id)
}

/// The course the formation steers now and its speed: the guide's velocity, or the axis
/// with the zig-zag's or turn's offset when it stands still.
fn formation_motion(c: &Convoy, tick: Tick) -> (f64, f64) {
    let speed = c.velocity.length();
    let course = if speed > 0.05 {
        bearing_of(c.velocity)
    } else {
        (c.axis + c.offset(tick)).rem_euclid(std::f64::consts::TAU)
    };
    (course, speed)
}

/// Starts running convoy `id` as a group (`detail`): every member on station is placed
/// on its station at the formation's course and speed; the members' last orders,
/// straggling records and screen sweeps are cleared.
pub fn enter_group(state: &mut SimState, id: ConvoyId) {
    let ci = id.0 as usize;
    if ci >= state.convoy.convoys.len() {
        return;
    }
    let tick = state.tick;
    {
        let sweeps = &mut state.convoy.sweeps;
        let c = &mut state.convoy.convoys[ci];
        let (course, speed) = formation_motion(c, tick);
        let points: Vec<(usize, DVec3)> = c
            .members
            .iter()
            .enumerate()
            .filter(|(_, m)| m.state == MemberState::OnStation)
            .map(|(k, m)| (k, c.station_point(m.station)))
            .collect();
        for (k, at) in points {
            let m = &mut c.members[k];
            m.behind = None;
            m.last_course = None;
            m.last_speed = None;
            sweeps.retain(|s| s.unit != m.unit);
            place(&mut state.bodies[m.unit.index()], at, course, speed);
        }
    }
}

/// Hands convoy `id`'s group back (`detail`): every member on station gets the engines
/// and helm for the formation's course and speed (`physics::settle`) where it stands, on
/// its station; returns them.
pub fn leave_group(state: &mut SimState, id: ConvoyId) -> Vec<UnitId> {
    let Some(c) = state.convoy.convoys.get(id.0 as usize) else {
        return Vec::new();
    };
    let (course, speed) = formation_motion(c, state.tick);
    let units: Vec<UnitId> = c
        .members
        .iter()
        .filter(|m| m.state == MemberState::OnStation)
        .map(|m| m.unit)
        .collect();
    for &u in &units {
        if state.units[u.index()].alive {
            crate::physics::settle(state, u, course, speed);
        }
    }
    units
}

fn place(body: &mut crate::state::Body, at: DVec3, course: f64, speed: f64) {
    body.position.x = at.x;
    body.position.z = at.z;
    body.heading = course;
    body.speed = speed;
    body.turn_rate = 0.0;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The station-keeping throttle (twoteam/behaviour_spec_two_team.md 1.13 (A), round 9):
    /// the speed difference plus 0.01 per metre behind her station, held within 0..1.
    #[test]
    fn station_throttle_follows_the_speed_and_place_errors() {
        let v = DVec3::new(0.0, 0.0, -4.0);
        // On station at the group's speed: no throttle of her own speed.
        assert_eq!(station_throttle(v, DVec3::ZERO, 4.0), 0.0);
        // 30 m behind, 0.5 m/s slow: 0.5 + 0.3.
        let t = station_throttle(v, DVec3::new(0.0, 0.0, -30.0), 3.5);
        assert!((t - 0.8).abs() < 1e-12, "{t}");
        // Ahead of her station or too fast: none; far behind: full.
        assert_eq!(station_throttle(v, DVec3::new(0.0, 0.0, 50.0), 4.0), 0.0);
        assert_eq!(station_throttle(v, DVec3::new(0.0, 0.0, -300.0), 0.0), 1.0);
        // A side offset is not along the path.
        assert_eq!(station_throttle(v, DVec3::new(80.0, 0.0, 0.0), 4.0), 0.0);
    }

    /// The lead passes to the first warship on station, else the first merchant on station;
    /// it stays with a leader on station, and with no one left on station.
    #[test]
    fn the_lead_passes_to_a_warship_on_station_first() {
        let member = |u: u32, merchant: bool, state: MemberState| Member {
            unit: UnitId(u),
            merchant,
            state,
            ..Member::default()
        };
        let mut c = Convoy {
            leader: UnitId(1),
            members: vec![
                member(1, true, MemberState::Straggling),
                member(2, true, MemberState::OnStation),
                member(3, false, MemberState::Lost),
                member(4, false, MemberState::OnStation),
            ],
            ..Convoy::default()
        };
        let all = |_: UnitId| true;
        pass_lead(&mut c, all);
        assert_eq!(c.leader, UnitId(4), "the warship on station");
        pass_lead(&mut c, all);
        assert_eq!(c.leader, UnitId(4), "she keeps it");
        // Sunk: the merchant on station.
        pass_lead(&mut c, |u| u != UnitId(4));
        assert_eq!(c.leader, UnitId(2));
        for m in &mut c.members {
            m.state = MemberState::Lost;
        }
        pass_lead(&mut c, all);
        assert_eq!(c.leader, UnitId(2), "no one to take it");
    }

    #[test]
    fn zigzag_clock_starts_at_the_age() {
        // A convoy that formed at tick 0 after 5 days and 7 minutes under way is 7 minutes
        // into its 30-minute plan (first leg 10 min at +25 degrees, then 5 min straight).
        let mut c = Convoy {
            zigzag: Some(convoy_zigzag()),
            under_way: 5.0 * 86_400.0 + 7.0 * 60.0,
            ..Convoy::default()
        };
        let plan = convoy_zigzag();
        assert_eq!(c.offset(Tick(0)), plan.offset_at(7.0 * 60.0));
        let five_min = Tick(5 * 60 * u64::from(crate::time::TICKS_PER_SECOND));
        assert_eq!(c.offset(five_min), plan.offset_at(12.0 * 60.0));
        assert_ne!(c.offset(five_min), c.offset(Tick(0)));
        c.under_way = 0.0;
        assert_eq!(c.offset(Tick(0)), plan.offset_at(0.0));
    }

    /// A settled jump ahead is taken for sure or never; one passed or missing stays.
    #[test]
    fn a_jump_ahead_settles_and_one_passed_does_not() {
        use crate::ai::Jump;
        let wp = |jump: Option<Jump>| Waypoint {
            jump,
            ..Waypoint::new(DVec3::ZERO, 4.0)
        };
        let half = Some(Jump {
            to: 3,
            probability: 50,
        });
        let mut table = ConvoyState {
            convoys: vec![Convoy {
                route: vec![wp(half), wp(None), wp(half), wp(None)],
                next: 1,
                ..Convoy::default()
            }],
            ..ConvoyState::default()
        };
        let id = ConvoyId(0);
        assert_eq!(table.route_progress(id), Some((4, 1)));
        assert!(table.settle_jump(id, 2, true));
        assert_eq!(table.convoys[0].route[2].jump.unwrap().probability, 100);
        assert!(table.settle_jump(id, 2, false));
        assert_eq!(table.convoys[0].route[2].jump.unwrap().probability, 0);
        assert!(!table.settle_jump(id, 0, true), "passed");
        assert_eq!(table.convoys[0].route[0].jump.unwrap().probability, 50);
        assert!(!table.settle_jump(id, 1, true), "no jump there");
        assert!(!table.settle_jump(ConvoyId(5), 2, true), "no such convoy");
    }
}
