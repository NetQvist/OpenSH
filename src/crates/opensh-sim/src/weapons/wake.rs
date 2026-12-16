//! Torpedo wakes as the target's lookouts see them (for the AI's evasion; pure apart from
//! reading the state). Model: `documentation/simulation/weapons.md`, "Weapons" (Wakes).
//!
//! A steam (or turbine) torpedo leaves a highly visible wake, an electric one essentially
//! none (manual p. 50, 52; `reliability::Propulsion`). The distance at which a wake is seen
//! is our own model: [`WAKE_SIGHT`] in daylight and a calm sea, shortened at night, in fog
//! and in rough water. What the AI does with a sighting (turn to comb the track with
//! [`comb_course`]) is the AI's choice.

use glam::{DVec2, DVec3};

use crate::sensors::SensorEnvironment;
use crate::state::{ClassParams, SimState, UnitId, UnitKind};
use crate::tdc::solve::{direction, plane};

/// GUESS: distance (m) at which lookouts see a steam torpedo's wake in daylight, a calm sea
/// and clear weather (no figure in the data, the manual or our history notes). To be
/// measured.
pub const WAKE_SIGHT: f64 = 1500.0;
/// GUESS: share of [`WAKE_SIGHT`] left in a dark night (the bubbles still show close by).
pub const NIGHT_SHARE: f64 = 0.2;
/// GUESS: significant wave height (m) at which wakes can no longer be told from the sea.
pub const LOST_IN_WAVES: f64 = 4.0;
/// Extra distance (m) beyond half the hull length within which a passing track counts as a
/// threat.
pub const THREAT_MARGIN: f64 = 30.0;

/// A running torpedo whose wake an observer sees.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WakeSighting {
    /// The torpedo.
    pub torpedo: UnitId,
    /// Its position (mission frame).
    pub position: DVec3,
    /// Its heading (compass radians).
    pub heading: f64,
    /// Distance from the observer (m).
    pub distance: f64,
    /// Closest approach to the observer on the present courses and speeds (m).
    pub closest: f64,
    /// Seconds to the closest approach (0 if it is already past).
    pub time_to_closest: f64,
    /// The track passes within the observer's half length plus [`THREAT_MARGIN`] and is
    /// still approaching.
    pub threat: bool,
}

/// The distance (m) at which a wake is seen in `env` with significant wave height `hs`.
pub fn wake_range(env: &SensorEnvironment, hs: f64) -> f64 {
    let light = NIGHT_SHARE + (1.0 - NIGHT_SHARE) * env.daylight.clamp(0.0, 1.0);
    let sea = (1.0 - hs.max(0.0) / LOST_IN_WAVES).max(0.0);
    (WAKE_SIGHT * light * sea).min(env.visibility.max(0.0))
}

/// Closest approach of a point at `rel` moving at `vel` relative to the origin:
/// (distance, time ≥ 0).
pub fn closest_approach(rel: DVec2, vel: DVec2) -> (f64, f64) {
    let v2 = vel.length_squared();
    let t = if v2 > 0.0 {
        (-rel.dot(vel) / v2).max(0.0)
    } else {
        0.0
    };
    ((rel + vel * t).length(), t)
}

/// The wakes `observer` sees now: running torpedoes with a wake ([`Propulsion`]
/// `leaves_wake`) within [`wake_range`] of a live ship or surfaced submarine, nearest
/// first. Empty for other observers.
///
/// [`Propulsion`]: super::Propulsion
pub fn sighted_torpedoes(state: &SimState, observer: UnitId) -> Vec<WakeSighting> {
    let mut out: Vec<WakeSighting> = sightings(state, observer).collect();
    out.sort_by(|a, b| a.distance.total_cmp(&b.distance));
    out
}

/// The nearest wake `observer` sees heading for its hull ([`sighted_torpedoes`]'s first
/// threat), without building the list.
pub(crate) fn nearest_threat(state: &SimState, observer: UnitId) -> Option<WakeSighting> {
    sightings(state, observer)
        .filter(|w| w.threat)
        .min_by(|a, b| a.distance.total_cmp(&b.distance))
}

/// [`sighted_torpedoes`] in id order.
fn sightings(state: &SimState, observer: UnitId) -> impl Iterator<Item = WakeSighting> + '_ {
    let watch = state.units.get(observer.index()).is_some_and(|info| {
        info.alive
            && match info.kind {
                UnitKind::Ship => true,
                UnitKind::Submarine => state.bodies[observer.index()].depth() < 1.0,
                _ => false,
            }
    });
    let own = state
        .bodies
        .get(observer.index())
        .copied()
        .unwrap_or_default();
    let range = wake_range(&state.sensors.environment, state.sea.significant_height());
    let half = state.weapons.hull(observer).map_or(0.0, |h| h.length / 2.0);
    state
        .ids()
        .filter(move |_| watch)
        .filter(|&t| {
            let u = &state.units[t.index()];
            u.alive && u.kind == UnitKind::Torpedo && state.weapons.run(t).is_some()
        })
        .filter(|&t| match &state.class_of(t).params {
            ClassParams::Torpedo(p) => p.propulsion.leaves_wake(),
            _ => false,
        })
        .filter_map(move |t| {
            let b = state.bodies[t.index()];
            let rel = plane(b.position) - plane(own.position);
            let distance = rel.length();
            if distance > range {
                return None;
            }
            let vel = direction(b.heading) * b.speed - direction(own.heading) * own.speed;
            let (closest, time) = closest_approach(rel, vel);
            Some(WakeSighting {
                torpedo: t,
                position: b.position,
                heading: b.heading,
                distance,
                closest,
                time_to_closest: time,
                threat: time > 0.0 && closest <= half + THREAT_MARGIN,
            })
        })
}

/// The course that combs a torpedo track (turns the bow or the stern onto it, so the hull
/// shows the smallest target): the torpedo's heading or its reciprocal, whichever is
/// nearer the present `heading`. Compass radians.
pub fn comb_course(heading: f64, torpedo_heading: f64) -> f64 {
    use std::f64::consts::{PI, TAU};
    let along = torpedo_heading.rem_euclid(TAU);
    let against = (torpedo_heading + PI).rem_euclid(TAU);
    let turn = |to: f64| opensh_core::angle::wrap_pi(to - heading).abs();
    if turn(along) <= turn(against) {
        along
    } else {
        against
    }
}

#[cfg(test)]
mod tests {
    use std::f64::consts::{FRAC_PI_2, PI};

    use super::*;

    #[test]
    fn closest_approach_of_a_crossing_track() {
        // 1000 m west, running east at 20 m/s: passes through the origin in 50 s.
        let (d, t) = closest_approach(DVec2::new(-1000.0, 0.0), DVec2::new(20.0, 0.0));
        assert!(d < 1e-9 && (t - 50.0).abs() < 1e-9);
        // Running away: closest now.
        let (d, t) = closest_approach(DVec2::new(-1000.0, 0.0), DVec2::new(-20.0, 0.0));
        assert!((d - 1000.0).abs() < 1e-9 && t == 0.0);
    }

    #[test]
    fn range_shrinks_at_night_and_in_waves() {
        let day = SensorEnvironment::default();
        assert!((wake_range(&day, 0.0) - WAKE_SIGHT).abs() < 1e-9);
        let night = SensorEnvironment {
            daylight: 0.0,
            ..day
        };
        assert!((wake_range(&night, 0.0) - WAKE_SIGHT * NIGHT_SHARE).abs() < 1e-9);
        assert!(wake_range(&day, 2.0) < WAKE_SIGHT * 0.6);
        assert_eq!(wake_range(&day, 5.0), 0.0);
    }

    #[test]
    fn combing_picks_the_smaller_turn() {
        assert!((comb_course(0.1, FRAC_PI_2) - FRAC_PI_2).abs() < 1e-12);
        assert!((comb_course(PI, 0.2) - (PI + 0.2)).abs() < 1e-12);
    }
}
