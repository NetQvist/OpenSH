//! The original's bitmap fonts on the CPU-drawn maps (`notes/formats/off.md`): a glyph
//! table (`.off`) and its atlas (`.tga`, white glyphs with alpha) from `data/Menu/Fonts`.
//! The navigation map's grid labels, scale bar and place names use the condensed face
//! (`FPCond12`, the face of the observed `AN93` labels and `125 KM` scale,
//! `notes/observed/ui/stations.md`), the plotting tools' labels the pencil face
//! (`FPPencil12`, *our choice*). Glyph metrics come from `opensh_ui::assets::BitmapFont`.

use glam::DVec2;
use opensh_formats::off;
use opensh_formats::text::encode_cp1252_char;
use opensh_ui::assets::{BitmapFont, TextureId};
use opensh_vfs::Vfs;

use crate::draw::{Canvas, Rgba};

/// Condensed face of the chart labels.
pub const CHART_FONT: &str = "data/Menu/Fonts/FPCond12";
/// Hand-written face of the plotting tools.
pub const PENCIL_FONT: &str = "data/Menu/Fonts/FPPencil12";

/// A bitmap font with its atlas coverage (alpha) in memory.
#[derive(Debug, Clone)]
pub struct ChartFont {
    metrics: BitmapFont,
    width: u32,
    height: u32,
    /// Coverage 0..=255 per atlas pixel (alpha times luminance).
    cover: Vec<u8>,
}

impl ChartFont {
    /// Loads `<base>.off` and `<base>.tga`; `None` (logged) if either is missing or bad.
    pub fn load(vfs: &Vfs, base: &str) -> Option<ChartFont> {
        let table = vfs
            .read(&format!("{base}.off"))
            .ok()
            .and_then(|b| off::Font::parse(&b).ok());
        let atlas = vfs
            .read(&format!("{base}.tga"))
            .ok()
            .and_then(|b| opensh_formats::tga::decode(&b).ok());
        match (table, atlas) {
            (Some(t), Some(a)) => Some(Self::from_parts(&t, a.width, a.height, &a.rgba)),
            _ => {
                tracing::warn!("map: font {base} not loaded");
                None
            }
        }
    }

    /// From a parsed table and an RGBA atlas.
    pub fn from_parts(table: &off::Font, width: u32, height: u32, rgba: &[u8]) -> ChartFont {
        let cover = rgba
            .chunks_exact(4)
            .map(|p| {
                let lum = (u32::from(p[0]) + u32::from(p[1]) + u32::from(p[2])) / 3;
                ((u32::from(p[3]) * lum) / 255) as u8
            })
            .collect();
        ChartFont {
            metrics: BitmapFont::new(table, TextureId(0), width, height),
            width,
            height,
            cover,
        }
    }

    /// Line height in screen pixels at `scale`.
    pub fn height(&self, scale: f64) -> f64 {
        f64::from(self.metrics.line_height) * scale
    }

    /// Width of `text` in screen pixels at `scale`.
    pub fn width(&self, text: &str, scale: f64) -> f64 {
        f64::from(self.metrics.line_width(&codes(text))) * scale
    }

    /// Draws `text` with its top-left corner at `at`, glyphs scaled by `scale` (bilinear).
    pub fn draw(&self, c: &mut Canvas, at: DVec2, text: &str, color: Rgba, scale: f64) {
        let scale = scale.max(0.1);
        let mut x = at.x;
        for code in codes(text) {
            if let Some(g) = self.metrics.glyph(code) {
                self.glyph(c, DVec2::new(x, at.y), g, color, scale);
            }
            x += f64::from(self.metrics.advance(code)) * scale;
        }
    }

    /// Draws `text` centred on `centre`.
    pub fn draw_centred(&self, c: &mut Canvas, centre: DVec2, text: &str, color: Rgba, scale: f64) {
        let size = DVec2::new(self.width(text, scale), self.height(scale));
        self.draw(c, centre - size * 0.5, text, color, scale);
    }

    /// Draws `text` centred on `centre` and turned by `angle` radians clockwise on the
    /// screen (bilinear, as [`ChartFont::draw`]).
    pub fn draw_turned(
        &self,
        c: &mut Canvas,
        centre: DVec2,
        text: &str,
        color: Rgba,
        scale: f64,
        angle: f64,
    ) {
        let scale = scale.max(0.1);
        let half = DVec2::new(self.width(text, scale), self.height(scale)) * 0.5;
        let (sin, cos) = angle.sin_cos();
        // Text space (from the text's centre) → screen, and back.
        let turn = |t: DVec2| centre + DVec2::new(t.x * cos - t.y * sin, t.x * sin + t.y * cos);
        let back = |p: DVec2| {
            let d = p - centre;
            DVec2::new(d.x * cos + d.y * sin, -d.x * sin + d.y * cos)
        };
        let mut x = -half.x;
        for code in codes(text) {
            if let Some(g) = self.metrics.glyph(code) {
                let (gw, gh) = (f64::from(g.w), f64::from(g.h));
                let t0 = DVec2::new(x, -half.y);
                let corners = [
                    t0,
                    t0 + DVec2::new(gw * scale, 0.0),
                    t0 + DVec2::new(0.0, gh * scale),
                    t0 + DVec2::new(gw, gh) * scale,
                ]
                .map(turn);
                let lo = corners.iter().fold(DVec2::INFINITY, |a, b| a.min(*b));
                let hi = corners.iter().fold(DVec2::NEG_INFINITY, |a, b| a.max(*b));
                for y in lo.y.floor() as i32..hi.y.ceil() as i32 {
                    for px in lo.x.floor() as i32..hi.x.ceil() as i32 {
                        let t = back(DVec2::new(f64::from(px) + 0.5, f64::from(y) + 0.5));
                        let uv = (t - t0) / scale - 0.5;
                        if uv.x < -0.5 || uv.y < -0.5 || uv.x > gw - 0.5 || uv.y > gh - 0.5 {
                            continue;
                        }
                        let k = self.sample(f64::from(g.x) + uv.x, f64::from(g.y) + uv.y, g);
                        if k > 0.0 {
                            c.blend(px, y, color, k);
                        }
                    }
                }
            }
            x += f64::from(self.metrics.advance(code)) * scale;
        }
    }

    fn glyph(
        &self,
        c: &mut Canvas,
        at: DVec2,
        g: opensh_ui::assets::GlyphRect,
        color: Rgba,
        scale: f64,
    ) {
        let (gw, gh) = (f64::from(g.w), f64::from(g.h));
        let x0 = at.x.floor() as i32;
        let y0 = at.y.floor() as i32;
        let x1 = (at.x + gw * scale).ceil() as i32;
        let y1 = (at.y + gh * scale).ceil() as i32;
        for y in y0..y1 {
            for x in x0..x1 {
                // Atlas position of the pixel centre.
                let u = (f64::from(x) + 0.5 - at.x) / scale - 0.5;
                let v = (f64::from(y) + 0.5 - at.y) / scale - 0.5;
                if u < -0.5 || v < -0.5 || u > gw - 0.5 || v > gh - 0.5 {
                    continue;
                }
                let k = self.sample(f64::from(g.x) + u, f64::from(g.y) + v, g);
                if k > 0.0 {
                    c.blend(x, y, color, k);
                }
            }
        }
    }

    /// Bilinear coverage 0..1 inside the glyph rectangle `g`.
    fn sample(&self, u: f64, v: f64, g: opensh_ui::assets::GlyphRect) -> f64 {
        let at = |x: f64, y: f64| {
            let inside = x >= f64::from(g.x)
                && y >= f64::from(g.y)
                && x < f64::from(g.x + g.w)
                && y < f64::from(g.y + g.h);
            if !inside {
                return 0.0;
            }
            let (xi, yi) = (x as u32, y as u32);
            if xi >= self.width || yi >= self.height {
                return 0.0;
            }
            f64::from(self.cover[(yi * self.width + xi) as usize]) / 255.0
        };
        let (fx, fy) = (u.floor(), v.floor());
        let (tx, ty) = (u - fx, v - fy);
        let top = at(fx, fy) * (1.0 - tx) + at(fx + 1.0, fy) * tx;
        let bottom = at(fx, fy + 1.0) * (1.0 - tx) + at(fx + 1.0, fy + 1.0) * tx;
        top * (1.0 - ty) + bottom * ty
    }
}

/// Text as cp1252 codes (characters outside cp1252 become `?`).
fn codes(text: &str) -> Vec<u8> {
    text.chars()
        .map(|ch| encode_cp1252_char(ch).unwrap_or(b'?'))
        .collect()
}

/// Text in the chart font if loaded, else the built-in face (`scale` rounded).
pub fn chart_text(
    c: &mut Canvas,
    font: Option<&ChartFont>,
    at: DVec2,
    text: &str,
    color: Rgba,
    scale: f64,
) {
    match font {
        Some(f) => f.draw(c, at, text, color, scale),
        None => c.text(
            at.x as i32,
            at.y as i32,
            text,
            color,
            scale.round().max(1.0) as u32,
        ),
    }
}

/// Text centred on `centre` and turned by `angle` radians clockwise in the chart font if
/// loaded, else upright in the built-in face (which does not turn).
pub fn chart_text_turned(
    c: &mut Canvas,
    font: Option<&ChartFont>,
    centre: DVec2,
    text: &str,
    color: Rgba,
    scale: f64,
    angle: f64,
) {
    match font {
        Some(f) => f.draw_turned(c, centre, text, color, scale, angle),
        None => {
            let size = DVec2::new(
                chart_text_width(None, text, scale),
                chart_text_height(None, scale),
            );
            chart_text(c, None, centre - size * 0.5, text, color, scale);
        }
    }
}

/// Width of `text` in the chart font if loaded, else the built-in face.
pub fn chart_text_width(font: Option<&ChartFont>, text: &str, scale: f64) -> f64 {
    match font {
        Some(f) => f.width(text, scale),
        None => f64::from(Canvas::text_width(text, scale.round().max(1.0) as u32)),
    }
}

/// Line height in the chart font if loaded, else the built-in face.
pub fn chart_text_height(font: Option<&ChartFont>, scale: f64) -> f64 {
    match font {
        Some(f) => f.height(scale),
        None => f64::from(Canvas::text_height(scale.round().max(1.0) as u32)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_synthetic_font_draws_its_glyph() {
        // One 2 × 3 glyph for `A` at (0, 0) of a 4 × 4 atlas, fully opaque white.
        let table = off::Font {
            flag: 0,
            glyphs: vec![off::Glyph {
                code: b'A',
                x: 0,
                y: 0,
                width: 2,
                height: 3,
            }],
        };
        let mut rgba = vec![0u8; 4 * 4 * 4];
        for y in 0..3 {
            for x in 0..2 {
                let i = (y * 4 + x) * 4;
                rgba[i..i + 4].copy_from_slice(&[255, 255, 255, 255]);
            }
        }
        let f = ChartFont::from_parts(&table, 4, 4, &rgba);
        assert_eq!(f.height(2.0), 6.0);
        assert_eq!(f.width("A", 1.0), 2.0);
        let mut c = Canvas::new(8, 8, [0, 0, 0, 255]);
        f.draw(&mut c, DVec2::new(1.0, 1.0), "A", [255, 0, 0, 255], 2.0);
        let px = |x: u32, y: u32| {
            let i = ((y * 8 + x) * 4) as usize;
            c.image().pixels[i]
        };
        assert!(px(2, 3) > 200, "inside the glyph");
        assert_eq!(px(7, 7), 0, "outside");
    }

    #[test]
    fn a_quarter_turned_label_lies_on_its_side() {
        // One 2 × 6 glyph: upright it is tall, turned a quarter it is wide.
        let table = off::Font {
            flag: 0,
            glyphs: vec![off::Glyph {
                code: b'I',
                x: 0,
                y: 0,
                width: 2,
                height: 6,
            }],
        };
        let rgba = vec![255u8; 8 * 8 * 4];
        let f = ChartFont::from_parts(&table, 8, 8, &rgba);
        let extent = |angle: f64| {
            let mut c = Canvas::new(32, 32, [0, 0, 0, 255]);
            f.draw_turned(
                &mut c,
                DVec2::new(16.0, 16.0),
                "I",
                [255, 0, 0, 255],
                2.0,
                angle,
            );
            let (mut w, mut h) = (0, 0);
            for y in 0..32u32 {
                let row = (0..32u32)
                    .filter(|&x| c.image().pixels[((y * 32 + x) * 4) as usize] > 128)
                    .count();
                w = w.max(row);
                h += usize::from(row > 0);
            }
            (w, h)
        };
        assert_eq!(extent(0.0), (4, 12), "upright");
        assert_eq!(extent(std::f64::consts::FRAC_PI_2), (12, 4), "on its side");
    }
}
