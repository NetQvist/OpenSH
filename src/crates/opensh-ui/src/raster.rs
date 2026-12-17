//! CPU backend for a [`DrawList`]: deterministic, headless, sRGB-correct.
//!
//! Texels are filtered in linear light with premultiplied alpha (no dark fringes); the
//! filtered sample is then encoded to sRGB, tinted and blended in gamma space with
//! premultiplied alpha, as the original's 2D interface blended (`opensh_render::ui2d`, the
//! GPU layer, does the same). Texture sampling never reads outside the quad's source rectangle (sprite sheets do not bleed):
//! - minification: trilinear filtering over the alpha-weighted mip chain;
//! - magnification: Catmull-Rom bicubic on level 0 (sharper than bilinear for the old
//!   bitmap art scaled up to high resolutions), clamped to the valid premultiplied range.
//!
//! Quad edges are anti-aliased by pixel coverage. Side areas of centred full-screen pages
//! are filled by [`extend_edges`] (`DrawCmd::ExtendEdges`).
//!
//! With [`RasterOptions::crisp`] (the GPU's crisp text, `opensh_render::GraphicsSettings`)
//! magnified quads whose source rectangle has a shape field take their coverage from it
//! ([`crate::field::FieldView::shade`], the GPU's `shaped`), and magnified font atlases
//! without one are re-cut at one half with a one-pixel ramp, as on the GPU.

use opensh_core::color::{linear_to_srgb, srgb_to_linear};
use opensh_gfx::mipmap::MipLevel;
use opensh_gfx::{RgbaImage, ui2d::UiRect};

use crate::assets::{Texture, TextureStore};
use crate::draw::{DrawCmd, DrawList};
use crate::field::FieldView;
use crate::tree::Rect;

type Px = [f32; 4];

/// A premultiplied RGBA float image of sRGB-encoded (gamma) values: what the interface
/// layers blend in.
#[derive(Debug, Clone)]
pub struct LayerImage {
    /// Width.
    pub width: u32,
    /// Height.
    pub height: u32,
    /// Pixels, row-major, top-left origin.
    pub pixels: Vec<Px>,
}

impl LayerImage {
    /// A image filled with an sRGB straight-alpha colour.
    pub fn new(width: u32, height: u32, fill: [u8; 4]) -> LayerImage {
        LayerImage {
            width,
            height,
            pixels: vec![encoded_premul(fill); width as usize * height as usize],
        }
    }

    /// Converts to sRGB RGBA8 with straight alpha.
    pub fn to_rgba8(&self) -> RgbaImage {
        let mut pixels = Vec::with_capacity(self.pixels.len() * 4);
        for p in &self.pixels {
            let a = p[3].clamp(0.0, 1.0);
            for c in &p[..3] {
                let v = if a > 0.0 {
                    (c / a).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                pixels.push((v * 255.0 + 0.5) as u8);
            }
            pixels.push((a * 255.0 + 0.5) as u8);
        }
        RgbaImage {
            width: self.width,
            height: self.height,
            pixels,
        }
    }

    fn blend(&mut self, x: u32, y: u32, src: Px, coverage: f32) {
        let i = y as usize * self.width as usize + x as usize;
        let d = &mut self.pixels[i];
        let k = 1.0 - src[3] * coverage;
        for c in 0..4 {
            d[c] = src[c] * coverage + d[c] * k;
        }
    }
}

/// sRGB byte → linear lookup.
struct Lut([f32; 256]);

impl Lut {
    fn new() -> Lut {
        Lut(std::array::from_fn(|i| srgb_to_linear(i as f32 / 255.0)))
    }

    fn premul(&self, c: [u8; 4]) -> Px {
        let a = f32::from(c[3]) / 255.0;
        [
            self.0[c[0] as usize] * a,
            self.0[c[1] as usize] * a,
            self.0[c[2] as usize] * a,
            a,
        ]
    }
}

/// An sRGB straight-alpha colour as premultiplied encoded values (fills and the
/// background: blended in gamma space).
fn encoded_premul(c: [u8; 4]) -> Px {
    let a = f32::from(c[3]) / 255.0;
    [
        f32::from(c[0]) / 255.0 * a,
        f32::from(c[1]) / 255.0 * a,
        f32::from(c[2]) / 255.0 * a,
        a,
    ]
}

/// A premultiplied linear sample encoded to sRGB (still premultiplied).
fn encode(s: Px) -> Px {
    let a = s[3];
    if a <= 0.0 {
        return [0.0; 4];
    }
    [
        linear_to_srgb(s[0] / a) * a,
        linear_to_srgb(s[1] / a) * a,
        linear_to_srgb(s[2] / a) * a,
        a,
    ]
}

/// Texel access with clamping to a rectangle of valid texel indices.
struct Sampler<'a> {
    level: &'a MipLevel,
    lut: &'a Lut,
    x0: i64,
    y0: i64,
    x1: i64,
    y1: i64,
}

impl Sampler<'_> {
    /// Straight linear colour and alpha of a texel.
    fn straight(&self, x: i64, y: i64) -> Px {
        let x = x.clamp(self.x0, self.x1) as usize;
        let y = y.clamp(self.y0, self.y1) as usize;
        let i = (y * self.level.width as usize + x) * 4;
        let p = &self.level.pixels[i..i + 4];
        [
            self.lut.0[p[0] as usize],
            self.lut.0[p[1] as usize],
            self.lut.0[p[2] as usize],
            f32::from(p[3]) / 255.0,
        ]
    }

    fn texel(&self, x: i64, y: i64) -> Px {
        let x = x.clamp(self.x0, self.x1) as usize;
        let y = y.clamp(self.y0, self.y1) as usize;
        let i = (y * self.level.width as usize + x) * 4;
        let p = &self.level.pixels[i..i + 4];
        self.lut.premul([p[0], p[1], p[2], p[3]])
    }

    /// Bilinear at continuous texel coordinates (texel centres at +0.5).
    fn bilinear(&self, u: f32, v: f32) -> Px {
        let (fu, fv) = (u - 0.5, v - 0.5);
        let (x, y) = (fu.floor(), fv.floor());
        let (tx, ty) = (fu - x, fv - y);
        let (x, y) = (x as i64, y as i64);
        let a = self.texel(x, y);
        let b = self.texel(x + 1, y);
        let c = self.texel(x, y + 1);
        let d = self.texel(x + 1, y + 1);
        std::array::from_fn(|i| {
            let top = a[i] + (b[i] - a[i]) * tx;
            let bottom = c[i] + (d[i] - c[i]) * tx;
            top + (bottom - top) * ty
        })
    }

    /// Catmull-Rom bicubic at continuous texel coordinates.
    fn bicubic(&self, u: f32, v: f32) -> Px {
        fn weights(t: f32) -> [f32; 4] {
            let t2 = t * t;
            let t3 = t2 * t;
            [
                0.5 * (-t3 + 2.0 * t2 - t),
                0.5 * (3.0 * t3 - 5.0 * t2 + 2.0),
                0.5 * (-3.0 * t3 + 4.0 * t2 + t),
                0.5 * (t3 - t2),
            ]
        }
        let (fu, fv) = (u - 0.5, v - 0.5);
        let (x, y) = (fu.floor(), fv.floor());
        let wx = weights(fu - x);
        let wy = weights(fv - y);
        let (x, y) = (x as i64, y as i64);
        let mut acc = [0.0f32; 4];
        for (j, wyj) in wy.iter().enumerate() {
            for (i, wxi) in wx.iter().enumerate() {
                let t = self.texel(x - 1 + i as i64, y - 1 + j as i64);
                let w = wxi * wyj;
                for c in 0..4 {
                    acc[c] += t[c] * w;
                }
            }
        }
        let a = acc[3].clamp(0.0, 1.0);
        [
            acc[0].clamp(0.0, a),
            acc[1].clamp(0.0, a),
            acc[2].clamp(0.0, a),
            a,
        ]
    }
}

fn sampler<'a>(level: &'a MipLevel, lut: &'a Lut, src: &Rect, div: f32) -> Sampler<'a> {
    let max_x = i64::from(level.width) - 1;
    let max_y = i64::from(level.height) - 1;
    let x0 = ((src.x / div).floor() as i64).clamp(0, max_x);
    let y0 = ((src.y / div).floor() as i64).clamp(0, max_y);
    let x1 = (((src.right() / div).ceil() as i64) - 1).clamp(x0, max_x);
    let y1 = (((src.bottom() / div).ceil() as i64) - 1).clamp(y0, max_y);
    Sampler {
        level,
        lut,
        x0,
        y0,
        x1,
        y1,
    }
}

/// How the CPU raster draws (the GPU layer's graphics options it mirrors).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RasterOptions {
    /// Crisp text and shape fields (`opensh_render::GraphicsSettings::crisp_text`).
    pub crisp: bool,
}

/// Renders a draw list over `background` (sRGB straight alpha), bitmaps only.
pub fn rasterize(
    list: &DrawList,
    textures: &TextureStore,
    width: u32,
    height: u32,
    background: [u8; 4],
) -> RgbaImage {
    rasterize_with(
        list,
        textures,
        width,
        height,
        background,
        RasterOptions::default(),
    )
}

/// Renders a draw list over `background` (sRGB straight alpha) with `options`.
pub fn rasterize_with(
    list: &DrawList,
    textures: &TextureStore,
    width: u32,
    height: u32,
    background: [u8; 4],
    options: RasterOptions,
) -> RgbaImage {
    let mut img = LayerImage::new(width, height, background);
    draw_into_with(&mut img, list, textures, options);
    img.to_rgba8()
}

/// Draws a list into a layer image, bitmaps only.
pub fn draw_into(img: &mut LayerImage, list: &DrawList, textures: &TextureStore) {
    draw_into_with(img, list, textures, RasterOptions::default());
}

/// Draws a list into a layer image with `options`.
pub fn draw_into_with(
    img: &mut LayerImage,
    list: &DrawList,
    textures: &TextureStore,
    options: RasterOptions,
) {
    let lut = Lut::new();
    // A quad's shape field and whether its texture is a font atlas, with crisp on.
    let shaping = |texture: crate::assets::TextureId, src: &Rect| -> Shaping<'_> {
        if !options.crisp {
            return Shaping::None;
        }
        let window = [
            src.x.min(src.x + src.w),
            src.y.min(src.y + src.h),
            src.w.abs(),
            src.h.abs(),
        ];
        if let Some(f) = textures.field(texture).and_then(|f| f.find(window)) {
            Shaping::Field(f)
        } else if textures.is_text(texture) {
            Shaping::Text
        } else {
            Shaping::None
        }
    };
    for cmd in &list.cmds {
        match cmd {
            DrawCmd::ExtendEdges { content } => extend_edges(img, content),
            DrawCmd::Fill { dst, color } => {
                let c = encoded_premul(*color);
                for_pixels(img, dst, None, |img, x, y, cov, _, _| {
                    img.blend(x, y, c, cov)
                });
            }
            DrawCmd::Image {
                texture,
                src,
                dst,
                tint,
                clip,
            } => {
                let Some(tex) = textures.get(*texture) else {
                    continue;
                };
                if dst.w <= 0.0 || dst.h <= 0.0 || src.w == 0.0 || src.h == 0.0 {
                    continue;
                }
                let quad = Quad::new(tex, &lut, *src, *dst, *tint, shaping(*texture, src));
                let draw = |img: &mut LayerImage, x: u32, y: u32, cov: f32, px: f32, py: f32| {
                    img.blend(x, y, quad.sample(px, py), cov);
                };
                for_pixels(img, dst, clip.as_ref(), draw);
            }
            DrawCmd::Rotated {
                texture,
                src,
                dst,
                pivot,
                degrees,
                tint,
                clip,
            } => {
                let Some(tex) = textures.get(*texture) else {
                    continue;
                };
                if dst.w <= 0.0 || dst.h <= 0.0 || src.w == 0.0 || src.h == 0.0 {
                    continue;
                }
                let quad = Quad::new(tex, &lut, *src, *dst, *tint, shaping(*texture, src));
                let (sin, cos) = degrees.to_radians().sin_cos();
                let b = opensh_gfx::ui2d::rotated_bounds(
                    UiRect::new(dst.x, dst.y, dst.w, dst.h),
                    *pivot,
                    *degrees,
                );
                let bounds = Rect::new(b.x, b.y, b.w, b.h);
                // As the GPU pass: the pixel centre turned back into the quad's frame,
                // sampled there; the coverage of a pixel-sized box there by the quad.
                let draw = |img: &mut LayerImage, x: u32, y: u32, cov: f32, px: f32, py: f32| {
                    let [qx, qy] = opensh_gfx::ui2d::rotate_point([px, py], *pivot, -sin, cos);
                    let cx = ((qx + 0.5).min(dst.right()) - (qx - 0.5).max(dst.x)).clamp(0.0, 1.0);
                    let cy = ((qy + 0.5).min(dst.bottom()) - (qy - 0.5).max(dst.y)).clamp(0.0, 1.0);
                    let cov = cov * cx * cy;
                    if cov > 0.0 {
                        img.blend(x, y, quad.sample(qx, qy), cov);
                    }
                };
                for_pixels(img, &bounds, clip.as_ref(), draw);
            }
        }
    }
}

/// How a quad's magnified coverage is re-cut ([`RasterOptions::crisp`]).
#[derive(Debug, Clone, Copy)]
enum Shaping<'a> {
    /// The bitmap as sampled.
    None,
    /// From the source rectangle's shape field.
    Field(FieldView<'a>),
    /// A font atlas: re-cut at one half with a one-pixel ramp.
    Text,
}

/// One textured quad's sampling: `src` mapped onto `dst`, tinted.
struct Quad<'a> {
    tex: &'a Texture,
    lut: &'a Lut,
    src: Rect,
    dst: Rect,
    /// Texels per pixel.
    scale: (f32, f32),
    footprint: f32,
    /// The sampling window (mirrored sources have negative sizes).
    window: Rect,
    tint: Px,
    shaping: Shaping<'a>,
}

impl<'a> Quad<'a> {
    fn new(
        tex: &'a Texture,
        lut: &'a Lut,
        src: Rect,
        dst: Rect,
        tint: [u8; 4],
        shaping: Shaping<'a>,
    ) -> Quad<'a> {
        let scale = (src.w / dst.w, src.h / dst.h);
        Quad {
            tex,
            lut,
            src,
            dst,
            scale,
            footprint: scale.0.abs().max(scale.1.abs()),
            window: Rect::new(
                src.x.min(src.x + src.w),
                src.y.min(src.y + src.h),
                src.w.abs(),
                src.h.abs(),
            ),
            // Tints multiply the encoded sample (gamma space).
            tint: tint.map(|c| f32::from(c) / 255.0),
            shaping,
        }
    }

    /// The tinted, premultiplied sample at the point (`px`, `py`) of `dst`.
    fn sample(&self, px: f32, py: f32) -> Px {
        let (tex, lut, window) = (self.tex, self.lut, &self.window);
        let u = self.src.x + (px - self.dst.x) * self.scale.0;
        let v = self.src.y + (py - self.dst.y) * self.scale.1;
        let s = if self.footprint <= 1.0 {
            sampler(&tex.levels[0], lut, window, 1.0).bicubic(u, v)
        } else {
            let lod = self.footprint.log2();
            let l0 = (lod.floor() as usize).min(tex.levels.len() - 1);
            let l1 = (l0 + 1).min(tex.levels.len() - 1);
            let f = (lod - l0 as f32).clamp(0.0, 1.0);
            let sample = |l: usize| {
                let div = (1u32 << l) as f32;
                sampler(&tex.levels[l], lut, window, div).bilinear(u / div, v / div)
            };
            let a = sample(l0);
            if f > 0.0 && l1 != l0 {
                let b = sample(l1);
                std::array::from_fn(|i| a[i] + (b[i] - a[i]) * f)
            } else {
                a
            }
        };
        let s = match self.shaping {
            Shaping::Field(f) if self.footprint < 0.999 => {
                let level = sampler(&tex.levels[0], lut, window, 1.0);
                f.shade(s, u, v, self.footprint, |x, y| level.straight(x, y))
            }
            Shaping::Text => crisp_coverage(s, 1.0 / self.footprint),
            _ => s,
        };
        let s = encode(s);
        let t = self.tint;
        [
            s[0] * t[0] * t[3],
            s[1] * t[1] * t[3],
            s[2] * t[2] * t[3],
            s[3] * t[3],
        ]
    }
}

/// Crisp text (the GPU's `crisp_coverage`): the sampled coverage re-cut at one half with a
/// ramp one screen pixel wide (`scale`: pixels per texel); colour kept. Minified text is
/// left as sampled.
fn crisp_coverage(s: Px, scale: f32) -> Px {
    let k = scale.max(1.0);
    let a = ((s[3] - 0.5) * k + 0.5).clamp(0.0, 1.0);
    if s[3] <= 1e-4 {
        return [0.0; 4];
    }
    s.map(|c| c * (a / s[3]))
}

/// Calls `f(img, x, y, coverage, centre_x, centre_y)` for every pixel touched by `dst`
/// (clipped), with the pixel's area coverage for anti-aliased edges.
fn for_pixels<F>(img: &mut LayerImage, dst: &Rect, clip: Option<&Rect>, mut f: F)
where
    F: FnMut(&mut LayerImage, u32, u32, f32, f32, f32),
{
    let screen = Rect::new(0.0, 0.0, img.width as f32, img.height as f32);
    let Some(mut area) = dst.intersect(&screen) else {
        return;
    };
    if let Some(c) = clip {
        match area.intersect(c) {
            Some(a) => area = a,
            None => return,
        }
    }
    let x0 = area.x.floor() as u32;
    let y0 = area.y.floor() as u32;
    let x1 = (area.right().ceil() as u32).min(img.width);
    let y1 = (area.bottom().ceil() as u32).min(img.height);
    for y in y0..y1 {
        let fy = y as f32;
        let cov_y = (area.bottom().min(fy + 1.0) - area.y.max(fy)).clamp(0.0, 1.0);
        for x in x0..x1 {
            let fx = x as f32;
            let cov_x = (area.right().min(fx + 1.0) - area.x.max(fx)).clamp(0.0, 1.0);
            let cov = cov_x * cov_y;
            if cov > 0.0 {
                f(img, x, y, cov, fx + 0.5, fy + 0.5);
            }
        }
    }
}

/// Fills the screen outside `content` with a darkened, vertically (or horizontally)
/// smeared continuation of the content's edge pixels, fading darker towards the screen
/// edges (ADR 0008: no black bars). Pixels drawn there before are covered.
pub fn extend_edges(img: &mut LayerImage, content: &Rect) {
    let (w, h) = (img.width as i64, img.height as i64);
    let cx0 = (content.x.ceil() as i64).clamp(0, w);
    let cx1 = (content.right().floor() as i64).clamp(0, w);
    let cy0 = (content.y.ceil() as i64).clamp(0, h);
    let cy1 = (content.bottom().floor() as i64).clamp(0, h);
    if cx1 <= cx0 || cy1 <= cy0 {
        return;
    }
    const BAND: i64 = 6;
    let blur = (h.max(w) / 12).max(2);
    // Average of a band of columns (left/right) or rows (top/bottom), then a box blur.
    let band_avg = |img: &LayerImage, along_rows: bool, from: i64, to: i64| -> Vec<Px> {
        let n = if along_rows { cy1 - cy0 } else { cx1 - cx0 };
        let mut v: Vec<Px> = vec![[0.0; 4]; n as usize];
        for (k, out) in v.iter_mut().enumerate() {
            let mut acc = [0.0f32; 4];
            for b in from..to {
                let (x, y) = if along_rows {
                    (b, cy0 + k as i64)
                } else {
                    (cx0 + k as i64, b)
                };
                let p = img.pixels[(y * w + x) as usize];
                for c in 0..4 {
                    acc[c] += p[c];
                }
            }
            let n = (to - from).max(1) as f32;
            *out = acc.map(|a| a / n);
        }
        box_blur(&v, blur as usize)
    };
    let fade = |d: f32, span: f32| 0.45 - 0.35 * (d / span.max(1.0)).clamp(0.0, 1.0).sqrt();
    if cx0 > 0 || cx1 < w {
        let left = band_avg(img, true, cx0, (cx0 + BAND).min(cx1));
        let right = band_avg(img, true, (cx1 - BAND).max(cx0), cx1);
        for y in 0..h {
            let k = (y.clamp(cy0, cy1 - 1) - cy0) as usize;
            for x in 0..cx0 {
                let d = fade((cx0 - x) as f32, cx0 as f32);
                img.pixels[(y * w + x) as usize] = opaque(left[k], d);
            }
            for x in cx1..w {
                let d = fade((x - cx1 + 1) as f32, (w - cx1) as f32);
                img.pixels[(y * w + x) as usize] = opaque(right[k], d);
            }
        }
    }
    if cy0 > 0 || cy1 < h {
        let top = band_avg(img, false, cy0, (cy0 + BAND).min(cy1));
        let bottom = band_avg(img, false, (cy1 - BAND).max(cy0), cy1);
        for x in cx0..cx1 {
            let k = (x - cx0) as usize;
            for y in 0..cy0 {
                let d = fade((cy0 - y) as f32, cy0 as f32);
                img.pixels[(y * w + x) as usize] = opaque(top[k], d);
            }
            for y in cy1..h {
                let d = fade((y - cy1 + 1) as f32, (h - cy1) as f32);
                img.pixels[(y * w + x) as usize] = opaque(bottom[k], d);
            }
        }
    }
}

/// An opaque version of a premultiplied colour, scaled by `k`.
fn opaque(p: Px, k: f32) -> Px {
    let a = p[3];
    if a <= 0.0 {
        return [0.0, 0.0, 0.0, 1.0];
    }
    [p[0] / a * k, p[1] / a * k, p[2] / a * k, 1.0]
}

fn box_blur(v: &[Px], r: usize) -> Vec<Px> {
    let n = v.len();
    let mut prefix = vec![[0.0f32; 4]; n + 1];
    for i in 0..n {
        for c in 0..4 {
            prefix[i + 1][c] = prefix[i][c] + v[i][c];
        }
    }
    (0..n)
        .map(|i| {
            let a = i.saturating_sub(r);
            let b = (i + r + 1).min(n);
            let k = (b - a) as f32;
            std::array::from_fn(|c| (prefix[b][c] - prefix[a][c]) / k)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assets::Texture;

    fn store_with(tex: Texture) -> (TextureStore, crate::assets::TextureId) {
        let mut s = TextureStore::default();
        let id = s.insert(tex);
        (s, id)
    }

    #[test]
    fn copies_1_to_1_and_respects_crop() {
        // 4x1 texture: red, green, blue, white. Crop the middle two texels.
        let px = vec![
            255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255,
        ];
        let (store, id) = store_with(Texture::from_rgba("t", 4, 1, px));
        let list = DrawList {
            cmds: vec![DrawCmd::Image {
                texture: id,
                src: Rect::new(1.0, 0.0, 2.0, 1.0),
                dst: Rect::new(0.0, 0.0, 2.0, 1.0),
                tint: [255; 4],
                clip: None,
            }],
            ..DrawList::default()
        };
        let out = rasterize(&list, &store, 3, 1, [0, 0, 0, 0]);
        assert_eq!(out.pixel(0, 0), [0, 255, 0, 255]);
        assert_eq!(out.pixel(1, 0), [0, 0, 255, 255]);
        assert_eq!(out.pixel(2, 0), [0, 0, 0, 0]);
    }

    #[test]
    fn scaling_stays_inside_the_crop_filters_in_linear_and_blends_in_gamma() {
        // Upscale one texel of a 2x1 sheet 4x: no colour of the neighbour bleeds in.
        let px = vec![200, 100, 50, 255, 0, 0, 0, 255];
        let (store, id) = store_with(Texture::from_rgba("t", 2, 1, px));
        let mut list = DrawList::default();
        list.cmds.push(DrawCmd::Image {
            texture: id,
            src: Rect::new(0.0, 0.0, 1.0, 1.0),
            dst: Rect::new(0.0, 0.0, 4.0, 4.0),
            tint: [255, 255, 255, 128],
            clip: None,
        });
        let out = rasterize(&list, &store, 4, 4, [0, 0, 0, 255]);
        let p = out.pixel(3, 3);
        // Half-transparent over black in gamma space (as the original's 2D): sRGB 200 at
        // 128/255 -> ~100 (in linear light it would be ~146).
        assert!((i32::from(p[0]) - 100).abs() <= 1, "{p:?}");
        assert_eq!(p[3], 255);
        // Downscale a 2x2 checker of black/white to one pixel: linear mean, sRGB ~188.
        let px = vec![
            0, 0, 0, 255, 255, 255, 255, 255, 255, 255, 255, 255, 0, 0, 0, 255,
        ];
        let (store, id) = store_with(Texture::from_rgba("c", 2, 2, px));
        let list = DrawList {
            cmds: vec![DrawCmd::Image {
                texture: id,
                src: Rect::new(0.0, 0.0, 2.0, 2.0),
                dst: Rect::new(0.0, 0.0, 1.0, 1.0),
                tint: [255; 4],
                clip: None,
            }],
            ..DrawList::default()
        };
        let p = rasterize(&list, &store, 1, 1, [0, 0, 0, 255]).pixel(0, 0);
        assert!((i32::from(p[0]) - 188).abs() <= 2, "{p:?}");
    }

    /// The crew page's dark boxes: the data's `BB00` swatch (black, alpha 127) over the
    /// page's grey reads 50 % in gamma space, as on the observer's crew screens
    /// (2026-12-15: about 93 over 185), not the linear-light blend's ~136.
    #[test]
    fn a_half_black_swatch_halves_the_encoded_value() {
        let (store, id) = store_with(Texture::from_rgba("bb00", 2, 2, [0, 0, 0, 127].repeat(4)));
        let list = DrawList {
            cmds: vec![DrawCmd::Image {
                texture: id,
                src: Rect::new(0.0, 0.0, 2.0, 2.0),
                dst: Rect::new(0.0, 0.0, 8.0, 8.0),
                tint: [255; 4],
                clip: None,
            }],
            ..DrawList::default()
        };
        let p = rasterize(&list, &store, 8, 8, [185, 185, 185, 255]).pixel(4, 4);
        assert!((i32::from(p[0]) - 93).abs() <= 1, "{p:?}");
    }

    #[test]
    fn fills_antialias_and_sides_extend() {
        let mut list = DrawList::default();
        list.cmds.push(DrawCmd::Fill {
            dst: Rect::new(2.5, 0.0, 4.0, 4.0),
            color: [255, 255, 255, 255],
        });
        list.cmds.push(DrawCmd::ExtendEdges {
            content: Rect::new(2.0, 0.0, 6.0, 4.0),
        });
        let out = rasterize(&list, &TextureStore::default(), 10, 4, [0, 0, 0, 255]);
        // Edge pixel half covered: blended in gamma space, 255 / 2.
        assert!((i32::from(out.pixel(2, 1)[0]) - 128).abs() <= 1);
        // Side areas are opaque and darker than the content.
        let side = out.pixel(0, 1);
        assert_eq!(side[3], 255);
        assert!(side[0] < out.pixel(3, 1)[0]);
    }
}
