//! Plane angles and horizontal geometry in the engine frame (radians; compass headings
//! clockwise from north, north = `-Z`, east = `+X`, ADR 0011).
//!
//! Each function keeps the exact formula its former copies used, so results are
//! bit-identical; where callers used a different formula (rounding differs in the last
//! bit) there is a separate function rather than one merged version.

use std::f64::consts::{PI, TAU};

use glam::DVec3;

/// An angle wrapped into `(−π, π]` (`a mod 2π`, then the upper half shifted down).
pub fn wrap_pi(a: f64) -> f64 {
    let r = a.rem_euclid(TAU);
    if r > PI { r - TAU } else { r }
}

/// An angle wrapped into `[−π, π)` by shifting (`(a + π) mod 2π − π`). Rounds differently
/// from [`wrap_pi`] in the last bit; kept for the callers written with this formula.
pub fn wrap_pi_shifted(a: f64) -> f64 {
    (a + PI).rem_euclid(TAU) - PI
}

/// Signed smallest difference `a − b` of two angles, in `(−π, π]`.
pub fn angle_diff(a: f64, b: f64) -> f64 {
    wrap_pi(a - b)
}

/// A heading normalised to `[0, 2π)` (a tiny negative angle whose `rem_euclid` rounds up to
/// `2π` gives 0).
pub fn wrap_tau(h: f64) -> f64 {
    let w = h.rem_euclid(TAU);
    if w >= TAU { 0.0 } else { w }
}

/// Compass bearing (radians, `[0, 2π)`) of the horizontal part of `d`.
pub fn bearing_of(d: DVec3) -> f64 {
    d.x.atan2(-d.z).rem_euclid(TAU)
}

/// The horizontal unit vector of a compass heading in radians: `(sin h, 0, −cos h)`.
/// [`crate::coords::bearing_vector`] is the same for degrees.
pub fn heading_vector(h: f64) -> DVec3 {
    DVec3::new(h.sin(), 0.0, -h.cos())
}

/// Horizontal length of `d`: `√(x² + z²)`.
pub fn horizontal(d: DVec3) -> f64 {
    (d.x * d.x + d.z * d.z).sqrt()
}

/// Horizontal length of `d` by `hypot` (no overflow for huge components). May differ from
/// [`horizontal`] in the last bit; kept for the callers written with `hypot`.
pub fn horizontal_hypot(d: DVec3) -> f64 {
    d.x.hypot(d.z)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wraps_and_differences() {
        assert_eq!(wrap_pi(3.0 * PI), PI);
        assert_eq!(wrap_pi(-PI), PI);
        assert_eq!(wrap_pi_shifted(PI), -PI);
        assert!((angle_diff(0.1, TAU - 0.1) - 0.2).abs() < 1e-12);
        assert_eq!(wrap_tau(-1e-20), 0.0);
        assert!((bearing_of(DVec3::new(1.0, 5.0, 0.0)) - PI / 2.0).abs() < 1e-12);
        let v = heading_vector(PI / 2.0);
        assert!((v - DVec3::X).length() < 1e-12);
        assert_eq!(horizontal(DVec3::new(3.0, 9.0, 4.0)), 5.0);
        assert_eq!(horizontal_hypot(DVec3::new(3.0, 9.0, 4.0)), 5.0);
    }
}
