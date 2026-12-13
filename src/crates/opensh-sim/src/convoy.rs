//! Convoys and other ship formations (owner: asw). Model, numbers and sources:
//! `documentation/simulation/convoys.md`, "Convoys".
//!
//! A mission or campaign group of ships whose members follow the command unit
//! (`mission::spawn_group`, `build_scenario`) becomes a [`Convoy`] ([`form`]): every
//! member keeps a station (metres to starboard and ahead) relative to a guide point that
//! runs the command unit's route at the convoy's speed of advance. Per tick ([`orders`],
//! after the helmsmen, before the escorts) the guide advances, wheels to a new leg, zig-zags
//! or turns away from an attack, and every member gets the course and speed that brings it
//! back to its station; screening escorts weave on theirs and sweep with their sonar. The
//! helmsman of a member is suspended while the convoy steers it (`ai`); the escort AI
//! (`asw`) takes an escort away to hunt and the convoy brings it back. After the tick's
//! weapons ([`update`]) a torpedoed convoy turns together away, a convoy facing a surface
//! raider (or left without escorts under heavy losses) scatters, and merchants that cannot
//! keep up fall out as stragglers on their own route.

mod save;

use glam::{DVec2, DVec3};
use opensh_core::angle::{angle_diff, heading_vector};

use crate::ai::{PathEnd, Route, Waypoint, ZigLeg, ZigZag, bearing_of};
use crate::command::{Command, Order};
use crate::event::{SimEvent, SimEventKind};
use crate::physics::KNOT;
use crate::state::{ClassParams, SimState, UnitId, UnitKind};
use crate::time::{DT, Tick};

/// Constants of the formation keeping. Every value is a guess unless marked.
#[derive(Debug, Clone, Copy, PartialEq)]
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
    /// useless below about 12 kn (`ship-hydrodynamics.md`, [ASW]).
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
    /// ([ASW]).
    pub escort_min_speed: f64,
    /// ... and at least this much faster than the convoy (m/s). *Historical*: convoy speed
    /// + 2 kn ([ASW]).
    pub escort_extra: f64,
    /// Length of one leg of an escort's weave (s). *Historical*: 15-17 course changes in a
    /// plan of about 57 minutes ([ASW]).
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ConvoyId(pub u32);

/// Where a member is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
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
#[derive(Debug, Clone, Copy, PartialEq)]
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

#[derive(Debug, Clone, PartialEq)]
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
    sonar_on: bool,
}

/// One convoy (or formation).
#[derive(Debug, Clone, PartialEq)]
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
#[derive(Debug, Clone, Default)]
pub struct ConvoyState {
    /// Constants.
    pub config: ConvoyConfig,
    convoys: Vec<Convoy>,
    /// (convoy, member) of every unit.
    member_of: Vec<Option<(u32, u32)>>,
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

    /// Every convoy.
    pub fn views(&self) -> Vec<ConvoyView> {
        self.convoys.iter().map(Convoy::view).collect()
    }

    /// One convoy.
    pub fn view(&self, id: ConvoyId) -> Option<ConvoyView> {
        self.convoys.get(id.0 as usize).map(Convoy::view)
    }
}

fn forward(course: f64) -> DVec3 {
    heading_vector(course)
}

fn right(course: f64) -> DVec3 {
    DVec3::new(course.cos(), 0.0, course.sin())
}

fn flat(d: DVec3) -> DVec3 {
    DVec3::new(d.x, 0.0, d.z)
}

impl Convoy {
    fn station_point(&self, station: DVec2) -> DVec3 {
        self.guide + right(self.axis) * station.x + forward(self.axis) * station.y
    }

    fn offset(&self, tick: Tick) -> f64 {
        match self.reaction {
            Reaction::EmergencyTurn { offset, .. } => offset,
            Reaction::Scattered => 0.0,
            Reaction::Steady => self.zigzag.as_ref().map_or(0.0, |z| {
                z.offset_at(tick.0.saturating_sub(self.started.0) as f64 * DT)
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
        let shift = right(self.axis) * station.x + forward(self.axis) * station.y;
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
/// the leader in its heading's frame. `date` (`YYYYMMDD`) dates the escorts' doctrine.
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
                station: DVec2::new(d.dot(right(axis)), d.dot(forward(axis))),
                merchant: is_merchant(state, u),
                state: MemberState::OnStation,
                behind: None,
                last_course: None,
                last_speed: None,
                hunted: false,
                sonar_on: false,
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
        velocity: forward(axis) * speed,
        axis,
        zigzag: None,
        started: state.tick,
        reaction: Reaction::Steady,
        hits: Vec::new(),
        date,
        pace_limit,
    });
    tracing::debug!(convoy = id.0, ships = ships.len(), "formation formed");
    Some(id)
}

/// Moves the guides and steers every member keeping station (after the helmsmen, before
/// the escorts).
pub fn orders(state: &mut SimState, orders: &mut Vec<Order>, events: &mut Vec<SimEvent>) {
    for ci in 0..state.convoy.convoys.len() {
        if state.convoy.convoys[ci].reaction == Reaction::Scattered {
            continue;
        }
        drive(state, ci, orders, events);
    }
}

fn drive(state: &mut SimState, ci: usize, orders: &mut Vec<Order>, events: &mut Vec<SimEvent>) {
    let tick = state.tick;
    let cfg = state.convoy.config;
    // Losses.
    for k in 0..state.convoy.convoys[ci].members.len() {
        let u = state.convoy.convoys[ci].members[k].unit;
        if !state.units[u.index()].alive {
            state.convoy.convoys[ci].members[k].state = MemberState::Lost;
        }
    }
    let live: Vec<(usize, UnitId, bool)> = state.convoy.convoys[ci]
        .members
        .iter()
        .enumerate()
        .filter(|(_, m)| m.state == MemberState::OnStation)
        .map(|(k, m)| (k, m.unit, m.merchant))
        .collect();
    if live.is_empty() {
        return;
    }
    let any_merchant = live.iter().any(|l| l.2);
    let seed = state.seed;
    let c = &mut state.convoy.convoys[ci];

    // Waypoints reached by the guide (jumps rolled like the helmsmen's).
    let count = c.route.len();
    for _ in 0..=count {
        if c.finished || c.next >= count {
            break;
        }
        let wp = c.route[c.next];
        let d = flat(wp.position) - c.guide;
        let dist = d.length();
        let abaft = angle_diff(bearing_of(d), c.axis).abs() > std::f64::consts::FRAC_PI_2;
        if dist > c.arrival_radius && !(abaft && dist < 4.0 * c.arrival_radius) {
            break;
        }
        if let Some(s) = wp.speed {
            c.leg_speed = s;
        }
        let jump = wp.jump.filter(|j| {
            j.to < count
                && crate::rng::unit_random(
                    seed,
                    tick,
                    c.leader,
                    crate::rng::Stream::ConvoyJump.salt() + c.next as u64,
                ) * 100.0
                    < f64::from(j.probability)
        });
        c.next = jump.map_or(c.next + 1, |j| j.to);
        if c.next >= count {
            match c.end {
                PathEnd::Loop if count > 0 => c.next = 0,
                PathEnd::Stop => {
                    c.finished = true;
                    c.leg_speed = 0.0;
                }
                _ => c.finished = true,
            }
        }
    }
    let base = if !c.finished && c.next < count {
        bearing_of(flat(c.route[c.next].position) - c.guide)
    } else {
        c.axis
    };
    // Wheel: the outermost merchant needs at most `wheel_extra` more speed.
    let reach = c
        .members
        .iter()
        .filter(|m| m.merchant || !any_merchant)
        .map(|m| m.station.length())
        .fold(500.0, f64::max);
    let rate = cfg.wheel_extra / reach;
    let turn = angle_diff(base, c.axis).clamp(-rate * DT, rate * DT);
    c.axis = (c.axis + turn).rem_euclid(std::f64::consts::TAU);

    // Speed of advance: the leg speed below the slowest ship, slowed while the
    // merchants lag.
    let soa = c.leg_speed.min(c.pace_limit).max(0.0);
    c.zigzag = (soa >= cfg.zigzag_speed - 1e-9).then(convoy_zigzag);
    if let Reaction::EmergencyTurn { until, .. } = c.reaction
        && tick >= until
    {
        c.reaction = Reaction::Steady;
    }
    let offset = c.offset(tick);
    let fwd = forward(c.axis);
    let (mut lag, mut n) = (0.0, 0.0);
    for m in c
        .members
        .iter()
        .filter(|m| m.state == MemberState::OnStation && (m.merchant || !any_merchant) && !m.hunted)
    {
        let p = flat(state.bodies[m.unit.index()].position);
        lag += (c.station_point(m.station) - p).dot(fwd).max(0.0);
        n += 1.0;
    }
    let lag = if n > 0.0 { lag / n } else { 0.0 };
    let pace = (1.0 - lag / cfg.catch_up).clamp(0.3, 1.0);
    c.velocity = forward(c.axis + offset) * soa * pace;
    c.guide += c.velocity * DT;

    // Members.
    let doctrine = crate::asw::doctrine::Doctrine::for_date(c.date);
    let (velocity, axis, started) = (c.velocity, c.axis, c.started);
    let convoy_id = c.id;
    let mut straggle = Vec::new();
    for (k, unit, merchant) in live {
        let body = state.bodies[unit.index()];
        let escort = !merchant && is_escort(state, unit);
        let hunting = state.asw.controls(unit);
        let flank = max_speed(state, unit);
        let share = speed_share(state, unit);
        // Courses and speeds are planned with the speed the ship can make now ...
        let top = flank * share;
        let c = &mut state.convoy.convoys[ci];
        let target = c.station_point(c.members[k].station);
        let m = &mut c.members[k];
        if hunting {
            m.hunted = true;
            continue;
        }
        if m.hunted {
            // Back from a hunt: give the orders again.
            m.hunted = false;
            m.last_course = None;
            m.last_speed = None;
            m.sonar_on = false;
        }
        let err = target - flat(body.position);
        let dist = err.length();
        let (course, speed) = if dist > cfg.rejoin_distance {
            let lead = dist / top.max(0.5);
            let aim = target + velocity * lead;
            (
                bearing_of(aim - flat(body.position)),
                if escort { 0.95 * top } else { top },
            )
        } else {
            let mut corr = err / cfg.station_time;
            // Escorts are fast: twice the correction.
            let limit = if escort { 2.0 } else { 1.0 } * cfg.max_correction;
            if corr.length() > limit {
                corr = corr.normalize() * limit;
            }
            let desired = velocity + corr;
            let d = desired.length();
            let c0 = if d > 0.05 {
                bearing_of(desired)
            } else {
                (axis + offset).rem_euclid(std::f64::consts::TAU)
            };
            if escort && dist <= cfg.weave_distance {
                // Weave about the station course: legs at ±θ whose run along it makes
                // good the wanted speed (weave speed: the wanted speed + `escort_extra`,
                // at least `escort_min_speed`, at most 90 % of flank). Farther off its
                // station an escort steers straight for it: the turns of a weave cost
                // speed, and an escort whose weave made good less than the convoy's speed
                // sat at `rejoin_distance` for ever, alternating between the run and the
                // weave.
                let ve = (d + cfg.escort_extra)
                    .max(cfg.escort_min_speed)
                    .min(0.9 * top)
                    .max(d.min(top))
                    // Legs no wider than 60°: slower when the station is slow (inside a
                    // wheel).
                    .min((2.0 * d).max(1.0));
                let theta = if ve > 0.1 {
                    (d / ve).clamp(-1.0, 1.0).acos()
                } else {
                    0.0
                };
                let leg_ticks = (cfg.weave_leg / DT).max(1.0) as u64;
                let phase = (tick.0.saturating_sub(started.0) / leg_ticks + k as u64) % 2;
                let sign = if phase == 0 { 1.0 } else { -1.0 };
                (c0 + sign * theta, ve)
            } else {
                (c0, d.min(top))
            }
        };
        if m.merchant {
            let (behind, out) = straggling(&cfg, m.behind, err.dot(forward(axis)), tick);
            m.behind = behind;
            if out {
                straggle.push(k);
                continue;
            }
        }
        let course = course.rem_euclid(std::f64::consts::TAU);
        if m.last_course
            .is_none_or(|c| angle_diff(course, c).abs() > 0.5f64.to_radians())
        {
            m.last_course = Some(course);
            orders.push(Order {
                unit,
                command: Command::Course(course),
            });
        }
        // ... and ordered as a share of the undamaged flank speed.
        let speed = (speed / share).min(flank);
        let speed = (speed / 0.05).round() * 0.05;
        if m.last_speed.is_none_or(|s| (s - speed).abs() > 0.06) {
            m.last_speed = Some(speed);
            orders.push(Order {
                unit,
                command: Command::Speed(speed),
            });
        }
        let ping = escort && doctrine.screen_pings;
        if ping && !m.sonar_on {
            m.sonar_on = true;
            state.sensors.acoustic.set_sonar_active(unit, true);
        }
    }
    for k in straggle {
        let c = &mut state.convoy.convoys[ci];
        let m = &mut c.members[k];
        m.state = MemberState::Straggling;
        let (unit, station) = (m.unit, m.station);
        let route = c.route_for(station, c.leg_speed);
        state.ai.set_route(unit, route);
        tracing::debug!(convoy = convoy_id.0, unit = unit.0, "straggler");
        events.push(SimEvent {
            tick,
            kind: SimEventKind::ConvoyStraggler {
                convoy: convoy_id,
                unit,
            },
        });
    }
}

/// Reactions to the tick's events (after weapons and the depth charges): emergency turns
/// and scatter orders.
pub fn update(state: &mut SimState, events: &mut Vec<SimEvent>) {
    let tick = state.tick;
    let cfg = state.convoy.config;
    let hits: Vec<UnitId> = events
        .iter()
        .filter(|e| e.tick == tick)
        .filter_map(|e| match e.kind {
            SimEventKind::TorpedoHit { target, .. } => Some(target),
            _ => None,
        })
        .collect();
    for target in hits {
        let Some((ci, k)) = state
            .convoy
            .member_of
            .get(target.index())
            .copied()
            .flatten()
        else {
            continue;
        };
        let c = &mut state.convoy.convoys[ci as usize];
        if c.reaction == Reaction::Scattered {
            continue;
        }
        c.hits.push(tick);
        // Turn away from the side that was hit (a hit on the starboard side of the
        // formation turns it to port).
        let station = c.members[k as usize].station;
        let offset = if station.x > 0.0 {
            -cfg.emergency_turn
        } else {
            cfg.emergency_turn
        };
        let until = Tick(tick.0 + (cfg.emergency_time / DT) as u64);
        let new_turn = !matches!(c.reaction, Reaction::EmergencyTurn { .. });
        let offset = match c.reaction {
            Reaction::EmergencyTurn { offset, .. } => offset,
            _ => offset,
        };
        c.reaction = Reaction::EmergencyTurn { offset, until };
        if new_turn {
            events.push(SimEvent {
                tick,
                kind: SimEventKind::ConvoyEmergencyTurn {
                    convoy: c.id,
                    offset,
                },
            });
        }
    }
    // Scatter checks, once a second.
    if !tick.0.is_multiple_of(20) {
        return;
    }
    for ci in 0..state.convoy.convoys.len() {
        if should_scatter(state, ci, &cfg) {
            scatter(state, ci, events);
        }
    }
}

fn should_scatter(state: &SimState, ci: usize, cfg: &ConvoyConfig) -> bool {
    let c = &state.convoy.convoys[ci];
    if c.reaction == Reaction::Scattered {
        return false;
    }
    let tick = state.tick;
    let on: Vec<UnitId> = c
        .members
        .iter()
        .filter(|m| m.state == MemberState::OnStation)
        .map(|m| m.unit)
        .collect();
    if !on.iter().any(|&u| is_merchant(state, u)) {
        return false;
    }
    let escorts = on
        .iter()
        .filter(|&&u| !is_merchant(state, u) && is_escort(state, u))
        .count();
    let recent = c
        .hits
        .iter()
        .filter(|t| (tick.0 - t.0) as f64 * DT <= cfg.loss_window)
        .count();
    if escorts == 0 && recent >= cfg.scatter_losses {
        return true;
    }
    // A hostile surface warship in sight.
    let side = state.units[c.leader.index()].side;
    on.iter().any(|&u| {
        state.ids().any(|t| {
            let info = &state.units[t.index()];
            info.alive
                && info.kind == UnitKind::Ship
                && crate::sensors::acoustic::hostile(side, info.side)
                && matches!(&state.class_of(t).params, ClassParams::Ship(p) if p.is_warship())
                && state.sensors.holds(u, t)
                && flat(state.bodies[t.index()].position - state.bodies[u.index()].position)
                    .length()
                    <= cfg.raider_range
        })
    })
}

/// Scatters a convoy: merchants fan out from the base course (−80° .. +80° by their
/// column, a guess) at full speed; escorts go on along the route.
fn scatter(state: &mut SimState, ci: usize, events: &mut Vec<SimEvent>) {
    let tick = state.tick;
    let c = &mut state.convoy.convoys[ci];
    c.reaction = Reaction::Scattered;
    let id = c.id;
    let axis = c.axis;
    let mut merchants: Vec<(UnitId, DVec2)> = c
        .members
        .iter()
        .filter(|m| m.state == MemberState::OnStation && m.merchant)
        .map(|m| (m.unit, m.station))
        .collect();
    merchants.sort_by(|a, b| a.1.x.total_cmp(&b.1.x));
    let others: Vec<(UnitId, DVec2)> = c
        .members
        .iter()
        .filter(|m| m.state == MemberState::OnStation && !m.merchant)
        .map(|m| (m.unit, m.station))
        .collect();
    let leg = c.leg_speed;
    let routes: Vec<(UnitId, Route)> = others
        .iter()
        .map(|&(u, s)| (u, c.route_for(s, leg)))
        .collect();
    for m in &mut c.members {
        if m.state == MemberState::OnStation {
            m.state = MemberState::Scattered;
        }
    }
    let n = merchants.len();
    for (i, (u, _)) in merchants.into_iter().enumerate() {
        let share = if n > 1 {
            i as f64 / (n - 1) as f64 * 2.0 - 1.0
        } else {
            0.0
        };
        let course = axis + share * 80f64.to_radians();
        let from = flat(state.bodies[u.index()].position);
        let top = max_speed(state, u);
        let mut route = Route::new(
            vec![Waypoint::new(from + forward(course) * 200_000.0, top)],
            top,
        );
        route.end = PathEnd::Hold;
        state.ai.set_route(u, route);
    }
    for (u, r) in routes {
        state.ai.set_route(u, r);
    }
    events.push(SimEvent {
        tick,
        kind: SimEventKind::ConvoyScattered { convoy: id },
    });
}
