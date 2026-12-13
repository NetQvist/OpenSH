//! The TDC's firing solution (pure functions): the torpedo course that meets a target
//! moving on a straight course at constant speed, including the turn from the tube onto the
//! gyro course. Model: `documentation/simulation/tdc.md`, "TDC".
//!
//! Plane geometry in the horizontal mission frame as (east, north) metres, angles as compass
//! radians (0 = north, π/2 = east).

use std::f64::consts::TAU;

use glam::{DVec2, DVec3};

use crate::weapons::run::wrap_angle;

/// Iterations of the turn correction (converges in 3–6 for every practical geometry).
const ITERATIONS: usize = 24;
/// Convergence limit for the course in radians.
const EPSILON: f64 = 1e-10;

/// A mission-frame position as (east, north).
pub fn plane(p: DVec3) -> DVec2 {
    DVec2::new(p.x, -p.z)
}

/// Unit vector of a compass direction as (east, north).
pub fn direction(compass: f64) -> DVec2 {
    DVec2::new(compass.sin(), compass.cos())
}

/// Compass direction of a vector (east, north) in [0, 2π).
pub fn compass(v: DVec2) -> f64 {
    v.x.atan2(v.y).rem_euclid(TAU)
}

/// How a torpedo leaves a tube.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Launch {
    /// Tube mouth (east, north).
    pub origin: DVec2,
    /// Heading of the torpedo as it leaves the tube (the boat's heading, reversed for a
    /// stern tube).
    pub heading: f64,
    /// Radius of the gyro turn in metres (0 = turns on the spot).
    pub turn_radius: f64,
    /// Running speed in m/s (> 0).
    pub speed: f64,
    /// Range of the speed setting in metres.
    pub range: f64,
    /// Largest gyro angle in radians.
    pub max_gyro: f64,
}

/// The target as the TDC believes it to be.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Track {
    /// Aim point now (east, north).
    pub position: DVec2,
    /// Velocity (east, north) in m/s.
    pub velocity: DVec2,
}

/// A firing solution.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Solution {
    /// Course the torpedo turns to (compass radians, [0, 2π)).
    pub course: f64,
    /// Gyro angle: course − launch heading, in (−π, π] (positive = to starboard).
    pub gyro: f64,
    /// Distance the torpedo runs to the predicted hit, in metres.
    pub run_distance: f64,
    /// Time to the predicted hit in seconds.
    pub run_time: f64,
    /// Predicted hit point (east, north).
    pub hit: DVec2,
    /// |gyro| is within the torpedo's limit (otherwise the tube clamps it and misses).
    pub gyro_ok: bool,
    /// The run is within the range of the speed setting.
    pub range_ok: bool,
}

/// Where the gyro turn ends and its length: a circle of `radius` from `origin`, starting
/// along `heading` and turning by `gyro` (positive = to starboard).
pub fn turn_exit(origin: DVec2, heading: f64, gyro: f64, radius: f64) -> (DVec2, f64) {
    if radius <= 0.0 || gyro == 0.0 {
        return (origin, 0.0);
    }
    let side = gyro.signum();
    let starboard = |h: f64| DVec2::new(h.cos(), -h.sin());
    let centre = origin + starboard(heading) * radius * side;
    let exit = centre - starboard(heading + gyro) * radius * side;
    (exit, radius * gyro.abs())
}

/// The shortest time τ ≥ 0 at which a runner at `speed` from the origin meets a point at
/// `offset` moving at `velocity`: |offset + velocity·τ| = speed·τ. `None` if it never can.
pub fn intercept_time(offset: DVec2, velocity: DVec2, speed: f64) -> Option<f64> {
    let a = velocity.length_squared() - speed * speed;
    let b = 2.0 * offset.dot(velocity);
    let c = offset.length_squared();
    if c == 0.0 {
        return Some(0.0);
    }
    if a.abs() < 1e-12 {
        return (b < 0.0).then(|| -c / b);
    }
    let disc = b * b - 4.0 * a * c;
    if disc < 0.0 {
        return None;
    }
    let root = disc.sqrt();
    let (t1, t2) = ((-b - root) / (2.0 * a), (-b + root) / (2.0 * a));
    let (lo, hi) = (t1.min(t2), t1.max(t2));
    if lo >= 0.0 {
        Some(lo)
    } else if hi >= 0.0 {
        Some(hi)
    } else {
        None
    }
}

/// The firing solution for a target track, or `None` if the torpedo cannot catch it.
///
/// The torpedo leaves the tube at `launch.origin` along `launch.heading`, turns on a circle
/// of `launch.turn_radius` onto its course, then runs straight. Fixed-point iteration:
/// course → turn exit and time → straight-line intercept from there → new course.
pub fn solve(launch: &Launch, target: &Track) -> Option<Solution> {
    if launch.speed <= 0.0 {
        return None;
    }
    let tau = intercept_time(
        target.position - launch.origin,
        target.velocity,
        launch.speed,
    )?;
    let mut course = compass(target.position + target.velocity * tau - launch.origin);
    let mut result = None;
    for _ in 0..ITERATIONS {
        let gyro = wrap_angle(course - launch.heading);
        let (exit, arc) = turn_exit(launch.origin, launch.heading, gyro, launch.turn_radius);
        let arc_time = arc / launch.speed;
        let offset = target.position + target.velocity * arc_time - exit;
        let tau = intercept_time(offset, target.velocity, launch.speed)?;
        let leg = offset + target.velocity * tau;
        let next = if leg.length_squared() > 0.0 {
            compass(leg)
        } else {
            course
        };
        let run_time = arc_time + tau;
        result = Some(Solution {
            course: next,
            gyro: wrap_angle(next - launch.heading),
            run_distance: run_time * launch.speed,
            run_time,
            hit: exit + leg,
            gyro_ok: false,
            range_ok: false,
        });
        let done = wrap_angle(next - course).abs() < EPSILON;
        course = next;
        if done {
            break;
        }
    }
    result.map(|s| Solution {
        gyro_ok: s.gyro.abs() <= launch.max_gyro + 1e-9,
        range_ok: s.run_distance <= launch.range,
        ..s
    })
}

/// A straight shot along a compass bearing (target speed 0: "point and shoot"); the run is
/// `range` metres (0 if unknown).
pub fn straight(launch: &Launch, bearing: f64, range: f64) -> Solution {
    let course = bearing.rem_euclid(TAU);
    let gyro = wrap_angle(course - launch.heading);
    let run_distance = range.max(0.0);
    Solution {
        course,
        gyro,
        run_distance,
        run_time: run_distance / launch.speed.max(f64::MIN_POSITIVE),
        hit: launch.origin + direction(course) * run_distance,
        gyro_ok: gyro.abs() <= launch.max_gyro + 1e-9,
        range_ok: run_distance <= launch.range,
    }
}

#[cfg(test)]
mod tests {
    use std::f64::consts::{FRAC_PI_2, PI};

    use super::*;

    fn launch(radius: f64) -> Launch {
        Launch {
            origin: DVec2::ZERO,
            heading: 0.0,
            turn_radius: radius,
            speed: 15.0,
            range: 10_000.0,
            max_gyro: 135f64.to_radians(),
        }
    }

    /// Flies the torpedo (turn then straight) and the target for the solution's run time;
    /// returns the miss distance.
    fn miss(l: &Launch, t: &Track, s: &Solution) -> f64 {
        let (exit, arc) = turn_exit(l.origin, l.heading, s.gyro, l.turn_radius);
        let torpedo = exit + direction(s.course) * (s.run_time * l.speed - arc);
        let target = t.position + t.velocity * s.run_time;
        (torpedo - target).length()
    }

    #[test]
    fn stationary_target_dead_ahead() {
        let l = launch(0.0);
        let t = Track {
            position: DVec2::new(0.0, 1000.0),
            velocity: DVec2::ZERO,
        };
        let s = solve(&l, &t).unwrap();
        assert!(
            s.gyro.abs() < 1e-9 && (s.run_distance - 1000.0).abs() < 1e-6,
            "{s:?}"
        );
    }

    #[test]
    fn crossing_target_leads_and_meets() {
        for radius in [0.0, 100.0] {
            let l = launch(radius);
            // 1500 m on the starboard bow, steaming west at 8 m/s.
            let t = Track {
                position: DVec2::new(800.0, 1300.0),
                velocity: DVec2::new(-8.0, 0.0),
            };
            let s = solve(&l, &t).unwrap();
            assert!(
                s.course < compass(t.position),
                "leads toward the target's track"
            );
            assert!(miss(&l, &t, &s) < 1e-3, "radius {radius}: {s:?}");
            assert!(s.gyro_ok && s.range_ok);
        }
    }

    #[test]
    fn large_gyro_on_the_beam_with_turn() {
        let l = launch(100.0);
        let t = Track {
            position: DVec2::new(-1200.0, -200.0),
            velocity: DVec2::new(0.0, 6.0),
        };
        let s = solve(&l, &t).unwrap();
        assert!(s.gyro < -FRAC_PI_2 * 0.8, "{s:?}");
        assert!(miss(&l, &t, &s) < 1e-3);
    }

    #[test]
    fn faster_target_running_away_has_no_solution() {
        let l = launch(0.0);
        let t = Track {
            position: DVec2::new(0.0, 1000.0),
            velocity: DVec2::new(0.0, 20.0),
        };
        assert_eq!(solve(&l, &t), None);
    }

    #[test]
    fn limits_are_flagged() {
        let mut l = launch(0.0);
        l.max_gyro = FRAC_PI_2;
        l.range = 500.0;
        let t = Track {
            position: DVec2::new(0.0, -1000.0),
            velocity: DVec2::ZERO,
        };
        let s = solve(&l, &t).unwrap();
        assert!((s.gyro.abs() - PI).abs() < 1e-9);
        assert!(!s.gyro_ok && !s.range_ok);
    }

    #[test]
    fn turn_exit_quarter_circle() {
        let (exit, arc) = turn_exit(DVec2::ZERO, 0.0, FRAC_PI_2, 100.0);
        assert!((exit - DVec2::new(100.0, 100.0)).length() < 1e-9, "{exit}");
        assert!((arc - 100.0 * FRAC_PI_2).abs() < 1e-9);
        let (exit, _) = turn_exit(DVec2::ZERO, 0.0, -FRAC_PI_2, 100.0);
        assert!((exit - DVec2::new(-100.0, 100.0)).length() < 1e-9, "{exit}");
    }
}
