//! Driving the convoys per tick ([`orders`]): losses, the guide's route, wheel and advance,
//! and each member's station course and orders, the screen's station keeping and sweeps out
//! (part of [`super`]).

use super::*;
use crate::asw::doctrine::{Screen, Tactics};
use crate::tunables::Tunable;

/// Moves the guides and steers every member keeping station (after the helmsmen, before
/// the escorts).
pub fn orders(state: &mut SimState, orders: &mut Vec<Order>, events: &mut Vec<SimEvent>) {
    let mut scratch = std::mem::take(&mut state.scratch.convoy);
    for ci in 0..state.convoy.convoys.len() {
        if state.convoy.convoys[ci].reaction == Reaction::Scattered {
            continue;
        }
        drive(state, ci, &mut scratch.live, orders, events);
    }
    state.scratch.convoy = scratch;
}

/// The convoys' per-tick buffer (`scratch`): one convoy's members on station.
#[derive(Default)]
pub(crate) struct ConvoyScratch {
    live: Vec<(usize, UnitId, bool)>,
}

/// Drives convoy `ci` (`live`: a buffer for its members on station).
pub(super) fn drive(
    state: &mut SimState,
    ci: usize,
    live: &mut Vec<(usize, UnitId, bool)>,
    orders: &mut Vec<Order>,
    events: &mut Vec<SimEvent>,
) {
    let tick = state.tick;
    let cfg = state.convoy.config;
    // Losses.
    for k in 0..state.convoy.convoys[ci].members.len() {
        let u = state.convoy.convoys[ci].members[k].unit;
        if !state.units[u.index()].alive {
            state.convoy.convoys[ci].members[k].state = MemberState::Lost;
        }
    }
    crate::scratch::refill(
        live,
        state.convoy.convoys[ci]
            .members
            .iter()
            .enumerate()
            .filter(|(_, m)| m.state == MemberState::OnStation)
            .map(|(k, m)| (k, m.unit, m.merchant)),
    );
    if live.is_empty() {
        return;
    }
    let any_merchant = live.iter().any(|l| l.2);
    let storm = storm_limit(state, live);
    let seed = state.seed;
    // The share of full throttle each member needs per m/s of the group's speed: a member
    // keeping station by the group's law holds that throttle only from a place error, so
    // she rides that far behind her station at the group's speed (`station_throttle`); an
    // escort keeps no such law (none), and one sweeping out is not counted at all.
    let (classes, units, damage) = (&state.classes, &state.units, &state.damage);
    let sweeps = &state.convoy.sweeps;
    let per_speed = |unit: UnitId, merchant: bool| {
        if sweeps.iter().any(|s| s.unit == unit) {
            return None;
        }
        let i = unit.index();
        let escort = !merchant
            && (!state.asw.launchers(unit).is_empty()
                || state.sensors.acoustic.sonar_set(unit).is_some());
        let flank = match &classes[units[i].class.0 as usize].params {
            ClassParams::Ship(p) => p.max_speed(),
            ClassParams::Submarine(p) => p.ship.max_speed(),
            _ => 0.0,
        } * damage.speed_factor(unit).clamp(0.05, 1.0);
        Some(if escort || flank <= 0.0 {
            0.0
        } else {
            1.0 / flank
        })
    };
    let c = &mut state.convoy.convoys[ci];
    follow_route(c, seed, tick);
    let offset = advance_guide(c, &cfg, &state.bodies, any_merchant, storm, tick, per_speed);
    // Out of play the formation runs as a group: the members ride their stations
    // (`detail`).
    if state.detail.grouped(c.id) {
        let (course, speed) = formation_motion(c, tick);
        for &(k, unit, _) in live.iter() {
            let at = c.station_point(c.members[k].station);
            place(&mut state.bodies[unit.index()], at, course, speed);
        }
        return;
    }

    // Members.
    let formation = Formation {
        velocity: c.velocity,
        axis: c.axis,
        offset,
        started: c.started,
        tick,
    };
    let convoy_id = c.id;
    let straggle = steer_members(state, ci, live, &formation, orders);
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

/// Waypoints reached by the guide (jumps rolled like the helmsmen's).
pub(super) fn follow_route(c: &mut Convoy, seed: u64, tick: Tick) {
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
}

/// The share of the convoy's speed of advance its ships keep in the wind: the smallest of
/// their wind cuts (`physics::heavy_weather`, GWX only; twoteam/behaviour_spec_two_team.md
/// 1.12 (A)), 1 without one. No sea slows a convoy otherwise (1.12).
pub(super) fn storm_limit(state: &SimState, live: &[(usize, UnitId, bool)]) -> f64 {
    live.iter()
        .filter_map(|&(_, u, _)| state.physics.storm_cap(u))
        .fold(1.0, f64::min)
}

/// Wheels the convoy's axis towards the next waypoint, sets the speed of advance (cut by
/// `storm`, [`storm_limit`]) and the zigzag, and moves the guide; returns the zigzag's
/// course offset this tick. `per_speed`: a member's throttle share per m/s of speed by the
/// group's law (0 for one without it; the guide's pace leaves out the place error it keeps;
/// `None` for one not counted, a screen escort sweeping out).
pub(super) fn advance_guide(
    c: &mut Convoy,
    cfg: &ConvoyConfig,
    bodies: &[crate::state::Body],
    any_merchant: bool,
    storm: f64,
    tick: Tick,
    per_speed: impl Fn(UnitId, bool) -> Option<f64>,
) -> f64 {
    // `storm`: the wind's cut of the order ([`storm_limit`]).
    let count = c.route.len();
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
    // merchants lag, cut by the wind as the ships' own orders.
    let soa = c.leg_speed.min(c.pace_limit).max(0.0);
    let soa = if (crate::physics::heavy_weather::ORDER_MIN
        ..=crate::physics::heavy_weather::ORDER_MAX)
        .contains(&soa)
    {
        soa * storm
    } else {
        soa
    };
    c.zigzag = (soa >= cfg.zigzag_speed - 1e-9).then(convoy_zigzag);
    if let Reaction::EmergencyTurn { until, .. } = c.reaction
        && tick >= until
    {
        c.reaction = Reaction::Steady;
    }
    let offset = c.offset(tick);
    let fwd = heading_vector(c.axis);
    let (mut lag, mut n) = (0.0, 0.0);
    for m in c
        .members
        .iter()
        .filter(|m| m.state == MemberState::OnStation && (m.merchant || !any_merchant) && !m.hunted)
    {
        let Some(per) = per_speed(m.unit, m.merchant) else {
            continue;
        };
        let p = flat(bodies[m.unit.index()].position);
        // A member keeping station by the group's throttle law rides behind her station by
        // the throttle the speed needs ÷ the law's gain per metre (twoteam/
        // behaviour_spec_two_team.md 1.13 (A), round 9): that is no lag (*ours*).
        let rides = (soa * per).min(1.0) / STATION_PLACE_GAIN;
        lag += ((c.station_point(m.station) - p).dot(fwd) - rides).max(0.0);
        n += 1.0;
    }
    let lag = if n > 0.0 { lag / n } else { 0.0 };
    let pace = (1.0 - lag / cfg.catch_up).clamp(0.3, 1.0);
    c.velocity = heading_vector(c.axis + offset) * soa * pace;
    c.guide += c.velocity * DT;
    offset
}

/// The convoy's motion this tick that the members keep station on.
pub(super) struct Formation {
    /// The guide's velocity, the convoy's axis and the zigzag's course offset.
    velocity: DVec3,
    axis: f64,
    offset: f64,
    /// When the convoy formed (the escorts' weave phase) and the current tick.
    started: Tick,
    tick: Tick,
}

/// Steers every member on station (course and speed orders; the screen by the escort
/// doctrine's screen row, [`Screen`]); returns the merchants that fall out as stragglers.
pub(super) fn steer_members(
    state: &mut SimState,
    ci: usize,
    live: &[(usize, UnitId, bool)],
    f: &Formation,
    orders: &mut Vec<Order>,
) -> Vec<usize> {
    let cfg = state.convoy.config;
    let (axis, tick, seed) = (f.axis, f.tick, state.seed);
    let mut straggle = Vec::new();
    let station_screen = Tactics::in_force(state).screen == Screen::Station;
    let ahead_share = state.tunables.get(Tunable::ConvoySweepAhead);
    let leader = state.convoy.convoys[ci].leader;
    // A sweep ends with its escort (sunk or gone) and under a doctrine that keeps none.
    {
        let units = &state.units;
        state.convoy.sweeps.retain(|s| {
            station_screen
                && units
                    .get(s.unit.index())
                    .is_some_and(|u| u.alive && !u.removed)
        });
    }
    // The formation's centre: the mean of its stations on station.
    let centre = {
        let c = &state.convoy.convoys[ci];
        let sum = live
            .iter()
            .fold(DVec2::ZERO, |a, &(k, ..)| a + c.members[k].station);
        c.station_point(sum / live.len().max(1) as f64)
    };
    for &(k, unit, merchant) in live {
        let body = state.bodies[unit.index()];
        let escort = !merchant && is_escort(state, unit);
        let hunting = state.asw.controls(unit);
        let dropped = crate::asw::dropped_out(state, unit);
        let flank = max_speed(state, unit);
        let share = speed_share(state, unit);
        // Courses and speeds are planned with the speed the ship can make now ...
        let top = flank * share;
        let target = {
            let c = &state.convoy.convoys[ci];
            c.station_point(c.members[k].station)
        };
        if hunting || dropped {
            state.convoy.sweeps.retain(|s| s.unit != unit);
        }
        let c = &mut state.convoy.convoys[ci];
        let m = &mut c.members[k];
        if hunting {
            m.hunted = true;
            continue;
        }
        // Out of the fight (twoteam/ai_escorts_spec_two_team.md 8.2 (A)): it leaves its
        // station and stops (`ai::update` stops a ship that dropped out).
        if dropped {
            straggle.push(k);
            continue;
        }
        if m.hunted {
            // Back from a hunt: give the orders again.
            m.hunted = false;
            m.last_course = None;
            m.last_speed = None;
        }
        let pos = flat(body.position);
        let err = target - pos;
        let (course, speed) = if escort && station_screen {
            let at = state.convoy.sweeps.iter().position(|s| s.unit == unit);
            let look = ScreenLook {
                station: target,
                centre,
                pos,
                top,
                velocity: f.velocity,
                axis: (f.axis + f.offset).rem_euclid(std::f64::consts::TAU),
                sweep: at.map(|i| state.convoy.sweeps[i]),
                // The formation's leader keeps no station of her own to leave.
                breaks: unit != leader && sweep_breaks(seed, tick, unit),
                roll: sweep_roll(seed, tick, unit),
                ahead_share,
                tick,
                unit,
            };
            let step = screen_steer(&look);
            match (step.sweep, at) {
                (Some(s), Some(i)) => state.convoy.sweeps[i] = s,
                (Some(s), None) => state.convoy.sweeps.push(s),
                (None, Some(i)) => {
                    state.convoy.sweeps.swap_remove(i);
                }
                (None, None) => {}
            }
            (step.course, step.speed)
        } else {
            // No longer a screen escort (her sets and launchers gone): no sweep.
            state.convoy.sweeps.retain(|s| s.unit != unit);
            station_course(&cfg, f, escort, target, pos, top, k)
        };
        let c = &mut state.convoy.convoys[ci];
        let m = &mut c.members[k];
        if m.merchant {
            let (behind, out) = straggling(&cfg, m.behind, err.dot(heading_vector(axis)), tick);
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
        // A merchant near her station keeps it by the group's throttle law; an escort
        // and a ship far off running for her station carry out an order
        // (twoteam/behaviour_spec_two_team.md 1.13 (A), round 9).
        if !escort && err.length() <= cfg.rejoin_distance {
            let law = station_throttle(f.velocity, err, body.speed);
            state
                .physics
                .set_speed_law(unit, crate::physics::SpeedLaw::Station(law));
        }
    }
    straggle
}

/// Throttle (0..1) per m/s of speed below the group's (twoteam/behaviour_spec_two_team.md
/// 1.13 (A), round 9).
pub const STATION_SPEED_GAIN: f64 = 1.0;
/// Throttle per metre her station lies ahead of her (1.13 (A), round 9).
pub const STATION_PLACE_GAIN: f64 = 0.01;

/// A group member's throttle keeping station (twoteam/behaviour_spec_two_team.md 1.13 (A),
/// round 9): [`STATION_SPEED_GAIN`] per m/s of her speed `speed` below the group's
/// (`velocity`, the formation's: our groups have no leading ship), plus
/// [`STATION_PLACE_GAIN`] per metre her station lies ahead of her along the group's path
/// (`err`, from her to her station), held between 0 and full, with no share for her own
/// speed. (A?: the spec's station is looked ahead along the leader's path by 200 s of his
/// speed, at most 300 m; *our reading* takes that look-ahead as her steering's, the place
/// error as her station's own.)
pub fn station_throttle(velocity: DVec3, err: DVec3, speed: f64) -> f64 {
    let lead = velocity.length();
    let ahead = if lead > 1e-6 {
        err.dot(velocity / lead)
    } else {
        0.0
    };
    (STATION_SPEED_GAIN * (lead - speed) + STATION_PLACE_GAIN * ahead).clamp(0.0, 1.0)
}

/// Whether convoy `ci` is alerted: one of its escorts hunts (the escort AI has it), or a
/// torpedo hit one of its ships within the data's lost-contact time (`Sim.cfg [AI
/// detection]`, stock 15 min). An alerted convoy is not run as a group out of play
/// (`may_group`). *Our choice*: which events alert the convoy and for how long
/// (`documentation/open-values.md`). The screen's sonars detect whether or not it is.
pub(super) fn alerted(state: &SimState, ci: usize, live: &[(usize, UnitId, bool)]) -> bool {
    if live.iter().any(|&(_, unit, _)| state.asw.controls(unit)) {
        return true;
    }
    let window = state.asw.config.lost_contact_time;
    let tick = state.tick;
    state.convoy.convoys[ci]
        .hits
        .iter()
        .any(|t| (tick.0.saturating_sub(t.0)) as f64 * DT <= window)
}

/// Course and speed (m/s) for member `k` at `pos` keeping its station point `target`
/// (`top`: the speed it can make now): far off, straight for where the station will be
/// (merchants beyond `rejoin_distance` at their top speed, escorts beyond `weave_distance`
/// at 95 % of theirs: an escort back from a hunt runs to its station instead of creeping
/// up on it at the station-keeping correction, *our choice*); near, the convoy's velocity
/// plus a correction, escorts weaving about the station course.
pub(super) fn station_course(
    cfg: &ConvoyConfig,
    f: &Formation,
    escort: bool,
    target: DVec3,
    pos: DVec3,
    top: f64,
    k: usize,
) -> (f64, f64) {
    let (velocity, axis, offset, started, tick) = (f.velocity, f.axis, f.offset, f.started, f.tick);
    let err = target - pos;
    let dist = err.length();
    let rejoin = if escort {
        cfg.weave_distance
    } else {
        cfg.rejoin_distance
    };
    if dist > rejoin {
        let lead = dist / top.max(0.5);
        let aim = target + velocity * lead;
        // An escort at 95 % of what it can make, yet never slower than the station
        // keeping's correction would close (a slow, damaged escort).
        let speed = if escort {
            (0.95 * top).max(top.min(velocity.length() + 2.0 * cfg.max_correction))
        } else {
            top
        };
        (bearing_of(aim - pos), speed)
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
    }
}

/// A screen escort steers for a point this many seconds of the formation's run ahead of
/// her station ... *Reference.*
pub const SCREEN_LEAD_TIME: f64 = 200.0;
/// ... at most this far ahead (m). *Reference.*
pub const SCREEN_LEAD_MAX: f64 = 300.0;
/// Farther than this from her station (m) she runs for it at full speed. *Reference.*
pub const SCREEN_RUN_DISTANCE: f64 = 300.0;
/// Her speed's correction per metre her station lies ahead of her, as a share of her top
/// speed: the station law's place gain ([`STATION_PLACE_GAIN`]) in speed. *Reference.*
pub const SCREEN_PLACE_GAIN: f64 = STATION_PLACE_GAIN;
/// Within this distance of her station (m) she may sweep out ... *Reference.*
pub const SWEEP_ON_STATION: f64 = 50.0;
/// A formation slower than this (m/s, about 1 kt) is at rest for its screen: an escort off
/// her station closes on it by the distance itself, not by how far it lies ahead (*ours*:
/// at rest no run of the formation brings her station to her).
pub const SCREEN_REST_SPEED: f64 = 0.5;
/// With the formation at rest an escort stops within this distance of her station (m;
/// *ours*: half the on-station distance, so she can still sweep from there).
pub const SCREEN_HOLD: f64 = 0.5 * SWEEP_ON_STATION;
/// ... on a seeded clock with this mean (s; a chance of 1/1200 per second). *Reference.*
pub const SWEEP_MEAN: f64 = 1200.0;
/// The sweep's point lies this far out from her station (m) ... *Reference.*
pub const SWEEP_OUT: f64 = 800.0;
/// ... times a share drawn evenly within these. *Reference.*
pub const SWEEP_SPREAD: (f64, f64) = (0.8, 1.2);
/// She runs there at the formation's speed plus this (m/s, about 5 kt). *Reference.*
pub const SWEEP_EXTRA: f64 = 2.575;
/// The point counts as reached within this distance (m); she then goes back to her
/// station. *Reference.*
pub const SWEEP_REACHED: f64 = 300.0;
/// A sweep that has not reached its point in this time (s) ends anyway, so a slowed escort
/// never runs after it for ever. *Ours.*
pub const SWEEP_LIMIT: f64 = 900.0;
/// The weight of the formation's course against the way out from its centre in a sweep's
/// direction: mostly out, partly ahead (the tunable `convoy.sweep_ahead_share`). *Guess.*
pub const SWEEP_AHEAD_SHARE: f64 = 0.5;
/// Salt of the sweep draws on the convoy stream (apart from the route jumps).
const SWEEP_SALT: u64 = 0x5357_4545_5000_0000;

/// One screen escort's look this tick for [`screen_steer`].
#[derive(Debug, Clone, Copy)]
pub(super) struct ScreenLook {
    /// Her station point and the formation's centre (mission frame, horizontal).
    pub(super) station: DVec3,
    pub(super) centre: DVec3,
    /// Where she is (horizontal) and the speed she can make now (m/s).
    pub(super) pos: DVec3,
    pub(super) top: f64,
    /// The formation's velocity and the course it steers (for a formation at rest).
    pub(super) velocity: DVec3,
    pub(super) axis: f64,
    /// Her sweep under way, if any.
    pub(super) sweep: Option<Sweep>,
    /// Her sweep clock runs out this tick ([`sweep_breaks`]; never for the leader).
    pub(super) breaks: bool,
    /// The draw (0..1) of a new sweep's distance ([`sweep_roll`]).
    pub(super) roll: f64,
    /// The weight of the formation's course against the way out from its centre in a
    /// sweep's direction (the tunable `convoy.sweep_ahead_share`).
    pub(super) ahead_share: f64,
    pub(super) tick: Tick,
    pub(super) unit: UnitId,
}

/// What [`screen_steer`] orders: course (compass radians), speed (m/s) and her sweep after
/// this tick.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct ScreenStep {
    pub(super) course: f64,
    pub(super) speed: f64,
    pub(super) sweep: Option<Sweep>,
}

/// A screen escort keeping station under the Faithful doctrine ([`Screen::Station`]):
/// - on a sweep, she runs for its point at the formation's speed + [`SWEEP_EXTRA`] (at most
///   her top speed) until within [`SWEEP_REACHED`] of it, or [`SWEEP_LIMIT`] has passed;
/// - else she steers for the point [`SCREEN_LEAD_TIME`] of the formation's run ahead of her
///   station (at most [`SCREEN_LEAD_MAX`]); farther than [`SCREEN_RUN_DISTANCE`] from her
///   station at her top speed, nearer at the formation's speed plus [`SCREEN_PLACE_GAIN`] of
///   her top speed per metre her station lies ahead of her; with the formation at rest
///   (slower than [`SCREEN_REST_SPEED`]) at least [`SCREEN_PLACE_GAIN`] of her top speed
///   per metre to her station, until within [`SCREEN_HOLD`] of it (so an escort abeam or
///   ahead of her station closes on it rather than wait for a run that never comes);
/// - within [`SWEEP_ON_STATION`] of her station, when her clock runs out, she starts a
///   sweep: [`SWEEP_OUT`] × a share within [`SWEEP_SPREAD`] from her station, along the
///   way out from the formation's centre plus `ahead_share` of its course (her station on
///   the centre: out to starboard).
pub(super) fn screen_steer(l: &ScreenLook) -> ScreenStep {
    let lead = l.velocity.length();
    let fwd = if lead > 1e-6 {
        l.velocity / lead
    } else {
        heading_vector(l.axis)
    };
    let top = l.top.max(0.0);
    let sweep = l.sweep.filter(|s| {
        flat(s.to - l.pos).length() > SWEEP_REACHED
            && (l.tick.0.saturating_sub(s.since.0)) as f64 * DT < SWEEP_LIMIT
    });
    let err = l.station - l.pos;
    let dist = err.length();
    let sweep = sweep.or_else(|| {
        (l.breaks && dist <= SWEEP_ON_STATION).then(|| {
            let out = flat(l.station - l.centre);
            let out = if out.length() > 1.0 {
                out.normalize()
            } else {
                right(l.axis)
            };
            let dir = (out + fwd * l.ahead_share.max(0.0))
                .try_normalize()
                .unwrap_or(out);
            let (lo, hi) = SWEEP_SPREAD;
            let reach = SWEEP_OUT * (lo + (hi - lo) * l.roll.clamp(0.0, 1.0));
            Sweep {
                unit: l.unit,
                to: l.station + dir * reach,
                since: l.tick,
            }
        })
    });
    if let Some(s) = sweep {
        return ScreenStep {
            course: bearing_of(s.to - l.pos),
            speed: (lead + SWEEP_EXTRA).min(top),
            sweep: Some(s),
        };
    }
    let aim = l.station + fwd * (lead * SCREEN_LEAD_TIME).min(SCREEN_LEAD_MAX);
    let course = if (aim - l.pos).length() > 1e-6 {
        bearing_of(aim - l.pos)
    } else {
        bearing_of(fwd)
    };
    let speed = if dist > SCREEN_RUN_DISTANCE {
        top
    } else {
        let along = lead + SCREEN_PLACE_GAIN * top * err.dot(fwd);
        let close = if lead < SCREEN_REST_SPEED && dist > SCREEN_HOLD {
            SCREEN_PLACE_GAIN * top * dist
        } else {
            0.0
        };
        along.max(close).clamp(0.0, top)
    };
    ScreenStep {
        course,
        speed,
        sweep: None,
    }
}

/// Whether screen escort `unit`'s sweep clock runs out at `tick`: a seeded draw with the
/// chance of one tick of a clock with mean [`SWEEP_MEAN`].
pub(super) fn sweep_breaks(seed: u64, tick: Tick, unit: UnitId) -> bool {
    let chance = 1.0 - (-DT / SWEEP_MEAN).exp();
    crate::rng::unit_random(
        seed,
        tick,
        unit,
        crate::rng::Stream::ConvoyJump.salt() + SWEEP_SALT,
    ) < chance
}

/// The draw (0..1) of the distance of a sweep `unit` starts at `tick`.
pub(super) fn sweep_roll(seed: u64, tick: Tick, unit: UnitId) -> f64 {
    crate::rng::unit_random(
        seed,
        tick,
        unit,
        crate::rng::Stream::ConvoyJump.salt() + SWEEP_SALT + 1,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The time to the first sweep of 400 escorts sitting on station averages the clock's
    /// 20 minutes.
    #[test]
    fn the_sweep_clock_averages_twenty_minutes() {
        let n = 400;
        let mut total = 0.0;
        for u in 0..n {
            let mut t = 0u64;
            while !sweep_breaks(11, Tick(t), UnitId(u)) {
                t += 1;
            }
            total += t as f64 * DT;
        }
        let mean = total / f64::from(n);
        // The mean of 400 exponential times: within about three standard errors (5 %).
        assert!((mean - SWEEP_MEAN).abs() < 0.15 * SWEEP_MEAN, "{mean}");
    }

    fn look() -> ScreenLook {
        ScreenLook {
            station: DVec3::new(1000.0, 0.0, -500.0),
            centre: DVec3::ZERO,
            pos: DVec3::new(1000.0, 0.0, -500.0),
            top: 16.0 * KNOT,
            velocity: DVec3::new(0.0, 0.0, -4.0),
            axis: 0.0,
            sweep: None,
            breaks: false,
            roll: 0.5,
            ahead_share: 0.5,
            tick: Tick(100),
            unit: UnitId(3),
        }
    }

    #[test]
    fn on_station_she_steers_ahead_and_trims_her_speed() {
        // Heading north at 4 m/s: the aim 300 m ahead of her station (200 s × 4 m/s capped).
        let s = screen_steer(&look());
        assert!(s.course.abs() < 1e-9 && s.sweep.is_none(), "{s:?}");
        assert!((s.speed - 4.0).abs() < 1e-9);
        // 20 m behind her station: faster by the place gain (100 m behind: her top speed);
        // 100 m to port: she turns in towards the aim.
        let behind = |m: f64| {
            screen_steer(&ScreenLook {
                pos: DVec3::new(1000.0, 0.0, -500.0 + m),
                ..look()
            })
            .speed
        };
        let gain = STATION_PLACE_GAIN * 16.0 * KNOT;
        assert!((behind(20.0) - (4.0 + gain * 20.0)).abs() < 1e-9);
        assert_eq!(behind(100.0), 16.0 * KNOT);
        assert_eq!(behind(-100.0), 0.0, "ahead of her station she slows");
        let port = screen_steer(&ScreenLook {
            pos: DVec3::new(900.0, 0.0, -500.0),
            ..look()
        });
        assert!(port.course > 0.0 && port.course < 0.5, "{}", port.course);
        // Far behind: full speed.
        let far = screen_steer(&ScreenLook {
            pos: DVec3::new(1000.0, 0.0, 500.0),
            ..look()
        });
        assert_eq!(far.speed, 16.0 * KNOT);
    }

    /// With the formation at rest an escort abeam or ahead of her station closes on it
    /// and stops near it; she never waits off station for a run that does not come.
    #[test]
    fn at_rest_an_escort_off_her_station_closes_on_it() {
        let at_rest = |pos: DVec3| {
            screen_steer(&ScreenLook {
                pos,
                velocity: DVec3::ZERO,
                ..look()
            })
        };
        let gain = STATION_PLACE_GAIN * 16.0 * KNOT;
        let station = look().station;
        // 60 m abeam: towards the station at the place gain.
        let pos = DVec3::new(940.0, 0.0, -500.0);
        let abeam = at_rest(pos);
        assert!((abeam.speed - gain * 60.0).abs() < 1e-9, "{abeam:?}");
        assert!(
            (abeam.course - bearing_of(station - pos)).abs() < 1e-9,
            "{abeam:?}"
        );
        // 80 m ahead: she comes about and closes.
        let pos = DVec3::new(1000.0, 0.0, -580.0);
        let ahead = at_rest(pos);
        assert!((ahead.speed - gain * 80.0).abs() < 1e-9, "{ahead:?}");
        assert!(
            (ahead.course - bearing_of(station - pos)).abs() < 1e-9,
            "{ahead:?}"
        );
        assert!((ahead.course - bearing_of(-heading_vector(0.0))).abs() < 1e-9);
        // Within the hold distance she stops.
        assert_eq!(at_rest(DVec3::new(990.0, 0.0, -500.0)).speed, 0.0);
    }

    #[test]
    fn a_sweep_goes_out_and_ends_near_its_point() {
        let start = screen_steer(&ScreenLook {
            breaks: true,
            ..look()
        });
        let sweep = start.sweep.expect("a sweep");
        // 800 m × 1.0 out, mostly away from the centre (east-north-east of her station).
        let out = sweep.to - look().station;
        assert!((out.length() - 800.0).abs() < 1e-6, "{out}");
        assert!(out.x > 0.0 && out.z < 0.0, "{out}");
        assert!((start.speed - (4.0 + SWEEP_EXTRA)).abs() < 1e-9);
        // Under way it holds; within 300 m of the point it ends.
        let on = screen_steer(&ScreenLook {
            sweep: Some(sweep),
            pos: look().station + out * 0.3,
            ..look()
        });
        assert_eq!(on.sweep, Some(sweep));
        let done = screen_steer(&ScreenLook {
            sweep: Some(sweep),
            pos: look().station + out * 0.7,
            ..look()
        });
        assert!(done.sweep.is_none());
        // Too long under way: it ends.
        let late = screen_steer(&ScreenLook {
            sweep: Some(sweep),
            pos: look().station + out * 0.3,
            tick: Tick(100 + (SWEEP_LIMIT / DT) as u64),
            ..look()
        });
        assert!(late.sweep.is_none());
        // Off her station she does not break away.
        let off = screen_steer(&ScreenLook {
            breaks: true,
            pos: DVec3::new(1000.0, 0.0, -420.0),
            ..look()
        });
        assert!(off.sweep.is_none());
    }
}
