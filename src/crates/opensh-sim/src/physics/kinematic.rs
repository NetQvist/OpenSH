//! A ship out of play (`crate::detail`, [`crate::detail::Detail::Kinematic`]): its
//! helmsman's or convoy's course and speed orders followed kinematically, and the hand-back
//! of a convoy member to full detail ([`settle`]). Part of [`super`].
//!
//! The speed follows the ordered speed (or telegraph) with the hull's own speed dynamics
//! from the data (`SpeedDynamics`, with the turn's drag; the engines answer at once, no
//! throttle or power ramp), less what the sea and the master's heavy-weather limit take;
//! the course helmsman, the rudder and the turn rate as at full detail (`step_steering`);
//! no heel, pitch or wave motion. The engines and helm are left as the physics reads them,
//! so the ship goes on at full detail without a jump.

use super::*;

/// One tick of a ship out of play (`speed_factor`: what flooding and the sea leave of
/// its speed, as `step_ship` takes it).
pub(super) fn step_ship_kinematic(
    p: &ShipParams,
    row: &mut Row,
    body: &mut Body,
    speed_factor: f64,
) {
    init_row(row, body, &p.telegraph, p.max_speed(), 0.0);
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
    body.speed = dynamics.step_turning(body.speed, wanted, body.turn_rate, p.hull.length, DT);
    // The course helmsman and the hull's turn response as at full detail.
    step_steering(&handling, p.hull.length, false, row, body, 1.0);
    advance(body, false);
    body.pitch = model::lag(body.pitch, 0.0, model::PITCH_TAU, DT);
    body.roll = model::lag(body.roll, 0.0, model::ROLL_TAU, DT);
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
