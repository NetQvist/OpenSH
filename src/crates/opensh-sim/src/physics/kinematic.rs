//! A ship or submarine out of play (`crate::detail`, [`crate::detail::Detail::Kinematic`]): its
//! helmsman's or convoy's course and speed orders followed kinematically, and the hand-back
//! of a convoy member to full detail ([`settle`]). Part of [`super`].
//!
//! Once a simulated second ([`FAR_TICKS`]) the speed follows the ordered speed (or
//! telegraph) with the hull's own speed dynamics from the data (`SpeedDynamics`; the
//! engines answer at once, no throttle or power ramp), less what the sea and the master's
//! heavy-weather limit take; the heading turns towards the ordered course at the steady
//! rate of a full rudder (with a rudder order and no course, at the steady rate of that
//! rudder; with neither, straight on) and the position moves along the arc; no rudder
//! movement, heel, pitch or wave motion, and a boat keeps her depth (a depth order waits
//! until she is in play). Far off only where a unit goes counts. The
//! engines and helm are left as the physics reads them, so the ship goes on at full detail
//! without a jump.

use super::*;

/// Ticks between two steps of a unit out of play (`step_ship_far`; one simulated second,
/// spread by unit id). *Our choice*: far from the player only where a unit goes counts.
pub const FAR_TICKS: u64 = 20;

/// One step of `dt` seconds of a ship or boat out of play (every [`FAR_TICKS`];
/// `speed_factor`: what flooding and the sea leave of its speed, as `step_ship` takes it;
/// `keel`: the keel depth a boat first seen here keeps as her ordered depth, 0 for a
/// ship): the speed follows the order with the hull's own dynamics,
/// the heading turns towards the ordered course at the steady rate of a full rudder, and
/// the position moves along the arc. Stable at any step; the hull is not modelled.
pub(super) fn step_ship_far(
    p: &ShipParams,
    row: &mut Row,
    body: &mut Body,
    speed_factor: f64,
    keel: f64,
    dt: f64,
) {
    init_row(row, body, &p.telegraph, p.max_speed(), keel);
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
    let handling = Handling::for_ship(p);
    let mut dynamics = SpeedDynamics::new(&p.propulsion, p.mass);
    dynamics.astern = handling.machinery.astern_factor();
    dynamics.turn_drag = handling.turn_drag;
    dynamics.max_speed *= speed_factor;
    row.throttle = wanted;
    if wanted != 0.0 {
        row.engine_dir = wanted.signum();
    }
    row.reversing = 0.0;
    body.speed = dynamics.step_turning(body.speed, wanted, body.turn_rate, p.hull.length, dt);
    let turn = match row.helm.ordered_course {
        Some(course) => {
            let most = handling
                .steady_rate(handling.max_rudder, body.speed, p.hull.length, false)
                .abs()
                * dt;
            model::angle_diff(course, body.heading).clamp(-most, most)
        }
        // A rudder order (no course): the steady turn of that rudder, the rudder kept.
        None => {
            let rudder = row
                .rudder_order
                .clamp(-handling.max_rudder, handling.max_rudder);
            row.helm.rudder = rudder;
            handling.steady_rate(rudder, body.speed, p.hull.length, false) * dt
        }
    };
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
    body.pitch = 0.0;
    body.roll = 0.0;
}

/// Sets unit `id`'s engines and helm as if it had held `course` at `speed` (m/s) for a
/// while: throttle and telegraph for the speed, the course ordered, the rudder amidships
/// and no turn (a convoy member handed back to full detail, `crate::detail`). Ships and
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
    let body = &mut state.bodies[i];
    body.heading = course;
    body.speed = speed;
    body.turn_rate = 0.0;
}
