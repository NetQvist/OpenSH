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

/// One level item's step in a mission: with the variation's chance one level up or down,
/// kept within its reach of the start and the item's range.
pub(super) fn step_level(
    cur: i64,
    start: i64,
    max: i64,
    v: Variation,
    change: f64,
    dir: f64,
) -> i64 {
    if change >= v.change_chance() {
        return cur;
    }
    let lo = (start - v.reach()).max(0);
    let hi = (start + v.reach()).min(max);
    let up = if cur <= lo {
        true
    } else if cur >= hi {
        false
    } else {
        dir < 0.5
    };
    (cur + if up { 1 } else { -1 }).clamp(lo, hi)
}

/// A patrol interval's change: the wind a random step pulled to the climate's mean, the
/// heading veering, clouds and rain following the wind's trend, fog only in light winds.
/// *Guesses* (`documentation/open-values.md`).
pub(super) fn patrol_step(cur: &Levels, c: Climate, r: &impl Fn(u64) -> f64) -> Levels {
    let wind = cur.wind_speed + (2.0 * r(7) - 1.0) * 3.0 + 0.3 * (c.mean_wind - cur.wind_speed);
    let wind = wind.clamp(0.0, MAX_WIND);
    let heading = (cur.wind_heading_deg + (2.0 * r(8) - 1.0) * 30.0).rem_euclid(360.0);
    // Worse weather comes with the wind above its mean.
    let up_bias = (0.5 + 0.25 * ((wind - c.mean_wind) / 5.0).clamp(-1.0, 1.0)).clamp(0.1, 0.9);
    let walk = |v: i64, max: i64, chance: f64, change: f64, dir: f64| {
        if change >= chance {
            v
        } else if dir < up_bias {
            (v + 1).min(max)
        } else {
            (v - 1).max(0)
        }
    };
    let clouds = walk(cur.clouds, 2, 0.5, r(3), r(4));
    let precip = if clouds == 0 {
        0
    } else {
        walk(cur.precip, 2, 0.4, r(5), r(6)).min(clouds)
    };
    let fog = if wind >= 8.0 {
        (cur.fog - 1).max(0)
    } else if cur.fog == 0 {
        i64::from(r(1) < c.fog_onset)
    } else if r(1) < 0.5 {
        if r(2) < 0.6 {
            cur.fog - 1
        } else {
            (cur.fog + 1).min(3)
        }
    } else {
        cur.fog
    };
    Levels {
        fog,
        clouds,
        precip,
        wind_speed: wind,
        wind_heading_deg: heading,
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
