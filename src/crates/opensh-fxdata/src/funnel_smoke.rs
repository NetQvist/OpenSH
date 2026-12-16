//! The look of funnel smoke from the data (`documentation/rendering/effects/particles.md`, "Funnel
//! smoke"): the particle library's `#funnel_smoke` generator
//! (`notes/formats/controllers/dat-effects.md`, "Funnel smoke") gives the puffs' life,
//! opacity, colour and the curves of opacity and size over their life. Without it the
//! renderer keeps its default (the stock generator's values).

use glam::{Vec2, Vec3};
use opensh_assets::AssetCache;
use opensh_core::color::srgb_u8_to_linear;
use opensh_formats::controllers::{self, Value};
use opensh_render::{FUNNEL_CURVE_KEYS, FunnelSmokeLook, Renderer};
use opensh_vfs::Vfs;

use crate::sinking::{PARTICLE_LIBRARY, particle_texture};

/// The particle library's funnel smoke generator (the one stock ships link to).
pub const FUNNEL_SMOKE: &str = "#funnel_smoke";

/// Reads the funnel smoke look and hands it to `renderer`. Returns whether the data had it.
pub fn apply(vfs: &Vfs, renderer: &mut Renderer) -> bool {
    let mut cache = AssetCache::new();
    match look(vfs, &mut cache) {
        Some(l) => {
            tracing::info!(
                "funnel smoke: life {:.1} s, opacity {:.3}, albedo {:.3?}",
                l.life,
                l.opacity,
                l.albedo.to_array()
            );
            renderer.set_funnel_smoke(l);
            true
        }
        None => false,
    }
}

/// The look of [`FUNNEL_SMOKE`] in the data set, if it has the generator.
///
/// - life: the bitmaps' `Life` (mean, weighted by `Creation.Rate`) × `GlobalScale.LifeScale`;
/// - opacity: the bitmaps' `Opacity.Opacity` (same mean) × `GlobalScale.OpacityScale`;
/// - curves: the first bitmap's `Color` key opacities and `Size.OverLife` (relative to the
///   first key);
/// - albedo: the texture's mean colour (weighted by its alpha) × the first bitmap's `Color`
///   key colour where its opacity peaks × `GlobalColorScale` (read as an `f32`, *Likely*).
pub fn look(vfs: &Vfs, cache: &mut AssetCache) -> Option<FunnelSmokeLook> {
    let scene = cache.scene(vfs, PARTICLE_LIBRARY).ok()?;
    let node = scene.node_by_name(FUNNEL_SMOKE)?;
    let body = scene
        .controllers_of(node.id)
        .filter(|c| c.class.ends_with("ParticleGenerator"))
        .find_map(|c| controllers::decode(c).ok())?;
    let tree = body.tree()?;
    let bitmaps = tree.get("BitmapParticles")?.as_array()?;
    let first = bitmaps.first()?;
    let scale = |name: &str| {
        tree.get("GlobalScale")
            .and_then(|g| g.get(name))
            .and_then(Value::as_f32)
            .unwrap_or(1.0)
    };
    // Rate-weighted means over the bitmaps.
    let mut weight = 0.0;
    let (mut life, mut opacity) = (0.0, 0.0);
    for b in bitmaps {
        let rate = b
            .path("Creation.Rate")
            .and_then(Value::as_f32)
            .unwrap_or(1.0)
            .max(0.0);
        let l = b.get("Life").and_then(Value::as_vec2).map(|v| v[0]);
        let o = b.path("Opacity.Opacity").and_then(Value::as_f32);
        if let (Some(l), Some(o)) = (l, o) {
            weight += rate;
            life += rate * l;
            opacity += rate * o;
        }
    }
    if weight <= 0.0 {
        return None;
    }
    let mut out = FunnelSmokeLook {
        life: life / weight * scale("LifeScale"),
        opacity: opacity / weight * scale("OpacityScale"),
        ..FunnelSmokeLook::default()
    };
    // Colour keys: (time, rgba, opacity).
    let keys: Vec<(f32, Vec3, f32)> = first
        .get("Color")
        .and_then(Value::as_array)
        .unwrap_or(&[])
        .iter()
        .filter_map(|k| match k {
            Value::Tuple(v) if v.len() == 3 => {
                let [r, g, b, _] = v[1].as_rgba()?.components();
                let c = Vec3::new(
                    srgb_u8_to_linear(r),
                    srgb_u8_to_linear(g),
                    srgb_u8_to_linear(b),
                );
                Some((v[0].as_f32()?, c, v[2].as_f32()?))
            }
            _ => None,
        })
        .collect();
    if !keys.is_empty() {
        let n = keys.len().min(FUNNEL_CURVE_KEYS);
        for (slot, k) in out.alpha.iter_mut().zip(&keys) {
            *slot = Vec2::new(k.0, k.2);
        }
        out.alpha_keys = n;
    }
    let size: Vec<[f32; 2]> = first
        .path("Size.OverLife")
        .and_then(Value::as_array)
        .unwrap_or(&[])
        .iter()
        .filter_map(Value::as_vec2)
        .collect();
    if let Some(s0) = size.first().map(|s| s[1]).filter(|&s| s > 0.0) {
        let n = size.len().min(FUNNEL_CURVE_KEYS);
        for (slot, k) in out.size.iter_mut().zip(&size) {
            *slot = Vec2::new(k[0], k[1] / s0);
        }
        out.size_keys = n;
    }
    let tint = keys
        .iter()
        .max_by(|a, b| a.2.total_cmp(&b.2))
        .map_or(Vec3::ONE, |k| k.1);
    let color_scale = first
        .get("GlobalColorScale")
        .and_then(Value::as_rgba)
        .map(|c| f32::from_bits(c.0))
        .filter(|v| v.is_finite() && *v > 0.0)
        .unwrap_or(1.0);
    if let Some(t) = particle_texture(vfs, cache, FUNNEL_SMOKE, 0)
        && let Some(mean) = mean_colour(&t.rgba)
    {
        out.albedo = mean * tint * color_scale;
    }
    Some(out.sanitized())
}

/// Mean linear colour of RGBA8 sRGB pixels, weighted by alpha.
fn mean_colour(rgba: &[u8]) -> Option<Vec3> {
    let (mut sum, mut w) = (Vec3::ZERO, 0.0f64);
    for p in rgba.chunks_exact(4) {
        let a = f32::from(p[3]) / 255.0;
        sum += Vec3::new(
            srgb_u8_to_linear(p[0]),
            srgb_u8_to_linear(p[1]),
            srgb_u8_to_linear(p[2]),
        ) * a;
        w += f64::from(a);
    }
    (w > 0.0).then(|| sum / w as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mean_colour_weights_by_alpha() {
        let px = [255, 255, 255, 0, 0, 0, 0, 255];
        assert_eq!(mean_colour(&px), Some(Vec3::ZERO));
        assert_eq!(mean_colour(&[9, 9, 9, 0]), None);
    }
}
