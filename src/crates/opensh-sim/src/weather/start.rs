//! A patrol's random starting weather (`Tuning::random_start_weather`: OAE, whose launcher
//! randomises the weather at a campaign start; mod-pack documentation,
//! `notes/content/mods/oae-behaviour.md`). The documents say only that it is random, so
//! the draw is *our choice* (`documentation/open-values.md`): wind around the region's
//! mean ([`Climate`]), any heading, clouds and rain leaning with the wind, fog by the
//! region's chance in light winds. Drawn once, at the patrol's first weather update.

use super::{Climate, DynamicWeather, Levels, MAX_WIND, roll};

/// The change number the start's draws use (apart from the changes 1, 2, …).
const START_DRAW: u64 = u64::MAX;

/// A random starting weather under `seed` in climate `c`.
pub fn random_start(seed: u64, c: Climate) -> Levels {
    let r = |salt: u64| roll(seed, START_DRAW, salt);
    // 0.4 to 1.6 × the region's mean wind.
    let wind = (c.mean_wind * (0.4 + 1.2 * r(1))).clamp(0.0, MAX_WIND);
    let heading = 360.0 * r(2);
    // Stronger wind than the mean, more cloud and rain.
    let lean = ((wind - c.mean_wind) / 5.0).clamp(-1.0, 1.0);
    let clouds = ((r(3) + 0.35 * lean) * 3.0).floor().clamp(0.0, 2.0) as i64;
    let precip = if clouds == 0 {
        0
    } else {
        (((r(4) + 0.3 * lean) * 3.0).floor() as i64 - 1).clamp(0, clouds)
    };
    let fog = if wind < 8.0 && r(5) < c.fog_onset {
        1 + (r(6) * 2.0) as i64
    } else {
        0
    };
    Levels {
        fog,
        clouds,
        precip,
        wind_speed: wind,
        wind_heading_deg: heading,
    }
}

impl DynamicWeather {
    /// Starts again settled at `start` (before the first change): the sensors, the sky
    /// and the sea take it at the next update. The region, the month, a hold and the forced
    /// changes still to come are kept.
    pub fn restart(&mut self, start: Levels) {
        let rules = self.rules;
        let (sea_type, month) = (self.sea_type, self.month);
        let held = self.held;
        let forced = std::mem::take(&mut self.forced);
        *self = Self::new(start, rules);
        self.sea_type = sea_type;
        self.month = month;
        self.held = held;
        self.forced = forced;
        self.applied = (f64::NAN, f64::NAN);
        self.sea_built = (f64::NAN, f64::NAN);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::weather::climate;

    #[test]
    fn random_starts_vary_and_stay_in_range() {
        let c = climate(None, Some(5));
        let starts: Vec<Levels> = (0..300).map(|s| random_start(s, c)).collect();
        for l in &starts {
            assert!((0.0..=MAX_WIND).contains(&l.wind_speed));
            assert!((0..=2).contains(&l.clouds) && l.precip <= l.clouds);
            assert!((0..=2).contains(&l.fog));
        }
        // Not one weather: calm and rough, clear and overcast, some fog.
        assert!(starts.iter().any(|l| l.wind_speed < 6.0));
        assert!(starts.iter().any(|l| l.wind_speed > 12.0));
        assert!(starts.iter().any(|l| l.clouds == 0));
        assert!(starts.iter().any(|l| l.clouds == 2 && l.precip > 0));
        assert!(starts.iter().any(|l| l.fog > 0));
        assert_eq!(random_start(7, c), random_start(7, c));
    }
}
