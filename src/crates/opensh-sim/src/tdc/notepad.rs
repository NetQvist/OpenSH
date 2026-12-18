//! The notepad's measurements (pure functions; manual pp. 39–40,
//! `notes/manual/torpedo-attacks.md`): stadimeter range from the mast height of the
//! recognition manual, the reticle graduations, timed fixes giving target speed and course,
//! the angle on bow from a course, and the "matching course" AOB.
//!
//! Angles in radians, distances in metres, times in seconds; plane positions as (east,
//! north) like [`super::solve`]. The game's notepad and stadimeter tool call these; the
//! values reach the TDC through [`super::TdcCommand`] when the player sends them.

use std::f64::consts::{PI, TAU};

use glam::DVec2;

use super::solve::{compass, direction};
use opensh_core::angle::wrap_pi;

/// Reticle graduations (manual p. 39): (small mark, large mark) in radians.
pub mod reticle {
    /// Periscope at 1× or 1.5×: 1° / 5°.
    pub const PERISCOPE_LOW: (f64, f64) = (1.0 * super::DEG, 5.0 * super::DEG);
    /// Periscope at 4× or 6×: 0.25° / 1.25°.
    pub const PERISCOPE_HIGH: (f64, f64) = (0.25 * super::DEG, 1.25 * super::DEG);
    /// UZO at 7×: 0.2° small mark (the manual's large mark is inconsistent, 1° or 0.25°).
    pub const UZO: (f64, f64) = (0.2 * super::DEG, 1.0 * super::DEG);
}

const DEG: f64 = PI / 180.0;

/// Angle (radians) under which a mast `mast` metres high stands above the waterline at
/// `range` metres, seen from sea level.
pub fn masthead_angle(mast: f64, range: f64) -> f64 {
    mast.atan2(range)
}

/// Stadimeter range: a mast of `mast` metres seen under `alpha` radians from waterline to
/// masthead is `mast / tan α` away (the manual prints `sin`, equal to 0.1 % below 2.5°).
/// `None` for a missing mast or angle.
pub fn stadimeter_range(mast: f64, alpha: f64) -> Option<f64> {
    (mast > 0.0 && alpha > 0.0 && alpha < PI / 2.0).then(|| mast / alpha.tan())
}

/// An angle read off a reticle to the nearest `fraction` of its small mark `mark`
/// (e.g. 0.5 = half marks). The reading a careful observer gives.
pub fn read_reticle(alpha: f64, mark: f64, fraction: f64) -> f64 {
    let step = mark * fraction;
    if step <= 0.0 {
        alpha
    } else {
        (alpha / step).round() * step
    }
}

/// Angle on bow of a target on true `course` seen on true `bearing`, in (−π, π]; positive
/// = the boat is on the target's starboard side (as the TDC keeps it).
pub fn aob(bearing: f64, course: f64) -> f64 {
    wrap_pi(bearing + PI - course)
}

/// The target's true course from an AOB taken on `bearing` (inverse of [`aob`]), [0, 2π).
pub fn course_from_aob(bearing: f64, aob: f64) -> f64 {
    (bearing + PI - aob).rem_euclid(TAU)
}

/// "Matching course" AOB (manual p. 40: AOB = 180° − bearing): with the boat steaming
/// parallel to the target, the AOB from the target's `relative` bearing off the bow
/// (positive to starboard), signed like [`aob`].
pub fn aob_matching_course(relative: f64) -> f64 {
    wrap_pi(relative - PI)
}

/// One timed sighting: when, the target's true bearing and range, and where the boat was.
#[derive(Debug, Clone, Copy, PartialEq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Fix {
    /// Time (s, any origin).
    pub time: f64,
    /// True bearing to the target.
    pub bearing: f64,
    /// Range to the target (m).
    pub range: f64,
    /// The boat's position (east, north).
    pub own: DVec2,
}

impl Fix {
    /// The target's position at the fix (east, north).
    pub fn target(&self) -> DVec2 {
        self.own + direction(self.bearing) * self.range
    }
}

/// Target speed (m/s) and true course from two fixes at least `min_interval` seconds apart
/// (manual p. 40, the clock: the target's displacement corrected for the boat's own);
/// `None` if they are too close in time. A stationary target gets course 0.
pub fn track_from_fixes(first: &Fix, second: &Fix, min_interval: f64) -> Option<(f64, f64)> {
    let dt = second.time - first.time;
    if dt < min_interval.max(f64::MIN_POSITIVE) {
        return None;
    }
    let moved = second.target() - first.target();
    let speed = moved.length() / dt;
    let course = if speed > 0.0 { compass(moved) } else { 0.0 };
    Some((speed, course))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stadimeter_inverts_the_masthead_angle() {
        let a = masthead_angle(30.0, 2000.0);
        assert!((stadimeter_range(30.0, a).unwrap() - 2000.0).abs() < 1e-9);
        assert_eq!(stadimeter_range(0.0, a), None);
        assert_eq!(stadimeter_range(30.0, 0.0), None);
        // A whole small mark at 6× (0.25°) on a 30 m mast: about 6.9 km.
        let r = stadimeter_range(30.0, reticle::PERISCOPE_HIGH.0).unwrap();
        assert!((r - 6875.0).abs() < 5.0, "{r}");
    }

    #[test]
    fn reticle_reading_rounds_to_the_fraction() {
        let m = reticle::PERISCOPE_HIGH.0;
        assert!((read_reticle(0.62 * m, m, 0.5) - 0.5 * m).abs() < 1e-15);
        assert!((read_reticle(0.8 * m, m, 0.5) - m).abs() < 1e-15);
        assert_eq!(read_reticle(0.3, m, 0.0), 0.3);
    }

    #[test]
    fn aob_conventions() {
        // Target dead ahead (bearing 0) steaming east: we are on its starboard side.
        assert!((aob(0.0, PI / 2.0) - PI / 2.0).abs() < 1e-12);
        assert!((course_from_aob(0.0, PI / 2.0) - PI / 2.0).abs() < 1e-12);
        // Parallel course, target on our starboard beam: we see its port side.
        assert!((aob_matching_course(PI / 2.0) + PI / 2.0).abs() < 1e-12);
        // Target bearing 30° on the bow, parallel: AOB 150° port.
        assert!((aob_matching_course(30f64.to_radians()).to_degrees() + 150.0).abs() < 1e-9);
    }

    #[test]
    fn two_fixes_give_speed_and_course() {
        // Target 2000 m north steaming west at 4 m/s; the boat runs north at 2 m/s.
        let a = Fix {
            time: 0.0,
            bearing: 0.0,
            range: 2000.0,
            own: DVec2::ZERO,
        };
        let own = DVec2::new(0.0, 120.0);
        let target = DVec2::new(-240.0, 2000.0);
        let rel = target - own;
        let b = Fix {
            time: 60.0,
            bearing: compass(rel),
            range: rel.length(),
            own,
        };
        let (speed, course) = track_from_fixes(&a, &b, 5.0).unwrap();
        assert!((speed - 4.0).abs() < 1e-9 && (course - 1.5 * PI).abs() < 1e-9);
        assert_eq!(track_from_fixes(&a, &b, 100.0), None);
    }
}
