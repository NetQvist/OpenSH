//! The aircraft's tick: carriers, take-off, radar sweeps, sighting reports.

use super::*;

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
        let attacking = state.air.rows[i].mode == AirMode::Attack;
        let breaking_away = attacking && state.air.rows[i].phase == AttackPhase::Breakaway;
        // An attack dive (not a level bomber) may sink as fast as it flies: the line to the
        // aim point below the target is steep at first (twoteam/behaviour_spec_two_team.md
        // 11.5 (A)).
        let diving = attacking && !breaking_away && !p.level_bomber;
        // Measured to where the aircraft takes the target to be (a dived boat's reckoned
        // datum), the point the goal steers at, so the dive starts as far out of that point
        // as `think::goal` begins it.
        let (tp, tv) = target_track(state, id);
        let target_at = state.air.rows[i]
            .target
            .map(|_| horizontal(tp - state.bodies[i].position));
        let dive_start = think::dive_start_on(state, id, &p, tp, tv);
        // The floor acts on the aircraft, never on the aim point (twoteam/behaviour_spec_two_team.md
        // 11.5 (A), round 4): while it attacks the larger of 50 m and `min_height`, once it has
        // left the attack (its last store gone) `min_height` alone.
        let floor = if attacking {
            p.min_height.max(super::ATTACK_HEIGHT_FLOOR)
        } else {
            p.min_height
        };
        let body = &mut state.bodies[i];
        let before = body.position;
        let mut climb = if breaking_away {
            (body.speed * PULL_OUT_ANGLE.tan()).max(flight::CLIMB_RATE)
        } else {
            flight::CLIMB_RATE
        };
        // Within half the reach the dive steers with the elevator, looking at the target
        // (at most 3 km ahead; 11.5 (A)); an aircraft still in a steep dive (its last store
        // gone) keeps steering with it until it has pulled out.
        let in_dive = body.vertical_speed < -flight::DESCENT_RATE;
        let sink = if diving || in_dive {
            body.speed.max(flight::DESCENT_RATE)
        } else {
            flight::DESCENT_RATE
        };
        let steering = (diving && target_at.is_some_and(|d| d <= dive_start)) || in_dive;
        let mut look = target_at.unwrap_or(flight::DIVE_LOOK_MAX);
        let mut goal = goal;
        // The pull-up (11.5 (A)): when its height less twice its sink rate falls below
        // 1.1 x the floor it climbs to the floor, unless the aim lies higher; below 0.9 x
        // the floor its look-ahead is capped, 100 m there growing to 1 km at sea level.
        let ahead = body.position.y - 2.0 * (-body.vertical_speed).max(0.0);
        if ahead < PULL_UP_SHARE * floor {
            goal.height = goal.height.max(floor);
            let low = LOOK_CAP_SHARE * floor;
            if body.position.y < low && low > 0.0 {
                let share = (body.position.y / low).clamp(0.0, 1.0);
                look = look.min(LOOK_CAP_SEA - (LOOK_CAP_SEA - LOOK_CAP_LOW) * share);
            }
            // Climbs are weakened when slow: scaled down below 75 % of top speed, none at
            // 45 % or less (11.5 (A)).
            climb *= climb_share(body.speed, p.max_speed);
        }
        let elevator = &mut state.air.rows[i].elevator;
        if !steering {
            *elevator = 0.0;
        }
        let dive = steering.then_some((look, elevator));
        let body = &mut state.bodies[i];
        flight::fly_with(
            body,
            &goal,
            (p.min_speed, p.max_speed),
            (climb, sink),
            dive,
            DT,
        );
        let flown = (body.position - before).length();
        let burn = (body.speed / p.cruise_speed.max(1.0)).powi(2).max(1.0);
        let r = &mut state.air.rows[i];
        r.fuel -= flown * burn;
        if r.mode == AirMode::Attack && r.phase == AttackPhase::Run {
            release(state, id, events);
        }
        // Flown into the sea (twoteam/behaviour_spec_two_team.md 11.4 (A)).
        let body = &state.bodies[i];
        if body.position.y < parts::CRASH_HEIGHT
            && body.vertical_speed < 0.0
            && state.air.rows[i].mode != AirMode::Landed
        {
            bring_down(state, id, None, events);
            continue;
        }
        if state.air.rows[i].fuel <= 0.0 {
            land(state, id, events, true);
        }
    }
    drop_stores(state, events);
    homing::update(state, events);
    torpedo::update(state, events);
}

/// The pull-up starts when the height two seconds ahead at the present sink rate falls below
/// this share of the floor (twoteam/behaviour_spec_two_team.md 11.5 (A): 1.1).
pub const PULL_UP_SHARE: f64 = 1.1;
/// Below this share of the floor the look-ahead is capped (11.5 (A): 0.9).
pub const LOOK_CAP_SHARE: f64 = 0.9;
/// The capped look-ahead just below [`LOOK_CAP_SHARE`] of the floor (m; 11.5 (A): 100 m) ...
pub const LOOK_CAP_LOW: f64 = 100.0;
/// ... growing in a straight line to this at sea level (m; 11.5 (A): 1 km).
pub const LOOK_CAP_SEA: f64 = 1000.0;
/// A climb is scaled down below this share of the top speed (11.5 (A): 75 %) ...
pub const CLIMB_FULL_SPEED: f64 = 0.75;
/// ... and none is made at this share or less (11.5 (A): 45 %).
pub const CLIMB_NONE_SPEED: f64 = 0.45;

/// The share (0..1) of its climb an aircraft at `speed` with top speed `max_speed` makes
/// (11.5 (A); the straight line between the two shares is *ours*).
pub fn climb_share(speed: f64, max_speed: f64) -> f64 {
    let v = speed / max_speed.max(1.0);
    ((v - CLIMB_NONE_SPEED) / (CLIMB_FULL_SPEED - CLIMB_NONE_SPEED)).clamp(0.0, 1.0)
}

/// A carrier's aircraft: its base is where the carrier is now (kept where she was last
/// afloat once she is gone).
pub(super) fn follow_carrier(state: &mut SimState, i: usize) {
    let Some(c) = state.air.rows[i].carrier.map(|c| c as usize) else {
        return;
    };
    if state.units.get(c).is_some_and(|u| u.alive && !u.removed) {
        let p = state.bodies[c].position;
        state.air.rows[i].base = Some(DVec3::new(p.x, 0.0, p.z));
    }
}

/// Base and fuel at the first tick.
pub(super) fn start(state: &mut SimState, id: UnitId) {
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
pub(super) fn radar_sweep(state: &mut SimState, id: UnitId) {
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
        .retain(|k| (tick.0 - k.last_seen.0) as f64 * DT <= RADAR_TRACK_MEMORY);
    state.scratch.air = scratch;
}

/// Whether the aircraft has its target in sight or on radar now.
pub(super) fn holds(state: &SimState, id: UnitId, target: UnitId) -> bool {
    state.sensors.holds(id, target) || state.air.radar_holds(id, target)
}

/// An aircraft holding hostile submarines (surfaced or at periscope depth: what it can
/// see) passes the nearest to its side's escorts within [`SPOT_CALL_RANGE`]: those on
/// patrol run to it (`asw::escort::report_sighting`). Its own attack goes on as before.
pub(super) fn report_boats(state: &mut SimState, id: UnitId) {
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
pub(super) fn announce(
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
