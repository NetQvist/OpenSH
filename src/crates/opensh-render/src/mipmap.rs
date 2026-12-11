//! CPU mipmap generation for RGBA8 textures.
//!
//! 2×2 box filter (odd edges clamp), done in linear light for sRGB textures, with colour
//! weighted by alpha so cut-out edges do not darken. Deterministic and independent of the
//! GPU. A GPU compute path can replace it when upload cost matters (`rendering.md`).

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

/// Levels 1.. (level 0 is the input itself) for a valid RGBA8 image.
pub fn generate(width: u32, height: u32, pixels: &[u8], color_space: ColorSpace) -> Vec<MipLevel> {
    let srgb = color_space == ColorSpace::Srgb;
    let lut: [f32; 256] = std::array::from_fn(|i| {
        if srgb {
            srgb_to_linear(i as u8)
        } else {
            i as f32 / 255.0
        }
    });
    let encode = |v: f32| {
        if srgb {
            linear_to_srgb(v)
        } else {
            (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
        }
    };

    let mut levels = Vec::new();
    let (mut w, mut h) = (width, height);
    let mut src: Vec<u8> = pixels.to_vec();
    while w > 1 || h > 1 {
        let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
        let mut dst = vec![0u8; nw as usize * nh as usize * 4];
        for y in 0..nh {
            for x in 0..nw {
                let mut rgb = [0f32; 3];
                let mut rgb_plain = [0f32; 3];
                let mut alpha = 0f32;
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let sx = (2 * x + dx).min(w - 1);
                    let sy = (2 * y + dy).min(h - 1);
                    let i = (sy as usize * w as usize + sx as usize) * 4;
                    let a = f32::from(src[i + 3]) / 255.0;
                    for c in 0..3 {
                        let v = lut[src[i + c] as usize];
                        rgb[c] += v * a;
                        rgb_plain[c] += v;
                    }
                    alpha += a;
                }
                let o = (y as usize * nw as usize + x as usize) * 4;
                for c in 0..3 {
                    let v = if alpha > 0.0 {
                        rgb[c] / alpha
                    } else {
                        rgb_plain[c] / 4.0
                    };
                    dst[o + c] = encode(v);
                }
                dst[o + 3] = (alpha / 4.0 * 255.0 + 0.5) as u8;
            }
        }
        levels.push(MipLevel {
            width: nw,
            height: nh,
            pixels: dst.clone(),
        });
        src = dst;
        w = nw;
        h = nh;
    }
    levels
}

#[cfg(test)]
mod tests {
    use super::*;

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
