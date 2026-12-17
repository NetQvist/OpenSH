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
        let target_at = state.air.rows[i]
            .target
            .map(|t| horizontal(state.bodies[t.index()].position - state.bodies[i].position));
        let body = &mut state.bodies[i];
        let before = body.position;
        let climb = if breaking_away {
            (body.speed * PULL_OUT_ANGLE.tan()).max(flight::CLIMB_RATE)
        } else {
            flight::CLIMB_RATE
        };
        let sink = if diving {
            body.speed.max(flight::DESCENT_RATE)
        } else {
            flight::DESCENT_RATE
        };
        // Within half the reach the dive steers with the elevator, looking at the target
        // (at most 3 km ahead; 11.5 (A?)).
        let steering = diving && target_at.is_some_and(|d| d <= think::run_in(&p) / 2.0);
        let look = target_at.unwrap_or(0.0);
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
        // The dive aims at the point below the target's top; the aircraft itself never goes
        // below the attack's floor (11.5 (A)): it levels off there, also when its last store
        // has gone and it turns for home still in the dive.
        let floor = p.min_height.max(super::ATTACK_HEIGHT_FLOOR);
        let in_dive = diving || body.vertical_speed < -flight::DESCENT_RATE;
        if in_dive && body.position.y < floor {
            body.position.y = floor;
            body.vertical_speed = body.vertical_speed.max(0.0);
            body.pitch = body.pitch.max(0.0);
        }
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
        .retain(|k| (tick.0 - k.last_seen.0) as f64 * DT <= LOST_TIME / 4.0);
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
