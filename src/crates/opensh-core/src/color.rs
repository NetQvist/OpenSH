//! Colour helpers: the sRGB transfer curve (IEC 61966-2-1) and relative luminance
//! (Rec. 709 weights).
//!
//! Each function is the exact expression its former copies used (some pictures are compared
//! byte for byte); where callers differ (clamping, `u8` input or output) there is a separate
//! function rather than one merged version. The shaders carry their own WGSL copies.

use glam::Vec3;

/// Rec. 709 luminance weights of linear red, green and blue.
pub const LUMA_709: Vec3 = Vec3::new(0.2126, 0.7152, 0.0722);

/// sRGB-encoded `c` (`0..1`) to linear light; not clamped (values outside `0..1` follow the
/// curve's two pieces).
pub fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// [`srgb_to_linear`] of `c` clamped to `0..=1` first.
pub fn srgb_to_linear_clamped(c: f32) -> f32 {
    srgb_to_linear(c.clamp(0.0, 1.0))
}

/// An sRGB byte to linear light: [`srgb_to_linear`] of `c / 255`.
pub fn srgb_u8_to_linear(c: u8) -> f32 {
    srgb_to_linear(f32::from(c) / 255.0)
}

/// [`srgb_to_linear`] per channel (not clamped).
pub fn srgb_to_linear_rgb(c: Vec3) -> Vec3 {
    Vec3::new(
        srgb_to_linear(c.x),
        srgb_to_linear(c.y),
        srgb_to_linear(c.z),
    )
}

/// [`srgb_to_linear_clamped`] per channel.
pub fn srgb_to_linear_rgb_clamped(c: Vec3) -> Vec3 {
    Vec3::new(
        srgb_to_linear_clamped(c.x),
        srgb_to_linear_clamped(c.y),
        srgb_to_linear_clamped(c.z),
    )
}

/// Linear light to sRGB encoding, not clamped (above 1 the curve continues).
pub fn linear_to_srgb_unclamped(c: f32) -> f32 {
    if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

/// Linear light to sRGB encoding, `c` clamped to `0..=1` first.
pub fn linear_to_srgb(c: f32) -> f32 {
    linear_to_srgb_unclamped(c.clamp(0.0, 1.0))
}

/// Linear light to an sRGB byte: [`linear_to_srgb`] times 255, rounded half up.
pub fn linear_to_srgb_u8(c: f32) -> u8 {
    (linear_to_srgb(c) * 255.0 + 0.5) as u8
}

/// Relative luminance of a linear colour ([`LUMA_709`]).
pub fn luminance(c: Vec3) -> f32 {
    c.dot(LUMA_709)
}

/// [`luminance`] of an `[r, g, b]` array: `0.2126 r + 0.7152 g + 0.0722 b`.
pub fn luminance_rgb(rgb: [f32; 3]) -> f32 {
    0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curve_ends_and_middle() {
        assert_eq!(srgb_to_linear(0.0), 0.0);
        assert!((srgb_to_linear(1.0) - 1.0).abs() < 1e-6);
        assert!((srgb_to_linear(0.5) - 0.214).abs() < 1e-3);
        assert_eq!(srgb_to_linear_clamped(-1.0), 0.0);
        assert_eq!(srgb_to_linear_clamped(2.0), srgb_to_linear(1.0));
        assert!(srgb_to_linear(2.0) > 1.0);
        assert_eq!(srgb_u8_to_linear(255), srgb_to_linear(1.0));
        assert_eq!(linear_to_srgb_u8(0.0), 0);
        assert_eq!(linear_to_srgb_u8(1.0), 255);
        assert_eq!(linear_to_srgb_u8(5.0), 255);
        assert!(linear_to_srgb_unclamped(2.0) > 1.0);
        for code in 0..=255u8 {
            assert_eq!(linear_to_srgb_u8(srgb_u8_to_linear(code)), code);
        }
    }

    #[test]
    fn same_bits_as_the_former_copies() {
        let old_decode = |c: f32| {
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        let old_encode = |c: f32| {
            let c = c.clamp(0.0, 1.0);
            if c <= 0.003_130_8 {
                c * 12.92
            } else {
                1.055 * c.powf(1.0 / 2.4) - 0.055
            }
        };
        for c in [-0.2f32, 0.0, 0.003, 0.04, 0.3, 0.77, 1.0, 1.3] {
            assert_eq!(srgb_to_linear(c).to_bits(), old_decode(c).to_bits());
            let clamped = old_decode(c.clamp(0.0, 1.0));
            assert_eq!(srgb_to_linear_clamped(c).to_bits(), clamped.to_bits());
            assert_eq!(linear_to_srgb(c).to_bits(), old_encode(c).to_bits());
            assert_eq!(linear_to_srgb_u8(c), (old_encode(c) * 255.0 + 0.5) as u8);
        }
        let v = Vec3::new(0.3, 0.6, 0.9);
        let rgb = [0.3f32, 0.6, 0.9];
        let old = 0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2];
        assert_eq!(luminance(v).to_bits(), old.to_bits());
        assert_eq!(luminance_rgb(rgb).to_bits(), old.to_bits());
    }
}
