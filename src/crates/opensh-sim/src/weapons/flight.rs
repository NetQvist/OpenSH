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

/// Per launcher: reload rates, the deck transfer (broken off with an enemy near), the
/// doors (a shot waiting for its door leaves once it is open) and the reloads.
fn tick_launchers(state: &mut SimState, events: &mut Vec<SimEvent>) {
    let tick = state.tick;
    // Shots whose door has just opened (fired after the loop: a launch spawns a unit).
    let mut ready: Vec<(UnitId, Shot)> = Vec::new();
    for i in 0..state.weapons.launchers.len() {
        if state.weapons.launchers[i].is_none() {
            continue;
        }
        let unit = UnitId(i as u32);
        let rates = if state.units[i].alive {
            reload_rates(state, unit)
        } else {
            [0.0; 2]
        };
        state.weapons.reload_rates[i] = rates;
        let allowed = transfer_allowed(state, unit);
        let running = allowed.is_ok() && state.units[i].alive;
        // Under the packs' rules an enemy coming near is an alarm: the transfer is broken
        // off and the deck secured (`interrupt_transfer`).
        if allowed == Err(TransferRefusal::EnemyNear)
            && state.weapons.launchers[i]
                .as_ref()
                .is_some_and(|l| l.transfer.is_some())
        {
            interrupt_transfer(state, unit);
        }
        let Some(l) = state.weapons.launchers[i].as_mut() else {
            continue;
        };
        if l.securing > 0.0 {
            l.securing = (l.securing - DT).max(0.0);
        }
        if running && let Some(tr) = l.transfer.as_mut() {
            tr.left -= DT;
            if tr.left <= RELOAD_EPSILON
                && let Some(tr) = l.transfer.take()
            {
                l.finish_transfer(tr);
            }
        }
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
    if torpedo.ejecting > 0.0 {
        // Still sliding out of the tube: it moves with the boat and starts its run at the
        // end of the eject time (twoteam/behaviour_spec_two_team.md 3.4 (A)).
        let boat = state.bodies[torpedo.shooter.index()];
        let f = boat.forward();
        body.position += glam::DVec3::new(f.x, 0.0, f.z) * boat.speed * DT;
        // It slides along its tube, its own length over the eject time (nose out first).
        let total = state.weapons.launchers[torpedo.shooter.index()]
            .as_ref()
            .map_or(EJECT_SECONDS, |l| l.eject_seconds)
            .max(DT);
        body.position += heading_vector(body.heading) * (params.length * DT / total);
        torpedo.ejecting -= DT;
        // It leaves with the boat's motion and gains speed on its run (`run::advance`).
        body.speed = boat.speed.max(0.0);
        if torpedo.ejecting <= 1e-9 {
            torpedo.ejecting = 0.0;
        }
        state.bodies[i] = body;
        state.weapons.runs[i] = Some(torpedo);
        return;
    }
    fill_targets(state, id, targets);
    let floor = state.seabed.depth_at(body.position.x, body.position.z);
    let outcome = run::advance(
        &mut body,
        &mut torpedo,
        params,
        targets,
        floor,
        (DT, SUBSTEPS),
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
        run::Outcome::UnderKeel { target, position } => {
            state.units[i].alive = false;
            state.bodies[i].speed = 0.0;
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
                    strength: params.impulse * reliability::UNDER_KEEL_FACTOR,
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
            // A soft graze of an armed pistol that fails runs on (B 2.7 (A)): it bounces off
            // the hull relative to the ship (`run::graze`), the pistol still armed, free to
            // strike and fire again; a harder dud ends the run.
            if failed
                && armed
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

/// How hard a unit's screws drive her (0..1), what an acoustic seeker hears: her speed over
/// her top speed on her present plant (diesels surfaced, electric submerged)
/// (twoteam/behaviour_spec_two_team.md 2.19 (A?): the item leaves the exact measure open).
fn loudness(state: &SimState, unit: UnitId, body: &crate::state::Body) -> f64 {
    let top = match &state.class_of(unit).params {
        ClassParams::Ship(p) => p.max_speed(),
        ClassParams::Submarine(p) if crate::physics::SubmarineParams::surfaced(body) => {
            p.ship.max_speed()
        }
        ClassParams::Submarine(p) => p.electric.max_speed,
        ClassParams::Torpedo(_) | ClassParams::Aircraft(_) => 0.0,
    };
    if top > 0.0 {
        (body.speed.abs() / top).min(1.0)
    } else {
        0.0
    }
}

/// A uniform number in [0, 1) from the scenario seed, the tick and the unit (no call-order
/// dependence; ADR 0016).
pub(super) fn roll(seed: u64, tick: u64, unit: UnitId) -> f64 {
    use opensh_core::rng::{GOLDEN, splitmix64, unit_f64};
    unit_f64(splitmix64(
        seed ^ tick.wrapping_mul(GOLDEN) ^ (u64::from(unit.0) << 32),
    ))
}
