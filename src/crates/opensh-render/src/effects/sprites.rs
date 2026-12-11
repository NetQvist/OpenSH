//! Procedural effect textures, made once at start-up (OpenSH ships no art, ADR 0009): the
//! particle sprites (soft smoke puff, clumpy spray, flame tongue) and a tiling foam pattern
//! for wakes. The foam can be replaced by a foam texture from the user's data
//! ([`crate::Renderer::set_wake_foam_texture`]). Deterministic: integer hashes only.

use super::hash_triple;

/// Edge of each particle sprite (texels).
pub(crate) const SPRITE_SIZE: u32 = 128;
/// Sprite layers, in the order of [`SpriteLayer`].
pub(crate) const SPRITE_LAYERS: u32 = 3;
/// Edge of the procedural foam pattern (texels; tiles seamlessly).
pub(crate) const FOAM_SIZE: u32 = 256;

/// Layer of the particle sprite array.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SpriteLayer {
    /// Soft, billowing puff (smoke, mist, steam).
    Puff = 0,
    /// Clumpy spray of droplets (water columns, splashes).
    Spray = 1,
    /// Flame tongue, brighter at the base.
    Flame = 2,
}

impl SpriteLayer {
    pub fn index(self) -> f32 {
        self as u32 as f32
    }
}

fn smooth(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

/// Periodic value noise: `period` cells over [0, 1), lattice values from `seed`.
fn value_noise(u: f32, v: f32, period: u32, seed: u32) -> f32 {
    let p = period as f32;
    let (x, y) = (u * p, v * p);
    let (xi, yi) = (x.floor(), y.floor());
    let (fx, fy) = (smooth(x - xi), smooth(y - yi));
    let wrap = |i: f32| (i as i64).rem_euclid(i64::from(period)) as u32;
    let (x0, y0) = (wrap(xi), wrap(yi));
    let (x1, y1) = ((x0 + 1) % period, (y0 + 1) % period);
    let h = |a: u32, b: u32| (hash_triple(a, b, seed) >> 8) as f32 / 16_777_216.0;
    let top = h(x0, y0) + (h(x1, y0) - h(x0, y0)) * fx;
    let bottom = h(x0, y1) + (h(x1, y1) - h(x0, y1)) * fx;
    top + (bottom - top) * fy
}

/// Fractal sum of `octaves` periodic noises starting at `period` cells (0 … 1).
fn fbm(u: f32, v: f32, period: u32, octaves: u32, seed: u32) -> f32 {
    let (mut sum, mut amp, mut norm) = (0.0, 0.5, 0.0);
    for o in 0..octaves {
        sum += amp * value_noise(u, v, period << o, seed.wrapping_add(o * 7919));
        norm += amp;
        amp *= 0.5;
    }
    sum / norm
}

/// Distance to the nearest of `cells`² jittered points and the second nearest (periodic).
fn worley(u: f32, v: f32, cells: u32, seed: u32) -> (f32, f32) {
    let c = cells as f32;
    let (x, y) = (u * c, v * c);
    let (xi, yi) = (x.floor() as i64, y.floor() as i64);
    let (mut d1, mut d2) = (f32::MAX, f32::MAX);
    for dy in -1..=1 {
        for dx in -1..=1 {
            let (cx, cy) = (xi + dx, yi + dy);
            let (wx, wy) = (
                cx.rem_euclid(i64::from(cells)) as u32,
                cy.rem_euclid(i64::from(cells)) as u32,
            );
            let jx = (hash_triple(wx, wy, seed) >> 8) as f32 / 16_777_216.0;
            let jy = (hash_triple(wx, wy, seed ^ 0x5bd1_e995) >> 8) as f32 / 16_777_216.0;
            let (px, py) = (cx as f32 + jx, cy as f32 + jy);
            let d = ((px - x).powi(2) + (py - y).powi(2)).sqrt();
            if d < d1 {
                d2 = d1;
                d1 = d;
            } else if d < d2 {
                d2 = d;
            }
        }
    }
    (d1, d2)
}

fn to_u8(x: f32) -> u8 {
    (x.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

/// The particle sprites: `SPRITE_LAYERS` RGBA8 (linear) images of `SPRITE_SIZE`², layer
/// after layer. RGB is a grey detail term (density variation used as shading), alpha the
/// coverage; every sprite fades to zero alpha before its edge.
pub(crate) fn particle_sprites() -> Vec<u8> {
    let n = SPRITE_SIZE;
    let mut out = Vec::with_capacity((n * n * 4 * SPRITE_LAYERS) as usize);
    for layer in 0..SPRITE_LAYERS {
        for j in 0..n {
            for i in 0..n {
                let u = (i as f32 + 0.5) / n as f32;
                let v = (j as f32 + 0.5) / n as f32;
                let (x, y) = (2.0 * u - 1.0, 2.0 * v - 1.0);
                let r = (x * x + y * y).sqrt();
                let (detail, alpha) = match layer {
                    0 => {
                        // Puff: billowy fbm inside a soft disc.
                        let f = fbm(u, v, 4, 4, 11);
                        let fall = (1.0 - r * r).max(0.0);
                        let a = (fall.powf(1.2) * (0.35 + 1.3 * f) - 0.12).max(0.0) / 0.88;
                        (0.55 + 0.6 * (f - 0.5) + 0.25 * (1.0 - r), a.min(1.0))
                    }
                    1 => {
                        // Spray: clumps of droplets, denser in the middle.
                        let f = fbm(u, v, 8, 3, 23);
                        let (d1, _) = worley(u, v, 10, 29);
                        let fall = (1.0 - r * r).max(0.0);
                        let clumps = ((f - 0.38) * 3.0).clamp(0.0, 1.0);
                        let drops = (1.0 - d1 * 2.2).clamp(0.0, 1.0);
                        let a = fall.powf(0.8) * (0.3 + 0.7 * clumps + 0.4 * drops);
                        (0.75 + 0.35 * (f - 0.5), a.min(1.0))
                    }
                    _ => {
                        // Flame: a tongue narrowing upwards (v = 0 is the top), with
                        // licking noise, brightest at the base.
                        let h = 1.0 - v; // 0 at the bottom edge, 1 at the top
                        let f = fbm(u, v * 0.7, 4, 4, 37);
                        let width = 0.75 * (1.0 - h).powf(0.6) * (0.75 + 0.5 * f);
                        let side = (1.0 - (x.abs() / width.max(1e-3)).powi(2)).max(0.0);
                        let base = (h / 0.15).clamp(0.0, 1.0);
                        let a = (side * base * (0.6 + 0.8 * f)).min(1.0);
                        (1.0 - 0.6 * h, a)
                    }
                };
                // Exactly transparent at the rim, so the quad's edge never shows.
                let alpha = alpha * ((0.98 - r) / 0.08).clamp(0.0, 1.0);
                let d = to_u8(detail);
                out.extend_from_slice(&[d, d, d, to_u8(alpha)]);
            }
        }
    }
    out
}

/// A seamless foam pattern (`FOAM_SIZE`², RGBA8 linear, white with the pattern in RGB
/// and alpha 255): bubble cells with bright walls, broken up by noise (sea foam is a
/// network of bubble walls; after the look of the observed wake foam, not copied).
pub(crate) fn foam_pattern() -> Vec<u8> {
    let n = FOAM_SIZE;
    let mut out = Vec::with_capacity((n * n * 4) as usize);
    for j in 0..n {
        for i in 0..n {
            let u = (i as f32 + 0.5) / n as f32;
            let v = (j as f32 + 0.5) / n as f32;
            let (a1, b1) = worley(u, v, 12, 101);
            let (a2, b2) = worley(u, v, 29, 103);
            // Walls where the two nearest cell points are about equally far.
            let wall1 = (1.0 - (b1 - a1) * 5.0).clamp(0.0, 1.0);
            let wall2 = (1.0 - (b2 - a2) * 4.0).clamp(0.0, 1.0);
            let f = fbm(u, v, 8, 5, 107);
            // Streaky patches of foam, with bubble walls inside them.
            let body = smooth(((f - 0.36) / 0.36).clamp(0.0, 1.0));
            let x = body * (0.55 + 0.45 * wall2) + 0.3 * wall1 * f;
            let g = to_u8(x);
            out.extend_from_slice(&[g, g, g, 255]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sprites_fade_at_the_edges() {
        let s = particle_sprites();
        let n = SPRITE_SIZE as usize;
        assert_eq!(s.len(), n * n * 4 * SPRITE_LAYERS as usize);
        for layer in 0..SPRITE_LAYERS as usize {
            let px = |i: usize, j: usize| s[((layer * n + j) * n + i) * 4 + 3];
            assert_eq!(px(0, n / 2), 0, "layer {layer} left edge");
            assert_eq!(px(n - 1, n / 2), 0, "layer {layer} right edge");
            assert_eq!(px(0, 0), 0, "layer {layer} corner");
            // A solid body in the middle third.
            let (lo, hi) = (n / 3, 2 * n / 3);
            let body: u32 = (lo..hi)
                .flat_map(|j| (lo..hi).map(move |i| (i, j)))
                .map(|(i, j)| u32::from(px(i, j)))
                .sum();
            let mean = body / ((hi - lo) * (hi - lo)) as u32;
            assert!(mean > 60, "layer {layer} has a body: {mean}");
        }
        assert_eq!(s, particle_sprites(), "deterministic");
    }

    #[test]
    fn foam_tiles_seamlessly() {
        let f = foam_pattern();
        let n = FOAM_SIZE as usize;
        let at = |i: usize, j: usize| i32::from(f[(j * n + i) * 4]);
        // Opposite edges continue each other about as much as neighbours inside do.
        let mut edge = 0;
        let mut inner = 0;
        for j in 0..n {
            edge += (at(n - 1, j) - at(0, j)).abs();
            inner += (at(n / 2, j) - at(n / 2 + 1, j)).abs();
        }
        assert!(edge < 2 * inner + n as i32, "edge {edge} inner {inner}");
        let mean = (0..n * n).map(|k| f[k * 4] as u32).sum::<u32>() / (n * n) as u32;
        assert!((40..200).contains(&mean), "{mean}");
    }
}
