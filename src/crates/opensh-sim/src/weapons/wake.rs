//! Running torpedoes as the target's lookouts see them (for the AI's evasion; pure apart
//! from reading the state). Model: `documentation/simulation/weapons.md`, "Weapons" (Wakes).
//!
//! A lookout sees a running torpedo only close by: never beyond about [`SIGHT_MAX`] nor
//! closer than [`SIGHT_MIN`], and much less often at night or in a sea, and less often on a
//! ship busy with contacts; steam and electric torpedoes alike
//! (twoteam/behaviour_spec_two_team.md 2.9 (A); twoteam/ai_escorts_spec_two_team.md 6.2
//! (A)). Whether a ship's lookouts see a given torpedo at all, and from how far, is one
//! fixed draw per ship and torpedo ([`sight_chance`], [`sight_distance`]). What the AI does
//! with a sighting (hard over away from it at full speed, 6.3 (A)) is the AI's choice.

use glam::{DVec2, DVec3};

use crate::rng::unit_random;
use crate::sensors::SensorEnvironment;
use crate::state::{SimState, UnitId, UnitKind};
use crate::tdc::solve::{direction, plane};
use crate::time::Tick;

/// Farthest a lookout sees a running torpedo (m): twoteam/behaviour_spec_two_team.md 2.9
/// (A), "never beyond about 600 m"; twoteam/ai_escorts_spec_two_team.md 6.2 (A).
pub const SIGHT_MAX: f64 = 600.0;
/// Nearest a lookout sees a running torpedo (m): twoteam/ai_escorts_spec_two_team.md 6.2
/// (A), "never ... closer than 10 m". The first-sighting distance is drawn evenly between
/// the two (*our choice*; the specification's chance grows with the time since the last
/// look).
pub const SIGHT_MIN: f64 = 10.0;
/// A ship already busy with contacts sees torpedoes this much less often:
/// twoteam/ai_escorts_spec_two_team.md 6.2 (A), "× 0.4".
pub const BUSY_SHARE: f64 = 0.4;
/// GUESS: chance left in a dark night that the lookouts see a torpedo at all (2.9 (A):
/// "much less often at night"; no figure).
pub const NIGHT_SHARE: f64 = 0.2;
/// GUESS: significant wave height (m) at which no lookout sees a torpedo any more (2.9
/// (A): "much less often ... in a sea"; no figure).
pub const LOST_IN_WAVES: f64 = 4.0;
/// Extra distance (m) beyond half the hull length within which a passing track counts as a
/// threat.
pub const THREAT_MARGIN: f64 = 30.0;
/// Salt of the lookouts' draws (ASCII "WAKE").
const SIGHT_SALT: u64 = 0x5741_4B45_0000_0000;

/// A running torpedo an observer's lookouts see.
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
    /// The lookouts see it for the first time this tick (it came within their sighting
    /// distance during the tick).
    pub first: bool,
}

/// Chance (0..1) that a ship's lookouts see a given running torpedo at all in `env` with
/// significant wave height `hs`: 1 by day in a calm sea, [`NIGHT_SHARE`] of it in a dark
/// night, none from [`LOST_IN_WAVES`].
pub fn sight_chance(env: &SensorEnvironment, hs: f64) -> f64 {
    let light = NIGHT_SHARE + (1.0 - NIGHT_SHARE) * env.daylight.clamp(0.0, 1.0);
    let sea = (1.0 - hs.max(0.0) / LOST_IN_WAVES).max(0.0);
    light * sea
}

/// Distance (m) at which lookouts who see a torpedo first see it, for a draw `roll` in
/// `[0, 1)`: [`SIGHT_MIN`] to [`SIGHT_MAX`], capped by the visibility.
pub fn sight_distance(env: &SensorEnvironment, roll: f64) -> f64 {
    let d = SIGHT_MIN + (SIGHT_MAX - SIGHT_MIN) * roll.clamp(0.0, 1.0);
    d.min(env.visibility.max(0.0))
}

/// How far `observer`'s lookouts see `torpedo` (m; 0 when they do not see it at all): the
/// fixed draws of [`sight_chance`] (× [`BUSY_SHARE`] while the ship is busy with contacts)
/// and [`sight_distance`] for the pair.
fn sight_range(state: &SimState, observer: UnitId, torpedo: UnitId) -> f64 {
    let env = &state.sensors.environment;
    let key = Tick(u64::from(torpedo.0));
    let seen = unit_random(state.seed, key, observer, SIGHT_SALT);
    let busy = if crate::asw::busy_with_contacts(state, observer) {
        BUSY_SHARE
    } else {
        1.0
    };
    if seen >= busy * sight_chance(env, state.sea.significant_height()) {
        return 0.0;
    }
    sight_distance(env, unit_random(state.seed, key, observer, SIGHT_SALT + 1))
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

/// The running torpedoes `observer` sees now (any drive): those within its lookouts'
/// sighting range ([`sight_chance`], [`sight_distance`]) of a live ship or surfaced
/// submarine, nearest first. Empty for other observers.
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
    let half = state.weapons.hull(observer).map_or(0.0, |h| h.length / 2.0);
    state
        .ids()
        .filter(move |_| watch)
        .filter(|&t| {
            let u = &state.units[t.index()];
            u.alive && u.kind == UnitKind::Torpedo && state.weapons.run(t).is_some()
        })
        .filter_map(move |t| {
            let b = state.bodies[t.index()];
            let rel = plane(b.position) - plane(own.position);
            let distance = rel.length();
            if !(SIGHT_MIN..=SIGHT_MAX).contains(&distance) {
                return None;
            }
            let range = sight_range(state, observer, t);
            if distance > range {
                return None;
            }
            let vel = direction(b.heading) * b.speed - direction(own.heading) * own.speed;
            let before = (rel - vel * crate::time::DT).length();
            let (closest, time) = closest_approach(rel, vel);
            Some(WakeSighting {
                torpedo: t,
                position: b.position,
                heading: b.heading,
                distance,
                closest,
                time_to_closest: time,
                threat: time > 0.0 && closest <= half + THREAT_MARGIN,
                first: before > range,
            })
        })
}

/// The rudder side that turns a ship away from a torpedo it sees
/// (twoteam/ai_escorts_spec_two_team.md 6.3 (A): "hard over the other way"): −1 (port)
/// when the torpedo lies to starboard of the bow, +1 (starboard) when it lies to port.
/// `heading` the ship's, `bearing` from the ship to the torpedo (compass radians).
pub fn dodge_side(heading: f64, bearing: f64) -> f64 {
    if opensh_core::angle::wrap_pi(bearing - heading) >= 0.0 {
        -1.0
    } else {
        1.0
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
    fn seen_only_close_and_less_often_at_night_and_in_waves() {
        let day = SensorEnvironment::default();
        assert!((sight_chance(&day, 0.0) - 1.0).abs() < 1e-12);
        let night = SensorEnvironment {
            daylight: 0.0,
            ..day
        };
        assert!((sight_chance(&night, 0.0) - NIGHT_SHARE).abs() < 1e-12);
        assert!(sight_chance(&day, 2.0) < 0.6);
        assert_eq!(sight_chance(&day, 5.0), 0.0);
        // From 10 m, never beyond 600 m (6.2 (A)).
        assert!((sight_distance(&day, 0.0) - SIGHT_MIN).abs() < 1e-9);
        assert!(sight_distance(&day, 0.999_999) <= SIGHT_MAX);
        let fog = SensorEnvironment {
            visibility: 100.0,
            ..day
        };
        assert_eq!(sight_distance(&fog, 0.5), 100.0);
    }

    #[test]
    fn dodging_turns_away_from_the_torpedo() {
        // Heading north, a torpedo to starboard (east): rudder to port.
        assert_eq!(dodge_side(0.0, FRAC_PI_2), -1.0);
        // Heading south, a torpedo to the east (to port): rudder to starboard.
        assert_eq!(dodge_side(PI, FRAC_PI_2), 1.0);
    }
}
