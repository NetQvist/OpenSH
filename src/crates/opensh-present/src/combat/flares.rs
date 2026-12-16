//! Star shells: their height, light and the light they give the scene.

use super::*;

/// A star shell's height above the sea and how far it has burst (0 rising .. 1 burning)
/// with `left` seconds of its time to go (`opensh_sim::asw::FLARE_TIME` in all).
pub(super) fn flare_height(left: f64) -> (f64, f32) {
    let left = left.max(0.0);
    let age = (opensh_sim::asw::FLARE_TIME - left).max(0.0);
    let burning = FLARE_LOW + FLARE_SINK * left;
    if age >= FLARE_RISE {
        let burn = ((age - FLARE_RISE) / FLARE_BURST).min(1.0);
        return (burning, burn as f32);
    }
    // Rising and slowing towards the top (where it bursts).
    let top = FLARE_LOW + FLARE_SINK * (opensh_sim::asw::FLARE_TIME - FLARE_RISE).max(0.0);
    let u = age / FLARE_RISE;
    (
        FLARE_FROM + (top - FLARE_FROM) * (1.0 - (1.0 - u) * (1.0 - u)),
        0.0,
    )
}

/// How much the star shells light the sea at `at` (0..1; the simulation's
/// `asw::AswState::illumination` from the captured flares).
pub fn flare_light(view: &CombatView, at: DVec3) -> f64 {
    use opensh_sim::asw::{FLARE_LIGHT, FLARE_RADIUS};
    view.flares
        .iter()
        .filter(|f| f.left > 0.0)
        .map(|f| {
            let d = (f.position.x - at.x).hypot(f.position.z - at.z);
            FLARE_LIGHT * (1.0 - d / FLARE_RADIUS).max(0.0)
        })
        .fold(0.0, f64::max)
}

/// Lights the scene round `at` with the star shells: the ambient (sky and ground colours)
/// raised to at least the flares' warm light (`lighting` stays as it is without flares).
pub fn light_by_flares(lighting: &mut opensh_render::Lighting, view: &CombatView, at: DVec3) {
    let k = flare_light(view, at) as f32;
    if k <= 0.0 {
        return;
    }
    let lit = FLARE_COLOUR * FLARE_AMBIENT * k;
    lighting.sky_color = lighting.sky_color.max(lit);
    lighting.ground_color = lighting.ground_color.max(lit * 0.6);
}
