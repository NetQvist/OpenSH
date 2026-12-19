//! Driving the convoys per tick ([`orders`]): losses, the guide's route, wheel and advance,
//! and each member's station course and orders (part of [`super`]).

use super::*;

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
    // escort keeps no such law (none).
    let (classes, units, damage) = (&state.classes, &state.units, &state.damage);
    let per_speed = |unit: UnitId, merchant: bool| {
        let i = unit.index();
        let escort = !merchant
            && (!state.asw.launchers(unit).is_empty()
                || state.sensors.acoustic.sonar_set(unit).is_some());
        let flank = match &classes[units[i].class.0 as usize].params {
            ClassParams::Ship(p) => p.max_speed(),
            ClassParams::Submarine(p) => p.ship.max_speed(),
            _ => 0.0,
        } * damage.speed_factor(unit).clamp(0.05, 1.0);
        if escort || flank <= 0.0 {
            0.0
        } else {
            1.0 / flank
        }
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
    let doctrine = crate::asw::doctrine::Doctrine::for_date(c.date);
    let convoy_id = c.id;
    let straggle = steer_members(state, ci, live, &formation, &doctrine, orders);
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
/// group's law (0 for one without it; the guide's pace leaves out the place error it keeps).
pub(super) fn advance_guide(
    c: &mut Convoy,
    cfg: &ConvoyConfig,
    bodies: &[crate::state::Body],
    any_merchant: bool,
    storm: f64,
    tick: Tick,
    per_speed: impl Fn(UnitId, bool) -> f64,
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
        let p = flat(bodies[m.unit.index()].position);
        // A member keeping station by the group's throttle law rides behind her station by
        // the throttle the speed needs ÷ the law's gain per metre (twoteam/
        // behaviour_spec_two_team.md 1.13 (A), round 9): that is no lag (*ours*).
        let rides = (soa * per_speed(m.unit, m.merchant)).min(1.0) / STATION_PLACE_GAIN;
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

/// Steers every member on station (course and speed orders, the escorts' screen pings);
/// returns the merchants that fall out as stragglers.
pub(super) fn steer_members(
    state: &mut SimState,
    ci: usize,
    live: &[(usize, UnitId, bool)],
    f: &Formation,
    doctrine: &crate::asw::doctrine::Doctrine,
    orders: &mut Vec<Order>,
) -> Vec<usize> {
    let cfg = state.convoy.config;
    let (axis, tick) = (f.axis, f.tick);
    let mut straggle = Vec::new();
    // The screen sweeps with its sonar only once the convoy is alerted (see `alerted`).
    let sweep = doctrine.screen_pings && alerted(state, ci, live);
    for &(k, unit, merchant) in live {
        let body = state.bodies[unit.index()];
        let escort = !merchant && is_escort(state, unit);
        let hunting = state.asw.controls(unit);
        let dropped = crate::asw::dropped_out(state, unit);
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
            m.sonar_on = false;
        }
        let pos = flat(body.position);
        let err = target - pos;
        let (course, speed) = station_course(&cfg, f, escort, target, pos, top, k);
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
        let ping = escort && sweep;
        if ping != m.sonar_on {
            m.sonar_on = ping;
            state.sensors.acoustic.set_sonar_active(unit, ping);
        }
        // A merchant near her station keeps it by the group's throttle law; an escort
        // weaving and a ship far off running for her station carry out an order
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
/// detection]`, stock 15 min). Until then the screen listens and looks but does not ping:
/// observed (the observer, 2026-12-13), escorts at a mission's start do not ping the boat; in
/// the original they ping once something has alerted them. *Our choice*: which events
/// alert the convoy and for how long (`documentation/open-values.md`).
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
