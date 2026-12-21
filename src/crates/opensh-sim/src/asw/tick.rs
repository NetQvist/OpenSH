//! The escorts' tick: orders expanded, charges sinking and bursting, boats jolted, launches.

use super::*;

/// Orders the player gives that imply another: rigging for silent running slows the
/// engines to ahead slow when they run faster than it (manual: silent running and slow
/// speed); an ordered speed already at or below ahead slow is kept.
pub fn expand_orders(state: &SimState, orders: &mut Vec<Order>) {
    for k in 0..orders.len() {
        let o = orders[k];
        if !matches!(o.command, Command::SilentRunning(true))
            || o.unit.index() >= state.units.len()
            || crate::crew::posts::refusal(state, &o).is_some()
        {
            continue;
        }
        let helm = state.physics.helm(o.unit);
        let slow = slow_speed(state, o.unit);
        if helm.ordered_speed.is_some_and(|v| v > slow)
            || order_index(helm.telegraph) > order_index(EngineOrder::Slow)
        {
            orders.push(Order {
                unit: o.unit,
                command: Command::Telegraph(EngineOrder::Slow),
            });
        }
    }
}

/// Speed of ahead slow for `unit` on its present plant (diesels surfaced, electric
/// submerged; m/s). An ordered speed at or below it is left alone by silent running.
pub(super) fn slow_speed(state: &SimState, unit: UnitId) -> f64 {
    let body = &state.bodies[unit.index()];
    match &state.class_of(unit).params {
        ClassParams::Submarine(p) => {
            let max = if crate::physics::SubmarineParams::surfaced(body) {
                p.ship.max_speed()
            } else {
                p.electric.max_speed
            };
            p.ship.telegraph.fraction(EngineOrder::Slow) * max
        }
        ClassParams::Ship(p) => p.telegraph.fraction(EngineOrder::Slow) * p.max_speed(),
        ClassParams::Torpedo(_) | ClassParams::Aircraft(_) => 0.0,
    }
}

/// The escorts decide and steer (after the helmsmen, before the orders are applied).
pub fn orders(state: &mut SimState, orders: &mut Vec<Order>, events: &mut Vec<SimEvent>) {
    escort::think(state, orders, events);
}

/// Runs the patterns, sinks and detonates the charges (after weapons, before damage).
pub fn update(state: &mut SimState, events: &mut Vec<SimEvent>) {
    let mut scratch = std::mem::take(&mut state.scratch.asw);
    neutral::update(state, events);
    escort::alarms(state, events, &mut scratch);
    escort::run_patterns(state, &mut scratch.launches, events);
    let tick = state.tick;
    state.asw.flares.retain(|f| f.until > tick);
    // Only the charges below read the hulls: without a charge in the water none are
    // taken. A live unit is never removed, so the live rows hold them all.
    scratch.boats.clear();
    if !state.asw.charges.is_empty() {
        scratch.boats.extend(
            state
                .live_ids()
                .filter(|&t| {
                    let u = &state.units[t.index()];
                    u.alive && matches!(u.kind, UnitKind::Submarine | UnitKind::Ship)
                })
                .map(|t| {
                    let (l, b) = state.class_of(t).length_beam();
                    let boat = state.units[t.index()].kind == UnitKind::Submarine;
                    (t, state.bodies[t.index()], l, b, boat)
                }),
        );
    }
    apply_kicks(state);
    let AswScratch {
        boats,
        exploded,
        jolted,
        ..
    } = &mut scratch;
    exploded.clear();
    // Every charge goes off at once on striking a hull (not its own ship's) or the sea bed,
    // a depth charge at its set depth, and none below `LOST_DEPTH`
    // (twoteam/behaviour_spec_two_team.md 2.4, 2.17 (A)).
    for c in &mut state.asw.charges {
        c.position.y -= c.params.fall_speed * DT;
        let depth = -c.position.y;
        let struck = boats.iter().any(|&(id, ref b, l, w, boat)| {
            id != c.escort
                && if boat {
                    on_hull(c.position, b, l, w)
                } else {
                    on_ship(c.position, b, state.weapons.hull(id))
                }
        });
        let bottom = state
            .seabed
            .depth_at(c.position.x, c.position.z)
            .is_some_and(|floor| depth >= floor);
        let blast = (
            (
                c.position,
                c.escort,
                c.params.impulse,
                c.params.explosion_range,
            ),
            c.params.damage,
        );
        if struck || bottom {
            exploded.push(blast);
            c.detonation_depth = 0.0;
        } else if !c.contact && depth >= c.detonation_depth && c.detonation_depth < LOST_DEPTH {
            c.position.y = -c.detonation_depth;
            exploded.push(((c.position, blast.0.1, blast.0.2, blast.0.3), blast.1));
        } else if depth >= c.detonation_depth.min(LOST_DEPTH) {
            // A contact bomb past its depth, or a charge set or sunk below the depth where
            // charges are lost: gone without effect.
            c.detonation_depth = 0.0;
        }
    }
    state
        .asw
        .charges
        .retain(|c| -c.position.y < c.detonation_depth);
    state.asw.detonations.clear();
    for (k, &((position, escort, strength, range), d)) in exploded.iter().enumerate() {
        let effect = d.min_effect
            + (d.max_effect - d.min_effect)
                * roll(state, tick, escort, Stream::ChargeEffect.salt() + k as u64);
        state.asw.detonations.push(Detonation {
            position,
            effect,
            damage: d,
            impulse: strength,
            range,
        });
        jolt_boats(state, jolted, position, strength, range);
        state.sensors.acoustic.add_disturbance(position, tick);
        // The data set's charge disturbance (OAE): a slot of the enemy impairment's ring.
        if let Some(c) = state.tuning.sensor_factors.charge_disturbance {
            state.sensors.acoustic.impairment.record_charge(tick, &c);
        }
        events.push(SimEvent {
            tick,
            kind: SimEventKind::Explosion { position, strength },
        });
        events.push(SimEvent {
            tick,
            kind: SimEventKind::DepthChargeDetonated {
                position,
                strength,
                range,
            },
        });
    }
    state.scratch.asw = scratch;
}

/// Jolts every live boat within `range` of a charge going off at `position`: a lurch now
/// (roll and pitch away from the blast, heave away from it) and the smaller kicks of
/// [`JOLT_AFTER`] later. Physics lets the kicks die away (roll, pitch and vertical speed
/// lag back to their wanted values). No damage: that is `damage`'s, from the record.
pub(super) fn jolt_boats(
    state: &mut SimState,
    boats: &mut Vec<UnitId>,
    position: DVec3,
    impulse: f64,
    range: f64,
) {
    let tick = state.tick;
    refill(
        boats,
        state.live_ids().filter(|&t| {
            let u = &state.units[t.index()];
            u.alive && u.kind == UnitKind::Submarine
        }),
    );
    for &unit in boats.iter() {
        let Some(distance) = crate::damage::distance_to_hull(state, unit, position) else {
            continue;
        };
        let s = jolt_strength(impulse, distance, range);
        if s <= 0.0 {
            continue;
        }
        let b = state.bodies[unit.index()];
        let away = b.position - position;
        let right = DVec3::new(b.heading.cos(), 0.0, b.heading.sin());
        let sign = |v: f64| if v >= 0.0 { 1.0 } else { -1.0 };
        // A blast to port heels her to starboard; one astern lifts the stern (bow down);
        // one below lifts her.
        // The push acts at the hull's nearest point: its direction sets the roll, pitch and
        // heave (the point's lever is ours: a fixed lurch per unit of push).
        let near = crate::damage::nearest_on_hull(state, unit, position).unwrap_or(b.position);
        let away = if (near - position).length_squared() > 1e-6 {
            near - position
        } else {
            away
        };
        let roll = JOLT_ROLL * s * sign(away.dot(right));
        let pitch = -JOLT_PITCH * s * sign(away.dot(b.forward()));
        // The push changes her speed by the impulse over her mass in long tons, away from
        // the charge (2.17 (A), round 9); only its vertical part is kept (no sway or surge
        // state for a jolt).
        let mass = match &state.class_of(unit).params {
            ClassParams::Submarine(p) if !crate::physics::SubmarineParams::surfaced(&b) => {
                p.submerged_mass.max(p.ship.mass)
            }
            ClassParams::Submarine(p) => p.ship.mass,
            _ => 0.0,
        } + state.damage.flood_mass(unit);
        let heave = jolt_speed(impulse, distance, range, mass) * away.normalize_or_zero().y;
        // A data set may have the blast push her off her depth (GWX).
        let push = if crate::physics::SubmarineParams::surfaced(&b) {
            0.0
        } else {
            state.tuning.charge_push.max(0.0) * s * sign(away.y)
        };
        state.asw.kicks.push(Kick {
            at: tick,
            unit,
            roll,
            pitch,
            heave,
            push,
            strength: s,
        });
        for (k, ((early, late), share)) in JOLT_AFTER.into_iter().enumerate() {
            let r = super::roll(
                state,
                tick,
                unit,
                Stream::ChargeEffect.salt() + 0x4B1C_0000 + k as u64,
            );
            let delay = early + (late - early) * r;
            state.asw.kicks.push(Kick {
                at: Tick(tick.0 + (delay / DT).round().max(1.0) as u64),
                unit,
                roll: roll * share,
                pitch: pitch * share,
                heave: heave * share,
                push: push * share,
                strength: s * share.abs(),
            });
        }
    }
    apply_kicks(state);
}

/// Applies the kicks that are due and carries on the pushes ([`PUSH_SPEED`]).
pub(super) fn apply_kicks(state: &mut SimState) {
    let mut pushes = std::mem::take(&mut state.asw.pushes);
    pushes.retain_mut(|(unit, left)| {
        if !state.units[unit.index()].alive {
            return false;
        }
        let step = left.abs().min(PUSH_SPEED * DT).copysign(*left);
        state.bodies[unit.index()].position.y += step;
        *left -= step;
        left.abs() > 1e-6
    });
    state.asw.pushes = pushes;
    let tick = state.tick;
    let (due, later): (Vec<Kick>, Vec<Kick>) =
        state.asw.kicks.drain(..).partition(|k| k.at <= tick);
    state.asw.kicks = later;
    for k in due {
        if !state.units[k.unit.index()].alive {
            continue;
        }
        let b = &mut state.bodies[k.unit.index()];
        b.roll += k.roll;
        b.pitch += k.pitch;
        b.vertical_speed += k.heave;
        if k.push != 0.0 {
            state.asw.pushes.push((k.unit, k.push));
        }
        state.asw.felt.retain(|(u, ..)| *u != k.unit);
        state.asw.felt.push((k.unit, tick, k.strength));
    }
}

/// A boat's hull, for a charge striking it, reaches this far above her reference point (m;
/// [`on_hull`]).
pub const BOAT_HULL_TOP: f64 = 3.0;

/// True if `p` touches the hull of a boat at `b` (length `l`, beam `w`; height from the
/// reference point −8 .. +[`BOAT_HULL_TOP`] m, a guess for a hull about 5 m deep plus the
/// tower).
pub(super) fn on_hull(p: DVec3, b: &Body, l: f64, w: f64) -> bool {
    let d = p - b.position;
    let fwd = b.forward();
    let right = DVec3::new(b.heading.cos(), 0.0, b.heading.sin());
    d.dot(fwd).abs() <= 0.5 * l
        && d.dot(right).abs() <= 0.5 * w + 0.5
        && (-8.0..=BOAT_HULL_TOP).contains(&d.y)
}

/// True if `p` lies inside a ship's hull box (`hull`, from `weapons`: length × beam, keel to
/// the box's top); a ship without one is never struck.
pub(super) fn on_ship(p: DVec3, b: &Body, hull: Option<crate::weapons::run::Hull>) -> bool {
    let Some(h) = hull else {
        return false;
    };
    let d = p - b.position;
    let right = DVec3::new(b.heading.cos(), 0.0, b.heading.sin());
    d.dot(b.forward()).abs() <= 0.5 * h.length
        && d.dot(right).abs() <= 0.5 * h.beam
        && (-h.draught..=h.freeboard).contains(&d.y)
}

/// Puts one contact-fused bomb (hedgehog) in the water at `position`.
pub fn launch_contact(
    state: &mut SimState,
    escort: UnitId,
    position: DVec3,
    params: &DepthChargeParams,
) {
    state.asw.charges.push(DepthCharge {
        escort,
        position: DVec3::new(position.x, 0.0, position.z),
        detonation_depth: params.default_depth.max(1.0),
        params: params.clone(),
        contact: true,
    });
}

/// An escort fires a star shell over `position` (`StarShell`; it lights the sea for
/// [`FLARE_TIME`]).
pub fn fire_star_shell(
    state: &mut SimState,
    escort: UnitId,
    position: DVec3,
    events: &mut Vec<SimEvent>,
) {
    let tick = state.tick;
    let position = DVec3::new(position.x, 0.0, position.z);
    let r = roll(
        state,
        tick,
        escort,
        0x5B_0000 + state.asw.flares.len() as u64,
    );
    state.asw.flares.push(Flare {
        escort,
        position,
        until: Tick(tick.0 + (FLARE_TIME / DT) as u64),
        height: FLARE_HEIGHT.0 + (FLARE_HEIGHT.1 - FLARE_HEIGHT.0) * r,
    });
    events.push(SimEvent {
        tick,
        kind: SimEventKind::StarShell { escort, position },
    });
}

/// Puts one charge in the water (used by the patterns and by tests).
pub fn launch(
    state: &mut SimState,
    escort: UnitId,
    position: DVec3,
    setting: f64,
    params: &DepthChargeParams,
    salt: u64,
    events: &mut Vec<SimEvent>,
) {
    let r = unit_random(
        state.seed,
        state.tick,
        escort,
        Stream::ChargeDepth.salt() + salt,
    );
    let depth = (setting + params.depth_precision * (2.0 * r - 1.0)).max(2.0);
    let position = DVec3::new(position.x, 0.0, position.z);
    state.asw.charges.push(DepthCharge {
        escort,
        position,
        detonation_depth: depth,
        params: params.clone(),
        contact: false,
    });
    events.push(SimEvent {
        tick: state.tick,
        kind: SimEventKind::DepthChargeLaunched {
            escort,
            position,
            depth,
        },
    });
}
