//! CPU mipmap generation for RGBA8 textures.
//!
//! 2×2 box filter (odd edges clamp), done in linear light for sRGB textures. How colour
//! and alpha combine depends on what the alpha means ([`AlphaUse`]): coverage alpha weights
//! the colour (cut-out edges do not darken); any other alpha (a gloss mask, data) is
//! averaged on its own and leaves the colour a plain average. Deterministic and independent
//! of the GPU. A GPU compute path can replace it when upload cost matters (`documentation/rendering/README.md`).
//!
//! sRGB decoding is a 256-entry table and encoding a table search ([`SrgbTables`]) that
//! gives exactly what the `powf` formulas give, without a `powf` per texel.

use std::sync::LazyLock;

use crate::scene::ColorSpace;

/// One mip level: width, height and tightly packed RGBA8 pixels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MipLevel {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// `width * height * 4` bytes.
    pub pixels: Vec<u8>,
}

/// Number of levels in a full chain down to 1×1.
pub fn mip_count(width: u32, height: u32) -> u32 {
    32 - width.max(height).max(1).leading_zeros()
}

fn srgb_to_linear(c: u8) -> f32 {
    let c = f32::from(c) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_to_srgb(c: f32) -> u8 {
    let c = c.clamp(0.0, 1.0);
    let s = if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    };
    (s * 255.0 + 0.5) as u8
}

/// Bins of the encode table's first guess: fine enough that the guess is at most one code
/// low (the steepest part of the sRGB curve spans about 0.8 codes per bin).
const ENCODE_BINS: usize = 4096;

/// sRGB conversion tables, built once from [`srgb_to_linear`] and [`linear_to_srgb`].
struct SrgbTables {
    /// Linear value of each sRGB code.
    decode: [f32; 256],
    /// `up[k]`: the least linear value that [`linear_to_srgb`] encodes to `k + 1` or more.
    up: [f32; 255],
    /// Code of the lower end of each of [`ENCODE_BINS`] equal bins of 0..1.
    guess: [u8; ENCODE_BINS],
}

static SRGB: LazyLock<SrgbTables> = LazyLock::new(|| {
    let up: [f32; 255] = std::array::from_fn(|k| {
        // Bisect the non-negative floats (ordered like their bits) for the first one that
        // encodes above `k`; the encoding rises with its input.
        let (mut lo, mut hi) = (0u32, 1f32.to_bits());
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            if usize::from(linear_to_srgb(f32::from_bits(mid))) > k {
                hi = mid;
            } else {
                lo = mid + 1;
            }
        }
        f32::from_bits(lo)
    });
    SrgbTables {
        decode: std::array::from_fn(|i| srgb_to_linear(i as u8)),
        up,
        guess: std::array::from_fn(|i| linear_to_srgb(i as f32 / ENCODE_BINS as f32)),
    }
});

/// The sRGB tables the GPU's interface mips use (`pass::ui2d_mips`): the linear value of
/// each code, and for each code k < 255 the least linear value that encodes above k.
pub(crate) fn srgb_tables() -> (&'static [f32; 256], &'static [f32; 255]) {
    let t = &*SRGB;
    (&t.decode, &t.up)
}

/// [`linear_to_srgb`] by table: the same code for every input, about four times faster.
fn linear_to_srgb_fast(v: f32) -> u8 {
    // NaN too, which the formula turns into 0.
    if v.is_nan() || v <= 0.0 {
        return 0;
    }
    if v >= 1.0 {
        return 255;
    }
    let t = &*SRGB;
    let mut c = t.guess[(v * ENCODE_BINS as f32) as usize];
    while c < 255 && v >= t.up[usize::from(c)] {
        c += 1;
    }
    c
}

/// What a texture's alpha channel means, which decides how its mips are filtered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum AlphaUse {
    /// Coverage (cut-outs, blending, UI images): colour is averaged weighted by alpha, so
    /// transparent texels lend no colour and cut-out edges keep the opaque texels' colour.
    #[default]
    Coverage,
    /// Not coverage (a gloss or specular mask, data, or unused): every channel is a plain
    /// average of its own, so the mean colour is the same at every level whatever the alpha.
    Independent,
}

/// Levels 1.. (level 0 is the input itself) for a valid RGBA8 image whose alpha is
/// coverage ([`AlphaUse::Coverage`]; the UI, sprites and other non-scene textures).
pub fn generate(width: u32, height: u32, pixels: &[u8], color_space: ColorSpace) -> Vec<MipLevel> {
    generate_with(width, height, pixels, color_space, AlphaUse::Coverage)
}

/// Levels 1.. of a linear data texture (RGBA8): every channel, alpha included, is a plain
/// 2×2 average, so the mips hold means (e.g. the cloud map's density and its square,
/// whose difference is the variance). Odd edges clamp like [`generate`].
pub fn generate_unweighted(width: u32, height: u32, pixels: &[u8]) -> Vec<MipLevel> {
    generate_with(
        width,
        height,
        pixels,
        ColorSpace::Linear,
        AlphaUse::Independent,
    )
}

/// Levels 1.. for a valid RGBA8 image, filtered as `alpha_use` says. Colour is averaged in
/// linear light (sRGB decoded first); alpha is always linear.
pub fn generate_with(
    width: u32,
    height: u32,
    pixels: &[u8],
    color_space: ColorSpace,
    alpha_use: AlphaUse,
) -> Vec<MipLevel> {
    let mut levels: Vec<MipLevel> = Vec::new();
    let (mut w, mut h) = (width, height);
    while w > 1 || h > 1 {
        let src = levels.last().map_or(pixels, |l| l.pixels.as_slice());
        let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
        let pixels = downsample(src, w, h, nw, nh, color_space, alpha_use);
        levels.push(MipLevel {
            width: nw,
            height: nh,
            pixels,
        });
        w = nw;
        h = nh;
    }
    levels
}

/// One 2×2 box step from `w`×`h` to `nw`×`nh`.
fn downsample(
    src: &[u8],
    w: u32,
    h: u32,
    nw: u32,
    nh: u32,
    color_space: ColorSpace,
    alpha_use: AlphaUse,
) -> Vec<u8> {
    let srgb = color_space == ColorSpace::Srgb;
    let linear_lut: [f32; 256];
    let lut = if srgb {
        &SRGB.decode
    } else {
        linear_lut = std::array::from_fn(|i| i as f32 / 255.0);
        &linear_lut
    };
    let mut dst = vec![0u8; nw as usize * nh as usize * 4];
    for y in 0..nh {
        for x in 0..nw {
            let mut texels = [[0u8; 4]; 4];
            for (t, (dx, dy)) in texels.iter_mut().zip([(0, 0), (1, 0), (0, 1), (1, 1)]) {
                let sx = (2 * x + dx).min(w - 1);
                let sy = (2 * y + dy).min(h - 1);
                let i = (sy as usize * w as usize + sx as usize) * 4;
                t.copy_from_slice(&src[i..i + 4]);
            }
            let alpha_sum: u32 = texels.iter().map(|t| u32::from(t[3])).sum();
            let weighted = alpha_use == AlphaUse::Coverage && alpha_sum > 0;
            let o = (y as usize * nw as usize + x as usize) * 4;
            for c in 0..3 {
                dst[o + c] = if weighted {
                    let sum: f32 = texels
                        .iter()
                        .map(|t| lut[t[c] as usize] * f32::from(t[3]))
                        .sum();
                    encode(sum / alpha_sum as f32, srgb)
                } else if srgb {
                    let sum: f32 = texels.iter().map(|t| lut[t[c] as usize]).sum();
                    linear_to_srgb_fast(sum / 4.0)
                } else {
                    // Linear plain average: exact in integers.
                    let sum: u32 = texels.iter().map(|t| u32::from(t[c])).sum();
                    ((sum + 2) / 4) as u8
                };
            }
            dst[o + 3] = ((alpha_sum + 2) / 4) as u8;
        }
    }
    dst
}

fn encode(v: f32, srgb: bool) -> u8 {
    if srgb {
        linear_to_srgb_fast(v)
    } else {
        (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Mean linear-light colour of an sRGB RGBA8 image.
    fn mean_linear(pixels: &[u8]) -> [f32; 3] {
        let n = (pixels.len() / 4) as f32;
        let mut m = [0f32; 3];
        for p in pixels.chunks_exact(4) {
            for c in 0..3 {
                m[c] += srgb_to_linear(p[c]) / n;
            }
        }
        m
    }

    #[test]
    fn gloss_alpha_keeps_the_mean_colour() {
        // A 64×32 camouflage-like texture: dark and light paint in irregular patches, the
        // alpha a gloss mask that is high on the light paint (as on unit textures).
        let (w, h) = (64u32, 32u32);
        let mut px = Vec::new();
        for y in 0..h {
            for x in 0..w {
                let light = (x * 7 + y * 3) % 11 < 4 || (x / 5 + y / 3) % 3 == 0;
                let (c, gloss) = if light {
                    ([200, 205, 210], 230)
                } else {
                    ([60, 70, 80], 20 + ((x * 13 + y * 5) % 40) as u8)
                };
                px.extend_from_slice(&[c[0], c[1], c[2], gloss]);
            }
        }
        let base = mean_linear(&px);
        let gloss = generate_with(w, h, &px, ColorSpace::Srgb, AlphaUse::Independent);
        assert_eq!(gloss.len(), 6);
        for l in &gloss {
            let m = mean_linear(&l.pixels);
            for c in 0..3 {
                // Within 1 % of the full-size mean at every level, down to 1×1.
                assert!(
                    (m[c] / base[c] - 1.0).abs() < 0.01,
                    "level {}×{} channel {c}: {} vs {}",
                    l.width,
                    l.height,
                    m[c],
                    base[c]
                );
            }
        }
        // Alpha is averaged on its own: the 1×1 level holds the mean gloss.
        let mean_a = px.chunks_exact(4).map(|p| f32::from(p[3])).sum::<f32>() / (w * h) as f32;
        let last = gloss.last().unwrap();
        assert!((f32::from(last.pixels[3]) - mean_a).abs() <= 2.0);
        // Weighting by the gloss as if it were coverage brightens the distant paint.
        let covered = generate_with(w, h, &px, ColorSpace::Srgb, AlphaUse::Coverage);
        let m = mean_linear(&covered.last().unwrap().pixels);
        assert!(m[0] / base[0] > 1.15, "{} vs {}", m[0], base[0]);
    }

    #[test]
    fn fast_srgb_encode_matches_the_formula() {
        // Every code boundary from both sides, a dense sweep, and the edges.
        for &u in &SRGB.up {
            let b = u.to_bits();
            for v in [f32::from_bits(b - 1), u, f32::from_bits(b + 1)] {
                assert_eq!(linear_to_srgb_fast(v), linear_to_srgb(v), "{v:e}");
            }
        }
        for i in 0..=1_000_000u32 {
            let v = i as f32 / 1_000_000.0;
            assert_eq!(linear_to_srgb_fast(v), linear_to_srgb(v), "{v:e}");
        }
        for v in [-1.0, -0.0, 0.0, 1e-30, 1.0, 1.5, f32::INFINITY, f32::NAN] {
            assert_eq!(linear_to_srgb_fast(v), linear_to_srgb(v), "{v:e}");
        }
        for (i, &d) in SRGB.decode.iter().enumerate() {
            assert_eq!(linear_to_srgb_fast(d), i as u8);
        }
    }

    #[test]
    fn unweighted_mips_average_every_channel() {
        // Alpha varies: the colour channels must not be weighted by it.
        let px = [
            10, 20, 30, 0, 30, 40, 50, 255, 10, 20, 30, 0, 30, 40, 50, 255,
        ];
        let mips = generate_unweighted(2, 2, &px);
        assert_eq!(mips.len(), 1);
        assert_eq!(mips[0].pixels, vec![20, 30, 40, 128]);
    }

    #[test]
    fn counts() {
        assert_eq!(mip_count(1, 1), 1);
        assert_eq!(mip_count(256, 256), 9);
        assert_eq!(mip_count(256, 1), 9);
        assert_eq!(mip_count(5, 3), 3);
    }

    #[test]
    fn chain_shapes_and_values() {
        // 4×2 linear image: left half black, right half white, opaque.
        let mut px = Vec::new();
        for _y in 0..2 {
            for x in 0..4 {
                let v = if x < 2 { 0 } else { 255 };
                px.extend_from_slice(&[v, v, v, 255]);
            }
        }
        let levels = generate(4, 2, &px, ColorSpace::Linear);
        assert_eq!(levels.len(), 2);
        assert_eq!((levels[0].width, levels[0].height), (2, 1));
        assert_eq!(levels[0].pixels, vec![0, 0, 0, 255, 255, 255, 255, 255]);
        assert_eq!((levels[1].width, levels[1].height), (1, 1));
        assert_eq!(levels[1].pixels, vec![128, 128, 128, 255]);
    }

    #[test]
    fn srgb_average_is_linear_light() {
        // Black and white average to 50 % linear = sRGB 188.
        let px = [0, 0, 0, 255, 255, 255, 255, 255];
        let levels = generate(2, 1, &px, ColorSpace::Srgb);
        assert_eq!(levels[0].pixels, vec![188, 188, 188, 255]);
    }

    #[test]
    fn transparent_texels_do_not_darken() {
        // Opaque red next to transparent black: colour stays red, alpha halves.
        let px = [255, 0, 0, 255, 0, 0, 0, 0];
        let levels = generate(2, 1, &px, ColorSpace::Srgb);
        assert_eq!(levels[0].pixels, vec![255, 0, 0, 128]);
    }
}
