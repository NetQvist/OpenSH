//! Attack approaches: standing off, the depth-charge and hedgehog approaches, ramming, and
//! the pattern counts (part of [`super`]).

use super::*;

/// Keeps [`DIRECT_RANGE`] from the datum, bow on, slowly.
pub(super) fn standoff(row: &mut Escort, body: &crate::state::Body, speed: f64) -> (f64, f64) {
    let to = row.datum - body.position;
    let d = horizontal_hypot(to);
    if d > DIRECT_RANGE + 300.0 {
        (bearing_of(to), speed)
    } else if d < DIRECT_RANGE - 300.0 {
        (bearing_of(to) + std::f64::consts::PI, speed)
    } else {
        (bearing_of(to), 0.6 * speed)
    }
}

/// A depth-charge approach's inputs ([`charge_approach`]): the escort's body, the ASW
/// configuration and doctrine, the fix's age (s), the crew's aim rolls, the attack speed,
/// the tick and the escort.
#[derive(Clone, Copy)]
pub(super) struct Approach<'a> {
    pub(super) body: &'a crate::state::Body,
    pub(super) cfg: &'a crate::asw::AswConfig,
    pub(super) doctrine: &'a Doctrine,
    pub(super) fix_age: f64,
    pub(super) aim_roll: (f64, f64, f64),
    pub(super) speed: f64,
    pub(super) tick: Tick,
    pub(super) id: UnitId,
}

/// The approach of a depth-charge attack: aim at the boat's position one run ahead (plus
/// the crew's aim error), release when the aim point is half a pattern astern.
pub(super) fn charge_approach(
    row: &mut Escort,
    a: &Approach,
    events: &mut Vec<SimEvent>,
) -> (f64, f64) {
    let Approach {
        body,
        cfg,
        doctrine,
        fix_age,
        aim_roll,
        speed,
        tick,
        id,
    } = *a;
    // The charge's default depth and sink rate (the stock charge's without one).
    let (default_depth, fall_speed) = row
        .launchers
        .iter()
        .find(|l| l.ammo > 0 && l.kind != LauncherKind::Hedgehog)
        .map_or_else(
            || {
                let d = crate::asw::DepthChargeParams::default();
                (d.default_depth, d.fall_speed)
            },
            |l| (l.charge.default_depth, l.charge.fall_speed),
        );
    let err = row.skill.depth_error() * (2.0 * aim_roll.2 - 1.0);
    let depth = (row.depth.unwrap_or(default_depth) + err).max(default_depth.min(10.0));
    let to_datum = horizontal_hypot(row.datum - body.position);
    let lead = fix_age + to_datum / speed + depth / fall_speed.max(0.1);
    let miss = {
        let a = aim_roll.0 * std::f64::consts::TAU;
        heading_vector(a) * row.skill.aim_error() * aim_roll.1
    };
    let aim = flat(row.datum + row.velocity * lead + miss);
    let dist = horizontal_hypot(aim - body.position);
    let size = if row.creeping {
        doctrine.pattern_size * CREEP_FACTOR
    } else {
        doctrine.pattern_size
    };
    let interval = if row.creeping {
        CREEP_SPACING / speed.max(0.5)
    } else {
        cfg.drop_interval
    };
    let (rack_total, throwers) = pattern_counts(&row.launchers, size);
    let release =
        (f64::from(rack_total.saturating_sub(1)) / 2.0 * interval * speed).max(MIN_RELEASE);
    if dist <= release && row.run.is_none() {
        row.run = Some(Run {
            racks_left: rack_total,
            rack_total,
            dropped: 0,
            thrown: throwers == 0,
            next_drop: tick,
            setting: depth,
            interval,
        });
        row.attacks += 1;
        row.phase = Phase::Opening(aim, cfg.open_distance);
        events.push(SimEvent {
            tick,
            kind: SimEventKind::DepthChargesInWater {
                escort: id,
                count: rack_total + throwers,
            },
        });
        (row.last_course.unwrap_or(body.heading), speed)
    } else {
        if age(tick, row.approach_since) > APPROACH_LIMIT && row.run.is_none() {
            // Could not get there: run out and come in again.
            row.phase = Phase::Opening(flat(body.position), cfg.open_distance);
        }
        (bearing_of(aim - body.position), speed)
    }
}

/// The approach of a hedgehog attack: aim at the boat's position when the bombs reach
/// it; fire when the aim point is at the throw range ahead (the salvo leaves in
/// [`run_patterns`]).
pub(super) fn hedgehog_approach(
    row: &mut Escort,
    body: &crate::state::Body,
    h: &Launcher,
    fix_age: f64,
    aim_roll: (f64, f64, f64),
    speed: f64,
    tick: Tick,
) -> (f64, f64) {
    let speed = speed.min(HEDGEHOG_SPEED);
    let range = h.throw_range().max(50.0);
    let depth = row.depth.unwrap_or(50.0);
    let to_datum = horizontal_hypot(row.datum - body.position);
    let run = (to_datum - range).max(0.0) / speed.max(0.5);
    let lead = fix_age + run + depth / h.charge.fall_speed.max(0.1);
    let miss = {
        let a = aim_roll.0 * std::f64::consts::TAU;
        heading_vector(a) * 0.5 * row.skill.aim_error() * aim_roll.1
    };
    let aim = flat(row.datum + row.velocity * lead + miss);
    let to = aim - body.position;
    let dist = horizontal_hypot(to);
    let off = angle_diff(bearing_of(to), body.heading).abs();
    if dist <= range + 15.0 && dist >= range - 60.0 && off < 20f64.to_radians() {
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
        row.phase = Phase::Opening(aim, 400.0);
        (row.last_course.unwrap_or(body.heading), speed)
    } else if dist < range - 60.0 {
        row.phase = Phase::Opening(aim, 600.0);
        (row.last_course.unwrap_or(body.heading), speed)
    } else {
        if age(tick, row.approach_since) > APPROACH_LIMIT {
            row.phase = Phase::Opening(flat(body.position), 600.0);
        }
        (bearing_of(to), speed)
    }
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

/// (charges from the racks, throwers firing) for a pattern of `size`.
pub(super) fn pattern_counts(launchers: &[Launcher], size: u32) -> (u32, u32) {
    let throwers = launchers
        .iter()
        .filter(|l| l.kind == LauncherKind::Thrower && l.ammo > 0)
        .count() as u32;
    let rack_ammo: u32 = launchers
        .iter()
        .filter(|l| l.kind == LauncherKind::Rack)
        .map(|l| l.ammo)
        .sum();
    let rack_total = size.saturating_sub(throwers).min(rack_ammo);
    (rack_total, throwers)
}
