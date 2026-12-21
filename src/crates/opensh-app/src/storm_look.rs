//! The colour tables' overcast set in rain (`documentation/rendering/storm.md`, "Storm
//! colours"). The data has one overcast set for a dry grey day and a storm alike. Where a
//! data set's overcast is a pale, bright grey, it is held to a grey day's light here and its
//! rain darkened to the light under a rain deck; a set that is that dark already is shown as
//! stored.

use glam::Vec3;
use opensh_core::color::{linear_to_srgb, luminance, srgb_to_linear_rgb};
use opensh_world::EnvColorSet;

/// Brightest haze (`FogColor`, linear luminance) under the heaviest rain, about sRGB 94.
/// *Our choice*: just under the darkest noon overcast that still reads as day in the data
/// (0.115); a bright overcast sky loses three quarters of its light under a rain deck.
pub const STORM_HAZE_LUMA: f32 = 0.11;

/// Brightest haze under a dry overcast, about sRGB 149. *Our choice*: the pale overcast of a
/// set read as a lit cyan sheet; stock's (0.115) and GWX's (0.065) lie well under it.
pub const OVERCAST_HAZE_LUMA: f32 = 0.3;

/// Share of the colours' hue taken away with the darkening at its most: rain light is a
/// slate grey. *Our choice*.
const STORM_GREY: f32 = 0.6;

/// Rain intensity (0 … 1) from which the darkening is whole ([`STORM_HAZE_LUMA`]).
const STORM_FULL_RAIN: f32 = 0.9;

/// Largest saturation ((max − min) / max, linear) of the colours at night in full rain. *Our
/// choice*, after an agent playing the original with OAE on a rainy night: a dark slate sky
/// over a darker sea. The night tables' near-pure blues drew a navy sea there.
const RAIN_NIGHT_SATURATION: f32 = 0.35;

/// Brightest sea at night in full rain, over the haze's luminance (same source: the sea is
/// darker than the sky over it).
const RAIN_NIGHT_SEA: f32 = 0.45;

/// The sun's heights (degrees) between which the night's rules come in.
const RAIN_NIGHT_SUN_DEG: (f32, f32) = (2.0, -6.0);

/// `c` (sRGB) held to the saturation `most` at the same luminance, by `share`.
fn less_saturated(c: Vec3, most: f32, share: f32) -> Vec3 {
    let lin = srgb_to_linear_rgb(c);
    let (max, min) = (lin.max_element(), lin.min_element());
    if max <= 0.0 || (max - min) <= most * max {
        return c;
    }
    // Mixed by t towards its grey of luminance l: (1 − t)(max − min) = most ((1 − t) max + t l).
    let l = luminance(lin);
    let over = (max - min) - most * max;
    let t = over / (over + most * l).max(1e-9);
    lin.lerp(Vec3::splat(l), t.clamp(0.0, 1.0) * share)
        .to_array()
        .map(linear_to_srgb)
        .into()
}

/// The night's rules of [`storm_colors`]: slate colours and a sea under the sky's brightness.
fn rain_night(set: EnvColorSet, share: f32) -> EnvColorSet {
    if share <= 0.0 {
        return set;
    }
    let grey = |c: Vec3| less_saturated(c, RAIN_NIGHT_SATURATION, share);
    let most = RAIN_NIGHT_SEA * luminance(srgb_to_linear_rgb(set.fog));
    let sea = |c: Vec3| -> Vec3 {
        let lin = srgb_to_linear_rgb(grey(c));
        let k = (most / luminance(lin).max(1e-9)).min(1.0);
        (lin * (1.0 + (k - 1.0) * share))
            .to_array()
            .map(linear_to_srgb)
            .into()
    };
    EnvColorSet {
        clouds: grey(set.clouds),
        fog: grey(set.fog),
        ambient_light: grey(set.ambient_light),
        water_light: sea(set.water_light),
        water_dark: sea(set.water_dark),
        wake_above: grey(set.wake_above),
        ..set
    }
}

/// `set` under rain of `rain` (0 … 1); `overcast`: it is the tables' overcast set. The haze
/// is no brighter than the weather allows (from its own brightness without rain, under an
/// overcast at most [`OVERCAST_HAZE_LUMA`], to [`STORM_HAZE_LUMA`], evenly in stops) and the clouds,
/// sea, foam and ambient light darkened with it, so the sea keeps its relation to the
/// horizon. The sun's and the under-water colours stay. A set at least as dark is unchanged
/// by day; at night the rain takes the saturated blues out of any set and holds the sea
/// under the haze's brightness.
pub fn storm_colors(set: EnvColorSet, rain: f32, overcast: bool) -> EnvColorSet {
    let full_rain = (rain / STORM_FULL_RAIN).clamp(0.0, 1.0);
    let (up, down) = RAIN_NIGHT_SUN_DEG;
    let night = ((up - set.sun_altitude_deg) / (up - down)).clamp(0.0, 1.0);
    let set = rain_night(set, full_rain * night);
    let haze = luminance(srgb_to_linear_rgb(set.fog));
    let dry = if overcast {
        haze.min(OVERCAST_HAZE_LUMA)
    } else {
        haze
    };
    let wet = dry * (STORM_HAZE_LUMA / dry.max(1e-6)).min(1.0).powf(full_rain);
    let scale = wet / haze.max(1e-6);
    if scale >= 1.0 || haze <= 0.0 {
        return set;
    }
    // The grey comes in with the darkening, so a set barely over the limit barely changes.
    let grey = STORM_GREY * (1.0 - scale);
    let dim = |c: Vec3| {
        let lin = srgb_to_linear_rgb(c);
        (lin.lerp(Vec3::splat(luminance(lin)), grey) * scale)
            .to_array()
            .map(linear_to_srgb)
            .into()
    };
    EnvColorSet {
        clouds: dim(set.clouds),
        fog: dim(set.fog),
        ambient_light: dim(set.ambient_light),
        water_light: dim(set.water_light),
        water_dark: dim(set.water_dark),
        wake_above: dim(set.wake_above),
        ..set
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(fog: [f32; 3], water: [f32; 3]) -> EnvColorSet {
        EnvColorSet {
            sun_altitude_deg: 40.0,
            clouds: Vec3::splat(0.8),
            fog: fog.into(),
            underwater_fog: Vec3::splat(0.1),
            sun: Vec3::ONE,
            sun_halo: Vec3::ONE,
            sun_light: Vec3::ONE,
            sun_reflect: Vec3::ONE,
            ambient_light: Vec3::splat(0.9),
            water_light: water.into(),
            water_dark: water.into(),
            underwater_up: (Vec3::ZERO, 0.0),
            underwater_down: (Vec3::ZERO, 0.0),
            wake_above: Vec3::splat(0.95),
            wake_under: Vec3::ZERO,
            sun_light_multiplication: 1.0,
        }
    }

    fn luma(c: Vec3) -> f32 {
        luminance(srgb_to_linear_rgb(c))
    }

    #[test]
    fn a_rainy_night_is_slate_over_a_darker_sea() {
        let mut night = set([0.09, 0.12, 0.2], [0.02, 0.14, 0.3]);
        night.sun_altitude_deg = -30.0;
        assert_eq!(storm_colors(night, 0.0, true), night);
        let wet = storm_colors(night, 1.0, true);
        for c in [wet.fog, wet.water_light] {
            let lin = srgb_to_linear_rgb(c);
            let spread = (lin.max_element() - lin.min_element()) / lin.max_element();
            assert!(spread < RAIN_NIGHT_SATURATION + 0.02, "{c}");
        }
        assert!((luma(wet.fog) - luma(night.fog)).abs() < 1e-3);
        assert!(luma(wet.water_light) < 0.5 * luma(wet.fog));
        // By day the same dark set stays as stored.
        night.sun_altitude_deg = 40.0;
        assert_eq!(storm_colors(night, 1.0, true), night);
    }

    #[test]
    fn a_pale_overcast_darkens_with_the_rain() {
        let pale = set([0.7, 0.8, 0.82], [0.29, 0.37, 0.38]);
        assert_eq!(storm_colors(pale, 0.0, false), pale);
        let dry = storm_colors(pale, 0.0, true);
        assert!((luma(dry.fog) - OVERCAST_HAZE_LUMA).abs() < 2e-3);
        let (half, full) = (storm_colors(pale, 0.5, true), storm_colors(pale, 1.0, true));
        assert!(luma(full.fog) < luma(half.fog) && luma(half.fog) < luma(dry.fog));
        assert!((luma(full.fog) - STORM_HAZE_LUMA).abs() < 1e-3);
        // The sea keeps its brightness relative to the haze.
        let ratio = |s: &EnvColorSet| luma(s.water_light) / luma(s.fog);
        assert!((ratio(&full) / ratio(&pale) - 1.0).abs() < 0.01);
        // Greyer, never brighter, and the under-water look untouched.
        let spread = |c: Vec3| c.max_element() / c.min_element();
        assert!(spread(full.fog) < spread(pale.fog));
        assert_eq!(full.underwater_fog, pale.underwater_fog);
    }

    #[test]
    fn a_dark_overcast_stays_as_stored() {
        let dark = set([0.24, 0.28, 0.31], [0.07, 0.09, 0.09]);
        assert_eq!(storm_colors(dark, 0.0, true), dark);
        assert_eq!(storm_colors(dark, 1.0, true), dark);
    }
}
