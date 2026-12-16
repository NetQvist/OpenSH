//! A small CPU 2D raster for the map screens: anti-aliased lines, circles, discs,
//! rectangles and text over an RGBA8 image (sRGB, straight alpha, top-left origin).
//!
//! The map is redrawn a few times per second at most and handed to the renderer as the
//! overlay (`Renderer::set_overlay`), like the HUD. Text uses the overlay's 8×8 font
//! ([`OverlayCanvas`]), drawn into a small canvas and blended in. ADR 0008 wants vector/SDF
//! drawing on the GPU for the styled UI later; this is the plain stand-in.

use font8x8::legacy::BASIC_LEGACY;
use glam::DVec2;
use opensh_render::RgbaImage;
use opensh_render::overlay::{GLYPH, OverlayCanvas};

/// An RGBA colour (sRGB, straight alpha).
pub type Rgba = [u8; 4];

/// An RGBA8 drawing surface.
#[derive(Debug, Clone)]
pub struct Canvas {
    image: RgbaImage,
}

impl Canvas {
    /// A canvas filled with `fill`.
    pub fn new(width: u32, height: u32, fill: Rgba) -> Self {
        let n = width as usize * height as usize;
        // One byte value throughout (transparent, black, white): a zeroed or filled
        // allocation, far quicker than pixel by pixel at full screen.
        let pixels = if fill.iter().all(|&b| b == fill[0]) {
            vec![fill[0]; n * 4]
        } else {
            fill.repeat(n)
        };
        Self {
            image: RgbaImage {
                width,
                height,
                pixels,
            },
        }
    }

    /// Refills the canvas with `fill` at `width` × `height`, reusing its buffer.
    pub fn reset(&mut self, width: u32, height: u32, fill: Rgba) {
        let n = width as usize * height as usize;
        let pixels = &mut self.image.pixels;
        pixels.resize(n * 4, 0);
        if fill.iter().all(|&b| b == fill[0]) {
            pixels.fill(fill[0]);
        } else {
            for px in pixels.chunks_exact_mut(4) {
                px.copy_from_slice(&fill);
            }
        }
        (self.image.width, self.image.height) = (width, height);
    }

    /// Makes the canvas a copy of `image`, reusing its buffer.
    pub fn copy_from(&mut self, image: &RgbaImage) {
        self.image.pixels.clear();
        self.image.pixels.extend_from_slice(&image.pixels);
        (self.image.width, self.image.height) = (image.width, image.height);
    }

    /// Multiplies the colour of every pixel by `factors` (R G B per pixel, the canvas's
    /// size; 255 keeps a pixel): a night filter's light over the chart.
    pub fn multiply(&mut self, factors: &[u8]) {
        for (px, f) in self
            .image
            .pixels
            .chunks_exact_mut(4)
            .zip(factors.chunks_exact(3))
        {
            for (c, &k) in px.iter_mut().zip(f) {
                *c = ((u16::from(*c) * u16::from(k) + 127) / 255) as u8;
            }
        }
    }

    /// A canvas over an existing image.
    pub fn from_image(image: RgbaImage) -> Self {
        Self { image }
    }

    /// Width in pixels.
    pub fn width(&self) -> u32 {
        self.image.width
    }

    /// Height in pixels.
    pub fn height(&self) -> u32 {
        self.image.height
    }

    /// The image.
    pub fn image(&self) -> &RgbaImage {
        &self.image
    }

    /// The image, to change in place.
    pub fn image_mut(&mut self) -> &mut RgbaImage {
        &mut self.image
    }

    /// The image, consuming the canvas.
    pub fn into_image(self) -> RgbaImage {
        self.image
    }

    /// Writes one pixel as is (no blending); outside does nothing.
    pub fn put(&mut self, x: i32, y: i32, color: Rgba) {
        if let Some(i) = self.index(x, y) {
            self.image.pixels[i..i + 4].copy_from_slice(&color);
        }
    }

    fn index(&self, x: i32, y: i32) -> Option<usize> {
        (x >= 0 && y >= 0 && (x as u32) < self.image.width && (y as u32) < self.image.height)
            .then(|| (y as usize * self.image.width as usize + x as usize) * 4)
    }

    /// Blends `color` over one pixel with an extra coverage factor (0..1).
    pub fn blend(&mut self, x: i32, y: i32, color: Rgba, coverage: f64) {
        let Some(i) = self.index(x, y) else {
            return;
        };
        let sa = f64::from(color[3]) / 255.0 * coverage.clamp(0.0, 1.0);
        if sa <= 0.0 {
            return;
        }
        blend_pixel(&mut self.image.pixels[i..i + 4], color, sa);
    }

    /// Blends a filled rectangle.
    pub fn fill_rect(&mut self, x: i32, y: i32, w: i32, h: i32, color: Rgba) {
        let x0 = x.max(0);
        let y0 = y.max(0);
        let x1 = (x + w).min(self.image.width as i32);
        let y1 = (y + h).min(self.image.height as i32);
        for py in y0..y1 {
            for px in x0..x1 {
                self.blend(px, py, color, 1.0);
            }
        }
    }

    /// A one-pixel rectangle outline.
    pub fn rect_outline(&mut self, x: i32, y: i32, w: i32, h: i32, color: Rgba) {
        self.fill_rect(x, y, w, 1, color);
        self.fill_rect(x, y + h - 1, w, 1, color);
        self.fill_rect(x, y, 1, h, color);
        self.fill_rect(x + w - 1, y, 1, h, color);
    }

    /// An anti-aliased line of `width` pixels from `a` to `b` (pixel centres at +0.5).
    pub fn line(&mut self, a: DVec2, b: DVec2, width: f64, color: Rgba) {
        if !(a.is_finite() && b.is_finite()) {
            return;
        }
        let Some((a, b)) = clip_segment(a, b, self.bounds(width + 2.0)) else {
            return;
        };
        let d = b - a;
        if d.length_squared() < 1e-12 {
            return;
        }
        // Walk the major axis; `swap` maps (major, minor) back to (x, y).
        let steep = d.y.abs() > d.x.abs();
        let (mut p, mut q) = if steep {
            (DVec2::new(a.y, a.x), DVec2::new(b.y, b.x))
        } else {
            (a, b)
        };
        if p.x > q.x {
            std::mem::swap(&mut p, &mut q);
        }
        let grad = (q.y - p.y) / (q.x - p.x);
        let half = 0.5 * width.max(0.5) * (1.0 + grad * grad).sqrt();
        let x_end = q.x.floor() as i64;
        for i in p.x.floor() as i64..=x_end {
            let xc = i as f64 + 0.5;
            // Coverage along the line at the two ends (one pixel wide ramp).
            let along = ((xc + 0.5).min(q.x + 0.5) - (xc - 0.5).max(p.x - 0.5)).clamp(0.0, 1.0);
            if along <= 0.0 {
                continue;
            }
            let yc = p.y + grad * (xc.clamp(p.x, q.x) - p.x);
            let (lo, hi) = (yc - half, yc + half);
            for j in lo.floor() as i64..=hi.floor() as i64 {
                let cov = (hi.min(j as f64 + 1.0) - lo.max(j as f64)).clamp(0.0, 1.0) * along;
                if cov > 0.0 {
                    let (x, y) = if steep { (j, i) } else { (i, j) };
                    self.blend(x as i32, y as i32, color, cov);
                }
            }
        }
    }

    /// A dashed line: `dash` pixels drawn, `gap` pixels skipped.
    pub fn dashed_line(&mut self, a: DVec2, b: DVec2, width: f64, dash: f64, gap: f64, c: Rgba) {
        let Some((a, b)) = clip_segment(a, b, self.bounds(width + 2.0)) else {
            return;
        };
        let len = (b - a).length();
        if len < 1e-9 || dash <= 0.0 {
            return;
        }
        let dir = (b - a) / len;
        let mut t = 0.0;
        while t < len {
            let e = (t + dash).min(len);
            self.line(a + dir * t, a + dir * e, width, c);
            t = e + gap.max(0.5);
        }
    }

    /// Joined line segments.
    pub fn polyline(&mut self, points: &[DVec2], width: f64, color: Rgba) {
        for w in points.windows(2) {
            self.line(w[0], w[1], width, color);
        }
    }

    /// A circle outline.
    pub fn circle(&mut self, centre: DVec2, radius: f64, width: f64, color: Rgba) {
        if !(radius.is_finite() && radius > 0.0) {
            return;
        }
        let segments = (radius * 0.75).clamp(12.0, 720.0) as usize;
        let at = |k: usize| {
            let t = k as f64 / segments as f64 * std::f64::consts::TAU;
            centre + DVec2::new(t.cos(), t.sin()) * radius
        };
        for k in 0..segments {
            self.line(at(k), at(k + 1), width, color);
        }
    }

    /// A filled anti-aliased disc.
    pub fn disc(&mut self, centre: DVec2, radius: f64, color: Rgba) {
        if !(centre.is_finite() && radius.is_finite() && radius > 0.0) {
            return;
        }
        let x0 = (centre.x - radius - 1.0).floor() as i32;
        let x1 = (centre.x + radius + 1.0).ceil() as i32;
        let y0 = (centre.y - radius - 1.0).floor() as i32;
        let y1 = (centre.y + radius + 1.0).ceil() as i32;
        let (w, h) = (self.width() as i32, self.height() as i32);
        for y in y0.max(0)..=y1.min(h - 1) {
            for x in x0.max(0)..=x1.min(w - 1) {
                let d = (DVec2::new(x as f64 + 0.5, y as f64 + 0.5) - centre).length();
                let cov = (radius + 0.5 - d).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend(x, y, color, cov);
                }
            }
        }
    }

    /// A filled convex polygon (anti-aliased edges by supersampling the coverage per
    /// pixel: 4 × 4 samples).
    pub fn fill_convex(&mut self, points: &[DVec2], color: Rgba) {
        if points.len() < 3 || points.iter().any(|p| !p.is_finite()) {
            return;
        }
        let (mut lo, mut hi) = (points[0], points[0]);
        for p in points {
            lo = lo.min(*p);
            hi = hi.max(*p);
        }
        // Orientation-independent inside test.
        let sign = {
            let mut area = 0.0;
            for (i, p) in points.iter().enumerate() {
                let q = points[(i + 1) % points.len()];
                area += p.x * q.y - q.x * p.y;
            }
            area.signum()
        };
        let inside = |s: DVec2| {
            points.iter().enumerate().all(|(i, p)| {
                let q = points[(i + 1) % points.len()];
                ((q - *p).perp_dot(s - *p)) * sign >= 0.0
            })
        };
        let (w, h) = (self.width() as i32, self.height() as i32);
        for y in (lo.y.floor() as i32).max(0)..=(hi.y.ceil() as i32).min(h - 1) {
            for x in (lo.x.floor() as i32).max(0)..=(hi.x.ceil() as i32).min(w - 1) {
                let mut n = 0;
                for sy in 0..4 {
                    for sx in 0..4 {
                        let s = DVec2::new(
                            x as f64 + (sx as f64 + 0.5) / 4.0,
                            y as f64 + (sy as f64 + 0.5) / 4.0,
                        );
                        if inside(s) {
                            n += 1;
                        }
                    }
                }
                if n > 0 {
                    self.blend(x, y, color, f64::from(n) / 16.0);
                }
            }
        }
    }

    /// Width in pixels of `text` at `scale`.
    pub fn text_width(text: &str, scale: u32) -> i32 {
        OverlayCanvas::text_width(text, scale) as i32
    }

    /// Line height of text at `scale`.
    pub fn text_height(scale: u32) -> i32 {
        (GLYPH * scale.max(1)) as i32
    }

    /// One line of text with its top-left corner at (`x`, `y`).
    pub fn text(&mut self, x: i32, y: i32, text: &str, color: Rgba, scale: u32) {
        // The built-in 8x8 face, straight onto the canvas (bit 0 is the leftmost pixel;
        // non-ASCII shows as `?`).
        let scale = scale.max(1) as i32;
        let mut pen = x;
        for ch in text.chars() {
            let code = if ch.is_ascii() {
                ch as usize
            } else {
                '?' as usize
            };
            for (gy, bits) in BASIC_LEGACY[code].iter().enumerate() {
                for gx in 0..8 {
                    if bits & (1 << gx) == 0 {
                        continue;
                    }
                    for sy in 0..scale {
                        for sx in 0..scale {
                            self.blend(
                                pen + gx * scale + sx,
                                y + gy as i32 * scale + sy,
                                color,
                                1.0,
                            );
                        }
                    }
                }
            }
            pen += GLYPH as i32 * scale;
        }
    }

    /// Text on a translucent box with `pad` pixels around it.
    pub fn label(&mut self, x: i32, y: i32, text: &str, color: Rgba, back: Rgba, scale: u32) {
        let pad = 2 * scale.max(1) as i32;
        let w = Self::text_width(text, scale);
        let h = Self::text_height(scale);
        self.fill_rect(x - pad, y - pad, w + 2 * pad, h + 2 * pad, back);
        self.text(x, y, text, color, scale);
    }

    /// Blends `top` over this canvas with its top-left corner at (`x`, `y`).
    pub fn composite_at(&mut self, top: &RgbaImage, x: i32, y: i32) {
        // The overlapping rows and columns only, row slice by row slice (full-screen
        // layers go over the map every redraw).
        let (w, h) = (self.image.width as i64, self.image.height as i64);
        let (tw, th) = (i64::from(top.width), i64::from(top.height));
        let (x, y) = (i64::from(x), i64::from(y));
        let (x0, x1) = (x.max(0), (x + tw).min(w));
        let (y0, y1) = (y.max(0), (y + th).min(h));
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        let len = (x1 - x0) as usize * 4;
        for dy in y0..y1 {
            let src = (((dy - y) * tw + (x0 - x)) * 4) as usize;
            let dst = ((dy * w + x0) * 4) as usize;
            let from = &top.pixels[src..src + len];
            let to = &mut self.image.pixels[dst..dst + len];
            for (s, d) in from.chunks_exact(4).zip(to.chunks_exact_mut(4)) {
                if s[3] != 0 {
                    blend_pixel(d, [s[0], s[1], s[2], s[3]], f64::from(s[3]) / 255.0);
                }
            }
        }
    }

    fn bounds(&self, margin: f64) -> (DVec2, DVec2) {
        (
            DVec2::splat(-margin),
            DVec2::new(
                f64::from(self.width()) + margin,
                f64::from(self.height()) + margin,
            ),
        )
    }
}

/// Blends `color` with alpha `sa` (0..1, already including coverage) over `dst`.
fn blend_pixel(dst: &mut [u8], color: Rgba, sa: f64) {
    let da = f64::from(dst[3]) / 255.0;
    let oa = sa + da * (1.0 - sa);
    if oa <= 0.0 {
        return;
    }
    for c in 0..3 {
        let v = (f64::from(color[c]) * sa + f64::from(dst[c]) * da * (1.0 - sa)) / oa;
        dst[c] = v.round() as u8;
    }
    dst[3] = (oa * 255.0).round() as u8;
}

/// Liang–Barsky clipping of a segment to a box; `None` if it lies outside.
pub fn clip_segment(a: DVec2, b: DVec2, (lo, hi): (DVec2, DVec2)) -> Option<(DVec2, DVec2)> {
    let d = b - a;
    let (mut t0, mut t1) = (0.0_f64, 1.0_f64);
    for (p, q) in [
        (-d.x, a.x - lo.x),
        (d.x, hi.x - a.x),
        (-d.y, a.y - lo.y),
        (d.y, hi.y - a.y),
    ] {
        if p == 0.0 {
            if q < 0.0 {
                return None;
            }
        } else {
            let r = q / p;
            if p < 0.0 {
                t0 = t0.max(r);
            } else {
                t1 = t1.min(r);
            }
            if t0 > t1 {
                return None;
            }
        }
    }
    Some((a + d * t0, a + d * t1))
}

#[cfg(test)]
mod tests {
    use super::*;

    const WHITE: Rgba = [255, 255, 255, 255];

    fn px(c: &Canvas, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * c.width() + x) * 4) as usize;
        c.image().pixels[i..i + 4].try_into().unwrap()
    }

    #[test]
    fn horizontal_line_covers_its_row() {
        let mut c = Canvas::new(20, 10, [0, 0, 0, 255]);
        c.line(DVec2::new(2.0, 5.5), DVec2::new(18.0, 5.5), 1.0, WHITE);
        assert_eq!(px(&c, 10, 5), WHITE);
        assert_eq!(px(&c, 10, 3), [0, 0, 0, 255]);
    }

    #[test]
    fn steep_and_offscreen_lines_do_not_panic() {
        let mut c = Canvas::new(16, 16, [0, 0, 0, 255]);
        c.line(DVec2::new(8.5, -1e9), DVec2::new(8.5, 1e9), 2.0, WHITE);
        assert_eq!(px(&c, 8, 8), WHITE);
        c.line(
            DVec2::new(-50.0, -50.0),
            DVec2::new(-10.0, -5.0),
            3.0,
            WHITE,
        );
        c.line(DVec2::NAN, DVec2::ZERO, 1.0, WHITE);
        c.dashed_line(DVec2::ZERO, DVec2::new(16.0, 16.0), 1.0, 3.0, 2.0, WHITE);
        c.circle(DVec2::new(8.0, 8.0), 1e7, 1.0, WHITE);
    }

    #[test]
    fn clip_keeps_the_inside_part() {
        let b = (DVec2::ZERO, DVec2::splat(10.0));
        let (p, q) = clip_segment(DVec2::new(-10.0, 5.0), DVec2::new(20.0, 5.0), b).unwrap();
        assert_eq!((p.x, q.x), (0.0, 10.0));
        assert!(clip_segment(DVec2::new(-5.0, -5.0), DVec2::new(-1.0, 20.0), b).is_none());
    }

    #[test]
    fn disc_polygon_and_text_draw() {
        let mut c = Canvas::new(32, 32, [0, 0, 0, 255]);
        c.disc(DVec2::splat(16.0), 5.0, WHITE);
        assert_eq!(px(&c, 16, 16), WHITE);
        let mut c = Canvas::new(32, 32, [0, 0, 0, 255]);
        c.fill_convex(
            &[
                DVec2::new(4.0, 4.0),
                DVec2::new(28.0, 4.0),
                DVec2::new(16.0, 28.0),
            ],
            WHITE,
        );
        assert_eq!(px(&c, 16, 10), WHITE);
        c.label(2, 2, "AB", WHITE, [0, 0, 0, 128], 1);
    }
}
