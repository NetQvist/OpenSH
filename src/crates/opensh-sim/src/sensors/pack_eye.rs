//! The packs' wolfpack eye (`documentation/simulation/sensors.md`, "Detection rule",
//! Wolfpack eye): an enemy visual record whose `MaxRange` is [`PACK_EYE_RANGE`] does not see by the
//! fall-off and the factors of the enemy's rule. Its level comes from the distance and the
//! weather level alone ([`PackEye::level`]):
//!
//! - beyond the far range, or at the heaviest fog's weather level ([`PACK_EYE_FOG_LEVEL`])
//!   or worse: nothing;
//! - within the near range: the certain level, an immediate detection ([`rate`]);
//! - between the two: the certain level too, for every unit that carries the record and
//!   every target (*ours*: the record is always on).
//!
//! The record is recognised by its range, never by its name ([`is_pack_record`]). The near
//! and far ranges and the certain level are the data set's profile values (`[SENSORS]
//! PackEyeNear`, `PackEyeFar`, `PackEyeCertain`, *reference*; `Tuning::pack_eye`); stock
//! has neither the values nor such a record. Everything else about the eye (its band, the
//! lowest target top, hulls blocking the look, the rounds, holding and losing a contact) is
//! the enemy's eyes' as usual (`observer`). A pure rule: distance and weather level in,
//! level out.

use super::detect;
use crate::state::SimState;

/// The `MaxRange` (m) of the packs' wolfpack visual record (*data*: the visual record of the
/// packs' wolfpack AI sensor library, OAE and GWX; none in stock). The data stores it as a
/// single-precision float, which holds it exactly; a record within half a metre of it counts.
pub const PACK_EYE_RANGE: f64 = 29_999.0;

/// The weather level from which the wolfpack eye sees nothing: the heaviest fog
/// (`attention::HEAVIEST_FOG_LEVEL`, *data*: the fog table's shortest fog).
pub const PACK_EYE_FOG_LEVEL: i64 = crate::attention::HEAVIEST_FOG_LEVEL;

/// The strength at and above which a level is an immediate detection: full strength on the
/// enemy's rule's scale (`detect::ai_strength` is at most 1). The packs' certain level
/// (10 000 on the data's detection-level scale) lies far above it.
pub const CERTAIN_STRENGTH: f64 = 1.0;

/// Whether a visual record of `MaxRange` `max_range` (m) is the packs' wolfpack record.
pub fn is_pack_record(max_range: f64) -> bool {
    (max_range - PACK_EYE_RANGE).abs() < 0.5
}

/// The wolfpack eye's rule values (profile `[SENSORS]`, *reference*).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PackEye {
    /// Within this distance (m) the level is the certain level (`PackEyeNear`, 1000).
    pub near: f64,
    /// Beyond this distance (m) the level is nothing (`PackEyeFar`, 6000).
    pub far: f64,
    /// The certain level on the data's detection-level scale (`PackEyeCertain`, 10 000):
    /// an immediate detection from [`CERTAIN_STRENGTH`] up.
    pub certain: f64,
}

/// Where a target lies for the wolfpack eye.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zone {
    /// Within the near range, in weather below the heaviest fog.
    Near,
    /// Between the near and the far range, in weather below the heaviest fog.
    Between,
    /// Beyond the far range, or in the heaviest fog or worse.
    Out,
}

impl PackEye {
    /// The rule from the profile's three values; `None` unless all three are given, finite,
    /// the ranges `0 <= near <= far` with `far > 0`, and the level not negative.
    pub fn new(near: Option<f64>, far: Option<f64>, certain: Option<f64>) -> Option<Self> {
        let (near, far, certain) = (near?, far?, certain?);
        let valid = [near, far, certain].iter().all(|v| v.is_finite())
            && near >= 0.0
            && far > 0.0
            && near <= far
            && certain >= 0.0;
        valid.then_some(Self { near, far, certain })
    }

    /// The zone of a target `distance` m off at weather level `weather_level`.
    pub fn zone(&self, distance: f64, weather_level: i64) -> Zone {
        if weather_level >= PACK_EYE_FOG_LEVEL || distance.is_nan() || distance > self.far {
            Zone::Out
        } else if distance <= self.near {
            Zone::Near
        } else {
            Zone::Between
        }
    }

    /// The level of a target `distance` m off at weather level `weather_level`: the certain
    /// level within the far range (between the near and the far range too: the record is
    /// always on, *ours*), nothing beyond it or in the heaviest fog.
    pub fn level(&self, distance: f64, weather_level: i64) -> f64 {
        match self.zone(distance, weather_level) {
            Zone::Near | Zone::Between => self.certain,
            Zone::Out => 0.0,
        }
    }
}

/// The rate per second of a wolfpack eye's `level` under the enemy's rule's keys `keys` (the
/// record's own sensitivity `own_sensitivity`, 0: `Sim.cfg`'s): an immediate detection
/// (infinite rate: the chance of the eye's next round is 1) from [`CERTAIN_STRENGTH`] up;
/// a lower level the ordinary rate of that strength (`detect::ai_rate`); nothing at 0.
pub fn rate(level: f64, keys: &detect::AiKeys, own_sensitivity: f64) -> f64 {
    if level.is_nan() || level <= 0.0 {
        return 0.0;
    }
    if level >= CERTAIN_STRENGTH {
        return f64::INFINITY;
    }
    let s = keys.sensitivity_for(own_sensitivity);
    detect::ai_rate(level, s, keys.detection_time)
}

/// The weather level now (0..3; the mission's `Fog` level) at the player's boat: the fog
/// level of the conditions as they are, the same level the pack's placement and the
/// U-tanker read ([`crate::weather::fog_level_at`]).
pub fn weather_level(state: &SimState) -> i64 {
    let at = state
        .player()
        .map_or(glam::DVec3::ZERO, |p| state.bodies[p.index()].position);
    crate::weather::fog_level_at(state, at)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The packs' profile values.
    fn packs() -> PackEye {
        PackEye::new(Some(1000.0), Some(6000.0), Some(10_000.0)).expect("valid")
    }

    #[test]
    fn the_record_is_known_by_its_range() {
        assert!(is_pack_record(29_999.0));
        assert!(is_pack_record(f64::from(29_999.0_f32)));
        assert!(!is_pack_record(30_000.0));
        assert!(!is_pack_record(9000.0));
        assert!(!is_pack_record(f64::NAN));
    }

    #[test]
    fn certain_within_the_far_range_nothing_beyond_or_in_the_heaviest_fog() {
        let p = packs();
        assert_eq!(p.zone(900.0, 0), Zone::Near);
        assert_eq!(p.zone(1000.0, 2), Zone::Near);
        assert_eq!(p.zone(3000.0, 0), Zone::Between);
        assert_eq!(p.zone(6000.0, 0), Zone::Between);
        assert_eq!(p.zone(6500.0, 0), Zone::Out);
        assert_eq!(p.zone(900.0, 3), Zone::Out, "the heaviest fog");
        assert_eq!(p.zone(900.0, 4), Zone::Out, "worse");
        assert_eq!(p.zone(f64::NAN, 0), Zone::Out);
        assert_eq!(p.level(900.0, 0), 10_000.0);
        assert_eq!(p.level(3000.0, 1), 10_000.0, "always on between");
        assert_eq!(p.level(6500.0, 0), 0.0);
        assert_eq!(p.level(500.0, 3), 0.0);
    }

    #[test]
    fn the_certain_level_is_an_immediate_detection() {
        let keys = detect::AiKeys {
            detection_time: 0.5,
            sensitivity: 0.01,
            ..detect::AiKeys::default()
        };
        let p = packs();
        let r = rate(p.level(3000.0, 0), &keys, 0.0);
        assert_eq!(r, f64::INFINITY);
        // The eye's round then sees the target for certain, held or not.
        for known in [detect::Known::No, detect::Known::Own, detect::Known::Helped] {
            assert_eq!(detect::look_chance(r, known, Some(0.7)), 1.0);
        }
        assert_eq!(rate(p.level(6500.0, 0), &keys, 0.0), 0.0);
        assert_eq!(detect::look_chance(0.0, detect::Known::No, Some(1.0)), 0.0);
        // A level below full strength keeps the ordinary rate of that strength.
        let half = rate(0.5, &keys, 0.0);
        assert!((half - detect::ai_rate(0.5, 0.01, 0.5)).abs() < 1e-12);
        assert_eq!(rate(f64::NAN, &keys, 0.0), 0.0);
    }

    #[test]
    fn the_profile_values_must_be_whole_and_ordered() {
        assert_eq!(PackEye::new(None, Some(6000.0), Some(1.0)), None);
        assert_eq!(PackEye::new(Some(1000.0), None, Some(1.0)), None);
        assert_eq!(PackEye::new(Some(1000.0), Some(6000.0), None), None);
        assert_eq!(PackEye::new(Some(7000.0), Some(6000.0), Some(1.0)), None);
        assert_eq!(PackEye::new(Some(-1.0), Some(6000.0), Some(1.0)), None);
        assert_eq!(PackEye::new(Some(0.0), Some(0.0), Some(1.0)), None);
        assert_eq!(PackEye::new(Some(0.0), Some(6000.0), Some(-1.0)), None);
        assert_eq!(
            PackEye::new(Some(0.0), Some(f64::INFINITY), Some(1.0)),
            None
        );
        assert_eq!(
            packs(),
            PackEye {
                near: 1000.0,
                far: 6000.0,
                certain: 10_000.0
            }
        );
    }

    #[test]
    fn the_weather_level_follows_the_visibility_without_a_weather() {
        let mut state = SimState::new(1);
        state.sensors.environment.visibility = 20_000.0;
        assert_eq!(weather_level(&state), 0);
        state.sensors.environment.visibility = opensh_core::visibility::fog_level_visibility(3);
        assert_eq!(weather_level(&state), 3);
    }
}
