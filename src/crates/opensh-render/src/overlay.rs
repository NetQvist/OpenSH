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

/// A rectangle of pixels: top-left corner and size (never empty where one is returned).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PixelRect {
    /// Left column.
    pub x: u32,
    /// Top row.
    pub y: u32,
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
}

impl PixelRect {
    /// The smallest rectangle holding both (either may be `None`).
    pub fn union(a: Option<Self>, b: Option<Self>) -> Option<Self> {
        match (a, b) {
            (Some(a), Some(b)) => {
                let x0 = a.x.min(b.x);
                let y0 = a.y.min(b.y);
                let x1 = (a.x + a.width).max(b.x + b.width);
                let y1 = (a.y + a.height).max(b.y + b.height);
                Some(Self {
                    x: x0,
                    y: y0,
                    width: x1 - x0,
                    height: y1 - y0,
                })
            }
            (a, b) => a.or(b),
        }
    }
}

/// Bounds as exclusive corners `(x0, y0, x1, y1)`.
type Bounds = (u32, u32, u32, u32);

fn to_rect(b: Option<Bounds>) -> Option<PixelRect> {
    b.map(|(x0, y0, x1, y1)| PixelRect {
        x: x0,
        y: y0,
        width: x1 - x0,
        height: y1 - y0,
    })
}

/// An RGBA8 drawing surface (top-left origin), initially fully transparent.
///
/// For an overlay redrawn often with little on it, keep one canvas and per redraw call
/// [`Self::restart`], draw, then upload [`Self::take_changed`] with
/// [`crate::Renderer::update_overlay`]: the canvas tracks the bounds of what it drew and
/// what it cleared, so only that rectangle is cleared and uploaded (a new canvas reports
/// itself whole once, `documentation/rendering/ui-backend.md`, "Overlay").
#[derive(Debug, Clone)]
pub struct OverlayCanvas {
    image: RgbaImage,
    /// Bounds of the pixels drawn since the last [`Self::restart`].
    drawn: Option<Bounds>,
    /// Bounds of the pixels cleared (or, for a new canvas, all) not yet reported by
    /// [`Self::take_changed`].
    cleared: Option<Bounds>,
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
            drawn: None,
            cleared: (width > 0 && height > 0).then_some((0, 0, width, height)),
        }
    }

    /// Bounds of the pixels drawn since the canvas was made or last restarted (`None`:
    /// nothing drawn; every pixel outside is transparent).
    pub fn drawn(&self) -> Option<PixelRect> {
        to_rect(self.drawn)
    }

    /// Makes the canvas transparent again by clearing only what was drawn since the last
    /// restart; that area counts as changed until [`Self::take_changed`].
    pub fn restart(&mut self) {
        let Some((x0, y0, x1, y1)) = self.drawn.take() else {
            return;
        };
        let w = self.image.width as usize;
        for y in y0..y1 {
            let row = (y as usize * w + x0 as usize) * 4..(y as usize * w + x1 as usize) * 4;
            self.image.pixels[row].fill(0);
        }
        self.cleared = Some(union_bounds(self.cleared, (x0, y0, x1, y1)));
    }

    /// The area whose pixels may differ from those of the last call (for a new canvas,
    /// all of it): what was cleared by [`Self::restart`] and drawn since. `None`: nothing
    /// changed. Resets the cleared part.
    pub fn take_changed(&mut self) -> Option<PixelRect> {
        let cleared = to_rect(self.cleared.take());
        PixelRect::union(cleared, self.drawn())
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
        let (x, y) = (x as u32, y as u32);
        self.drawn = Some(union_bounds(self.drawn, (x, y, x + 1, y + 1)));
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

fn union_bounds(a: Option<Bounds>, b: Bounds) -> Bounds {
    match a {
        Some(a) => (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3)),
        None => b,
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

    fn rect(x: u32, y: u32, width: u32, height: u32) -> Option<PixelRect> {
        Some(PixelRect {
            x,
            y,
            width,
            height,
        })
    }

    #[test]
    fn tracks_drawn_and_cleared_bounds() {
        let mut c = OverlayCanvas::new(50, 40);
        // A new canvas reports itself whole once.
        assert_eq!(c.take_changed(), rect(0, 0, 50, 40));
        assert_eq!(c.take_changed(), None);
        c.fill_rect(-5, 2, 10, 3, [255, 0, 0, 255]); // clipped to x 0..5
        c.blend(20, 30, [0, 255, 0, 255]);
        c.blend(200, 1, [0, 0, 0, 255]); // outside: not drawn
        c.blend(40, 0, [0, 0, 0, 0]); // fully transparent over nothing: not drawn
        assert_eq!(c.drawn(), rect(0, 2, 21, 29));
        assert_eq!(c.take_changed(), rect(0, 2, 21, 29));

        // Restart clears what was drawn; the next change covers it and the new drawing.
        c.restart();
        assert_eq!(c.drawn(), None);
        assert!(c.image().pixels.iter().all(|&b| b == 0));
        c.fill_rect(30, 5, 4, 4, [9, 9, 9, 200]);
        assert_eq!(c.take_changed(), rect(0, 2, 34, 29));
        // Same picture again: only the drawn rectangle changes.
        c.restart();
        c.fill_rect(30, 5, 4, 4, [9, 9, 9, 200]);
        assert_eq!(c.take_changed(), rect(30, 5, 4, 4));
        // Nothing drawn after a restart: the cleared rectangle alone, then nothing.
        c.restart();
        assert_eq!(c.take_changed(), rect(30, 5, 4, 4));
        c.restart();
        assert_eq!(c.take_changed(), None);
    }

    #[test]
    fn restarted_canvas_matches_a_new_one() {
        let draw = |c: &mut OverlayCanvas, s: &str| {
            c.fill_rect(3, 4, 30, 12, [0, 0, 0, 128]);
            c.text(4, 6, s, [255, 255, 0, 255], 1);
        };
        let mut kept = OverlayCanvas::new(64, 32);
        draw(&mut kept, "WIDE TEXT");
        kept.restart();
        draw(&mut kept, "AB");
        let mut fresh = OverlayCanvas::new(64, 32);
        draw(&mut fresh, "AB");
        assert_eq!(kept.image().pixels, fresh.image().pixels);
    }
}
