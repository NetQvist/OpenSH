//! Point-mass flight model of an aircraft (owner: air). Pure functions on a [`Body`].
//!
//! The aircraft flies coordinated turns: the bank angle gives the turn rate `g·tan φ / v`;
//! it climbs and descends at limited rates and changes speed at a limited acceleration.
//! `Body::speed` is the horizontal speed, `position.y` the height above the sea,
//! `vertical_speed` the climb rate, `roll` the bank (positive = right wing down, turning
//! to starboard) and `pitch` the flight-path angle. Every constant is a *guess* within
//! the historical figures of patrol aircraft (no data: `unit_Airplane` has drag numbers
//! only).

use std::f64::consts::{PI, TAU};

use glam::DVec3;

use crate::state::Body;

/// Gravity (m/s²).
const G: f64 = 9.81;
/// Bank angle on patrol (rad). *Guess.*
pub const PATROL_BANK: f64 = 30.0 * PI / 180.0;
/// Bank angle in an attack (rad). *Guess.*
pub const ATTACK_BANK: f64 = 45.0 * PI / 180.0;
/// Largest climb rate (m/s; *historical order*: patrol aircraft 3–6 m/s).
pub const CLIMB_RATE: f64 = 5.0;
/// Largest sink rate (m/s; a diving approach). *Guess.*
pub const DESCENT_RATE: f64 = 12.0;
/// Largest change of the climb or sink rate (m/s²). *Guess.*
pub const VERTICAL_ACCELERATION: f64 = 3.0;
/// The elevator's largest deflection (rad; 10°).
pub const ELEVATOR_LIMIT: f64 = 10.0 * PI / 180.0;
/// How fast the elevator moves (rad/s; 10°/s).
pub const ELEVATOR_RATE: f64 = 10.0 * PI / 180.0;
/// The path-angle rate (rad/s) full deflection gives at top speed; it grows with the square
/// of the airspeed (`documentation/open-values/escorts-aircraft.md`; A?; the original has no fixed
/// rate, the elevator's force grows with the airspeed squared and a lift figure from the top speed;
/// "a cap of about 10° a second of path angle at full deflection is an acceptable stand-in").
pub const PITCH_RATE_FULL: f64 = 10.0 * PI / 180.0;
/// The pitch command (in full deflections) per unit of the sine of the path error
/// (`documentation/open-values/escorts-aircraft.md`; 20, full deflection at about 3° of error).
pub const ELEVATOR_GAIN: f64 = 20.0;
/// The command taken off per rad/s of pitch rate (`documentation/open-values/escorts-aircraft.md`;
/// 15, cancelling full deflection at about 3.8°/s).
pub const ELEVATOR_DAMPING: f64 = 15.0;
/// The command added per unit of the size of the rudder command, a pull in turns
/// (`documentation/simulation/aircraft.md`; 6). Our aircraft have no rudder: a turn share stands
/// in, 0 on course and 1 from [`TURN_PULL_FULL`] off it ([`turn_pull`]; A? for the stand-in, round
/// 5).
pub const ELEVATOR_TURN_PULL: f64 = 6.0;
/// Heading error (rad) from which the turn share of [`ELEVATOR_TURN_PULL`] is full: the
/// original's rudder command is full beyond about 12° off the nose
/// (`documentation/simulation/aircraft.md`).
pub const TURN_PULL_FULL: f64 = 12.0 * PI / 180.0;
/// The dive looks at the aim point at most this far ahead (m; A?; 3 km).
pub const DIVE_LOOK_MAX: f64 = 3000.0;
/// Time constant of the height keeping (s). *Guess.*
pub const HEIGHT_TAU: f64 = 8.0;
/// Speed change (m/s²). *Guess.*
pub const ACCELERATION: f64 = 1.5;
/// Roll rate (rad/s) towards the wanted bank. *Guess.*
const ROLL_RATE: f64 = 20.0 * PI / 180.0;
/// Heading error (rad) at which the full bank is used; less error, proportionally less.
const FULL_BANK_ERROR: f64 = 20.0 * PI / 180.0;

/// What the pilot flies for this tick.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Goal {
    /// Compass heading wanted (rad).
    pub heading: f64,
    /// Height wanted (m).
    pub height: f64,
    /// Speed wanted (m/s).
    pub speed: f64,
    /// Largest bank (rad).
    pub bank: f64,
}

/// Compass heading from `from` to `to` (rad, 0 = north = −Z).
pub fn bearing(from: DVec3, to: DVec3) -> f64 {
    opensh_core::angle::bearing_of(to - from)
}

/// Signed smallest angle from `a` to `b` (rad, positive = to starboard).
pub fn angle_to(a: f64, b: f64) -> f64 {
    opensh_core::angle::wrap_pi_shifted(b - a)
}

/// Turn radius at speed `v` and bank `bank` (m).
pub fn turn_radius(v: f64, bank: f64) -> f64 {
    v * v / (G * bank.tan().max(1e-6))
}

/// Advances `body` by `dt` seconds towards `goal`, within `min_speed..=max_speed`.
pub fn fly(body: &mut Body, goal: &Goal, min_speed: f64, max_speed: f64, dt: f64) {
    fly_with(
        body,
        goal,
        (min_speed, max_speed),
        (CLIMB_RATE, DESCENT_RATE),
        None,
        dt,
    );
}

/// The elevator's command (in full deflections, within ±1) for a path error `error` (rad,
/// wanted flight-path angle less the present one), a pitch rate `rate` (rad/s) and a rudder
/// command of size `turn` (0..1): 20 × sin(error) − 15 × rate + 6 × turn
/// (`documentation/simulation/aircraft.md`).
pub fn elevator_command(error: f64, rate: f64, turn: f64) -> f64 {
    (ELEVATOR_GAIN * error.sin() - ELEVATOR_DAMPING * rate + ELEVATOR_TURN_PULL * turn.abs())
        .clamp(-1.0, 1.0)
}

/// The path-angle rate (rad/s) an elevator at `elevator` (rad) gives at `speed` of an
/// aircraft whose top speed is `max_speed` (m/s): [`PITCH_RATE_FULL`] at full deflection and
/// top speed, with the square of the airspeed (A?).
pub fn pitch_rate(elevator: f64, speed: f64, max_speed: f64) -> f64 {
    let v = (speed / max_speed.max(1.0)).max(0.0);
    PITCH_RATE_FULL * (elevator / ELEVATOR_LIMIT) * v * v
}

/// How much of the turn share [`turn_pull`] a turn already under way takes off, per rad/s
/// of turn rate towards the wanted heading (s/rad). *Guess*: the rudder eases as the nose
/// swings, so a steady turn in the attack bank at top speed (about 0.1 rad/s) leaves next
/// to no pull for a 12° error; only a heading error the aircraft is not yet turning to
/// pulls the nose up.
pub const TURN_PULL_EASE: f64 = 7.7;

/// The stand-in for the size of the rudder command (0..1) at a heading error `error` (rad)
/// while turning at `turn_rate` (rad/s, positive to starboard like the error): 0 on course,
/// growing in a straight line to 1 at [`TURN_PULL_FULL`] and full beyond
/// (`documentation/simulation/aircraft.md`; A? for the stand-in), less
/// [`TURN_PULL_EASE`] × the rate of a turn towards the error.
pub fn turn_pull(error: f64, turn_rate: f64) -> f64 {
    let easing = if error * turn_rate > 0.0 {
        TURN_PULL_EASE * turn_rate.abs()
    } else {
        0.0
    };
    (error.abs() / TURN_PULL_FULL - easing).clamp(0.0, 1.0)
}

/// [`fly`] with the speed range `(min, max)` (m/s) and the largest climb and sink rates
/// `(climb, sink)` (m/s) given: a pull-out climbs at an angle, not at the patrol rate, and an
/// attack dive sinks faster than [`DESCENT_RATE`]. With `dive` = `Some((look, elevator))` the
/// aircraft steers its flight path towards `goal.height` at `look` m ahead (at most
/// [`DIVE_LOOK_MAX`]) with the elevator (`elevator`: its present deflection, rad) by the
/// command law of [`elevator_command`], the surface moving at [`ELEVATOR_RATE`] to at most
/// [`ELEVATOR_LIMIT`] (`documentation/simulation/aircraft.md`), instead of the height keeping.
pub fn fly_with(
    body: &mut Body,
    goal: &Goal,
    speeds: (f64, f64),
    rates: (f64, f64),
    dive: Option<(f64, &mut f64)>,
    dt: f64,
) {
    let (min_speed, max_speed) = speeds;
    let (climb, sink) = rates;
    // Speed.
    let want = goal.speed.clamp(min_speed, max_speed.max(min_speed));
    let dv = (want - body.speed).clamp(-ACCELERATION * dt, ACCELERATION * dt);
    body.speed = (body.speed + dv).max(min_speed.min(want)).max(1.0);
    // Bank and turn.
    let error = angle_to(body.heading, goal.heading);
    let turn = (error / FULL_BANK_ERROR).clamp(-1.0, 1.0);
    let bank_wanted = goal.bank * turn;
    let dr = (bank_wanted - body.roll).clamp(-ROLL_RATE * dt, ROLL_RATE * dt);
    body.roll += dr;
    let mut rate = G * body.roll.tan() / body.speed;
    // Do not turn past the wanted heading within this step.
    if (rate * dt).abs() > error.abs() && rate.signum() == error.signum() {
        rate = error / dt;
    }
    body.turn_rate = rate;
    body.heading = (body.heading + rate * dt).rem_euclid(TAU);
    // Height.
    if let Some((look, elevator)) = dive {
        let wanted = (goal.height - body.position.y).atan2(look.clamp(1.0, DIVE_LOOK_MAX));
        let rate = pitch_rate(*elevator, body.speed, max_speed);
        let command = elevator_command(wanted - body.pitch, rate, turn_pull(error, body.turn_rate))
            * ELEVATOR_LIMIT;
        *elevator += (command - *elevator).clamp(-ELEVATOR_RATE * dt, ELEVATOR_RATE * dt);
        let path = body.pitch + pitch_rate(*elevator, body.speed, max_speed) * dt;
        body.vertical_speed = (body.speed * path.tan()).clamp(-sink, climb);
    } else {
        let vs = ((goal.height - body.position.y) / HEIGHT_TAU).clamp(-sink, climb);
        let dvs = (vs - body.vertical_speed)
            .clamp(-VERTICAL_ACCELERATION * dt, VERTICAL_ACCELERATION * dt);
        body.vertical_speed += dvs;
    }
    body.pitch = body.vertical_speed.atan2(body.speed);
    // Move.
    body.position += body.forward() * body.speed * dt;
    body.position.y += body.vertical_speed * dt;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turns_to_a_heading_and_climbs() {
        let mut b = Body {
            position: DVec3::new(0.0, 100.0, 0.0),
            speed: 60.0,
            ..Body::default()
        };
        let goal = Goal {
            heading: PI / 2.0,
            height: 300.0,
            speed: 70.0,
            bank: PATROL_BANK,
        };
        for _ in 0..(120 * 20) {
            fly(&mut b, &goal, 30.0, 90.0, 0.05);
        }
        assert!(angle_to(b.heading, PI / 2.0).abs() < 0.01, "{}", b.heading);
        assert!((b.position.y - 300.0).abs() < 2.0, "{}", b.position.y);
        assert!((b.speed - 70.0).abs() < 1e-6);
        assert!(b.roll.abs() < 0.05);
    }

    #[test]
    fn the_dive_steers_with_a_limited_elevator() {
        // 3 km out at 80 m/s from 600 m, aiming at the water: the path steepens smoothly
        // to about the line to the aim point, the elevator never past its limit and the
        // path angle changing at most at the elevator's rate.
        let mut b = Body {
            position: DVec3::new(0.0, 600.0, 0.0),
            speed: 80.0,
            ..Body::default()
        };
        let goal = Goal {
            heading: 0.0,
            height: 10.0,
            speed: 80.0,
            bank: ATTACK_BANK,
        };
        let mut elevator = 0.0;
        let mut last = b.pitch;
        for _ in 0..(10 * 20) {
            fly_with(
                &mut b,
                &goal,
                (30.0, 90.0),
                (CLIMB_RATE, 80.0),
                Some((3000.0, &mut elevator)),
                0.05,
            );
            assert!(elevator.abs() <= ELEVATOR_LIMIT + 1e-12);
            assert!((b.pitch - last).abs() <= PITCH_RATE_FULL * 0.05 + 1e-9);
            last = b.pitch;
        }
        assert!(b.pitch < -0.05 && b.pitch > -0.5, "{}", b.pitch);
    }

    #[test]
    fn the_elevator_law_is_full_at_three_degrees_and_damped_by_the_pitch_rate() {
        // 20 sin(error) - 15 rate + 6 |rudder|, within +-1.
        assert!((elevator_command(3f64.to_radians(), 0.0, 0.0) - 1.0).abs() < 0.05);
        assert_eq!(elevator_command(0.5, 0.0, 0.0), 1.0);
        assert!(elevator_command(0.0, 3.8f64.to_radians(), 0.0) < -0.99);
        assert!((elevator_command(0.0, 0.0, 0.1) - 0.6).abs() < 1e-12);
        assert_eq!(elevator_command(0.0, 0.0, -1.0), 1.0);
        // The turn share: nothing on course, full from 12 degrees off.
        assert_eq!(turn_pull(0.0, 0.0), 0.0);
        assert!((turn_pull(-6f64.to_radians(), 0.0) - 0.5).abs() < 1e-12);
        assert_eq!(turn_pull(40f64.to_radians(), 0.0), 1.0);
        // A turn under way towards the error eases it; one away from it does not.
        assert!(
            (turn_pull(-6f64.to_radians(), -0.03) - (0.5 - TURN_PULL_EASE * 0.03)).abs() < 1e-12
        );
        assert!((turn_pull(-6f64.to_radians(), 0.03) - 0.5).abs() < 1e-12);
        assert_eq!(turn_pull(12f64.to_radians(), 0.2), 0.0);
        // Full deflection at top speed: 10 deg/s of path; at half speed a quarter.
        let full = pitch_rate(ELEVATOR_LIMIT, 100.0, 100.0);
        assert!((full - PITCH_RATE_FULL).abs() < 1e-12);
        assert!((pitch_rate(ELEVATOR_LIMIT, 50.0, 100.0) - full / 4.0).abs() < 1e-12);
    }

    #[test]
    fn turn_radius_matches_bank() {
        // 60 m/s at 30°: 636 m.
        assert!((turn_radius(60.0, PATROL_BANK) - 636.0).abs() < 2.0);
    }
}
