//! The northern lights (`documentation/simulation/sensor-factors.md`, "Northern lights"): a
//! data set's aurora as one pure function of the mission's seed, the mission clock, the
//! player's latitude and the sun's height. Nothing is saved: the same seed and time give the
//! same aurora, so a loaded save and a replay show it again as it was. Their strength lowers
//! the enemy's night light factor, so the enemy sees farther (`factors::NightLight::value`;
//! the way the file's comment lowers the factor), and drives the sky scene's
//! aurora object (`factors::NightLook`, the snapshot's `WeatherView::night`). Stock and GWX
//! have none; OAE's values come from its global tuning file (*data*, read by
//! `opensh::profile::sensor_factors`).

use opensh_core::rng::{GOLDEN, splitmix64};

use crate::state::SimState;
use crate::time::TICKS_PER_SECOND;

/// How long one stretch of the episode clock runs, in the mean cycles (half the longest
/// gap plus half the longest episode) it holds: the clock starts afresh with a gap at each
/// stretch's start, so finding the episode at an instant walks at most one stretch, whatever
/// the mission's length. With OAE's 12 h and 2 h one stretch is about 300 days, longer than
/// any patrol. *Our choice*.
pub const STRETCH_CYCLES: f64 = 1024.0;

/// The most gaps and episodes walked in one stretch ([`STRETCH_CYCLES`]); past it no
/// episode runs until the next stretch (only reached with absurdly short draws). *Our
/// choice*.
const MAX_EPISODES: u64 = 8 * STRETCH_CYCLES as u64;

/// The episode clock's own draws (a SplitMix64 stream per stretch, keyed by the seed and
/// this salt: one hash gives a cycle's gap and length, so the walk stays cheap).
const SALT: u64 = 0x4155_524f_5241;

/// A data set's northern lights (OAE's global tuning file, the "Northern lights" block,
/// under its switch).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NorthernLights {
    /// The drawn light's multiplier at full strength (the file: the amount of the northern
    /// lights' light only, not the detection; OAE 5).
    pub light_multiplier: f64,
    /// The drawn object's opacity at full strength (the file's opacity multiplier: higher is
    /// a lighter, more lit object; OAE 0.6).
    pub opacity_multiplier: f64,
    /// The longest gap between two episodes (s; the file gives hours, OAE 12 h).
    pub max_interval_s: f64,
    /// The longest episode (s; the file gives hours, OAE 2 h).
    pub max_duration_s: f64,
    /// The impact on the night light factor (the file's "Impact Norther lights on night
    /// light factor"; OAE 0.15): the night light's weight, the factor's reciprocal, gains
    /// `base × J / (1 − impact × J)` at strength `J` ([`NorthernLights::share`]), which
    /// lowers the factor.
    pub impact: f64,
    /// The sun's tangent below the horizon by which they are at full strength (OAE −0.25,
    /// about 14° down); none with the sun up, a linear fade in between (the file's comment).
    pub threshold_tan: f64,
    /// Map metres north of the equator from which they appear (OAE 6 500 000, about 54° N).
    pub start_zone_m: f64,
    /// Map metres north of the equator from which they are at full strength (OAE 7 000 000,
    /// about 58° N).
    pub end_zone_m: f64,
}

impl NorthernLights {
    /// Reads the northern lights' keys through `num` (a key's number in the data set's
    /// global tuning file) when `on` (the file's switch); `None` when off or without the
    /// interval, the duration or the zones. Without the multipliers 1, without the impact
    /// 0, without the threshold full strength once the sun is down (*ours*).
    pub fn from_keys(num: &dyn Fn(&str) -> Option<f64>, on: bool) -> Option<Self> {
        if !on {
            return None;
        }
        let hours = |k: &str| num(k).map(|h| h * 3600.0);
        Some(Self {
            light_multiplier: num("Northern lights light multiplier").unwrap_or(1.0),
            // The file's key is spelt so.
            opacity_multiplier: num("Norther lights opacity multiplier").unwrap_or(1.0),
            max_interval_s: hours(
                "Maximum interval between two occurences of Northern lights in hours",
            )?,
            max_duration_s: hours("Maximum duration of Northern lights in hours")?,
            impact: num("Impact Norther lights on night light factor").unwrap_or(0.0),
            threshold_tan: num("Northern lights threshold sun under horizon").unwrap_or(0.0),
            start_zone_m: num("Start zone northern lights")?,
            end_zone_m: num("End zone northern lights")?,
        })
    }

    /// The latitude's share 0..1 at `north_m` map metres north of the equator: 0 up to the
    /// start zone, rising linearly to 1 at the end zone (a step at the start zone when the
    /// end is not past it). The southern hemisphere has none.
    pub fn latitude_share(&self, north_m: f64) -> f64 {
        let span = self.end_zone_m - self.start_zone_m;
        if span > 0.0 {
            ((north_m - self.start_zone_m) / span).clamp(0.0, 1.0)
        } else if north_m >= self.start_zone_m {
            1.0
        } else {
            0.0
        }
    }

    /// The darkness's share 0..1 at the sun's tangent `sun_tan`: 0 with the sun on or above
    /// the horizon, linear in the tangent to 1 at [`NorthernLights::threshold_tan`], 1
    /// below.
    pub fn dark_share(&self, sun_tan: f64) -> f64 {
        if sun_tan >= 0.0 {
            0.0
        } else if self.threshold_tan < 0.0 {
            (sun_tan / self.threshold_tan).clamp(0.0, 1.0)
        } else {
            1.0
        }
    }

    /// The episode running at `seconds` (mission clock) under `seed`, as its start and end
    /// (s); `None` between episodes. The clock: a gap uniform in 0 to the longest interval,
    /// then an episode uniform in 0 to the longest duration, again and again (*ours*: the
    /// file gives only the longest of each), from the start of each stretch of
    /// [`STRETCH_CYCLES`] mean cycles.
    pub fn episode_at(&self, seed: u64, seconds: f64) -> Option<(f64, f64)> {
        let gap = self.max_interval_s.max(0.0);
        let length = self.max_duration_s.max(0.0);
        let cycle = 0.5 * (gap + length);
        if length <= 0.0 || !cycle.is_finite() || seconds.is_nan() || seconds < 0.0 {
            return None;
        }
        let stretch_s = STRETCH_CYCLES * cycle;
        let stretch = (seconds / stretch_s).floor();
        let mut t = stretch * stretch_s;
        let key = splitmix64(seed ^ SALT ^ splitmix64(stretch as u64));
        // Each cycle's gap and length from the high and low halves of one hash.
        let half = |h: u64| h as f64 / 4_294_967_296.0;
        for n in 0..MAX_EPISODES {
            let bits = splitmix64(key.wrapping_add(n.wrapping_mul(GOLDEN)));
            t += gap * half(bits >> 32);
            if seconds < t {
                return None;
            }
            let start = t;
            t += length * half(bits & 0xFFFF_FFFF);
            if seconds < t {
                return Some((start, t));
            }
        }
        None
    }

    /// The strength 0..1 at `seconds` (mission clock) under `seed`, `north_m` map metres
    /// north of the equator and the sun's tangent `sun_tan`: an episode's
    /// ([`NorthernLights::episode_at`]) × the latitude's share × the darkness's share; 0
    /// between episodes.
    pub fn intensity(&self, seed: u64, seconds: f64, north_m: f64, sun_tan: f64) -> f64 {
        let lat = self.latitude_share(north_m);
        let dark = self.dark_share(sun_tan);
        if lat <= 0.0 || dark <= 0.0 {
            return 0.0;
        }
        if self.episode_at(seed, seconds).is_some() {
            lat * dark
        } else {
            0.0
        }
    }

    /// The share `s` the night light's value gains as `base × s` at strength `j`: `j / (1 −
    /// impact × j)`, `j` itself where that divisor is 0 or less (as the moon's divisor falls
    /// back, *ours*). 0 without northern lights.
    pub fn share(&self, j: f64) -> f64 {
        let j = j.clamp(0.0, 1.0);
        let d = 1.0 - self.impact * j;
        if d > 0.0 { j / d } else { j }
    }

    /// The drawn light's multiple at strength `j`: the light multiplier × `j`.
    pub fn light(&self, j: f64) -> f64 {
        self.light_multiplier.max(0.0) * j.clamp(0.0, 1.0)
    }

    /// The drawn object's opacity at strength `j`: the opacity multiplier × `j`.
    pub fn opacity(&self, j: f64) -> f64 {
        (self.opacity_multiplier.max(0.0) * j.clamp(0.0, 1.0)).clamp(0.0, 1.0)
    }
}

/// The data set's northern lights and their strength now at the player's place (else the
/// mission frame's origin): the sky clock's last light gives the sun; `None` without the
/// set's northern lights, the sky clock or its light.
pub fn now(state: &SimState) -> Option<(NorthernLights, f64)> {
    let n = state.tuning.sensor_factors.northern_lights?;
    let clock = state.sensors.sky?;
    let light = clock.light?;
    let at = state
        .player()
        .map_or(glam::DVec3::ZERO, |p| state.bodies[p.index()].position);
    // Map metres north of the equator (the world position's z points south).
    let north = -clock.origin.offset(at).0.z;
    let sun_tan = light
        .sun_elevation_deg
        .clamp(-89.0, 89.0)
        .to_radians()
        .tan();
    let seconds = state.tick.0 as f64 / f64::from(TICKS_PER_SECOND);
    Some((n, n.intensity(state.seed, seconds, north, sun_tan)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::time::Tick;

    /// OAE's values (*data*: the global tuning file's northern lights block).
    fn oae() -> NorthernLights {
        NorthernLights {
            light_multiplier: 5.0,
            opacity_multiplier: 0.6,
            max_interval_s: 12.0 * 3600.0,
            max_duration_s: 2.0 * 3600.0,
            impact: 0.15,
            threshold_tan: -0.25,
            start_zone_m: 6_500_000.0,
            end_zone_m: 7_000_000.0,
        }
    }

    /// An instant in the first episode under `seed`.
    fn in_episode(n: &NorthernLights, seed: u64) -> f64 {
        (0..20_000)
            .map(|k| f64::from(k) * 60.0)
            .find(|&t| n.episode_at(seed, t).is_some())
            .expect("an episode within two weeks")
    }

    #[test]
    fn the_keys_are_read_under_the_switch() {
        let keys = |k: &str| match k {
            "Northern lights light multiplier" => Some(5.0),
            "Maximum interval between two occurences of Northern lights in hours" => Some(12.0),
            "Maximum duration of Northern lights in hours" => Some(2.0),
            "Impact Norther lights on night light factor" => Some(0.15),
            "Northern lights threshold sun under horizon" => Some(-0.25),
            "Norther lights opacity multiplier" => Some(0.6),
            "Start zone northern lights" => Some(6_500_000.0),
            "End zone northern lights" => Some(7_000_000.0),
            _ => None,
        };
        assert_eq!(NorthernLights::from_keys(&keys, true), Some(oae()));
        assert_eq!(NorthernLights::from_keys(&keys, false), None);
        assert_eq!(NorthernLights::from_keys(&|_| None, true), None);
    }

    #[test]
    fn none_south_of_the_start_zone_or_by_day_rising_across_the_zone() {
        let n = oae();
        let t = in_episode(&n, 7);
        let dark = -0.5;
        // South of the start zone and by day: none, in an episode too.
        assert_eq!(n.intensity(7, t, 6_400_000.0, dark), 0.0);
        assert_eq!(n.intensity(7, t, -7_500_000.0, dark), 0.0);
        assert_eq!(n.intensity(7, t, 8_000_000.0, 0.1), 0.0);
        assert_eq!(n.intensity(7, t, 8_000_000.0, 0.0), 0.0);
        // Across the zone: linear from 0 to 1.
        assert!((n.intensity(7, t, 6_750_000.0, dark) - 0.5).abs() < 1e-12);
        assert_eq!(n.intensity(7, t, 7_000_000.0, dark), 1.0);
        // 68° N (8 160 000 map metres): whole.
        assert_eq!(n.intensity(7, t, 68.0 * 120_000.0, dark), 1.0);
        let lats: Vec<f64> = (0..=10)
            .map(|k| n.intensity(7, t, 6_500_000.0 + 50_000.0 * f64::from(k), dark))
            .collect();
        assert!(lats.windows(2).all(|w| w[1] > w[0]), "{lats:?}");
        // Twilight: linear in the sun's tangent to full at the threshold.
        assert!((n.intensity(7, t, 8_000_000.0, -0.125) - 0.5).abs() < 1e-12);
        assert_eq!(n.intensity(7, t, 8_000_000.0, -0.25), 1.0);
    }

    #[test]
    fn episodes_stay_within_the_maxima_and_follow_the_seed() {
        let n = oae();
        let (gap, length) = (n.max_interval_s, n.max_duration_s);
        // Ten days minute by minute: every episode and every gap within its maximum.
        let on: Vec<bool> = (0..14_400)
            .map(|k| n.episode_at(3, f64::from(k) * 60.0).is_some())
            .collect();
        let mut runs: Vec<(bool, usize)> = Vec::new();
        for &o in &on {
            match runs.last_mut() {
                Some((v, k)) if *v == o => *k += 1,
                _ => runs.push((o, 1)),
            }
        }
        assert!(runs.iter().filter(|r| r.0).count() >= 10, "{runs:?}");
        for &(o, k) in &runs[..runs.len() - 1] {
            let s = k as f64 * 60.0;
            if o {
                assert!(s <= length + 60.0, "episode {s} s");
            } else {
                assert!(s <= gap + 60.0, "gap {s} s");
            }
        }
        // An episode's own bounds hold the instant and stay within the maximum.
        let t = in_episode(&n, 3);
        let (a, b) = n.episode_at(3, t).unwrap();
        assert!(a <= t && t < b && b - a <= length);
        // The same seed and time give the same aurora; another seed other episodes.
        assert_eq!(
            on,
            (0..14_400)
                .map(|k| n.episode_at(3, f64::from(k) * 60.0).is_some())
                .collect::<Vec<_>>()
        );
        let other: Vec<bool> = (0..14_400)
            .map(|k| n.episode_at(4, f64::from(k) * 60.0).is_some())
            .collect();
        assert_ne!(on, other);
        // A year in: still found (a later stretch of the clock).
        let year = 365.0 * 86_400.0;
        assert!((0..2_000).any(|k| n.episode_at(3, year + f64::from(k) * 60.0).is_some()));
        // No episodes with no duration, before the clock starts.
        let none = NorthernLights {
            max_duration_s: 0.0,
            ..n
        };
        assert_eq!(none.episode_at(3, t), None);
        assert_eq!(n.episode_at(3, -1.0), None);
    }

    #[test]
    fn the_share_and_the_drawn_strength() {
        let n = oae();
        // At J = 0.5: 0.5 / (1 − 0.075).
        assert!((n.share(0.5) - 0.5 / 0.925).abs() < 1e-12);
        assert_eq!(n.share(0.0), 0.0);
        // Full: 1 / 0.85.
        assert!((n.share(1.0) - 1.0 / 0.85).abs() < 1e-12);
        let whole = NorthernLights { impact: 1.0, ..n };
        assert_eq!(whole.share(1.0), 1.0);
        assert!((n.light(0.5) - 2.5).abs() < 1e-12);
        assert!((n.opacity(0.5) - 0.3).abs() < 1e-12);
        assert_eq!(n.opacity(0.0), 0.0);
    }

    #[test]
    fn the_state_reads_the_players_latitude_and_the_suns_height() {
        use crate::sensors::daylight::{Light, SkyClock};
        use opensh_core::coords::WorldPos;
        let n = oae();
        let mut state = SimState::new(5);
        assert!(now(&state).is_none());
        state.tuning.sensor_factors.northern_lights = Some(n);
        let start = opensh_core::astro::UtcDateTime::midnight(1941, 1, 15)
            .unwrap()
            .julian_day();
        // The mission frame's origin at 68° N.
        let origin = WorldPos(glam::DVec3::new(0.0, 0.0, -68.0 * 120_000.0));
        let mut clock = SkyClock::new(start, origin, 0.0);
        clock.light = Some(Light {
            sun_elevation_deg: -30.0,
            moon_elevation_deg: -10.0,
            moon_illuminated: 0.0,
            lux: 0.001,
            daylight: 0.0,
        });
        state.sensors.sky = Some(clock);
        let t = in_episode(&n, 5);
        state.tick = Tick((t * f64::from(TICKS_PER_SECOND)).ceil() as u64);
        let (_, j) = now(&state).expect("northern lights");
        assert_eq!(j, 1.0);
        // By day none.
        let mut day = state;
        if let Some(l) = day.sensors.sky.as_mut().and_then(|c| c.light.as_mut()) {
            l.sun_elevation_deg = 5.0;
        }
        assert_eq!(now(&day).unwrap().1, 0.0);
    }
}
