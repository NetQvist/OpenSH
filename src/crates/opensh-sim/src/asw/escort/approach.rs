//! The attack run (twoteam/ai_escorts_spec_two_team.md 4 (A)) and ramming (part of
//! [`super`]).

use super::*;

/// The lead point of an attack: the contact's dead-reckoned position plus its remembered
/// course times depth × skill × speed / [`LEAD_DIVISOR`] (4.1 (A); an elite crew leads a
/// deep, moving boat by tens of metres, a green one aims almost at the boat, a boat on the
/// surface gets no lead). Returns the point and the contact's remembered speed (m/s).
pub(super) fn lead_point(row: &Escort, tick: Tick) -> (DVec3, f64) {
    let (at, speed) = row.reckoned(tick);
    let depth = row.depth.unwrap_or(0.0).max(0.0);
    let dir = flat(row.velocity).normalize_or_zero();
    (
        at + dir * (depth * row.skill.0 * speed / LEAD_DIVISOR),
        speed,
    )
}

/// Helm and speed of an attacking escort (4.1–4.5 (A)): steer for the lead point, on an
/// offset while 500 m to 3 km off when the leader's skill gives one; full speed when the
/// contact is in sight or on radar, when the point is beyond [`FULL_SPEED_BEYOND`] and
/// over the boat, else the boat's speed plus [`LISTEN_MARGIN`] (at least [`LISTEN_MIN`]);
/// the first escort to have the point [`LEAD_AHEAD`] ahead within [`LEAD_RANGE`] takes the
/// lead, the others so placed stop while it holds it; over the boat ([`OVER_BOX`]) the run
/// starts ([`run_patterns`] rolls the charges) and the helm is held; a passed point is
/// opened out from before the next run (*ours*). Fires the hedgehog in its window.
pub(super) fn attack_steer(
    row: &mut Escort,
    s: &Situation,
    ctx: &ThinkCtx,
    (fresh_quality, _fix_age): (Option<u8>, f64),
) -> (Helm, f64) {
    let tick = ctx.tick;
    let cfg = &ctx.cfg;
    let body = s.body;
    let full = s.full_speed.max(LISTEN_MIN.min(s.max_speed));
    let (aim, boat_speed) = lead_point(row, tick);
    if let Phase::Opening(from, distance) = row.phase {
        if horizontal_hypot(from - body.position) >= distance {
            row.phase = Phase::Approach;
            row.approach_since = tick;
        } else {
            return (Helm::Course(bearing_of(body.position - from)), full);
        }
    }
    let fwd = body.forward();
    let right = DVec3::new(body.heading.cos(), 0.0, body.heading.sin());
    let to = flat(aim - body.position);
    let d = to.length();
    let (ahead, side) = (to.dot(fwd), to.dot(right));

    // 4.4 (A): one escort runs in, the others wait.
    let window = d <= LEAD_RANGE && (LEAD_AHEAD.0..=LEAD_AHEAD.1).contains(&ahead);
    if row.lead && (ahead <= -LEAD_PASSED || d > LEAD_RANGE) {
        row.lead = false;
    } else if !row.lead && window && !s.other_lead {
        row.lead = true;
    }
    let wait = window && !row.lead && s.other_lead;

    // Over the boat (4.5 (A)).
    let over = ahead.abs() <= OVER_BOX && side.abs() <= OVER_BOX && !wait;
    // A boat in sight near the surface is not depth-charged: the escort comes on.
    let spare = s.in_sight && s.boat_depth.is_some_and(|d| d < NO_CHARGE_DEPTH);
    let deep_water = s.water.is_none_or(|w| w > SHALLOW_WATER);
    if over && !spare && deep_water {
        if row.run.is_none() {
            row.attacks += 1;
            row.run = Some(Run {
                aim,
                dropped: 0,
                next_drop: tick,
                next_throw: tick,
                hedgehog: false,
            });
        }
    } else if row.run.is_some() {
        row.run = None;
    }
    if let Some(run) = &mut row.run {
        run.aim = aim;
    }

    // The hedgehog (4.5 (A)): the point within its window ahead.
    let mut slowed = false;
    if let Some(h) = row.hedgehog().cloned() {
        let throw = h.throw_range();
        let fired = row.run.is_some_and(|r| r.hedgehog);
        if tick >= row.hedgehog_ready
            && !fired
            && !spare
            && side.abs() <= HEDGEHOG_WINDOW
            && (ahead - throw).abs() <= HEDGEHOG_WINDOW
        {
            if let Some(l) = row
                .launchers
                .iter_mut()
                .find(|l| l.kind == LauncherKind::Hedgehog && l.ammo > 0)
            {
                l.ammo -= 1;
            }
            row.hedgehog_ready = Tick(tick.0 + (h.reload / DT) as u64);
            row.hedgehog_salvos += 1;
            row.pending_salvo = Some((aim, h.clone()));
            if let Some(r) = &mut row.run {
                r.hedgehog = true;
            }
        }
        let since_salvo = h.reload - (row.hedgehog_ready.0.saturating_sub(tick.0) as f64 * DT);
        slowed = row.hedgehog_salvos > 0 && since_salvo < HEDGEHOG_SLOW_TIME;
    }

    // Speed (4.3 (A)).
    let seen = fresh_quality == Some(1);
    let speed = if wait {
        0.0
    } else if slowed {
        HEDGEHOG_SLOW_SPEED.min(s.max_speed)
    } else if over || seen || d > FULL_SPEED_BEYOND {
        full
    } else {
        (boat_speed + LISTEN_MARGIN)
            .max(LISTEN_MIN)
            .min(s.max_speed)
    };

    // The point passed: open out before the next run (*ours*).
    if ahead <= -LEAD_PASSED && d <= LEAD_RANGE && !over {
        row.phase = Phase::Opening(aim, cfg.open_distance);
        row.run = None;
        return (Helm::Course(body.heading), full);
    }
    if row.run.is_none() && age(tick, row.approach_since) > APPROACH_LIMIT && d > OVER_BOX {
        // Could not get there: run out and come in again.
        row.phase = Phase::Opening(flat(body.position), cfg.open_distance);
        row.approach_since = tick;
    }

    // Helm: held amidships over the boat (4.5 (A)), an offset approach (4.2 (A)), or
    // straight at the point.
    if over || slowed {
        return (Helm::Hold, speed);
    }
    let bearing = bearing_of(to);
    let offset = s.rolls.0 < s.leader_skill - OFFSET_CHANCE_LESS;
    if offset && (OFFSET_BAND.0..=OFFSET_BAND.1).contains(&d) {
        let a = (OFFSET_DEG.0 + (OFFSET_DEG.1 - OFFSET_DEG.0) * s.rolls.1).to_radians();
        // The target stays on the side it is on; it swings across when the point passes
        // through the bow (the drawn side while it is dead ahead).
        let rel = angle_diff(bearing, body.heading);
        let side = if rel.abs() < 1e-3 {
            if s.rolls.2 < 0.5 { 1.0 } else { -1.0 }
        } else {
            rel.signum()
        };
        return (Helm::Course(bearing - side * a), speed);
    }
    (Helm::Course(bearing), speed)
}

/// The course and flank speed to ram the escort's target if it is a surfaced submarine
/// with a fresh fix within [`RAM_RANGE`], with the target and whether the escort opens out
/// from it: the turning-circle tangent onto the intercept point (`ram::steer`; a pure
/// pursuit of a hull with the yaw lag overshoots, and circles a boat inside the circle).
pub(super) fn ram_course(
    state: &SimState,
    id: UnitId,
    fix_age: f64,
    max_speed: f64,
) -> Option<(f64, f64, UnitId, bool)> {
    let target = state.asw.rows[id.index()].target?;
    let info = state.units.get(target.index())?;
    if !info.alive || info.kind != crate::state::UnitKind::Submarine || fix_age > FRESH {
        return None;
    }
    let boat = state.bodies[target.index()];
    if !crate::physics::SubmarineParams::surfaced(&boat) || max_speed <= 0.0 {
        return None;
    }
    let me = state.bodies[id.index()];
    if horizontal_hypot(boat.position - me.position) > RAM_RANGE {
        return None;
    }
    let crate::state::ClassParams::Ship(p) = &state.class_of(id).params else {
        return None;
    };
    let rammer = crate::ram::Rammer {
        max_speed,
        ..crate::ram::Rammer::of(p, me.speed, true)
    };
    let (course, opening) = crate::ram::steer(state, id, target, &rammer, state.ram.opening(id));
    Some((course, max_speed, target, opening))
}
