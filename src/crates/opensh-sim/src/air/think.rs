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
            // The target is kept the data's `Lost contact time` after its last detection,
            // as the ships keep a contact (a dived boat too: its datum is dead-reckoned).
            let forget = state.asw.config.lost_contact_time;
            let lost = t.zip(prey).is_none_or(|(t, prey)| {
                !prey_alive(state, t, prey, Some(row.shallow_at))
                    || (!holds(state, id, t) && (tick.0 - row.datum_at.0) as f64 * DT > forget)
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

/// A contact passed to aircraft `id` by a unit of its side (the side's detections and
/// torpedo alarms spread one unit a detection round, `asw::escort`): an armed aircraft on
/// patrol takes boat `target` at `fix`, moving at `velocity`, as its target as if its own
/// eyes had found it, and attacks the dead-reckoned datum while the contact is remembered
/// (the data's `Lost contact time` after `fix` was taken, now). Returns whether it did.
pub(crate) fn take_contact(
    state: &mut SimState,
    id: UnitId,
    target: UnitId,
    fix: DVec3,
    velocity: DVec3,
) -> bool {
    let i = id.index();
    let Some(row) = state.air.rows.get(i).filter(|r| r.aircraft) else {
        return false;
    };
    let Some(p) = row.params.clone() else {
        return false;
    };
    let u = &state.units[target.index()];
    let usable = row.mode == AirMode::Patrol
        && state.units[i].alive
        && u.alive
        && !u.removed
        && hostile(state.units[i].side, u.side)
        && prey_of(state, target).is_some_and(|prey| {
            prey != Prey::Aircraft && can_attack(&row.stores, p.role(), has_guns(state, id), prey)
        });
    if !usable {
        return false;
    }
    let tick = state.tick;
    let r = &mut state.air.rows[i];
    r.mode = AirMode::Attack;
    r.phase = AttackPhase::Approach;
    r.target = Some(target);
    r.datum = DVec3::new(fix.x, 0.0, fix.z);
    r.datum_velocity = DVec3::new(velocity.x, 0.0, velocity.z);
    r.datum_at = tick;
    r.shallow_at = tick;
    r.announced = false;
    true
}

/// The reach (m): [`APPROACH_TIME`] of flight at the aircraft's top speed; a run starts
/// within it.
pub(super) fn run_in(p: &AircraftParams) -> f64 {
    APPROACH_TIME * p.max_speed
}

/// The height (m) an attacking aircraft (not a level bomber) is sent to at horizontal
/// distance `dist` from a target whose top is at `top`, with a reach of `reach`, its dive
/// starting `start` m out ([`dive_start`]) and a floor of `floor`
/// (twoteam/behaviour_spec_two_team.md 11.5 (A)): farther out the approach height, the reach
/// × tan [`APPROACH_HEIGHT_ANGLE`] (never below the floor); nearer a straight dive from the
/// present height at a point [`DIVE_AIM_ANGLE`] × distance below the top (the aim point
/// itself, never floored: the elevator steers at it, `flight::fly_with`; the floor acts on
/// the aircraft, its pull-up in `tick`, 11.5 (A)).
pub fn attack_height(dist: f64, top: f64, reach: f64, start: f64, floor: f64) -> f64 {
    if dist > start {
        (reach * APPROACH_HEIGHT_ANGLE.tan()).max(floor)
    } else {
        top - DIVE_AIM_ANGLE.tan() * dist
    }
}

/// Seconds an aircraft needs to pitch over from level flight into a dive of `angle` (rad):
/// the elevator's travel to full deflection, then the flight path turning down at the
/// full-deflection rate.
pub fn push_over_time(angle: f64) -> f64 {
    flight::ELEVATOR_LIMIT / flight::ELEVATOR_RATE + angle.abs() / flight::PITCH_RATE_FULL
}

/// The height (m above the target's top) of the dive line from the approach height at half
/// the reach where an aircraft of `p` may first let its stores go: the larger of 3 s of
/// flight at top speed and 250 m from the target.
fn drop_height(p: &AircraftParams) -> f64 {
    let gate = (RELEASE_GATE_TIME * p.max_speed).max(RELEASE_GATE_MIN);
    gate * 2.0 * APPROACH_HEIGHT_ANGLE.tan()
}

/// Whether a crew of `skill` diving on a target that crosses its line of sight at `crossing`
/// m/s would see its stores go wide: at its drop height ([`drop_height`]) the lead of its
/// aim ([`dive_lead`]) carries its track farther from the target than its cross-track limit
/// ([`super::attack::cross_limit`]) allows. Then it must come lower, where both lead and
/// limit let it go.
pub fn drop_goes_wide(p: &AircraftParams, skill: f64, crossing: f64) -> bool {
    let h = drop_height(p);
    let lead = dive_lead(0.0, run_in(p), h, skill) * crossing.abs();
    lead > super::attack::cross_limit(skill, h)
}

/// How far from its target (m) an aircraft of `p`, `above` m over the target's top, begins
/// its dive: half the reach. On a target it would miss wide ([`drop_goes_wide`]) it pushes
/// over earlier, by the ground it covers at top speed in [`push_over_time`] for the dive
/// from its height at half the reach: on the dive line from there rather than lagging it,
/// it comes down to the drop point low enough for the lead to fall within the limit, where
/// from half the reach it would pass over too high to let go. A dive on any other target
/// keeps the lag: started earlier it would meet the floor short of the drop point and level
/// out there, too low and flat to let go.
pub fn dive_start(p: &AircraftParams, above: f64, wide: bool) -> f64 {
    let half = run_in(p) / 2.0;
    if !wide {
        return half;
    }
    let angle = (above.max(0.0) / half).atan();
    half + push_over_time(angle) * p.max_speed
}

/// [`dive_start`] for attacking aircraft `id` of `p` on its target, taken to be at `tp`
/// making `tv` ([`target_track`]): its height over the target's top, and whether the
/// target's way across the line of sight would carry the drop wide.
pub(super) fn dive_start_on(
    state: &SimState,
    id: UnitId,
    p: &AircraftParams,
    tp: DVec3,
    tv: DVec3,
) -> f64 {
    let body = &state.bodies[id.index()];
    let to = tp - body.position;
    let dist = horizontal(to);
    let crossing = if dist > 0.0 {
        (tv.x * to.z - tv.z * to.x) / dist
    } else {
        0.0
    };
    let wide = drop_goes_wide(p, crate::asw::crew_skill(state, id), crossing);
    let top = tp.y.max(0.0) + target_top(state, state.air.rows[id.index()].target);
    dive_start(p, body.position.y - top, wide)
}

/// The lead time (s) an attacking aircraft at `height` with a crew of `skill` points ahead
/// of a ship or boat at horizontal distance `dist`, with a reach of `reach`: none beyond
/// half the reach, within it [`DIVE_LEAD_PER_HEIGHT`] × height × (skill +
/// [`DIVE_LEAD_SKILL_OFFSET`]). The aim is a fixed lead, not an intercept: a fast target
/// or a low dive leaves the stores behind it.
pub fn dive_lead(dist: f64, reach: f64, height: f64, skill: f64) -> f64 {
    if dist >= reach / 2.0 {
        return 0.0;
    }
    DIVE_LEAD_PER_HEIGHT * height.max(0.0) * (skill.clamp(0.0, 1.0) + DIVE_LEAD_SKILL_OFFSET)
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
                height: state.air.rows[i].leave_height.unwrap_or(cruise_height),
                speed: p.cruise_speed,
                bank: PATROL_BANK,
            }
        }
        AirMode::Attack => {
            let (tp, tv) = target_track(state, id);
            let r = &state.air.rows[i];
            let t = r.target;
            let to = tp - body.position;
            let dist = horizontal(to);
            if t.is_some_and(|t| state.units[t.index()].kind == UnitKind::Aircraft) {
                // A fighter on an aircraft: lead pursuit at its height, flat out; its guns
                // fire within reach (`guns`). No run, no stores.
                let lead = tp + tv * (dist / body.speed.max(1.0));
                return Goal {
                    heading: flight::bearing(body.position, lead),
                    height: tp.y.max(p.min_height),
                    speed: p.max_speed,
                    bank: ATTACK_BANK,
                };
            }
            let run_in = run_in(&p);
            let skill = crate::asw::crew_skill(state, id);
            let aim = tp + tv * dive_lead(dist, run_in, body.position.y, skill);
            let heading_to = flight::bearing(body.position, aim);
            let error = flight::angle_to(body.heading, heading_to).abs();
            let phase = r.phase;
            // A level bomber keeps its waypoint height and never dives; any other aircraft
            // flies the approach height and dives from its dive start on. Once diving it
            // stays in the dive: the start moves in as it comes down or the target turns,
            // and would otherwise call it back up to the approach height.
            let height = if p.level_bomber {
                cruise_height.max(floor)
            } else {
                let top = tp.y.max(0.0) + target_top(state, t);
                let start = if body.vertical_speed < -flight::DESCENT_RATE {
                    f64::INFINITY
                } else {
                    dive_start_on(state, id, &p, tp, tv)
                };
                attack_height(dist, top, run_in, start, floor)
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
/// (`asw::AswState::tops`); without a model a boat's surfaced silhouette height
/// (`sensors::radar::BOAT_ECHO_HEIGHT`), a ship's [`SHIP_TOP`] (*guesses*).
fn target_top(state: &SimState, t: Option<UnitId>) -> f64 {
    let Some(t) = t else { return SHIP_TOP };
    if let Some(top) = state.asw.tops.get(&state.class_of(t).model) {
        return *top;
    }
    match state.units[t.index()].kind {
        UnitKind::Submarine => crate::sensors::radar::BOAT_ECHO_HEIGHT,
        _ => SHIP_TOP,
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
