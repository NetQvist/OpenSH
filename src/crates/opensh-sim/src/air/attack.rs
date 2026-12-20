//! Attack runs: release, falling stores and what they strike, landing and falling.

use super::*;

/// Whether the aircraft is a level bomber (`level_bomber`, its cfg).
fn level_bomber(state: &SimState, id: UnitId) -> bool {
    state.air.rows[id.index()]
        .params
        .as_ref()
        .is_some_and(|p| p.level_bomber)
}

/// Half-width of the release window (m) of a crew of `skill` (0.2 green .. 1 elite):
/// 500 - 450 x skill, 410 m to 50 m (twoteam/behaviour_spec_two_team.md 11.5 (A)).
pub fn release_half_width(skill: f64) -> f64 {
    (RELEASE_WINDOW_BASE - RELEASE_WINDOW_PER_SKILL * skill.clamp(0.0, 1.0)).max(0.0)
}

/// The window a pass of `stores` stores releases in (m, half-width): the crew's, and for a
/// level bomber 40 m more per extra bomb.
fn window_of(state: &SimState, id: UnitId, stores: usize) -> f64 {
    let base = release_half_width(crate::asw::crew_skill(state, id));
    if level_bomber(state, id) {
        base + RELEASE_WINDOW_PER_EXTRA_BOMB * stores.saturating_sub(1).min(1000) as f64
    } else {
        base
    }
}

/// How early in its window a level bomber's stick goes (m ahead of the ideal point), drawn
/// from the uniform `u`: about half a window on average (twoteam/behaviour_spec_two_team.md
/// 11.5 (A)).
fn early_by(window: f64, u: f64) -> f64 {
    window * u
}

/// The release rate (per s) of an aircraft other than a level bomber inside its window:
/// its ground speed over half of (the distance left to the drop point + the window), at most
/// [`RELEASE_RATE_MAX`] (twoteam/behaviour_spec_two_team.md 11.5 (A)); drawn afresh every
/// moment, after a release as before.
pub fn release_rate(speed: f64, ahead: f64, window: f64) -> f64 {
    let half = (ahead + window).max(0.0) / 2.0;
    if half <= 0.0 {
        return RELEASE_RATE_MAX;
    }
    (speed.max(0.0) / half).min(RELEASE_RATE_MAX)
}

/// The largest miss of the aim point across the track at which a store is let go (m):
/// 50 m + (1 − skill) × a tenth of the height (*ours*). Nothing is drawn at random across
/// the track.
pub fn cross_limit(skill: f64, height: f64) -> f64 {
    CROSS_LIMIT_BASE + (1.0 - skill.clamp(0.0, 1.0)) * CROSS_HEIGHT_SHARE * height.max(0.0)
}

/// Whether a crew of `skill` at `height` may let a store go with the aim point `ahead` m
/// beyond and `across` m to the side of its stores' point of impact ([`drop_miss`]) and
/// `below` m under the aircraft (*ours*): the aim point inside the along-track window
/// `window` (both ways), within [`cross_limit`] across the track, and at least
/// [`RELEASE_MIN_ABOVE_TARGET`] below.
pub fn in_release_window(
    (ahead, across): (f64, f64),
    window: f64,
    skill: f64,
    height: f64,
    below: f64,
) -> bool {
    ahead.abs() <= window
        && across.abs() <= cross_limit(skill, height)
        && below >= RELEASE_MIN_ABOVE_TARGET
}

/// Where a store let go now comes down (its height is the aircraft's). It leaves with the
/// aircraft's own velocity (11.5 (A)): in a dive it falls the height in less time than from
/// level flight.
fn drop_point(body: &crate::state::Body) -> DVec3 {
    let h = body.position.y.max(0.0);
    let vy = body.vertical_speed;
    let fall = (vy + (vy * vy + 2.0 * G * h).sqrt()) / G;
    body.position + body.forward() * body.speed * fall
}

/// Where `target` lies from [`drop_point`]: metres beyond it along the aircraft's track and
/// to starboard of it.
pub fn drop_miss(body: &crate::state::Body, target: DVec3) -> (f64, f64) {
    let fwd = body.forward();
    let right = DVec3::new(-fwd.z, 0.0, fwd.x);
    let d = target - drop_point(body);
    (d.x * fwd.x + d.z * fwd.z, d.x * right.x + d.z * right.z)
}

/// Starts a run: the stick size, and for a level bomber how early in the window it goes.
pub(super) fn start_run(state: &mut SimState, id: UnitId) {
    let i = id.index();
    let usable = state.air.rows[i]
        .target
        .and_then(|t| prey_of(state, t))
        .map_or(0, |prey| usable_stores(&state.air.rows[i].stores, prey));
    let level = level_bomber(state, id);
    // The aircraft's level-bomber setting decides (twoteam/behaviour_spec_two_team.md 2.10
    // (A)): a level bomber drops its whole load in one pass as a stick; any other aircraft
    // one store per release, several in a pass when the chance comes again, and more passes
    // while stores remain. Aerial torpedoes go the same way (11.5 (A)).
    let along = if level {
        let u = unit_random(state.seed, state.tick, id, Stream::BombRun.salt() + 1);
        early_by(window_of(state, id, usable), u)
    } else {
        0.0
    };
    let r = &mut state.air.rows[i];
    r.phase = AttackPhase::Run;
    r.run = Run {
        released: 0,
        stick: usable,
        along_error: along,
        next: 0.0,
    };
}

/// In the run: let stores go as the impact point reaches the target.
pub(super) fn release(state: &mut SimState, id: UnitId, events: &mut Vec<SimEvent>) {
    let i = id.index();
    let body = state.bodies[i];
    let r = &state.air.rows[i];
    let Some(t) = r.target else { return };
    // The crew judges the drop against where the target is now, not where it will be when
    // the store comes down: only the lead of the dive ([`super::think::dive_lead`]) allows
    // for its way, so a store falls short of a target running away and behind a crossing one
    // by the target's way in the fall less that lead.
    let (tp, _) = target_track(state, id);
    let (ahead, across) = drop_miss(&body, tp);
    let impact = drop_point(&body);
    let fwd = body.forward();
    let run = r.run;
    let level = level_bomber(state, id);
    let window = window_of(state, id, run.stick);
    let released_now = if level && run.released > 0 {
        // A level bomber's later stores follow by the stick's spacing.
        let r = &mut state.air.rows[i];
        r.run.next -= DT;
        r.run.next <= 0.0
    } else {
        let to = tp - body.position;
        let target_ahead = to.x * fwd.x + to.z * fwd.z > 0.0;
        if !target_ahead {
            // Past the target: fly on, climb out and come round again
            // (twoteam/behaviour_spec_two_team.md 11.5 (A)). Not when the drop point has
            // passed the window: high in the run in, before the dive, the drop point from
            // level flight lies beyond the target, and the dive brings it back.
            let r = &mut state.air.rows[i];
            if r.run.released > 0 {
                r.attacks += 1;
            }
            r.phase = AttackPhase::Breakaway;
            return;
        }
        // Let go only inside the window (a hard limit both ways), with the target ahead and
        // at least 20 m below, and the path within the skill's cross-track limit (*ours*).
        let skill = crate::asw::crew_skill(state, id);
        let below = body.position.y - tp.y;
        if !in_release_window((ahead, across), window, skill, body.position.y, below) {
            return;
        }
        if level {
            let half_stick = run.stick.saturating_sub(1) as f64 * LEVEL_STICK_SPACING / 2.0;
            ahead <= half_stick + run.along_error
        } else {
            // Within the larger of 3 s of flight and 250 m of the target, then a chance
            // every moment.
            let gate = (RELEASE_GATE_TIME * body.speed).max(RELEASE_GATE_MIN);
            let u = unit_random(state.seed, state.tick, id, Stream::BombRun.salt() + 8);
            horizontal(to) <= gate && u < release_rate(body.speed, ahead, window) * DT
        }
    };
    if !released_now {
        return;
    }
    // A ship takes bombs and straight torpedoes only (depth charges stay aboard for a
    // boat).
    let pick = prey_of(state, t).and_then(|prey| next_store(&state.air.rows[i].stores, prey));
    let r = &mut state.air.rows[i];
    let Some(store) = pick.map(|k| r.stores.remove(k)) else {
        r.phase = AttackPhase::Breakaway;
        return;
    };
    r.run.released += 1;
    r.run.next = LEVEL_STICK_SPACING / body.speed.max(1.0);

    if let Some(t) = r.target {
        // The stick falling makes the attack plain even to a boat that never saw the
        // aircraft.
        announce(state, id, t, true, events);
    }
    let r = &mut state.air.rows[i];
    // The store leaves with the aircraft's own velocity and falls freely (11.5 (A)).
    let position = body.position;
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
        aim: body.heading,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_release_window_narrows_with_skill() {
        // 11.5 (A): half-width 500 - 450 x skill, 410 m green to 50 m elite.
        assert!((release_half_width(0.2) - 410.0).abs() < 1e-9);
        assert!((release_half_width(1.0) - 50.0).abs() < 1e-9);
        assert!(release_half_width(0.6) < release_half_width(0.4));
    }

    #[test]
    fn the_dive_leads_the_target_by_height_and_skill_only_inside_half_the_reach() {
        use super::super::think::dive_lead;
        // Beyond half the reach the run-in heads straight at the target.
        assert_eq!(dive_lead(1300.0, 2500.0, 300.0, 0.8), 0.0);
        // A veteran at 100 m leads by 5 s, a green crew by 2 s; higher, longer.
        assert!((dive_lead(1000.0, 2500.0, 100.0, 0.8) - 5.0).abs() < 1e-9);
        assert!((dive_lead(1000.0, 2500.0, 100.0, 0.2) - 2.0).abs() < 1e-9);
        assert!(dive_lead(1000.0, 2500.0, 200.0, 0.8) > dive_lead(1000.0, 2500.0, 100.0, 0.8));
        assert_eq!(dive_lead(1000.0, 2500.0, -5.0, 0.8), 0.0);
    }

    #[test]
    fn the_drop_is_judged_against_the_target_where_it_is_now() {
        // Level at 100 m, 100 m/s north: a store falls for about 4.5 s and lands about 452 m
        // on.
        let body = crate::state::Body {
            position: DVec3::new(0.0, 100.0, 0.0),
            heading: 0.0,
            speed: 100.0,
            ..Default::default()
        };
        let throw = 100.0 * (2.0 * 100.0 / G).sqrt();
        let (ahead, across) = drop_miss(&body, DVec3::new(0.0, 0.0, -throw));
        assert!(ahead.abs() < 1e-9 && across.abs() < 1e-9);
        // A target 30 m to starboard of that point and 40 m short of it.
        let (ahead, across) = drop_miss(&body, DVec3::new(30.0, 0.0, -(throw - 40.0)));
        assert!((ahead + 40.0).abs() < 1e-9, "{ahead}");
        assert!((across - 30.0).abs() < 1e-9, "{across}");
        // In a dive the store is down sooner and lands nearer.
        let diving = crate::state::Body {
            vertical_speed: -40.0,
            ..body
        };
        assert!(drop_miss(&diving, DVec3::ZERO).0 > drop_miss(&body, DVec3::ZERO).0);
    }

    #[test]
    fn a_target_crossing_fast_enough_to_carry_the_drop_wide_is_dived_on_earlier() {
        use super::super::think::{
            attack_height, dive_start, drop_goes_wide, push_over_time, run_in,
        };
        use crate::physics::KNOT;
        let p = AircraftParams::stand_in_patrol();
        let reach = run_in(&p);
        let approach = reach * APPROACH_HEIGHT_ANGLE.tan();
        // Elevator travel (1 s), then the path turning at 10°/s.
        assert!((push_over_time(0.0) - 1.0).abs() < 1e-9);
        assert!((push_over_time(-20f64.to_radians()) - 3.0).abs() < 1e-9);
        // A veteran crew (0.8): 17 kn across goes wide either way, 10 kn or a target coming
        // straight on does not; a green crew's wider limit takes 17 kn too.
        assert!(drop_goes_wide(&p, 0.8, 17.0 * KNOT));
        assert!(drop_goes_wide(&p, 0.8, -17.0 * KNOT));
        assert!(!drop_goes_wide(&p, 0.8, 10.0 * KNOT));
        assert!(!drop_goes_wide(&p, 0.8, 0.0));
        assert!(!drop_goes_wide(&p, 0.2, 17.0 * KNOT));
        // Not wide: half the reach, whatever the height.
        assert_eq!(dive_start(&p, approach, false), reach / 2.0);
        assert_eq!(dive_start(&p, 100.0, false), reach / 2.0);
        // Wide: earlier by the push-over into the dive from its height at half the reach.
        let angle = (approach / (reach / 2.0)).atan();
        let full = reach / 2.0 + push_over_time(angle) * p.max_speed;
        assert!((dive_start(&p, approach, true) - full).abs() < 1e-6);
        assert!(dive_start(&p, approach / 2.0, true) < full);
        assert!((dive_start(&p, 0.0, true) - (reach / 2.0 + p.max_speed)).abs() < 1e-6);
        // Outside the start the approach height (never below the floor); inside it the aim
        // below the target's top.
        assert_eq!(
            attack_height(full + 1.0, 5.0, reach, full, 100.0),
            approach.max(100.0)
        );
        let aim = attack_height(500.0, 5.0, reach, full, 100.0);
        assert!((aim - (5.0 - DIVE_AIM_ANGLE.tan() * 500.0)).abs() < 1e-9);
    }

    #[test]
    fn the_release_window_at_two_skills() {
        // At 300 m: an elite crew (1.0) lets go within 50 m of the aim point across the
        // track, a green one (0.2) within 74 m; never on a target less than 20 m below.
        let window = 100.0;
        assert!(in_release_window((10.0, 49.0), window, 1.0, 300.0, 300.0));
        assert!(!in_release_window((10.0, 51.0), window, 1.0, 300.0, 300.0));
        assert!(in_release_window((10.0, -73.0), window, 0.2, 300.0, 300.0));
        assert!(!in_release_window((10.0, -75.0), window, 0.2, 300.0, 300.0));
        assert!(!in_release_window((0.0, 0.0), window, 0.2, 300.0, 19.0));
        assert!(in_release_window((0.0, 0.0), window, 0.2, 300.0, 20.0));
        // Along the track the window holds both ways.
        assert!(!in_release_window((-101.0, 0.0), window, 1.0, 300.0, 300.0));
    }

    #[test]
    fn skill_tightens_the_cross_track_miss() {
        // 50 m + (1 - skill) x a tenth of the height.
        assert!((cross_limit(1.0, 300.0) - 50.0).abs() < 1e-9);
        assert!((cross_limit(0.2, 300.0) - 74.0).abs() < 1e-9);
        assert!(cross_limit(0.2, 300.0) > cross_limit(0.6, 300.0));
    }

    #[test]
    fn the_release_chance_is_drawn_every_moment_and_grows_towards_the_drop_point() {
        // 11.5 (A): ground speed / half of (distance left + window), at most 4 a second.
        assert!((release_rate(100.0, 300.0, 100.0) - 0.5).abs() < 1e-12);
        assert!(release_rate(100.0, 0.0, 100.0) > release_rate(100.0, 300.0, 100.0));
        assert_eq!(release_rate(100.0, -100.0, 100.0), RELEASE_RATE_MAX);
        assert_eq!(release_rate(100.0, 20.0, 30.0), RELEASE_RATE_MAX);
        // A level bomber goes about half a window early on average.
        let mean = (0..1000)
            .map(|k| early_by(100.0, (f64::from(k) + 0.5) / 1000.0))
            .sum::<f64>()
            / 1000.0;
        assert!((mean - 50.0).abs() < 0.1);
    }
}
