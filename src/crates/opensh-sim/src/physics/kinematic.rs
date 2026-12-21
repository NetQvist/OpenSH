//! A ship or submarine out of play (`crate::detail`, [`crate::detail::Detail::Kinematic`]): its
//! helmsman's or convoy's course and speed orders followed kinematically, and the hand-back
//! of a convoy member to full detail (`settle`). Part of `super`.
//!
//! Once a simulated second ([`FAR_TICKS`]) the speed follows the ordered speed (or
//! telegraph) by a ship's way law in play (`engine::ship_way`: the screws' constant power
//! against the hull's resistance from the data; the engines answer at once, no throttle
//! ramp), less what the sea and the master's heavy-weather limit take and the way the turn
//! costs; the heading turns towards the
//! ordered course at the hull's own steady rate of a full rudder, weakened by its damage
//! (with a rudder order and no course, at the steady rate of that rudder; with neither,
//! straight on) and the position moves along the arc; no rudder movement, drift, heel,
//! pitch or wave motion, and a boat keeps her depth (a depth order waits until she is in
//! play). Far off only where a unit goes counts. The
//! engines and helm are left as the physics reads them, so the ship goes on at full detail
//! without a jump.

use super::*;

/// Ticks between two steps of a unit out of play (`step_ship_far`; one simulated second,
/// spread by unit id). *Our choice*: far from the player only where a unit goes counts.
pub const FAR_TICKS: u64 = 20;

/// One step of `dt` seconds of a ship or boat out of play (every [`FAR_TICKS`];
/// `speed_factor`: what flooding and the sea leave of its speed, as `step_ship` takes it;
/// `steer`: the hull's steering terms (`HullSteer::of_ship` or `of_boat`) with her rudder's
/// damage (`HullSteer::with_efficiency`); `keel`: the keel depth a boat first seen here
/// keeps as her ordered depth, 0 for a ship): the heading turns towards the ordered course
/// at the hull's own steady hard-over rate, the speed follows the order by the way law in
/// play (`engine::ship_way`) less the way that turn costs (`HullSteer::steady_turn_loss`,
/// × the square of the share of hard over's rate turned, *ours*), and the position moves
/// along the arc. The hull's drift is not modelled (she has none here).
pub(super) fn step_ship_far(
    p: &ShipParams,
    steer: &handling::HullSteer,
    row: &mut Row,
    body: &mut Body,
    speed_factor: f64,
    keel: f64,
    dt: f64,
) {
    init_row(row, body, &p.telegraph, p.max_speed(), keel);
    // No drift is carried out of play (`settle` and the step at full detail start from none).
    row.sway = 0.0;
    let max = p.max_speed();
    let held = heavy_weather::limit_order(&p.telegraph, max, row);
    let wanted = match row.helm.ordered_speed {
        Some(v) if row.telegraph_ordered => {
            let fraction = speed_fraction(&p.telegraph, v, max);
            row.helm.telegraph = nearest_step(&p.telegraph, fraction);
            fraction
        }
        _ if row.telegraph_ordered => p.telegraph.fraction(row.helm.telegraph),
        _ => row.throttle,
    };
    if let Some(ordered) = held {
        (row.helm.telegraph, row.helm.ordered_speed) = ordered;
    }
    let max_rudder = handling::SHIP_MAX_RUDDER;
    let mut dynamics = SpeedDynamics::new(&p.propulsion, p.mass);
    dynamics.max_speed *= speed_factor;
    row.throttle = wanted;
    if wanted != 0.0 {
        row.engine_dir = wanted.signum();
    }
    row.reversing = 0.0;
    let (turn, loss) = match row.helm.ordered_course {
        Some(course) => {
            let (rate, loss) = steer.steady_turn_loss(&dynamics, body.speed, max_rudder);
            let most = rate.abs() * dt;
            let turn = model::angle_diff(course, body.heading).clamp(-most, most);
            let share = if most > 0.0 { turn / most } else { 0.0 };
            (turn, loss * share * share)
        }
        // A rudder order (no course): the steady turn of that rudder, the rudder kept.
        None => {
            let rudder = row.rudder_order.clamp(-max_rudder, max_rudder);
            row.helm.rudder = rudder;
            let (rate, loss) = steer.steady_turn_loss(&dynamics, body.speed, rudder);
            (rate * dt, loss)
        }
    };
    body.speed = engine::ship_way(&dynamics, wanted, p.max_force, body, loss, dt);
    body.turn_rate = turn / dt;
    if row.helm.ordered_course.is_some() {
        // The helmsman sets the rudder again at full detail.
        row.helm.rudder = 0.0;
        row.rudder_order = 0.0;
    }
    let mid = opensh_core::angle::wrap_tau(body.heading + 0.5 * turn);
    let forward = opensh_core::angle::heading_vector(mid);
    body.position.x += forward.x * body.speed * dt;
    body.position.z += forward.z * body.speed * dt;
    body.heading = opensh_core::angle::wrap_tau(body.heading + turn);
    // Level and still: back in play her body starts from rest, not with old rates.
    body.pitch = 0.0;
    body.roll = 0.0;
    row.pitch_rate = 0.0;
    row.roll_rate = 0.0;
}

/// Sets unit `id`'s engines and helm as if it had held `course` at `speed` (m/s) for a
/// while: throttle and telegraph for the speed, the course ordered, the rudder amidships
/// and no turn or drift (a convoy member handed back to full detail, `crate::detail`). Ships and
/// submarines only.
pub(crate) fn settle(state: &mut SimState, id: UnitId, course: f64, speed: f64) {
    let i = id.index();
    let p = match &state.classes[state.units[i].class.0 as usize].params {
        ClassParams::Ship(p) => p,
        ClassParams::Submarine(p) => &p.ship,
        _ => return,
    };
    let (max, telegraph) = (p.max_speed(), &p.telegraph);
    let Some(row) = state.physics.rows.get_mut(i) else {
        return;
    };
    let fraction = speed_fraction(telegraph, speed, max);
    row.ready = true;
    row.throttle = fraction;
    if fraction != 0.0 {
        row.engine_dir = fraction.signum();
    }
    row.reversing = 0.0;
    row.telegraph_ordered = true;
    row.helm.ordered_speed = Some(speed);
    row.helm.telegraph = nearest_step(telegraph, fraction);
    row.helm.ordered_course = Some(course);
    row.helm.rudder = 0.0;
    row.rudder_order = 0.0;
    row.sway = 0.0;
    let body = &mut state.bodies[i];
    body.heading = course;
    body.speed = speed;
    body.turn_rate = 0.0;
}
