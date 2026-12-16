//! Plane angles and horizontal geometry in the engine frame (radians; compass headings
//! clockwise from north, north = `-Z`, east = `+X`, ADR 0011).
//!
//! Each function keeps the exact formula its former copies used, so results are
//! bit-identical; where callers used a different formula (rounding differs in the last
//! bit) there is a separate function rather than one merged version.

use std::f64::consts::{PI, TAU};

use glam::{DVec2, DVec3};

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

/// An `f32` angle wrapped into `[−π, π)` by shifting (`(a + π) mod 2π − π`), as
/// [`wrap_pi_shifted`]; angles already in `[−π, π]` are returned unchanged (so `π` stays `π`).
pub fn wrap_pi_f32(a: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    if (-PI..=PI).contains(&a) {
        a
    } else {
        (a + PI).rem_euclid(TAU) - PI
    }
}

/// An `f32` angle wrapped into `[−π, π)` by shifting (`(a + π) mod 2π − π`); not finite
/// gives 0. Differs from [`wrap_pi_f32`] at `π` and for finite inputs just inside the range.
pub fn wrap_pi_shifted_f32(a: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    if !a.is_finite() {
        return 0.0;
    }
    (a + PI).rem_euclid(TAU) - PI
}

/// Radians as compass degrees in `[0, 360)` (`to_degrees`, then `mod 360`).
pub fn compass_degrees(radians: f64) -> f64 {
    radians.to_degrees().rem_euclid(360.0)
}

/// Radians as signed degrees in `[−180, 180)` (`(deg + 180) mod 360 − 180`).
pub fn signed_degrees(radians: f64) -> f64 {
    (radians.to_degrees() + 180.0).rem_euclid(360.0) - 180.0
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

/// The world `(x, z)` unit vector of a compass heading: `(sin h, −cos h)`, the horizontal
/// part of [`heading_vector`].
pub fn heading_xz(h: f64) -> DVec2 {
    DVec2::new(h.sin(), -h.cos())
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
        assert!((heading_xz(PI / 2.0) - DVec2::X).length() < 1e-12);
        assert_eq!(compass_degrees(-PI / 2.0), 270.0);
        assert_eq!(signed_degrees(1.5 * PI), -90.0);
        assert_eq!(signed_degrees(PI), -180.0);
    }

    #[test]
    fn f32_wraps_keep_their_edges() {
        use std::f32::consts::{PI as PI32, TAU as TAU32};
        // In range: unchanged (π stays π); outside: shifted.
        assert_eq!(wrap_pi_f32(PI32), PI32);
        assert_eq!(wrap_pi_f32(0.3), 0.3);
        assert!((wrap_pi_f32(TAU32 + 0.5) - 0.5).abs() < 1e-5);
        // Always shifted (π becomes −π); not finite gives 0.
        assert_eq!(wrap_pi_shifted_f32(PI32), -PI32);
        assert_eq!(wrap_pi_shifted_f32(f32::NAN), 0.0);
        assert_eq!(wrap_pi_shifted_f32(f32::INFINITY), 0.0);
        for a in [-7.0f32, -1.0, 0.25, 3.0, 9.5] {
            let old = (a + PI32).rem_euclid(TAU32) - PI32;
            assert_eq!(wrap_pi_shifted_f32(a).to_bits(), old.to_bits());
        }
    }
}
