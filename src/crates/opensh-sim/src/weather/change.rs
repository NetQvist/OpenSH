//! How the weather changes: values cleaned and stepped toward their targets, the patrol's steps, the rolls.

use super::*;

pub(super) fn clean_wind(v: f64) -> f64 {
    if v.is_finite() {
        v.clamp(0.0, MAX_WIND)
    } else {
        0.0
    }
}

pub(super) fn clean_heading(v: f64) -> f64 {
    if v.is_finite() {
        v.rem_euclid(360.0)
    } else {
        0.0
    }
}

/// `from` moved towards `to` by at most `step`.
pub(super) fn approach(from: f64, to: f64, step: f64) -> f64 {
    if (to - from).abs() <= step {
        to
    } else {
        from + step.copysign(to - from)
    }
}

/// Signed shortest turn from `from` to `to` (degrees, −180..180).
pub(super) fn signed_angle(from: f64, to: f64) -> f64 {
    (to - from + 540.0).rem_euclid(360.0) - 180.0
}

pub(super) fn approach_angle(from: f64, to: f64, step: f64) -> f64 {
    let d = signed_angle(from, to);
    if d.abs() <= step {
        to.rem_euclid(360.0)
    } else {
        (from + step.copysign(d)).rem_euclid(360.0)
    }
}

/// A random whole step of the cloud, rain or weather level from `u` in `[0, 1)`: a uniform
/// draw from −4 to +4 cut towards zero, so none [`NO_STEP_SHARE`] of the time and each of
/// ±1..±[`LEVEL_STEP`] an eighth (`documentation/simulation/sensors-light-weather.md`).
pub(super) fn level_step(u: f64) -> i64 {
    let span = (LEVEL_STEP + 1) as f64;
    let x = (2.0 * u.clamp(0.0, 1.0) - 1.0) * span;
    (x.trunc() as i64).clamp(-LEVEL_STEP, LEVEL_STEP)
}

/// A weather change:
/// a walk from `from`, the levels aimed at before, under `rule` at `now`; `floor` is the
/// place's least wind ([`wind_floor`]), `r(salt)` the change's draws (one each, in the
/// order wind, heading, cloud, rain, level). Returns the new levels and the walk's memory.
/// - OAE's storm end: a change made while the levels are at the rain level is counted; from
///   the [`STORM_END_CHANGE`]-th on the wind aimed at starts from a whole 0..[`STORM_END_WIND`]
///   m/s raised to the floor and the weather level from 0 (clouds and rain as they stand); at
///   [`STORM_COUNT_CYCLE`] the count starts again at 0. The change then walks on as usual.
/// - GWX's storm start is stamped at a change when the levels held since the last change
///   are rain and the ones before were not (one change after the change that brought it).
/// - The wind aimed at moves by a uniform −[`WIND_WALK`]..+[`WIND_WALK`]; after
///   [`RISES_IN_A_ROW`] rises the next rise is turned into a fall. A walk below the floor is
///   held at the floor first; then past [`MAX_WIND`] stock holds it there, OAE draws a fresh
///   whole value 0..15 raised to the floor, GWX folds it within a stamped storm's
///   [`STORM_WINDOW_H`] the first [`STORM_FOLDS`] times (the excess kept), else resets: the
///   fold count to 0, the wind to [`STORM_CALM_WIND`] and, at the rain level, the weather
///   level to 1 and the window closed (the rain falling is not cleared).
/// - The heading moves by a uniform −[`HEADING_WALK`]..+[`HEADING_WALK`].
/// - The cloud level steps by [`level_step`], clamped to 0..2. Rain only under overcast:
///   the rain before plus its own step, clamped to none, half, full; and every change that
///   ends overcast adds [`OVERCAST_WIND`] to the floored wind, up to [`MAX_WIND`], whatever
///   the reset. Not overcast means no rain.
/// - The weather level (`fog`, 0..2 here) steps by its own draw, clamped to 0..2, then
///   within the sky's range (5.2); with any rain it is the rain level, 3.
pub(super) fn walk_step(
    from: &Levels,
    mut walk: Walk,
    rule: &WeatherRule,
    floor: f64,
    now: Tick,
    r: &impl Fn(u64) -> f64,
) -> (Levels, Walk) {
    let floor = floor.clamp(0.0, MAX_WIND);
    let raining = is_storm(from);
    let mut wind_from = from.wind_speed;
    let mut level_from = from.fog.min(2);
    if rule.storm_end && raining {
        walk.rain_changes += 1;
        if walk.rain_changes >= STORM_END_CHANGE {
            wind_from = (r(20) * (STORM_END_WIND + 1.0))
                .floor()
                .min(STORM_END_WIND)
                .max(floor);
            level_from = 0;
        }
        if walk.rain_changes >= STORM_COUNT_CYCLE {
            walk.rain_changes = 0;
        }
    }
    // GWX: the storm's start, one change after the change that brought the rain.
    if rule.past_max == WindPastMax::Fold && raining && !walk.rain_before {
        walk.storm_start = Some(now);
        walk.folds = 0;
    }
    walk.rain_before = raining;
    // The wind and its heading.
    let mut by = (2.0 * r(7) - 1.0) * WIND_WALK;
    if by > 0.0 && walk.rises >= RISES_IN_A_ROW {
        by = -by;
    }
    walk.rises = if by > 0.0 { walk.rises + 1 } else { 0 };
    let mut wind = (wind_from + by).max(floor);
    let heading = from.wind_heading_deg + (2.0 * r(8) - 1.0) * HEADING_WALK;
    if wind > MAX_WIND {
        match rule.past_max {
            WindPastMax::Clamp => wind = MAX_WIND,
            // A fresh whole value, never under the place's least wind.
            WindPastMax::Redraw => {
                wind = (r(9) * (MAX_WIND + 1.0)).floor().min(MAX_WIND).max(floor);
            }
            WindPastMax::Fold => {
                let window = walk.storm_start.is_some_and(|s| {
                    now.0.saturating_sub(s.0) as f64 / f64::from(TICKS_PER_SECOND)
                        <= STORM_WINDOW_H * 3600.0
                });
                if window && walk.folds < STORM_FOLDS {
                    walk.folds += 1;
                    wind -= MAX_WIND;
                } else {
                    walk.folds = 0;
                    wind = STORM_CALM_WIND;
                    if raining {
                        level_from = 1;
                        walk.storm_start = None;
                    }
                }
            }
        }
    }
    // The cloud, then rain under overcast with the overcast wind, then the weather level.
    let clouds = (from.clouds + level_step(r(3))).clamp(0, 2);
    let precip = if clouds >= 2 {
        wind = (wind + OVERCAST_WIND).min(MAX_WIND);
        (from.precip + level_step(r(5))).clamp(0, 2)
    } else {
        0
    };
    let level = (level_from + level_step(r(1))).clamp(0, 2);
    let fog = weather_level_for_sky(clouds, precip, level);
    let next = Levels {
        fog,
        clouds,
        precip,
        wind_speed: wind.clamp(0.0, MAX_WIND),
        wind_heading_deg: heading.rem_euclid(360.0),
    };
    (next, walk)
}

/// The weather level (the mission's `Fog`) under a sky, from the walked level `level`: rain
/// 3, overcast 1..2, clear or partly cloudy 0..1
/// (`documentation/simulation/sensors-light-weather.md`; the walk keeps 0..2).
pub fn weather_level_for_sky(clouds: i64, precip: i64, level: i64) -> i64 {
    if precip > 0 {
        3
    } else if clouds >= 2 {
        level.clamp(1, 2)
    } else {
        level.clamp(0, 1)
    }
}

/// The lowest wind (m/s) of a weather change at latitude `lat` (degrees; `None`: unknown,
/// the Arctic sea type `sea_type` counts as far north): [`WIND_FLOOR`], beyond
/// [`POLAR_LAT`] north or south `polar`; a set's `least` (GWX 3) everywhere instead
/// (`documentation/simulation/sensors-light-weather.md`).
pub fn wind_floor(lat: Option<f64>, sea_type: Option<i64>, polar: f64, least: Option<f64>) -> f64 {
    if let Some(least) = least {
        return least.max(0.0);
    }
    let far = match lat {
        Some(l) => l.abs() > POLAR_LAT,
        None => sea_type == Some(visibility::ARCTIC_SEA_TYPE),
    };
    if far {
        polar.max(WIND_FLOOR)
    } else {
        WIND_FLOOR
    }
}

/// Uniform in `[0, 1)` for change `n` and `salt` under `seed` (SplitMix64's finaliser,
/// public-domain constants).
pub(super) fn roll(seed: u64, n: u64, salt: u64) -> f64 {
    use opensh_core::rng::{GOLDEN, finalize, unit_f64};
    let h = finalize(seed ^ 0x5745_4154_4845_5221);
    let h = finalize(h ^ n.wrapping_mul(GOLDEN));
    let h = finalize(h ^ salt.wrapping_add(GOLDEN));
    unit_f64(h)
}

/// The sea wind (m/s) to build the simulation's sea for, from the `built` one and the
/// weather's `now`: one [`SEA_STEP`] towards `now` once it has moved that far, so a
/// growing or calming sea changes in even steps whatever the update interval; `now` itself
/// after a jump of two steps or more (a restart, a hold, a forced change, a load) or with
/// nothing built yet.
pub(super) fn sea_step(built: f64, now: f64) -> f64 {
    let moved = now - built;
    if !built.is_finite() || moved.abs() >= 2.0 * SEA_STEP {
        now
    } else if moved.abs() >= SEA_STEP {
        built + SEA_STEP.copysign(moved)
    } else {
        built
    }
}

impl Variation {
    /// The variation a mission header writes (*data*: `WeatherRndInterval`, the `*Rand`
    /// keys and the start levels of `[Mission]`).
    pub fn from_header(h: &MisHeader) -> Self {
        Self {
            interval_h: h.weather_interval_h,
            rand: h.weather_rand,
            start: Levels {
                fog: h.fog,
                clouds: h.clouds,
                precip: h.precip,
                wind_speed: clean_wind(h.wind_speed),
                wind_heading_deg: clean_heading(h.wind_heading_deg),
            },
        }
    }

    /// Hours between the mission's own changes: `WeatherRndInterval` as written; 0 (also
    /// for a negative or unreadable value) means the weather never changes by itself.
    pub fn interval_h(&self) -> f64 {
        if self.interval_h.is_finite() {
            self.interval_h.max(0.0)
        } else {
            0.0
        }
    }

    /// True if the mission's weather never changes by itself (interval 0).
    pub fn still(&self) -> bool {
        self.interval_h() <= 0.0
    }

    /// `levels` held within the mission's drift limits: the weather level (`Fog`), the
    /// clouds and the precipitation each within their `*Rand` steps of the start (0: the
    /// start's), the wind speed within `WindRand` × `wind_step` m/s of the start wind, each
    /// still in its own range. The heading is not limited.
    pub fn bound(&self, levels: Levels, wind_step: f64) -> Levels {
        let s = &self.start;
        let [fog, clouds, precip, wind] = self.rand.map(|r| r.max(0));
        let near = |v: i64, start: i64, r: i64, max: i64| {
            v.clamp(start.saturating_sub(r), start.saturating_add(r))
                .clamp(0, max)
        };
        let reach = wind as f64 * wind_step.max(0.0);
        let wind_speed = if levels.wind_speed.is_finite() {
            levels
                .wind_speed
                .clamp(s.wind_speed - reach, s.wind_speed + reach)
        } else {
            s.wind_speed
        };
        Levels {
            fog: near(levels.fog, s.fog, fog, 3),
            clouds: near(levels.clouds, s.clouds, clouds, 2),
            precip: near(levels.precip, s.precip, precip, 2),
            wind_speed: clean_wind(wind_speed),
            wind_heading_deg: levels.wind_heading_deg,
        }
    }
}
