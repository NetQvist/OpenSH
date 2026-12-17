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

/// A weather change (twoteam/behaviour_spec_two_team.md 5.1, 5.2 (A)): the wind anywhere
/// from its floor to [`MAX_WIND`] and any heading, the cloud level any of the three, rain
/// only under cloud, and the fog from the sky: clear or partly cloudy 0-1, overcast 1-3,
/// rain always 3 (never heavy fog under a clear sky). The draws' weights are *our choice*.
/// `wind_floor` is the lowest wind (m/s) of the place ([`wind_floor`]).
pub(super) fn free_step(wind_floor: f64, r: &impl Fn(u64) -> f64) -> Levels {
    let floor = wind_floor.clamp(0.0, MAX_WIND);
    let wind = floor + r(7) * (MAX_WIND - floor);
    let clouds = ((r(3) * 3.0) as i64).min(2);
    let precip = if clouds == 0 {
        0
    } else {
        ((r(5) * 3.0) as i64).min(clouds)
    };
    Levels {
        fog: fog_for_sky(clouds, precip, r(1)),
        clouds,
        precip,
        wind_speed: wind,
        wind_heading_deg: r(8) * 360.0,
    }
}

/// The fog level under a sky (`unit` in `[0, 1)` picks within the range): rain 3, overcast
/// 1-3, clear or partly cloudy 0-1 (5.2 (A)).
pub fn fog_for_sky(clouds: i64, precip: i64, unit: f64) -> i64 {
    if precip > 0 {
        3
    } else if clouds >= 2 {
        1 + ((unit * 3.0) as i64).min(2)
    } else {
        ((unit * 2.0) as i64).min(1)
    }
}

/// The lowest wind (m/s) of a weather change in `sea_type`: [`WIND_FLOOR`], in far northern
/// waters (the Arctic sea type) `polar` (5.1 (A); only that region is known to be far north,
/// and no region is far south).
pub fn wind_floor(sea_type: Option<i64>, polar: f64) -> f64 {
    if sea_type == Some(visibility::ARCTIC_SEA_TYPE) {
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
