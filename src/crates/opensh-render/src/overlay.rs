//! CPU-drawn 2D overlay for tools and debugging (viewer help, search box, stats): panels and
//! monospaced ASCII text from an embedded public-domain 8×8 font (`font8x8`, ADR 0011).
//! Not the game UI, which will use the original's fonts and menu layouts.
//!
//! Draw into an [`OverlayCanvas`] the size of the output, then hand
//! [`OverlayCanvas::image`] to [`crate::Renderer::set_overlay`]. Colours are sRGB RGBA8
//! with straight alpha; drawing blends "over" what is already there.

use font8x8::legacy::BASIC_LEGACY;

use crate::RgbaImage;

/// Glyph cell size in pixels at scale 1.
pub const GLYPH: u32 = 8;

/// An RGBA8 drawing surface (top-left origin), initially fully transparent.
#[derive(Debug, Clone)]
pub struct OverlayCanvas {
    image: RgbaImage,
}

impl OverlayCanvas {
    /// A transparent canvas.
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            image: RgbaImage {
                width,
                height,
                pixels: vec![0; (width as usize) * (height as usize) * 4],
            },
        }
    }

    /// Width in pixels.
    pub fn width(&self) -> u32 {
        self.image.width
    }

    /// Height in pixels.
    pub fn height(&self) -> u32 {
        self.image.height
    }

    /// The finished image.
    pub fn image(&self) -> &RgbaImage {
        &self.image
    }

    /// Blends `color` over one pixel; outside the canvas does nothing.
    pub fn blend(&mut self, x: i32, y: i32, color: [u8; 4]) {
        if x < 0 || y < 0 || x as u32 >= self.image.width || y as u32 >= self.image.height {
            return;
        }
        let i = ((y as usize) * (self.image.width as usize) + x as usize) * 4;
        let dst = &mut self.image.pixels[i..i + 4];
        let sa = f32::from(color[3]) / 255.0;
        let da = f32::from(dst[3]) / 255.0;
        let oa = sa + da * (1.0 - sa);
        if oa <= 0.0 {
            return;
        }
        for c in 0..3 {
            let v = (f32::from(color[c]) * sa + f32::from(dst[c]) * da * (1.0 - sa)) / oa;
            dst[c] = v.round() as u8;
        }
        dst[3] = (oa * 255.0).round() as u8;
    }

    /// Blends a filled rectangle.
    pub fn fill_rect(&mut self, x: i32, y: i32, w: u32, h: u32, color: [u8; 4]) {
        let x0 = x.max(0);
        let y0 = y.max(0);
        let x1 = (x + w as i32).min(self.image.width as i32);
        let y1 = (y + h as i32).min(self.image.height as i32);
        for py in y0..y1 {
            for px in x0..x1 {
                self.blend(px, py, color);
            }
        }
    }

    /// Width in pixels of `text` at `scale`.
    pub fn text_width(text: &str, scale: u32) -> u32 {
        text.chars().count() as u32 * GLYPH * scale
    }

    /// Draws one line of text with its top-left corner at (`x`, `y`); non-ASCII characters
    /// show as `?`. Returns the x after the last glyph.
    pub fn text(&mut self, x: i32, y: i32, text: &str, color: [u8; 4], scale: u32) -> i32 {
        text_pixels(x, y, text, scale, |px, py| self.blend(px, py, color))
    }
}

/// Calls `pixel(x, y)` for every lit pixel of one line of `text` in the 8×8 font at
/// `scale`, top-left corner at (`x`, `y`): glyph by glyph, rows top to bottom, columns
/// left to right, each lit font pixel as a `scale`×`scale` block (rows, then columns);
/// non-ASCII characters show as `?`. Returns the x after the last glyph. The one glyph
/// walk of [`OverlayCanvas::text`] and the map canvas, which blend differently.
pub fn text_pixels(x: i32, y: i32, text: &str, scale: u32, mut pixel: impl FnMut(i32, i32)) -> i32 {
    let scale = scale.max(1) as i32;
    let mut pen = x;
    for ch in text.chars() {
        let code = if ch.is_ascii() {
            ch as usize
        } else {
            '?' as usize
        };
        let rows = BASIC_LEGACY[code];
        for (gy, bits) in rows.iter().enumerate() {
            for gx in 0..8 {
                // Bit 0 is the leftmost pixel.
                if bits & (1 << gx) != 0 {
                    let px = pen + gx * scale;
                    let py = y + gy as i32 * scale;
                    for sy in 0..scale {
                        for sx in 0..scale {
                            pixel(px + sx, py + sy);
                        }
                    }
                }
            }
        }
        pen += GLYPH as i32 * scale;
    }
    pen
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draws_text_and_blends() {
        let mut c = OverlayCanvas::new(40, 10);
        c.fill_rect(0, 0, 40, 10, [0, 0, 0, 128]);
        let end = c.text(0, 0, "I?", [255, 255, 255, 255], 1);
        assert_eq!(end, 16);
        assert_eq!(OverlayCanvas::text_width("I?", 2), 32);
        let px = |x: u32, y: u32| c.image().pixel(x, y);
        // Some pixel of the 'I' is white and opaque; the panel elsewhere is half-transparent black.
        let lit = (0..8)
            .flat_map(|y| (0..8).map(move |x| (x, y)))
            .any(|(x, y)| px(x, y) == [255, 255, 255, 255]);
        assert!(lit);
        assert_eq!(px(39, 9), [0, 0, 0, 128]);
        c.blend(100, 100, [1, 2, 3, 4]); // outside: ignored
    }
}
