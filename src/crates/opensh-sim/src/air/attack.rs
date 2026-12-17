//! Attack runs: release, falling stores and what they strike, landing and falling.

use super::*;

/// Whether the aircraft is a level bomber (`level_bomber`, its cfg).
fn level_bomber(state: &SimState, id: UnitId) -> bool {
    state.air.rows[id.index()]
        .params
        .as_ref()
        .is_some_and(|p| p.level_bomber)
}

/// Spacing of the stick on the water (m): a level bomber's [`LEVEL_STICK_SPACING`], else
/// [`STICK_SPACING`].
fn stick_spacing(state: &SimState, id: UnitId) -> f64 {
    if level_bomber(state, id) {
        LEVEL_STICK_SPACING
    } else {
        STICK_SPACING
    }
}

/// Starts a run: the stick size and this run's aiming errors.
pub(super) fn start_run(state: &mut SimState, id: UnitId) {
    let i = id.index();
    let h = state.bodies[i].position.y.max(1.0);
    let usable = state.air.rows[i]
        .target
        .and_then(|t| prey_of(state, t))
        .map_or(0, |prey| usable_stores(&state.air.rows[i].stores, prey));
    let seed = state.seed;
    let tick = state.tick;
    let u = |salt: u64| unit_random(seed, tick, id, Stream::BombRun.salt() + salt);
    let along = crate::guns::ballistics::normal(u(1), u(2)) * (ALONG_ERROR + ALONG_ERROR_PER_M * h);
    let cross = crate::guns::ballistics::normal(u(3), u(4)) * CROSS_ERROR;
    // A torpedo goes alone.
    let level = level_bomber(state, id);
    let stick = if torpedo_next(state, id) {
        1
    } else if level {
        // A level bomber's whole load in one pass (twoteam/behaviour_spec_two_team.md 2.10 (A)).
        usize::MAX
    } else {
        STICK
    };
    let r = &mut state.air.rows[i];
    r.phase = AttackPhase::Run;
    r.run = Run {
        released: 0,
        stick: usable.min(stick),
        along_error: along,
        cross_error: cross,
        next: 0.0,
    };
}

/// In the run: release the stick when the impact point reaches the target.
pub(super) fn release(state: &mut SimState, id: UnitId, events: &mut Vec<SimEvent>) {
    let i = id.index();
    let body = state.bodies[i];
    let r = &state.air.rows[i];
    let Some(t) = r.target else { return };
    let tb = state.bodies[t.index()];
    let (tp, tv) = if holds(state, id, t) {
        (tb.position, tb.forward() * tb.speed)
    } else {
        let age = (state.tick.0 - r.datum_at.0) as f64 * DT;
        (r.datum + r.datum_velocity * age, r.datum_velocity)
    };
    let h = body.position.y.max(0.0);
    let fall = (2.0 * h / G).sqrt();
    let fwd = body.forward();
    let right = DVec3::new(body.heading.cos(), 0.0, body.heading.sin());
    let impact = body.position + fwd * body.speed * fall;
    let future = tp + tv * fall;
    let d = future - impact;
    let ahead = d.x * fwd.x + d.z * fwd.z;
    let across = d.x * right.x + d.z * right.z;
    let run = r.run;
    let half_stick = (run.stick.saturating_sub(1)) as f64 * stick_spacing(state, id) / 2.0;
    let mut released_now = false;
    let mut aim = body.heading;
    if run.released == 0 && torpedo_next(state, id) {
        // A torpedo: dropped when its point of entry is within its dropping range of the
        // target, the aircraft headed within the limit of the torpedo's course to it.
        match torpedo::drop_course(impact, tp + tv * fall, tv, run.along_error) {
            torpedo::Drop::Wait => return,
            torpedo::Drop::Missed => {
                state.air.rows[i].phase = AttackPhase::Breakaway;
                return;
            }
            torpedo::Drop::Release { course, range } => {
                if flight::angle_to(body.heading, course).abs() > torpedo::AIM_LIMIT {
                    state.air.rows[i].phase = AttackPhase::Breakaway;
                    return;
                }
                // The across error of the run, as an angle at the dropping range.
                aim = course + run.cross_error / range.max(1.0);
                released_now = true;
            }
        }
    } else if run.released == 0 {
        if ahead <= half_stick + run.along_error {
            if across.abs() > CROSS_LIMIT {
                // Not lined up: fly on and come round again.
                state.air.rows[i].phase = AttackPhase::Breakaway;
                return;
            }
            released_now = true;
        } else if ahead < -200.0 {
            state.air.rows[i].phase = AttackPhase::Breakaway;
            return;
        }
    } else {
        let r = &mut state.air.rows[i];
        r.run.next -= DT;
        released_now = r.run.next <= 0.0;
    }
    if !released_now {
        return;
    }
    // A ship takes bombs and straight torpedoes only (depth charges stay aboard for a
    // boat).
    let spacing = stick_spacing(state, id);
    let pick = prey_of(state, t).and_then(|prey| next_store(&state.air.rows[i].stores, prey));
    let r = &mut state.air.rows[i];
    let Some(store) = pick.map(|k| r.stores.remove(k)) else {
        r.phase = AttackPhase::Breakaway;
        return;
    };
    r.run.released += 1;
    r.run.next = spacing / body.speed.max(1.0);
    if let Some(t) = r.target {
        // The stick falling makes the attack plain even to a boat that never saw the
        // aircraft.
        announce(state, id, t, true, events);
    }
    let r = &mut state.air.rows[i];
    let position = body.position + right * r.run.cross_error;
    let velocity = fwd * body.speed + DVec3::Y * body.vertical_speed;
    // The first stick of depth charges of an aircraft brings a homing torpedo along
    // where the data set has them (`homing`).
    let homing =
        (r.run.released == 1 && r.attacks == 0 && !store.contact_fuse && store.torpedo.is_none())
            .then_some(r.target)
            .flatten();
    if r.run.released >= r.run.stick || r.stores.is_empty() {
        r.phase = AttackPhase::Breakaway;
        r.attacks += 1;
    }
    events.push(SimEvent {
        tick: state.tick,
        kind: SimEventKind::StoreReleased {
            aircraft: id,
            position,
        },
    });
    state.air.stores.push(FallingStore {
        aircraft: id,
        position,
        velocity,
        params: store,
        target: Some(t),
        aim,
    });
    if let Some(t) = homing {
        homing::drop(state, id, t, impact, events);
    }
}

/// Moves the falling stores; on the water they strike a hull or enter the sea.
pub(super) fn drop_stores(state: &mut SimState, events: &mut Vec<SimEvent>) {
    let mut landed = Vec::new();
    for s in &mut state.air.stores {
        s.velocity.y -= G * DT;
        s.position += s.velocity * DT;
        if s.position.y <= 0.0 {
            landed.push(s.clone());
        }
    }
    state.air.stores.retain(|s| s.position.y > 0.0);
    for (k, s) in landed.into_iter().enumerate() {
        let point = DVec3::new(s.position.x, 0.0, s.position.z);
        if let Some(t) = s.params.torpedo {
            torpedo::enter(state, &s, t, point, events);
            continue;
        }
        let struck = if s.params.contact_fuse {
            struck_hull(state, point)
        } else {
            None
        };
        if let Some(target) = struck {
            let position = DVec3::new(point.x, 0.5, point.z);
            events.push(SimEvent {
                tick: state.tick,
                kind: SimEventKind::StoreHit {
                    aircraft: s.aircraft,
                    target,
                    position,
                },
            });
            events.push(SimEvent {
                tick: state.tick,
                kind: SimEventKind::Explosion {
                    position,
                    strength: s.params.charge.impulse,
                },
            });
        } else {
            crate::asw::launch(
                state,
                s.aircraft,
                point,
                s.params.charge.default_depth,
                &s.params.charge,
                Stream::AircraftCharge.salt() + k as u64,
                events,
            );
        }
    }
}

/// The live ship or surfaced boat whose hull (waterline box) contains `point`.
pub(crate) fn struck_hull(state: &SimState, point: DVec3) -> Option<UnitId> {
    state.live_ids().find(|&id| {
        let info = &state.units[id.index()];
        if !info.alive || !matches!(info.kind, UnitKind::Ship | UnitKind::Submarine) {
            return false;
        }
        let body = &state.bodies[id.index()];
        if info.kind == UnitKind::Submarine && !SubmarineParams::surfaced(body) {
            return false;
        }
        let (l, b) = state.class_of(id).length_beam();
        let rel = point - body.position;
        let fwd = body.forward();
        let right = DVec3::new(body.heading.cos(), 0.0, body.heading.sin());
        (rel.x * fwd.x + rel.z * fwd.z).abs() <= l / 2.0
            && (rel.x * right.x + rel.z * right.z).abs() <= b / 2.0
    })
}

/// Landing (or ditching without fuel): the aircraft leaves the scenario.
pub(super) fn land(state: &mut SimState, id: UnitId, events: &mut Vec<SimEvent>, ditched: bool) {
    let i = id.index();
    state.air.rows[i].mode = AirMode::Landed;
    state.units[i].alive = false;
    state.units[i].removed = true;
    state.release_unit(id);
    events.push(SimEvent {
        tick: state.tick,
        kind: SimEventKind::AircraftLanded { unit: id, ditched },
    });
}

/// A shot-down aircraft glides into the sea with its engines off
/// (twoteam/behaviour_spec_two_team.md 11.4 (A)): it slows to its slowest flying speed and
/// sinks at [`parts::GLIDE_ANGLE`] below its path.
pub(super) fn fall(state: &mut SimState, id: UnitId, events: &mut Vec<SimEvent>) {
    let i = id.index();
    let min_speed = state.air.rows[i]
        .params
        .as_ref()
        .map_or(0.0, |p| p.min_speed);
    let body = &mut state.bodies[i];
    if body.position.y <= 0.0 {
        return;
    }
    body.speed = (body.speed - 2.0 * DT).max(min_speed.min(body.speed));
    let sink = -body.speed.max(1.0) * parts::GLIDE_ANGLE.tan();
    body.vertical_speed += (sink - body.vertical_speed).clamp(-G * DT, G * DT);
    body.roll = (body.roll + 0.3 * DT).min(1.2);
    body.pitch = body.vertical_speed.atan2(body.speed.max(1.0));
    let fwd = body.forward();
    body.position += fwd * body.speed * DT;
    body.position.y += body.vertical_speed * DT;
    if body.position.y <= 0.0 {
        body.position.y = 0.0;
        body.speed = 0.0;
        body.vertical_speed = 0.0;
        let position = body.position;
        events.push(SimEvent {
            tick: state.tick,
            kind: SimEventKind::AircraftCrashed { unit: id, position },
        });
    }
}
