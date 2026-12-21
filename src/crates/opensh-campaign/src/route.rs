//! Dead reckoning along a layer route (`documentation/campaign/layers.md`, "Movement").
//!
//! A route starts at the group's or unit's own position with its own speed and runs
//! through the waypoints in order. A waypoint's `Speed` applies from that waypoint on
//! (no `Speed` key, NaN, keeps the current speed; 0 stops the unit at that waypoint for
//! good, twoteam/behaviour_spec_two_team.md 9.4 (A), as in the sim's mission loader). On reaching waypoint `k`
//! with `Loop = L`, the next waypoint is `L` (a 0-based index) with `LoopProbability`
//! percent, else `k + 1`: in the random layer most such jumps point *forward* (2229 of
//! 3094 stock jumps skip exactly one waypoint at 50 %, i.e. alternative routes), the rest
//! back (patrol cycles). After the last waypoint the route ends: the unit is deleted
//! (`DeleteOnLastWaypoint`), stops there or, for a random group's instance, sails straight on
//! at the last waypoint's speed.
//!
//! Positions are map metres (`Long` east, `Lat` north; map space is flat and is
//! the gameplay metric), so dead reckoning follows the same route the sim steers. Speeds
//! convert with the mission layer's knot ([`MISSION_KNOT`], about 0.1 % above the nautical
//! knot the physics uses), as for every unit the campaign and mission layers move.

use opensh_core::angle::compass_degrees;
use opensh_core::units::MISSION_KNOT;

/// One waypoint of a route, already placed (radius applied), in map metres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct PathPoint {
    /// Map metres east.
    pub east: f64,
    /// Map metres north.
    pub north: f64,
    /// Speed from here on, knots; NaN (no `Speed` key) keeps the current speed, 0 stops the
    /// unit here for good.
    pub speed_kn: f64,
    /// `Loop` target and probability.
    pub jump: Option<(usize, i64)>,
}

/// What happens after the last waypoint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PathEnd {
    /// The unit is removed.
    Delete,
    /// The unit stops at the last waypoint.
    Stop,
    /// The unit takes the last waypoint's speed and sails straight on along its heading
    /// (a random group's instance without `DeleteOnLastWaypoint`, twoteam/
    /// behaviour_spec_two_team.md 9.1 (A)); with a speed of 0 it stays there.
    Continue,
}

/// Where a route has taken its unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MotionState {
    /// Under way towards a waypoint.
    Moving,
    /// Stopped (end of a kept route, or no speed).
    Stopped,
    /// Removed at the end of its route.
    Finished,
}

/// Result of [`walk`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Motion {
    /// Map metres east.
    pub east: f64,
    /// Map metres north.
    pub north: f64,
    /// Course over ground, compass degrees.
    pub course_deg: f64,
    /// Speed, knots.
    pub speed_kn: f64,
    /// Index of the waypoint being steered for (`None` at the end).
    pub next: Option<usize>,
    /// State.
    pub state: MotionState,
}

/// Whether arriving at waypoint `p` stops the unit for good: a `Speed` of 0 (not a missing
/// one, NaN, which keeps the speed).
fn stops(p: &PathPoint) -> bool {
    p.speed_kn.is_finite() && p.speed_kn <= 0.0
}

/// Compass bearing in degrees from `a` to `b` (map metres; east, north).
pub(crate) fn bearing_deg(a: (f64, f64), b: (f64, f64)) -> f64 {
    compass_degrees((b.0 - a.0).atan2(b.1 - a.1))
}

/// Legs walked at most per call; a route this long in one query is a data error.
const MAX_LEGS: usize = 1_000_000;

/// A motion at rest where it is: no speed, the given next waypoint.
fn rest(pos: (f64, f64), course: f64, next: Option<usize>) -> Motion {
    Motion {
        east: pos.0,
        north: pos.1,
        course_deg: course,
        speed_kn: 0.0,
        next,
        state: MotionState::Stopped,
    }
}

/// Walks a route for `elapsed_min` minutes. `jump(k, visit)` decides a probabilistic
/// jump at waypoint `k` on its `visit`-th arrival (0-based); jumps of 0 % and 100 % are
/// not rolled. Deterministic cycles (no rolls between two arrivals at the same waypoint
/// at the same speed) are fast-forwarded, so years of patrol loops cost one cycle.
#[expect(
    clippy::float_cmp,
    reason = "a repeating cycle has exactly the same speed"
)]
pub(crate) fn walk(
    start: (f64, f64),
    start_speed_kn: f64,
    start_heading_deg: f64,
    points: &[PathPoint],
    end: PathEnd,
    elapsed_min: f64,
    mut jump: impl FnMut(usize, u64) -> bool,
) -> Motion {
    let mut pos = start;
    let mut speed = start_speed_kn.max(0.0);
    let mut remaining = elapsed_min.max(0.0);
    let mut course = start_heading_deg.rem_euclid(360.0);
    let Some(_) = points.first() else {
        return rest(pos, course, None);
    };
    let mut target = 0usize;
    let mut visits = vec![0u64; points.len()];
    // Per waypoint: (remaining minutes, rolls so far, speed) at the last arrival.
    let mut last_arrival: Vec<Option<(f64, u64, f64)>> = vec![None; points.len()];
    let mut rolls = 0u64;

    for _ in 0..MAX_LEGS {
        let p = points[target];
        let (de, dn) = (p.east - pos.0, p.north - pos.1);
        let dist = de.hypot(dn);
        let rate = speed * MISSION_KNOT * 60.0; // metres per minute
        if dist > 0.0 && rate > 0.0 {
            course = bearing_deg(pos, (p.east, p.north));
        }
        if dist > 0.0 && rate <= 0.0 {
            // No speed: stays put with its last heading (land units, moored ships).
            return rest(pos, course, Some(target));
        }
        let needed = if dist > 0.0 { dist / rate } else { 0.0 };
        if needed > remaining {
            let f = remaining * rate / dist;
            return Motion {
                east: pos.0 + de * f,
                north: pos.1 + dn * f,
                course_deg: course,
                speed_kn: speed,
                next: Some(target),
                state: MotionState::Moving,
            };
        }
        remaining -= needed;
        pos = (p.east, p.north);
        if p.speed_kn > 0.0 {
            speed = p.speed_kn;
        } else if stops(&p) {
            // A waypoint speed of 0 stops the unit at that waypoint for good.
            return rest(pos, course, Some(target));
        }

        // Arrival at `target`: fast-forward a deterministic cycle.
        if let Some((before, rolls_before, speed_before)) = last_arrival[target]
            && rolls_before == rolls
            && speed_before == speed
        {
            let period = before - remaining;
            if period <= 1e-9 {
                // A cycle of zero length: the unit circles on the spot.
                return rest(pos, course, Some(target));
            }
            remaining %= period;
        }
        last_arrival[target] = Some((remaining, rolls, speed));

        let visit = visits[target];
        visits[target] += 1;
        let next = match p.jump {
            Some((to, prob)) if to < points.len() => {
                let taken = if prob >= 100 {
                    true
                } else if prob <= 0 {
                    false
                } else {
                    rolls += 1;
                    jump(target, visit)
                };
                if taken { to } else { target + 1 }
            }
            _ => target + 1,
        };
        if next >= points.len() {
            if end == PathEnd::Continue && speed > 0.0 {
                let metres = remaining * speed * MISSION_KNOT * 60.0;
                let (sin, cos) = course.to_radians().sin_cos();
                return Motion {
                    east: pos.0 + sin * metres,
                    north: pos.1 + cos * metres,
                    course_deg: course,
                    speed_kn: speed,
                    next: None,
                    state: MotionState::Moving,
                };
            }
            return Motion {
                east: pos.0,
                north: pos.1,
                course_deg: course,
                speed_kn: if end == PathEnd::Delete { speed } else { 0.0 },
                next: None,
                state: match end {
                    PathEnd::Delete => MotionState::Finished,
                    PathEnd::Stop | PathEnd::Continue => MotionState::Stopped,
                },
            };
        }
        target = next;
    }
    tracing::warn!("route walk stopped after {MAX_LEGS} legs");
    Motion {
        east: pos.0,
        north: pos.1,
        course_deg: course,
        speed_kn: speed,
        next: Some(target),
        state: MotionState::Moving,
    }
}

/// The straight run through the listed waypoints at the group's speed to the first and each
/// waypoint's speed after, in minutes; back jumps are not followed (twoteam/
/// behaviour_spec_two_team.md 9.1 (A)). `None` when no running time can be worked out: no
/// waypoints, a leg without speed, or a waypoint before the last at speed 0.
pub(crate) fn running_time(
    start: (f64, f64),
    start_speed_kn: f64,
    points: &[PathPoint],
) -> Option<f64> {
    if points.is_empty() {
        return None;
    }
    let (mut speed, mut pos, mut total) = (start_speed_kn, start, 0.0);
    for (k, p) in points.iter().enumerate() {
        let dist = (p.east - pos.0).hypot(p.north - pos.1);
        if dist > 0.0 {
            if speed <= 0.0 {
                return None;
            }
            total += dist / (speed * MISSION_KNOT * 60.0);
        }
        pos = (p.east, p.north);
        if p.speed_kn > 0.0 {
            speed = p.speed_kn;
        } else if stops(p) && k + 1 < points.len() {
            return None;
        }
    }
    Some(total)
}

/// How long a route can run before it ends ([`route_bound`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum RouteBound {
    /// It ends within this many minutes whatever the rolls.
    Finite(f64),
    /// It ends for certain, but after a number of chance back jumps (`Loop` to an earlier
    /// or the same waypoint below 100 %) that has no upper bound; the value is the bound of
    /// one pass with no back jump taken.
    Chance(f64),
    /// It may never end: a back jump of 100 %, or a leg without speed.
    Endless,
}

/// How long a route can run before it ends. `slack_m` is added to every leg (waypoint
/// radii). Forward jumps only shorten a route, so the full sequence is the longest pass.
pub(crate) fn route_bound(
    start: (f64, f64),
    start_speed_kn: f64,
    points: &[PathPoint],
    slack_m: &[f64],
) -> RouteBound {
    let back = |sure: bool| {
        points.iter().enumerate().any(|(k, p)| {
            matches!(p.jump, Some((to, prob)) if to <= k && prob > 0 && (prob >= 100) == sure)
        })
    };
    if back(true) {
        return RouteBound::Endless;
    }
    let mut speed = start_speed_kn;
    let mut pos = start;
    let mut total = 0.0;
    for (k, p) in points.iter().enumerate() {
        let dist = (p.east - pos.0).hypot(p.north - pos.1) + slack_m.get(k).copied().unwrap_or(0.0);
        if dist > 0.0 {
            if speed <= 0.0 {
                return RouteBound::Endless;
            }
            total += dist / (speed * MISSION_KNOT * 60.0);
        }
        pos = (p.east, p.north);
        if p.speed_kn > 0.0 {
            speed = p.speed_kn;
        } else if stops(p) {
            // Stopped there for good.
            return RouteBound::Endless;
        }
    }
    if back(false) {
        RouteBound::Chance(total)
    } else {
        RouteBound::Finite(total)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pt(east: f64, north: f64, speed: f64, jump: Option<(usize, i64)>) -> PathPoint {
        PathPoint {
            east,
            north,
            speed_kn: speed,
            jump,
        }
    }

    /// Minutes to cover `m` metres at `kn` knots.
    fn minutes(m: f64, kn: f64) -> f64 {
        m / (kn * MISSION_KNOT * 60.0)
    }

    #[test]
    fn straight_route_and_end() {
        let pts = [
            // 20 knots from waypoint 0 on, i.e. on the second leg.
            pt(0.0, 10_000.0, 20.0, None),
            pt(10_000.0, 10_000.0, f64::NAN, None),
        ];
        let m = walk(
            (0.0, 0.0),
            10.0,
            0.0,
            &pts,
            PathEnd::Delete,
            minutes(5000.0, 10.0),
            |_, _| false,
        );
        assert_eq!(m.state, MotionState::Moving);
        assert!((m.north - 5000.0).abs() < 1e-6 && m.east.abs() < 1e-9);
        assert_eq!(m.course_deg, 0.0);
        assert_eq!(m.next, Some(0));
        // Second leg at 20 knots (the waypoint's speed from there on), heading east.
        let t = minutes(10_000.0, 10.0) + minutes(2000.0, 20.0);
        let m = walk((0.0, 0.0), 10.0, 0.0, &pts, PathEnd::Delete, t, |_, _| {
            false
        });
        assert!((m.east - 2000.0).abs() < 1e-6);
        assert!((m.course_deg - 90.0).abs() < 1e-9);
        assert_eq!(m.speed_kn, 20.0);
        let m = walk((0.0, 0.0), 10.0, 0.0, &pts, PathEnd::Delete, 1e6, |_, _| {
            false
        });
        assert_eq!(m.state, MotionState::Finished);
        let m = walk((0.0, 0.0), 10.0, 0.0, &pts, PathEnd::Stop, 1e6, |_, _| {
            false
        });
        assert_eq!(m.state, MotionState::Stopped);
        assert_eq!((m.east, m.north), (10_000.0, 10_000.0));
        // `Continue`: past the last waypoint it sails on along its heading at its speed.
        let t = minutes(10_000.0, 10.0) + minutes(2000.0, 20.0);
        let m = walk(
            (0.0, 0.0),
            10.0,
            0.0,
            &pts,
            PathEnd::Continue,
            t + minutes(3000.0, 20.0),
            |_, _| false,
        );
        assert_eq!(m.state, MotionState::Moving);
        assert!((m.east - 5000.0).abs() < 1e-6, "{}", m.east);
        assert!((m.north - 10_000.0).abs() < 1e-6);
        assert_eq!((m.course_deg.round(), m.speed_kn), (90.0, 20.0));
    }

    #[test]
    fn endless_cycle_is_fast_forwarded() {
        // A square patrol of 4 km sides looping back to waypoint 0 for ever.
        let pts = [
            pt(0.0, 1000.0, f64::NAN, None),
            pt(1000.0, 1000.0, f64::NAN, None),
            pt(1000.0, 0.0, f64::NAN, None),
            pt(0.0, 0.0, f64::NAN, Some((0, 100))),
        ];
        let lap = minutes(4000.0, 10.0);
        let start = (0.0, 0.0);
        let a = walk(
            start,
            10.0,
            0.0,
            &pts,
            PathEnd::Delete,
            3.25 * lap,
            |_, _| false,
        );
        let b = walk(
            start,
            10.0,
            0.0,
            &pts,
            PathEnd::Delete,
            30_000.25 * lap,
            |_, _| false,
        );
        assert_eq!(a.state, MotionState::Moving);
        assert!((a.east - b.east).abs() < 1e-3 && (a.north - b.north).abs() < 1e-3);
        assert!((a.north - 1000.0).abs() < 1e-6);
        assert_eq!(route_bound(start, 10.0, &pts, &[]), RouteBound::Endless);
    }

    #[test]
    fn forward_jump_skips_a_waypoint() {
        let pts = [
            pt(0.0, 1000.0, f64::NAN, Some((2, 50))),
            pt(5000.0, 1000.0, f64::NAN, None),
            pt(0.0, 3000.0, f64::NAN, None),
        ];
        let t = minutes(1000.0, 10.0) + minutes(1000.0, 10.0);
        let taken = walk((0.0, 0.0), 10.0, 0.0, &pts, PathEnd::Delete, t, |_, _| true);
        assert!((taken.north - 2000.0).abs() < 1e-6 && taken.east.abs() < 1e-6);
        let not = walk((0.0, 0.0), 10.0, 0.0, &pts, PathEnd::Delete, t, |_, _| {
            false
        });
        assert!((not.east - 1000.0).abs() < 1e-6);
        let RouteBound::Finite(bound) = route_bound((0.0, 0.0), 10.0, &pts, &[]) else {
            panic!("a forward jump keeps the route finite");
        };
        assert!(bound >= minutes(1000.0 + 5000.0 + 5000.0f64.hypot(2000.0), 10.0) - 1e-6);
        // A chance jump back: certain to end, after any number of laps.
        let back = [
            pt(0.0, 1000.0, f64::NAN, None),
            pt(5000.0, 1000.0, f64::NAN, Some((0, 50))),
            pt(0.0, 3000.0, f64::NAN, None),
        ];
        assert!(matches!(
            route_bound((0.0, 0.0), 10.0, &back, &[]),
            RouteBound::Chance(m) if m > 0.0
        ));
    }

    #[test]
    fn a_waypoint_speed_of_zero_stops_the_unit_there() {
        let pts = [
            pt(0.0, 1000.0, f64::NAN, None),
            pt(0.0, 2000.0, 0.0, None),
            pt(0.0, 3000.0, 5.0, None),
        ];
        let m = walk((0.0, 0.0), 10.0, 0.0, &pts, PathEnd::Delete, 1e6, |_, _| {
            false
        });
        assert_eq!(m.state, MotionState::Stopped);
        assert_eq!((m.east, m.north), (0.0, 2000.0));
        assert_eq!(m.next, Some(1));
        assert_eq!(
            route_bound((0.0, 0.0), 10.0, &pts, &[]),
            RouteBound::Endless
        );
    }

    #[test]
    fn a_day_at_eight_knots_uses_the_mission_layer_knot() {
        let pts = [pt(0.0, 1.0e7, f64::NAN, None)];
        let m = walk(
            (0.0, 0.0),
            8.0,
            0.0,
            &pts,
            PathEnd::Delete,
            1440.0,
            |_, _| false,
        );
        let day = 8.0 * 0.514_999_33 * 86_400.0;
        assert!((m.north - day).abs() < 1e-6, "{}", m.north);
        // Longer than a day at true knots by about 384 m.
        assert!(m.north - 8.0 * opensh_core::units::KNOT * 86_400.0 > 380.0);
        let run = running_time((0.0, 0.0), 8.0, &[pt(0.0, day, f64::NAN, None)]).unwrap();
        assert!((run - 1440.0).abs() < 1e-9, "{run}");
    }

    #[test]
    fn no_speed_means_stopped() {
        let pts = [pt(0.0, 1000.0, f64::NAN, None)];
        let m = walk(
            (0.0, 0.0),
            0.0,
            45.0,
            &pts,
            PathEnd::Delete,
            100.0,
            |_, _| false,
        );
        assert_eq!(m.state, MotionState::Stopped);
        assert_eq!((m.east, m.north), (0.0, 0.0));
        assert_eq!(route_bound((0.0, 0.0), 0.0, &pts, &[]), RouteBound::Endless);
    }
}
