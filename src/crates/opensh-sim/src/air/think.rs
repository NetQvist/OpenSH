//! An aircraft's decisions: its mode and goal, patrols and groups.

use super::*;

/// Decisions once a second.
pub(super) fn think(state: &mut SimState, id: UnitId, events: &mut Vec<SimEvent>) {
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

/// The reach (m): [`APPROACH_TIME`] of flight at the aircraft's top speed; a run starts
/// within it.
pub(super) fn run_in(p: &AircraftParams) -> f64 {
    APPROACH_TIME * p.max_speed
}

/// The height (m) an attacking aircraft (not a level bomber) is sent to at horizontal
/// distance `dist` from a target whose top is at `top`, with a reach of `reach` and a floor
/// of `floor` (twoteam/behaviour_spec_two_team.md 11.5 (A)): beyond half the reach the
/// approach height, the reach × tan [`APPROACH_HEIGHT_ANGLE`] (never below the floor);
/// within it a straight dive from the present height at a point [`DIVE_AIM_ANGLE`] ×
/// distance below the top (the aim point itself, never floored: the elevator steers at it,
/// `flight::fly_with`; the floor acts on the aircraft, its pull-up in `tick`, 11.5 (A)).
pub fn attack_height(dist: f64, top: f64, reach: f64, floor: f64) -> f64 {
    if dist > reach / 2.0 {
        (reach * APPROACH_HEIGHT_ANGLE.tan()).max(floor)
    } else {
        top - DIVE_AIM_ANGLE.tan() * dist
    }
}

/// Where the aircraft flies this tick.
pub(super) fn goal(state: &mut SimState, id: UnitId, events: &mut Vec<SimEvent>) -> Goal {
    let i = id.index();
    let body = state.bodies[i];
    let p = state.air.rows[i].params.clone().expect("aircraft row");
    // The floor of an attack, aerial torpedoes too (no aircraft is a torpedo bomber).
    let floor = p.min_height.max(ATTACK_HEIGHT_FLOOR);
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
            let run_in = run_in(&p);
            // A level bomber keeps its waypoint height and never dives; any other aircraft
            // flies the approach height and dives within half the reach.
            let height = if p.level_bomber {
                cruise_height.max(floor)
            } else {
                let top = tp.y.max(0.0) + target_top(state, t);
                attack_height(dist, top, run_in, floor)
            };
            let attack = Goal {
                heading: heading_to,
                height,
                speed: p.max_speed,
                bank: ATTACK_BANK,
            };
            match phase {
                AttackPhase::Approach => {
                    let usable = t
                        .and_then(|t| prey_of(state, t))
                        .is_some_and(|prey| usable_stores(&r.stores, prey) > 0);
                    if dist <= run_in {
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
                    if dist >= BREAKAWAY_REACHES * run_in {
                        state.air.rows[i].phase = AttackPhase::Approach;
                    }
                    // The pull-out: a climb at [`PULL_OUT_ANGLE`] (`flight::fly_with`) back
                    // to the approach height (a level bomber to its own), out to
                    // [`BREAKAWAY_REACHES`] × the reach.
                    let climb_to = if p.level_bomber {
                        cruise_height.max(floor)
                    } else {
                        (run_in * APPROACH_HEIGHT_ANGLE.tan()).max(floor)
                    };
                    Goal {
                        heading: body.heading,
                        height: climb_to,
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

/// Height of a target's top above its reference point (m): the top of the box of its main
/// model object alone (twoteam/behaviour_spec_two_team.md 11.5 (A; A? for the masts: parts
/// the model holds as separate objects below it are not included)), read with the class's
/// other data
/// (`asw::AswState::tops`); without a model a boat's [`BOAT_HEIGHT`], a ship's
/// [`SHIP_ECHO_HEIGHT`] (*guess*).
fn target_top(state: &SimState, t: Option<UnitId>) -> f64 {
    let Some(t) = t else { return SHIP_ECHO_HEIGHT };
    if let Some(top) = state.asw.tops.get(&state.class_of(t).model) {
        return *top;
    }
    match state.units[t.index()].kind {
        UnitKind::Submarine => BOAT_HEIGHT,
        _ => SHIP_ECHO_HEIGHT,
    }
}

/// Patrol: the route's next waypoint, else an expanding-square search.
pub(super) fn patrol_goal(state: &mut SimState, id: UnitId) -> Goal {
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
pub(super) fn group_datum(state: &SimState, id: UnitId) -> Option<DVec3> {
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
