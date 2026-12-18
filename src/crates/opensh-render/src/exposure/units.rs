//! The renderer's light unit in physical terms (`documentation/rendering/lighting.md`,
//! "Light units").
//!
//! Every light source is on one scale: an irradiance of 1 is the sun's illuminance at the
//! top of the atmosphere (the game's weather sets the sun's to 1), a radiance of 1 is what
//! a white diffuse surface under that light shows (`1 / π` of it per steradian). The data
//! and the observed looks set each source's level on it; these functions name the
//! physical values (lux, cd/m², EV at ISO 100) for the docs, the tools and the tests.

use std::f32::consts::PI;

use super::KEY;

/// Illuminance (lux) of one irradiance unit: the sun's at the top of the atmosphere
/// (physics: the solar constant, 1361 W/m², at about 94 lm/W).
pub const LUX_PER_UNIT: f32 = 128_000.0;
/// Luminance (cd/m²) of one radiance unit: a white diffuse surface lit by one irradiance
/// unit.
pub const NITS_PER_UNIT: f32 = LUX_PER_UNIT / PI;
/// The reflected-light meter's calibration constant (ISO 2720: 12.5 cd/m²·s at ISO 100).
pub const METER_K: f32 = 12.5;

/// Illuminance (lux) of an irradiance in the renderer's units.
pub fn lux(irradiance: f32) -> f32 {
    irradiance * LUX_PER_UNIT
}

/// Luminance (cd/m²) of a radiance in the renderer's units.
pub fn nits(radiance: f32) -> f32 {
    radiance * NITS_PER_UNIT
}

/// The exposure value at ISO 100 a light meter reads for a scene of mean luminance
/// `luminance` (renderer units): `log2(L × 100 / K)` with L in cd/m².
pub fn ev100(luminance: f32) -> f32 {
    (nits(luminance) * 100.0 / METER_K).log2()
}

/// The renderer's exposure (EV, log2 of the multiplier before the tone curve) that shows a
/// scene metered at `ev100` at mid-grey ([`KEY`]).
pub fn exposure_of_ev100(ev100: f32) -> f32 {
    (KEY * NITS_PER_UNIT * 100.0 / METER_K).log2() - ev100
}

/// The EV at ISO 100 whose mid-grey the renderer's exposure `ev` shows at [`KEY`]: the
/// inverse of [`exposure_of_ev100`].
pub fn ev100_of_exposure(ev: f32) -> f32 {
    (KEY * NITS_PER_UNIT * 100.0 / METER_K).log2() - ev
}
