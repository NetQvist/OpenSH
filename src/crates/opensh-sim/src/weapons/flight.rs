//! Torpedoes in the water per tick ([`update`]): the launchers' upkeep, each torpedo's run
//! and its outcome (part of [`super`]).

use super::*;

/// Launches due salvo torpedoes (`tdc::fire_due`), advances reloads and running torpedoes
/// by one tick; resolves hits and run-outs.
pub fn update(state: &mut SimState, events: &mut Vec<SimEvent>) {
    crate::tdc::fire_due(state, events);
    tick_launchers(state, events);
    let mut scratch = std::mem::take(&mut state.scratch.weapons);
    for i in state.live_ids().map(|id| id.index()) {
        advance_torpedo(state, i, &mut scratch.targets, events);
    }
    state.scratch.weapons = scratch;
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
    fill_targets(state, id, targets);
    let was_circling = torpedo
        .faults
        .circular_at
        .is_some_and(|d| torpedo.travelled >= d);
    let outcome = run::advance(&mut body, &mut torpedo, params, targets, DT, SUBSTEPS);
    if !was_circling
        && torpedo
            .faults
            .circular_at
            .is_some_and(|d| torpedo.travelled >= d)
    {
        events.push(SimEvent {
            tick: state.tick,
            kind: SimEventKind::TorpedoCircling { torpedo: id },
        });
    }
    let warhead = Warhead {
        impulse: params.impulse,
        propulsion: params.propulsion,
    };
    state.bodies[i] = body;
    let impact_roll = torpedo.faults.impact_roll;
    state.weapons.runs[i] = Some(torpedo);
    resolve(
        state,
        id,
        outcome,
        warhead,
        body.heading,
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
}

/// A torpedo's outcome this tick: running on, run out, premature, under the keel, or a
/// contact hit (or a dud: unarmed, the dated impact failure, the configured dud chance).
fn resolve(
    state: &mut SimState,
    id: UnitId,
    outcome: run::Outcome,
    params: Warhead,
    heading: f64,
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
        } => {
            state.units[i].alive = false;
            state.bodies[i].speed = 0.0;
            let dated = match state.weapons.config.date {
                Some(date) => {
                    let r = dated_reliability(state, date, params.propulsion);
                    let angle = heading - state.bodies[target.index()].heading;
                    reliability::impact_dud_chance(r.impact_square, r.impact_dud, angle)
                }
                _ => 0.0,
            };
            let dud = !armed
                || impact_roll < dated
                || roll(state.seed, tick.0, id) < state.weapons.config.dud_chance;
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
/// `out` (cleared first).
fn fill_targets(state: &SimState, torpedo: UnitId, out: &mut Vec<run::Target>) {
    crate::scratch::refill(
        out,
        state.live_ids().filter(|&t| t != torpedo).filter_map(|t| {
            let u = &state.units[t.index()];
            if !u.alive || u.kind == UnitKind::Torpedo {
                return None;
            }
            Some(run::Target {
                id: t,
                body: state.bodies[t.index()],
                hull: state.weapons.hulls[t.index()]?,
            })
        }),
    );
}

/// A uniform number in [0, 1) from the scenario seed, the tick and the unit (no call-order
/// dependence; ADR 0016).
pub(super) fn roll(seed: u64, tick: u64, unit: UnitId) -> f64 {
    use opensh_core::rng::{GOLDEN, splitmix64, unit_f64};
    unit_f64(splitmix64(
        seed ^ tick.wrapping_mul(GOLDEN) ^ (u64::from(unit.0) << 32),
    ))
}
