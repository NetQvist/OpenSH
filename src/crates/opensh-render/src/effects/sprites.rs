//! Procedural effect textures, made once at start-up (OpenSH ships no art): the
//! particle sprites (soft smoke puff, clumpy spray, flame tongue, bubble cluster, glow,
//! droplet streak) and a
//! tiling foam pattern for wakes. Both can be replaced by textures from the user's data
//! ([`crate::Renderer::set_wake_foam_texture`], [`crate::Renderer::set_effect_sprite`],
//! converted by [`sprite_from_texture`]). Deterministic: integer hashes only.

use super::rand3;

/// Edge of each particle sprite (texels).
pub(crate) const SPRITE_SIZE: u32 = 128;
/// Procedural sprite layers, in the order of [`SpriteLayer`] (before the data's).
pub(crate) const FIXED_LAYERS: u32 = 9;
/// Sprite layers: the procedural ones, then one per data effect texture
/// ([`SpriteLayer::Data`], `crate::effects::data_effect::DATA_SPRITES`), then one per hull
/// spray texture ([`SpriteLayer::Hull`], `crate::effects::hull_spray::HULL_SPRITES`), then
/// the surface mark's picture ([`SpriteLayer::Mark`]).
pub(crate) const SPRITE_LAYERS: u32 = MARK_LAYER + 1;
/// The first hull spray layer (`shaders/effects.wgsl`, `HULL_LAYER`: lit as white water).
pub(crate) const HULL_LAYER: u32 = FIXED_LAYERS + crate::effects::data_effect::DATA_SPRITES as u32;
/// The surface mark's layer (`shaders/effects.wgsl`, `MARK_LAYER`: shown in its own colours).
pub(crate) const MARK_LAYER: u32 = HULL_LAYER + crate::effects::hull_spray::HULL_SPRITES as u32;
/// Edge of the procedural foam pattern (texels; tiles seamlessly).
pub(crate) const FOAM_SIZE: u32 = 256;

/// Layer of the particle sprite array.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SpriteLayer {
    /// Soft, billowing puff (smoke, mist, steam).
    Puff,
    /// Clumpy spray of droplets (water columns, splashes).
    Spray,
    /// Flame tongue, brighter at the base.
    Flame,
    /// A cluster of small air bubbles.
    Bubble,
    /// A smooth hot glow (gaussian falloff, no noise): muzzle flashes, tracers, sparks,
    /// bombs and propeller blur.
    Glow,
    /// A streak of water droplets (opaque white filaments with fine drops round them,
    /// tapering at both ends): bow spray, drawn stretched along its flight.
    Droplets,
    /// The propeller wash's bitmaps from the data (`crate::screws::PropWash`, sprites
    /// `EffectSprite::Wash(0 … 2)`); procedurally a bubble cluster like [`Self::Bubble`].
    WashA,
    WashB,
    WashC,
    /// Texture `n` of the data effects (`crate::effects::data_effect`); procedurally a
    /// soft puff.
    Data(u8),
    /// Texture `n` of the hull sprays (`crate::effects::hull_spray`); procedurally a soft
    /// puff. Lit as white water (the sky's light from all round).
    Hull(u8),
    /// The picture of the mark over a dived boat (`crate::effects::surface_mark`), in its own
    /// colours; only drawn once the data's picture is there.
    Mark,
}

impl SpriteLayer {
    /// The layer's index in the sprite array.
    pub fn slot(self) -> u32 {
        match self {
            Self::Puff => 0,
            Self::Spray => 1,
            Self::Flame => 2,
            Self::Bubble => 3,
            Self::Glow => 4,
            Self::Droplets => 5,
            Self::WashA => 6,
            Self::WashB => 7,
            Self::WashC => 8,
            Self::Data(n) => FIXED_LAYERS + u32::from(n),
            Self::Hull(n) => HULL_LAYER + u32::from(n),
            Self::Mark => MARK_LAYER,
        }
    }

    pub fn index(self) -> f32 {
        self.slot() as f32
    }

    /// The layer of the propeller wash's bitmap `i` (the last for `i` past it).
    pub fn wash(i: usize) -> Self {
        match i {
            0 => Self::WashA,
            1 => Self::WashB,
            _ => Self::WashC,
        }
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
    let h = |a: u32, b: u32| rand3(a, b, seed);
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
            let jx = rand3(wx, wy, seed);
            let jy = rand3(wx, wy, seed ^ 0x5bd1_e995);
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
    for layer in 0..FIXED_LAYERS {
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
                    3 | 6..=8 => {
                        // Bubbles: a cluster of small bright rings (cell walls of a
                        // fine Worley pattern), thinning out towards the rim.
                        let (d1, _) = worley(u, v, 7, 53);
                        let ring = (1.0 - ((d1 - 0.22).abs() / 0.07)).clamp(0.0, 1.0);
                        let fill = (1.0 - d1 / 0.3).clamp(0.0, 1.0);
                        let keep = fbm(u, v, 4, 2, 59);
                        let fall = (1.0 - r * r).max(0.0);
                        let keep = smooth(((keep - 0.25) * 2.5).clamp(0.0, 1.0));
                        let a = fall * (0.9 * ring + 0.45 * fill) * keep;
                        (0.6 + 0.4 * ring, a.min(1.0))
                    }
                    4 => {
                        // Glow: a gaussian core inside a soft halo (stretched, it is a
                        // tracer line; round, a flash).
                        let g = (-r * r * 7.0).exp();
                        (0.9, (0.15 * (1.0 - r * r).max(0.0) + g).min(1.0))
                    }
                    5 => {
                        // Broken filaments along v, with beads separating towards the
                        // edges. A solid centre repeats as a row of white dashes.
                        let fall = (1.0 - r * r).max(0.0);
                        let fil = fbm(u, v * 0.18, 30, 2, 71);
                        let filaments = ((fil - 0.49) * 5.0).clamp(0.0, 1.0);
                        let core = (1.0 - x.abs()).powi(2);
                        let (d1, _) = worley(u, v, 23, 73);
                        let drops = (1.0 - d1 * 3.6).max(0.0);
                        let a = fall * (core * (0.12 + filaments) + 0.8 * drops);
                        (0.9 + 0.1 * filaments, a.min(1.0))
                    }
                    _ => {
                        debug_assert_eq!(layer, 2);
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
                // Exactly transparent at the rim, so the quad's edge never shows (the foam
                // heap fills its quad's corners: a box rim).
                let rim = ((0.98 - r) / 0.08).clamp(0.0, 1.0);
                let alpha = alpha * rim;
                let d = to_u8(detail);
                out.extend_from_slice(&[d, d, d, to_u8(alpha)]);
            }
        }
    }
    // The data effects' layers start as the puff.
    let layer_bytes = (n * n * 4) as usize;
    for _ in FIXED_LAYERS..SPRITE_LAYERS {
        out.extend_from_within(..layer_bytes);
    }
    out
}

/// How a data texture's pixels become sprite coverage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SpriteAlpha {
    /// The alpha channel is the coverage; the colour's brightness is the detail.
    Alpha,
    /// An additive texture on black (no useful alpha): brightness is the coverage.
    Luminance,
}

/// Converts any RGBA8 image (rows top to bottom) into one sprite layer: resampled
/// (bilinear, area-averaged when shrinking) to `SPRITE_SIZE`², grey detail from the
/// brightness, coverage by `mode`, faded to zero at the rim like the procedural sprites.
pub(crate) fn sprite_from_texture(
    width: u32,
    height: u32,
    rgba: &[u8],
    mode: SpriteAlpha,
) -> Vec<u8> {
    let n = SPRITE_SIZE;
    let (w, h) = (width.max(1) as usize, height.max(1) as usize);
    let texel = |x: usize, y: usize| -> [f32; 4] {
        let i = (y.min(h - 1) * w + x.min(w - 1)) * 4;
        match rgba.get(i..i + 4) {
            Some(p) => [p[0], p[1], p[2], p[3]].map(|c| c as f32 / 255.0),
            None => [0.0; 4],
        }
    };
    // Box filter footprint per output texel (≥ 1 source texel).
    let (sx, sy) = (w as f32 / n as f32, h as f32 / n as f32);
    let taps = |s: f32| (s.ceil() as usize).clamp(1, 8);
    let (tx, ty) = (taps(sx), taps(sy));
    // Resample to (brightness, coverage) per texel.
    let mut texels = Vec::with_capacity((n * n) as usize);
    for j in 0..n {
        for i in 0..n {
            let mut acc = [0.0f32; 4];
            for b in 0..ty {
                for a in 0..tx {
                    let x = ((i as f32 + (a as f32 + 0.5) / tx as f32) * sx).floor() as usize;
                    let y = ((j as f32 + (b as f32 + 0.5) / ty as f32) * sy).floor() as usize;
                    let t = texel(x, y);
                    for k in 0..4 {
                        acc[k] += t[k];
                    }
                }
            }
            let k = (tx * ty) as f32;
            let [r, g, b, a] = acc.map(|c| c / k);
            let lum = opensh_core::color::luminance_rgb([r, g, b]);
            texels.push(match mode {
                SpriteAlpha::Alpha => (lum, a),
                SpriteAlpha::Luminance => (1.0, lum.max(r.max(g).max(b))),
            });
        }
    }
    // Detail is relative: scaled so the covered texels average 0.55, as the procedural
    // sprites do (the shader lights by `0.45 + detail`).
    let (sum, weight) = texels
        .iter()
        .fold((0.0, 0.0), |(s, w), &(l, a)| (s + l * a, w + a));
    let scale = if mode == SpriteAlpha::Alpha && sum > 1e-3 {
        0.55 * weight / sum
    } else {
        1.0
    };
    let mut out = Vec::with_capacity((n * n * 4) as usize);
    for (idx, &(lum, alpha)) in texels.iter().enumerate() {
        let (i, j) = (idx as u32 % n, idx as u32 / n);
        let u = (i as f32 + 0.5) / n as f32;
        let v = (j as f32 + 0.5) / n as f32;
        let rr = ((2.0 * u - 1.0).powi(2) + (2.0 * v - 1.0).powi(2)).sqrt();
        // The data's sprites fade out by themselves; only the corners are cut (they
        // swing out when the billboard rotates).
        let alpha = alpha * ((1.4 - rr) / 0.12).clamp(0.0, 1.0);
        let d = to_u8(lum * scale);
        out.extend_from_slice(&[d, d, d, to_u8(alpha)]);
    }
    out
}

/// Converts a picture (rows top to bottom, sRGB colours) into one sprite layer that keeps
/// its colours: resampled (bilinear, area-averaged when shrinking) to `SPRITE_SIZE`², linear
/// colour weighted by the coverage. Where nothing covers, the picture's mean colour stands,
/// so its edges do not darken in the smaller mip levels.
pub(crate) fn sprite_from_picture(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let n = SPRITE_SIZE;
    let (w, h) = (width.max(1) as usize, height.max(1) as usize);
    // Premultiplied linear colour and coverage.
    let texel = |x: f32, y: f32| -> glam::Vec4 {
        let x = (x.max(0.0) as usize).min(w - 1);
        let y = (y.max(0.0) as usize).min(h - 1);
        let i = (y * w + x) * 4;
        rgba.get(i..i + 4).map_or(glam::Vec4::ZERO, |p| {
            let a = f32::from(p[3]) / 255.0;
            let c = |v: u8| opensh_core::color::srgb_u8_to_linear(v) * a;
            glam::Vec4::new(c(p[0]), c(p[1]), c(p[2]), a)
        })
    };
    let bilinear = |x: f32, y: f32| {
        let (x, y) = (x - 0.5, y - 0.5);
        let (fx, fy) = (x - x.floor(), y - y.floor());
        let row = |y: f32| texel(x.floor(), y).lerp(texel(x.floor() + 1.0, y), fx);
        row(y.floor()).lerp(row(y.floor() + 1.0), fy)
    };
    let (sx, sy) = (w as f32 / n as f32, h as f32 / n as f32);
    let taps = |s: f32| (s.ceil() as usize).clamp(1, 8);
    let (tx, ty) = (taps(sx), taps(sy));
    let mut texels = Vec::with_capacity((n * n) as usize);
    for j in 0..n {
        for i in 0..n {
            let mut sum = glam::Vec4::ZERO;
            for b in 0..ty {
                for a in 0..tx {
                    sum += bilinear(
                        (i as f32 + (a as f32 + 0.5) / tx as f32) * sx,
                        (j as f32 + (b as f32 + 0.5) / ty as f32) * sy,
                    );
                }
            }
            texels.push(sum / (tx * ty) as f32);
        }
    }
    let total: glam::Vec4 = texels.iter().sum();
    let mean = total.truncate() / total.w.max(1e-6);
    let mut out = Vec::with_capacity((n * n * 4) as usize);
    for t in texels {
        let c = if t.w > 1e-3 { t.truncate() / t.w } else { mean };
        out.extend_from_slice(&[to_u8(c.x), to_u8(c.y), to_u8(c.z), to_u8(t.w)]);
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
    fn a_picture_keeps_its_colours_and_its_edges_do_not_darken() {
        // Left half orange, right half clear (and black).
        let mut rgba = Vec::new();
        for i in 0..16 * 16 {
            rgba.extend_from_slice(if i % 16 < 8 {
                &[255, 128, 0, 255]
            } else {
                &[0, 0, 0, 0]
            });
        }
        let s = sprite_from_picture(16, 16, &rgba);
        let n = SPRITE_SIZE as usize;
        assert_eq!(s.len(), n * n * 4);
        let px = |i: usize| &s[(n / 2 * n + i) * 4..][..4];
        assert_eq!(px(10), &[255, 55, 0, 255], "linear orange");
        assert_eq!(px(n - 10)[3], 0);
        for i in 0..n {
            assert!(px(i)[0] >= 254 && px(i)[2] == 0, "column {i}: {:?}", px(i));
        }
    }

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
            // Bubbles are a sparse cluster; the others are solid.
            let least = if matches!(layer, 3 | 6..=8) { 20 } else { 60 };
            assert!(mean > least, "layer {layer} has a body: {mean}");
        }
        assert_eq!(s, particle_sprites(), "deterministic");
    }

    #[test]
    fn data_textures_become_sprites() {
        // A 2×2 image: white opaque left column, black transparent right column.
        let px = [
            255, 255, 255, 255, 0, 0, 0, 0, 255, 255, 255, 255, 0, 0, 0, 0,
        ];
        let s = sprite_from_texture(2, 2, &px, SpriteAlpha::Alpha);
        let n = SPRITE_SIZE as usize;
        assert_eq!(s.len(), n * n * 4);
        let at = |i: usize, j: usize, c: usize| s[(j * n + i) * 4 + c];
        assert!(at(n / 4, n / 2, 3) > 200 && at(3 * n / 4, n / 2, 3) < 10);
        // Detail normalised to a mean of 0.55 over the covered texels.
        assert!((130..=150).contains(&at(n / 4, n / 2, 0)));
        // Additive: brightness is the coverage.
        let add = sprite_from_texture(2, 2, &px, SpriteAlpha::Luminance);
        assert!(add[((n / 2) * n + n / 4) * 4 + 3] > 200);
        // Short or empty input does not panic.
        assert_eq!(
            sprite_from_texture(4, 4, &[], SpriteAlpha::Alpha).len(),
            n * n * 4
        );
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
