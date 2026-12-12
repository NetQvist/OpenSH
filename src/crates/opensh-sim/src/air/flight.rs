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
/// Time constant of the height keeping (s). *Guess.*
const HEIGHT_TAU: f64 = 8.0;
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
    let d = to - from;
    d.x.atan2(-d.z).rem_euclid(TAU)
}

/// Signed smallest angle from `a` to `b` (rad, positive = to starboard).
pub fn angle_to(a: f64, b: f64) -> f64 {
    (b - a + PI).rem_euclid(TAU) - PI
}

/// Turn radius at speed `v` and bank `bank` (m).
pub fn turn_radius(v: f64, bank: f64) -> f64 {
    v * v / (G * bank.tan().max(1e-6))
}

/// Advances `body` by `dt` seconds towards `goal`, within `min_speed..=max_speed`.
pub fn fly(body: &mut Body, goal: &Goal, min_speed: f64, max_speed: f64, dt: f64) {
    // Speed.
    let want = goal.speed.clamp(min_speed, max_speed.max(min_speed));
    let dv = (want - body.speed).clamp(-ACCELERATION * dt, ACCELERATION * dt);
    body.speed = (body.speed + dv).max(min_speed.min(want)).max(1.0);
    // Bank and turn.
    let error = angle_to(body.heading, goal.heading);
    let bank_wanted = goal.bank * (error / FULL_BANK_ERROR).clamp(-1.0, 1.0);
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
    let vs = ((goal.height - body.position.y) / HEIGHT_TAU).clamp(-DESCENT_RATE, CLIMB_RATE);
    let dvs = (vs - body.vertical_speed).clamp(-3.0 * dt, 3.0 * dt);
    body.vertical_speed += dvs;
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
    fn turn_radius_matches_bank() {
        // 60 m/s at 30°: 636 m.
        assert!((turn_radius(60.0, PATROL_BANK) - 636.0).abs() < 2.0);
    }
}
