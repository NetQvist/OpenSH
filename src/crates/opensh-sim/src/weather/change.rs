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

/// A random whole step of the cloud or weather level from `u` in `[0, 1)`: none
/// [`NO_STEP_SHARE`] of the time, else −[`LEVEL_STEP`]..+[`LEVEL_STEP`] without 0, alike
/// (twoteam/behaviour_spec_two_team.md 5.1 (A); the even spread is *our reading*).
pub(super) fn level_step(u: f64) -> i64 {
    if u < NO_STEP_SHARE {
        return 0;
    }
    let n = 2 * LEVEL_STEP;
    let k = (((u - NO_STEP_SHARE) / (1.0 - NO_STEP_SHARE) * n as f64) as i64).min(n - 1);
    if k < LEVEL_STEP {
        k - LEVEL_STEP
    } else {
        k - LEVEL_STEP + 1
    }
}

/// A weather change (twoteam/behaviour_spec_two_team.md 5.1, 5.2 (A)): a walk from `from`,
/// the levels aimed at before, under `rule` at `now`; `floor` is the place's least wind
/// ([`wind_floor`]), `r(salt)` the change's draws. Returns the new levels and the walk's
/// memory.
/// - OAE's storm end: a change at the rain level is counted (1..[`STORM_COUNT_CYCLE`]); the
///   [`STORM_END_CHANGE`]-th starts from a wind of 0..[`STORM_END_WIND`], a clear sky and
///   no rain, and walks from there (A? for the walk after it).
/// - The wind aimed at moves by up to [`WIND_WALK`] either way; after [`RISES_IN_A_ROW`]
///   rises the next rise is turned into a fall. Past [`MAX_WIND`]: stock holds it there,
///   OAE draws a fresh whole value 0..15, GWX folds it in a storm's window (below).
/// - The heading moves by up to [`HEADING_WALK`] either way.
/// - The cloud level and the weather level (`fog`, 0..2 here) each step by [`level_step`],
///   clamped to 0..2; the weather level then within the sky's range (5.2: clear or partly
///   cloudy 0..1, overcast 1..2).
/// - Rain only under overcast: twice the rain before plus a step, clamped to none, light,
///   heavy; with any rain the weather level is the rain level, 3. A change that ends
///   overcast adds [`OVERCAST_WIND`] to the wind, up to [`MAX_WIND`].
/// - GWX: a storm starts with the change that brings rain; a walk past [`MAX_WIND`] within
///   [`STORM_WINDOW_H`] of its start keeps the excess the first [`STORM_FOLDS`] times,
///   otherwise the wind goes to [`STORM_CALM_WIND`] and a storm turns to the lightest
///   bad-weather level (light fog, no rain; *our reading*: no overcast wind is added then).
/// - Last the wind is held to the floor.
pub(super) fn walk_step(
    from: &Levels,
    mut walk: Walk,
    rule: &WeatherRule,
    floor: f64,
    now: Tick,
    r: &impl Fn(u64) -> f64,
) -> (Levels, Walk) {
    let mut from = *from;
    if rule.storm_end && is_storm(&from) {
        walk.rain_changes = walk.rain_changes % STORM_COUNT_CYCLE + 1;
        if walk.rain_changes == STORM_END_CHANGE {
            from = Levels {
                fog: 0,
                clouds: 0,
                precip: 0,
                wind_speed: r(20) * STORM_END_WIND,
                wind_heading_deg: from.wind_heading_deg,
            };
        }
    }
    // The wind and its heading.
    let mut by = (2.0 * r(7) - 1.0) * WIND_WALK;
    if by > 0.0 && walk.rises >= RISES_IN_A_ROW {
        by = -by;
    }
    walk.rises = if by > 0.0 { walk.rises + 1 } else { 0 };
    let mut wind = from.wind_speed + by;
    let heading = from.wind_heading_deg + (2.0 * r(8) - 1.0) * HEADING_WALK;
    // The cloud and weather levels, then rain.
    let clouds = (from.clouds + level_step(r(3))).clamp(0, 2);
    let level = (from.fog.min(2) + level_step(r(1))).clamp(0, 2);
    let precip = if clouds >= 2 {
        (2 * from.precip + level_step(r(5))).clamp(0, 2)
    } else {
        0
    };
    let mut fog = weather_level_for_sky(clouds, precip, level);
    let mut precip = precip;
    // GWX's storm starts with the change that brings rain.
    if rule.past_max == WindPastMax::Fold && precip > 0 && from.precip == 0 {
        walk.storm_start = Some(now);
        walk.folds = 0;
    }
    let mut calmed = false;
    if wind > MAX_WIND {
        match rule.past_max {
            WindPastMax::Clamp => wind = MAX_WIND,
            WindPastMax::Redraw => wind = (r(9) * (MAX_WIND + 1.0)).floor().min(MAX_WIND),
            WindPastMax::Fold => {
                let window = walk.storm_start.is_some_and(|s| {
                    now.0.saturating_sub(s.0) as f64 / f64::from(TICKS_PER_SECOND)
                        <= STORM_WINDOW_H * 3600.0
                });
                if window && walk.folds < STORM_FOLDS {
                    walk.folds += 1;
                    wind -= MAX_WIND;
                } else {
                    wind = STORM_CALM_WIND;
                    calmed = true;
                    if precip > 0 {
                        precip = 0;
                        fog = 1;
                        walk.storm_start = None;
                    }
                }
            }
        }
    }
    if clouds >= 2 && !calmed {
        wind = (wind + OVERCAST_WIND).min(MAX_WIND);
    }
    wind = wind.clamp(floor.clamp(0.0, MAX_WIND), MAX_WIND);
    let next = Levels {
        fog,
        clouds,
        precip,
        wind_speed: wind,
        wind_heading_deg: heading.rem_euclid(360.0),
    };
    (next, walk)
}

/// The weather level (the mission's `Fog`) under a sky, from the walked level `level`: rain
/// 3, overcast 1..2, clear or partly cloudy 0..1 (5.2 (A); the walk keeps 0..2).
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
/// [`POLAR_LAT`] north or south `polar`; a set's `least` (GWX 3) everywhere instead (5.1
/// (A)).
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
