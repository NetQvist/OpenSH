//! CPU pictures: [`RgbaImage`] and how texel values are read ([`ColorSpace`]).

/// Tightly packed RGBA8 image (sRGB-encoded, rows top to bottom), e.g. a screenshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RgbaImage {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// `width * height * 4` bytes.
    pub pixels: Vec<u8>,
}

impl RgbaImage {
    /// The pixel at (`x`, `y`) (top-left origin). Panics when out of range.
    pub fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        let i = (y as usize * self.width as usize + x as usize) * 4;
        [
            self.pixels[i],
            self.pixels[i + 1],
            self.pixels[i + 2],
            self.pixels[i + 3],
        ]
    }
}

/// How texel values are interpreted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ColorSpace {
    /// sRGB-encoded colour (base colour, light maps). Decoded to linear by the sampler.
    #[default]
    Srgb,
    /// Linear data (normal, roughness maps …).
    Linear,
}
