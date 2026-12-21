//! Torpedoes in the water per tick ([`update`]): the launchers' upkeep, each torpedo's run
//! and its outcome (part of [`super`]).

use glam::DVec3;

use super::*;

/// Launches due salvo torpedoes (`tdc::fire_due`), advances reloads and running torpedoes
/// by one tick; resolves hits and run-outs.
pub fn update(state: &mut SimState, events: &mut Vec<SimEvent>) {
    stamp_tubes(state);
    crate::tdc::fire_due(state, events);
    tick_launchers(state, events);
    let mut scratch = std::mem::take(&mut state.scratch.weapons);
    for i in state.live_ids().map(|id| id.index()) {
        advance_torpedo(state, i, &mut scratch.targets, events);
    }
    state.scratch.weapons = scratch;
}

/// Stamps every loaded tube not yet stamped with the game's date (the tubes loaded at the
/// start, on a save load and by a finished reload or a move: twoteam/behaviour_spec_two_team.md
/// B 2.6 (A): the torpedo's pistol, dud chances, arming distance and gyro limit are those of
/// the date it entered its tube): the running date of the mission's clock ([`running_date`]);
/// without a mission date ([`WeaponsConfig::date`]) nothing is stamped.
fn stamp_tubes(state: &mut SimState) {
    let Some(date) = running_date(state) else {
        return;
    };
    for row in state.weapons.launchers.iter_mut().flatten() {
        for t in &mut row.tubes {
            if t.loaded.is_some() && t.loaded_on == 0 {
                t.loaded_on = date;
            }
        }
    }
}

/// The running date (`YYYYMMDD`) of the mission's clock now: the date moves on with game
/// time, across midnight and month ends (twoteam/behaviour_spec_two_team.md 2.6 (A), round 4:
/// the date a torpedo enters its tube, not the start date; only its year and month count in
/// the dated rules). The sky clock's date where the mission has one, else the mission's
/// date ([`WeaponsConfig::date`]) moved on by the whole days run; `None` without a mission
/// date.
pub fn running_date(state: &SimState) -> Option<u32> {
    running_date_at(state, state.tick)
}

/// [`running_date`] at `tick` (for example the tick a unit was set up in play).
pub fn running_date_at(state: &SimState, tick: crate::time::Tick) -> Option<u32> {
    let start = state.weapons.config.date?;
    let seconds = tick.seconds().max(0.0);
    if let Some(clock) = state.sensors.sky {
        let u = clock.time_at(seconds as u64).to_utc();
        if let Ok(year) = u32::try_from(u.year) {
            return Some(year * 10_000 + u32::from(u.month) * 100 + u32::from(u.day));
        }
    }
    let (y, m, d) = (start / 10_000, (start / 100) % 100, start % 100);
    if !(1..=12).contains(&m) || d == 0 {
        return Some(start);
    }
    let days = opensh_core::calendar::days_from_civil(i64::from(y), m, d)
        + (seconds / 86_400.0).floor() as i64;
    let (y, m, d) = opensh_core::calendar::civil_from_days(days);
    Some(u32::try_from(y).map_or(start, |y| y * 10_000 + m * 100 + d))
}

/// The torpedoes' per-tick buffer (`scratch`): one torpedo's homing targets.
#[derive(Default)]
pub(crate) struct FlightScratch {
    targets: Vec<run::Target>,
}

/// Per launcher: reload rates, restowing the stores, the deck work (dropped when the boat
/// leaves the surface, broken off by the packs' alarm, held by their weather and speed
/// rules), the doors (a shot waiting for its door leaves once it is open) and the reloads.
fn tick_launchers(state: &mut SimState, events: &mut Vec<SimEvent>) {
    let tick = state.tick;
    let realistic = state.realism.realistic_reload;
    // Shots whose door has just opened (fired after the loop: a launch spawns a unit).
    let mut ready: Vec<(UnitId, Shot)> = Vec::new();
    for i in 0..state.weapons.launchers.len() {
        if state.weapons.launchers[i].is_none() {
            continue;
        }
        let unit = UnitId(i as u32);
        let alive = state.units[i].alive;
        let rates = if alive {
            reload_rates(state, unit)
        } else {
            [0.0; 2]
        };
        state.weapons.reload_rates[i] = rates;
        let ordered = state.weapons.launchers[i]
            .as_ref()
            .is_some_and(Launcher::deck_work_ordered);
        let (allowed, paces) = if ordered && alive {
            (transfer_allowed(state, unit), deck_paces(state, unit))
        } else {
            (Ok(()), [0.0; 2])
        };
        // With the extra `deck_work_enemy_watch` under the packs' rules an enemy coming near
        // is an alarm: the work is broken off and the deck secured (`interrupt_transfer`).
        if ordered && allowed == Err(TransferRefusal::EnemyNear) {
            interrupt_transfer(state, unit);
        }
        let Some(l) = state.weapons.launchers[i].as_mut() else {
            continue;
        };
        if l.securing > 0.0 {
            l.securing = (l.securing - DT).max(0.0);
        }
        // The rooms load their empty tubes before they bring anything down from the deck.
        if alive {
            l.auto_reload(realistic);
            // Restowing the stores, at the tube work's pace, while no tube is worked.
            l.tick_restows(rates);
        }
        if ordered {
            l.adopt_old_transfer(realistic);
            match allowed {
                // Leaving the surface drops every order: the torpedoes stay on deck and the
                // work done is lost.
                Err(TransferRefusal::NotSurfaced) => l.deck_orders.clear(),
                Err(TransferRefusal::RoughSea) => l.weather_turns(),
                Ok(()) if alive => l.tick_deck_work(paces),
                _ => {}
            }
        }
        l.deck_held = ordered && allowed == Err(TransferRefusal::RoughSea) && l.deck_work_ordered();
        for t in &mut l.tubes {
            t.door.tick(t.reloading.is_some());
            if t.door.is_open()
                && let Some(shot) = t.door.shot.take()
            {
                ready.push((unit, shot));
            }
        }
        for tube in l.tick_reloads(rates) {
            events.push(SimEvent {
                tick,
                kind: SimEventKind::TubeReloaded { unit, tube },
            });
        }
    }
    for (unit, shot) in ready {
        if state.units[unit.index()].alive {
            fire(state, unit, &shot, events);
        }
    }
}

/// Velocity during ejection, in the mission frame. The boat contributes in the
/// opposite direction for a stern tube. Only called for a positive eject time.
pub(super) fn eject_velocity(boat: &Body, axis: DVec3, length: f64, seconds: f64) -> DVec3 {
    boat.forward() * boat.speed + axis * (length / seconds)
}

/// Advances torpedo `i` (if it is one and running) by one tick and resolves its outcome
/// (`targets`: a buffer for its homing targets).
fn advance_torpedo(
    state: &mut SimState,
    i: usize,
    targets: &mut Vec<run::Target>,
    events: &mut Vec<SimEvent>,
) {
    let id = UnitId(i as u32);
    if !state.units[i].alive || state.units[i].kind != UnitKind::Torpedo {
        return;
    }
    let Some(mut torpedo) = state.weapons.runs[i].clone() else {
        return;
    };
    // The class's parameters, borrowed from the class table alone (the bodies and runs
    // change below).
    let ClassParams::Torpedo(params) = &state.classes[state.units[i].class.0 as usize].params
    else {
        return;
    };
    let mut body = state.bodies[i];
    let mut run_dt = DT;
    if torpedo.ejecting > 0.0 {
        // Still sliding out of the tube: it moves with the boat and starts its run at the
        // end of the eject time (twoteam/behaviour_spec_two_team.md 3.4 (A)).
        let boat = state.bodies[torpedo.shooter.index()];
        // Move exactly one length relative to the boat, even when the tail clears
        // between ticks. Keep the velocity along the tube for the start of the run.
        let total = state.weapons.launchers[torpedo.shooter.index()]
            .as_ref()
            .map_or(EJECT_SECONDS, |l| l.eject_seconds)
            .max(torpedo.ejecting);
        let slide_dt = torpedo.ejecting.min(DT);
        let axis = body.forward();
        let velocity = eject_velocity(&boat, axis, params.length, total);
        body.position += velocity * slide_dt;
        body.speed = velocity.dot(axis);
        torpedo.ejecting -= slide_dt;
        run_dt -= slide_dt;
        if torpedo.ejecting <= 1e-9 {
            torpedo.ejecting = 0.0;
        }
        state.bodies[i] = body;
        if run_dt <= 1e-9 {
            state.weapons.runs[i] = Some(torpedo);
            return;
        }
    }
    fill_targets(state, id, targets);
    let floor = state.seabed.depth_at(body.position.x, body.position.z);
    let outcome = run::advance(
        &mut body,
        &mut torpedo,
        params,
        targets,
        floor,
        (run_dt, SUBSTEPS),
    );
    let warhead = Warhead {
        impulse: params.impulse,
        propulsion: params.propulsion,
        family: params.family(),
    };
    state.bodies[i] = body;
    let impact_roll = torpedo.faults.impact_roll;
    let dated = torpedo.dated;
    state.weapons.runs[i] = Some(torpedo);
    resolve(
        state,
        id,
        outcome,
        warhead,
        (body.heading, dated),
        impact_roll,
        events,
    );
}

/// What [`resolve`] needs of a torpedo class.
#[derive(Clone, Copy)]
struct Warhead {
    /// `TorpedoParams::impulse`.
    impulse: f64,
    /// `TorpedoParams::propulsion`.
    propulsion: Propulsion,
    /// `TorpedoParams::family`.
    family: TorpedoFamily,
}

/// A torpedo's outcome this tick: running on, run out, premature, under the keel, or a
/// contact hit (or a dud: unarmed, the dated impact failure, the configured dud chance).
fn resolve(
    state: &mut SimState,
    id: UnitId,
    outcome: run::Outcome,
    params: Warhead,
    (heading, dated_on): (f64, u32),
    impact_roll: f64,
    events: &mut Vec<SimEvent>,
) {
    let i = id.index();
    let tick = state.tick;
    match outcome {
        run::Outcome::Running => {}
        run::Outcome::RanOut => {
            state.units[i].alive = false;
            state.bodies[i].speed = 0.0;
            events.push(SimEvent {
                tick,
                kind: SimEventKind::TorpedoRanOut { torpedo: id },
            });
        }
        run::Outcome::Premature { position } => {
            state.units[i].alive = false;
            state.bodies[i].speed = 0.0;
            events.push(SimEvent {
                tick,
                kind: SimEventKind::TorpedoPremature {
                    torpedo: id,
                    position,
                },
            });
            events.push(SimEvent {
                tick,
                kind: SimEventKind::Explosion {
                    position,
                    strength: params.impulse,
                },
            });
        }
        run::Outcome::Grounded { position, armed } => {
            // An armed contact pistol fires against the bottom as against a hull: by the
            // angle it strikes the slope at, a dud by its type's chance; a dud, or a pistol
            // not yet armed, and the torpedo is simply lost.
            let date = if dated_on != 0 {
                Some(dated_on)
            } else {
                state.weapons.config.date
            };
            let dud = match date {
                Some(date) => {
                    let off = bottom_off_square(state, &state.bodies[i]);
                    dated_reliability(state, date, params.family, params.propulsion).impact_dud(off)
                }
                None => 0.0,
            };
            let failed =
                impact_roll < dud || roll(state.seed, tick.0, id) < state.weapons.config.dud_chance;
            state.units[i].alive = false;
            state.bodies[i].speed = 0.0;
            if armed && !failed {
                events.push(SimEvent {
                    tick,
                    kind: SimEventKind::TorpedoPremature {
                        torpedo: id,
                        position,
                    },
                });
                events.push(SimEvent {
                    tick,
                    kind: SimEventKind::Explosion {
                        position,
                        strength: params.impulse,
                    },
                });
            } else {
                events.push(SimEvent {
                    tick,
                    kind: SimEventKind::TorpedoRanOut { torpedo: id },
                });
            }
        }
        run::Outcome::UnderKeel { target, position } => {
            state.units[i].alive = false;
            state.bodies[i].speed = 0.0;
            crate::physics::impulse::torpedo_hit(state, target, position, heading, params.impulse);
            events.push(SimEvent {
                tick,
                kind: SimEventKind::TorpedoHit {
                    torpedo: id,
                    target,
                    position,
                },
            });
            events.push(SimEvent {
                tick,
                kind: SimEventKind::TorpedoUnderKeel {
                    torpedo: id,
                    target,
                },
            });
            events.push(SimEvent {
                tick,
                kind: SimEventKind::Explosion {
                    position,
                    // The warhead itself: under the keel it reaches more of the hull
                    // (`damage::flotation`), it is not a bigger charge.
                    strength: params.impulse,
                },
            });
        }
        run::Outcome::Contact {
            target,
            position,
            armed,
            part: (part_body, part_hull),
        } => {
            let date = if dated_on != 0 {
                Some(dated_on)
            } else {
                state.weapons.config.date
            };
            // The angle is taken to the face of the box struck (2.20 (A)).
            let face = run::face_outward(position, &part_body, &part_hull);
            let dated = match date {
                Some(date) => {
                    let r = dated_reliability(state, date, params.family, params.propulsion);
                    r.impact_dud(run::off_square(position, heading, &part_body, &part_hull))
                }
                _ => 0.0,
            };
            let failed = impact_roll < dated
                || roll(state.seed, tick.0, id) < state.weapons.config.dud_chance;
            // A soft graze that does not fire, of a pistol that fails or is not yet armed, runs
            // on (B 2.7 (A)): it bounces off the hull relative to the ship (`run::graze`), free
            // to strike and fire again (once armed); a harder dud ends the run.
            if (failed || !armed)
                && face != DVec3::ZERO
                && run::closing_speed(
                    heading,
                    state.bodies[i].speed,
                    &state.bodies[target.index()],
                    face,
                ) < run::SOFT_GRAZE_SPEED
            {
                if let Some(torpedo) = state.weapons.runs[i].as_mut() {
                    run::graze(&mut state.bodies[i], torpedo, face, &part_body, &part_hull);
                }
                return;
            }
            state.units[i].alive = false;
            state.bodies[i].speed = 0.0;
            let dud = !armed || failed;
            if dud {
                events.push(SimEvent {
                    tick,
                    kind: SimEventKind::TorpedoDud {
                        torpedo: id,
                        target,
                    },
                });
            } else {
                crate::physics::impulse::torpedo_hit(
                    state,
                    target,
                    position,
                    heading,
                    params.impulse,
                );
                events.push(SimEvent {
                    tick,
                    kind: SimEventKind::TorpedoHit {
                        torpedo: id,
                        target,
                        position,
                    },
                });
                events.push(SimEvent {
                    tick,
                    kind: SimEventKind::Explosion {
                        position,
                        strength: params.impulse,
                    },
                });
            }
        }
    }
}

/// How far (radians, 0..π) a torpedo on `body` strikes off square to the sea bed or shore
/// under it: the angle between its line of run (heading and pitch) and the bottom's slope
/// there, from the floor's depth a metre either side (a flat bottom where it is not known).
fn bottom_off_square(state: &SimState, body: &crate::state::Body) -> f64 {
    let p = body.position;
    let depth = |dx: f64, dz: f64| state.seabed.depth_at(p.x + dx, p.z + dz);
    let slope = |a: Option<f64>, b: Option<f64>| match (a, b) {
        (Some(a), Some(b)) => (a - b) / 2.0,
        _ => 0.0,
    };
    // The bottom's upward normal: its height is minus the depth.
    let normal = DVec3::new(
        slope(depth(1.0, 0.0), depth(-1.0, 0.0)),
        1.0,
        slope(depth(0.0, 1.0), depth(0.0, -1.0)),
    )
    .normalize();
    let (sh, ch) = body.heading.sin_cos();
    let (sp, cp) = body.pitch.sin_cos();
    let run = DVec3::new(sh * cp, sp, -ch * cp);
    (-run.dot(normal)).clamp(-1.0, 1.0).acos()
}

/// Live ships and submarines with a hull, in id order, except the torpedo itself, into
/// `out` (cleared first). A unit whose class has a collision shape (`collision::hull`, its
/// `.zon` boxes) and lies within [`PART_REACH`] of its hull box from the torpedo is listed
/// once per box (twoteam/behaviour_spec_two_team.md 2.20 (A)); others once with the hull box.
fn fill_targets(state: &SimState, torpedo: UnitId, out: &mut Vec<run::Target>) {
    out.clear();
    let at = state.bodies[torpedo.index()].position;
    for t in state.live_ids().filter(|&t| t != torpedo) {
        let u = &state.units[t.index()];
        if !u.alive || u.kind == UnitKind::Torpedo {
            continue;
        }
        let Some(hull) = state.weapons.hulls[t.index()] else {
            continue;
        };
        let body = state.bodies[t.index()];
        let target = run::Target {
            id: t,
            body,
            hull,
            loudness: loudness(state, t, &body),
            part: None,
        };
        let near = (at - body.position).length() <= hull.length / 2.0 + PART_REACH;
        let shape = near
            .then(|| state.collisions.hulls.of_class(u.class))
            .flatten()
            .and_then(|d| d.shape.as_ref());
        let Some(shape) = shape else {
            out.push(target);
            continue;
        };
        let forward = body.forward();
        let right = DVec3::new(body.heading.cos(), 0.0, body.heading.sin());
        for b in &shape.boxes {
            // Model space: x to starboard, y up, z aft (`collision::Shape::place`).
            let part_body = crate::state::Body {
                position: body.position + right * b.centre.x + DVec3::Y * b.centre.y
                    - forward * b.centre.z,
                ..body
            };
            let part_hull = run::Hull {
                length: 2.0 * b.half.z,
                beam: 2.0 * b.half.x,
                draught: b.half.y,
                freeboard: b.half.y,
            };
            out.push(run::Target {
                part: Some((part_body, part_hull)),
                ..target
            });
        }
    }
}

/// A unit is tested box by box when the torpedo lies within this of her hull box's half
/// length from her centre (m; *ours*: a torpedo runs well under this in a tick).
pub const PART_REACH: f64 = 100.0;

/// How loud a unit is to an acoustic seeker (`pattern::loudness`, twoteam/
/// behaviour_spec_two_team.md 2.19 (A), round 9): ships and boats by their speed.
fn loudness(state: &SimState, unit: UnitId, body: &crate::state::Body) -> f64 {
    match &state.class_of(unit).params {
        ClassParams::Ship(_) | ClassParams::Submarine(_) => super::pattern::loudness(body.speed),
        ClassParams::Torpedo(_) | ClassParams::Aircraft(_) => 0.0,
    }
}

/// A uniform number in [0, 1) from the scenario seed, the tick and the unit (no call-order
/// dependence).
pub(super) fn roll(seed: u64, tick: u64, unit: UnitId) -> f64 {
    use opensh_core::rng::{GOLDEN, splitmix64, unit_f64};
    unit_f64(splitmix64(
        seed ^ tick.wrapping_mul(GOLDEN) ^ (u64::from(unit.0) << 32),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::seabed::SlopedSeabed;
    use std::f64::consts::FRAC_PI_2;

    #[test]
    fn a_grounding_torpedo_strikes_the_bottom_by_its_slope_and_its_dive() {
        let mut state = SimState::new(1);
        let run = |heading: f64, pitch: f64| crate::state::Body {
            position: DVec3::new(0.0, -20.0, 0.0),
            heading,
            pitch,
            ..crate::state::Body::default()
        };
        // No floor known: a flat bottom. Running level it grazes it (90° off square); nosing
        // down 30° it strikes 60° off; straight down, square on.
        assert!((bottom_off_square(&state, &run(0.0, 0.0)) - FRAC_PI_2).abs() < 1e-12);
        let down = bottom_off_square(&state, &run(0.0, -30f64.to_radians()));
        assert!((down - 60f64.to_radians()).abs() < 1e-12, "{down}");
        assert!(bottom_off_square(&state, &run(0.0, -FRAC_PI_2)).abs() < 1e-6);
        // A bottom rising 45° to the west: a level run west meets it 45° off square, one
        // east runs away from it.
        state.set_seabed(Some(std::sync::Arc::new(SlopedSeabed {
            depth: 20.0,
            gradient: glam::DVec2::new(1.0, 0.0),
        })));
        let west = bottom_off_square(&state, &run(-FRAC_PI_2, 0.0));
        assert!((west - 45f64.to_radians()).abs() < 1e-9, "{west}");
        let east = bottom_off_square(&state, &run(FRAC_PI_2, 0.0));
        assert!((east - 135f64.to_radians()).abs() < 1e-9, "{east}");
    }
}
