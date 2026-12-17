//! Shape fields (ADR 0008 preferences 1 and 2, `documentation/ui/pipeline.md`, "Shape
//! fields"): multi-channel signed distance fields of the outlines in the data's 2D art (font
//! glyphs, dial needles and other turning pieces), made at load from the pictures' alpha,
//! so magnified quads draw those outlines sharp at any size while the colours inside
//! still come from the data's texels.
//!
//! The data's fonts and needles are bitmaps with anti-aliased edges, not vector outlines;
//! the outline is the half-coverage line of the alpha (`contour`), with the corners the
//! anti-aliasing cut off restored where two straight runs meet; the field is built from
//! it (`msdf`). A rectangle gets a field only if the field gives back the bitmap: the
//! field's outline must cover each texel as the bitmap's own half-cut does to within
//! [`MAX_AREA_DIFF`]. Art drawn soft (shadows, fading tails, faint rims, see-through
//! parts: partly covered texels away from any edge) is the outline between two smooth
//! layers of alpha measured from the bitmap (`layers`), kept beside the field; it gets
//! them if the layers and the outline give back each texel's alpha to within
//! [`MAX_LAYER_DIFF`] and the art has a hard edge at all ([`MIN_HARD_STEP`]). The rest
//! keep their bitmap ([`Verdict`]). Drawn 1:1 the bitmap is always used; the field only
//! replaces the alpha of magnified quads, on the GPU
//! (`opensh_gfx::ui2d::UiBackend::set_ui_texture_field`, the renderer's) and the CPU
//! raster (`crate::raster::RasterOptions::crisp`, [`FieldView`]).

mod contour;
mod layers;
mod msdf;
#[cfg(test)]
mod tests;
mod view;

use std::collections::HashMap;

use contour::Grid;
use opensh_formats::menu::MenuLayout;

use crate::widgets::Display;

pub use view::FieldView;

/// Field texels per source texel. *Our choice*: two keep the art's one-texel strokes and
/// corners apart in the field at 16 bytes per source texel.
pub const FIELD_SCALE: u32 = 2;

/// Distance (source texels) at which the field saturates, either side of the outline.
/// *Our choice*: the widest ramp drawn is one screen pixel at 1:1, half a texel each side.
pub const FIELD_RANGE: f32 = 2.0;

/// The largest share of one texel on which the field's outline and the bitmap's own
/// half-cut (bilinear alpha above one half) may differ. *Our choice*: a restored square
/// corner differs by an eighth of a texel; a lost or added stroke by half or more.
pub const MAX_AREA_DIFF: f32 = 0.25;

/// The largest difference (0–1) between a soft rectangle's texel alpha and the share of it
/// its outline and layers cover (each point inside taking the inner layer, outside the
/// outer; 4×4 samples). *Our choice*: a quarter, as [`MAX_AREA_DIFF`] (where the outline
/// cuts a sharp tip shorter than the art's anti-aliasing, the inner layer cannot make up
/// for it; a lost or added stroke is half or more).
pub const MAX_LAYER_DIFF: f32 = 0.25;

/// The least step from the outer to the inner layer somewhere on a soft rectangle's
/// outline: below it the art has no hard edge to sharpen (a fade or glow) and keeps its
/// bitmap. *Our choice*: half of full.
pub const MIN_HARD_STEP: f32 = 0.5;

/// The most texels of a soft rectangle given a field and layers. *Our choice*: 256×256
/// (about 1.3 MB of field and layers, at most a few tenths of a second to build). The
/// stock set's soft needles and pointers are all smaller (the largest, a TDC dial, is
/// 129²); larger soft art is the mods' dial discs and compass cards (up to 2772² texels),
/// which cost 0.3–2 s each to try and are drawn at about their size on today's screens.
pub const MAX_SOFT_TEXELS: usize = 256 * 256;

/// Coverage between these (0–1) makes a texel partly covered: it must lie on an edge.
/// *Our choice*: 0.1 and 0.9 of full.
const PARTIAL: (f32, f32) = (0.1, 0.9);

/// A rectangle of level-0 texels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TexelRect {
    /// Left.
    pub x: u32,
    /// Top.
    pub y: u32,
    /// Width.
    pub w: u32,
    /// Height.
    pub h: u32,
}

impl TexelRect {
    /// The whole-texel rectangle of a source rectangle in texels (mirrored ones
    /// normalised), if its edges lie on texel edges (within 0.02) and inside a texture of
    /// `tw`×`th`.
    pub fn from_src(x: f32, y: f32, w: f32, h: f32, tw: u32, th: u32) -> Option<TexelRect> {
        let (x0, x1) = (x.min(x + w), x.max(x + w));
        let (y0, y1) = (y.min(y + h), y.max(y + h));
        let whole = |v: f32| (v - v.round()).abs() <= 0.02;
        if !(whole(x0) && whole(x1) && whole(y0) && whole(y1)) {
            return None;
        }
        let (x0, x1, y0, y1) = (x0.round(), x1.round(), y0.round(), y1.round());
        if x0 < 0.0 || y0 < 0.0 || x1 > tw as f32 || y1 > th as f32 || x1 <= x0 || y1 <= y0 {
            return None;
        }
        Some(TexelRect {
            x: x0 as u32,
            y: y0 as u32,
            w: (x1 - x0) as u32,
            h: (y1 - y0) as u32,
        })
    }
}

/// The source rectangles to give a field, by texture key (`opensh_vfs::normalise` of the
/// material path): the crops of every turning piece (`Display=5`: the dials' needles, the
/// bearing rings, knobs and pointers), as fractions of the texture (`[u, v, w, h]`).
/// The fonts' glyphs are added when a font loads (`assets::FontStore`).
pub fn requests(layout: &MenuLayout) -> HashMap<String, Vec<[f32; 4]>> {
    let mut out: HashMap<String, Vec<[f32; 4]>> = HashMap::new();
    for item in &layout.items {
        if Display::of(item) != Display::Rotation {
            continue;
        }
        for m in item.materials.iter().flatten() {
            let crop = m.crop.unwrap_or([0.0, 0.0, 1.0, 1.0]);
            let list = out.entry(opensh_vfs::normalise(&m.path)).or_default();
            if !list.contains(&crop) {
                list.push(crop);
            }
        }
    }
    out
}

/// How a rectangle compares with its field (all in source texels or 1/255 of coverage).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct FieldStats {
    /// Drawn 1:1 from the field (the coverage ramp at the texel centres, as the shader
    /// would): mean absolute difference from the texels' alpha, in 1/255.
    pub mean_1x: f32,
    /// The same, largest.
    pub max_1x: f32,
    /// Largest share of a texel on which the field's outline and the bitmap's half-cut
    /// differ (4×4 samples per texel).
    pub max_area: f32,
    /// Largest difference between a texel's alpha and the share of it inside the field's
    /// outline (4×4 samples), 0–1.
    pub max_cover: f32,
    /// Corners in the outline (sharp in the field).
    pub corners: u32,
    /// Field texels that fell back to the plain distance.
    pub plain: u32,
    /// Drawn with soft layers (the art is soft: `layers`).
    pub layered: bool,
    /// With layers: the largest difference between a texel's alpha and the share of it
    /// the outline and layers cover (4×4 samples), 0–1.
    pub max_layer: f32,
}

/// Whether a rectangle is drawn with a field, and why not.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Verdict {
    /// Drawn with its field.
    Field(FieldStats),
    /// No outline inside (all covered or all empty): nothing to sharpen.
    NoEdge,
    /// Partly covered texels away from any edge (fades, glows, see-through strokes) whose
    /// outline and layers do not give back the bitmap, or with no hard edge at all.
    Soft,
    /// The field does not give back the bitmap ([`MAX_AREA_DIFF`]).
    Mismatch(FieldStats),
}

impl Verdict {
    /// True if drawn with a field.
    pub fn is_field(&self) -> bool {
        matches!(self, Verdict::Field(_))
    }
}

/// One rectangle's field: `w·S`×`h·S` texels of three channels (0–255, 128 = the outline).
#[derive(Debug, Clone)]
pub struct RectField {
    /// The channels, row-major.
    pub rgb: Vec<[u8; 3]>,
    /// Soft art: per field texel its inner and outer layer (0–255 alpha); empty for crisp
    /// art (inner opaque, outer empty).
    pub layers: Vec<[u8; 2]>,
    /// The comparison with the bitmap.
    pub stats: FieldStats,
}

fn encode(d: f32) -> u8 {
    ((0.5 + d / (2.0 * FIELD_RANGE)).clamp(0.0, 1.0) * 255.0).round() as u8
}

/// Bilinear sample of a field at field coordinates (texel centres at `+0.5`), clamped to
/// the field, as the shader reads it; the median as a signed distance in source texels.
pub fn sample(rgb: &[[u8; 3]], fw: usize, fh: usize, x: f32, y: f32) -> f32 {
    let (fx, fy) = (x - 0.5, y - 0.5);
    let (bx, by) = (fx.floor(), fy.floor());
    let (tx, ty) = (fx - bx, fy - by);
    let at = |i: f32, j: f32| {
        let i = (i as i64).clamp(0, fw as i64 - 1) as usize;
        let j = (j as i64).clamp(0, fh as i64 - 1) as usize;
        rgb[j * fw + i].map(|c| f32::from(c) / 255.0)
    };
    let (a, b, c, d) = (
        at(bx, by),
        at(bx + 1.0, by),
        at(bx, by + 1.0),
        at(bx + 1.0, by + 1.0),
    );
    let v: [f32; 3] = std::array::from_fn(|k| {
        let top = a[k] + (b[k] - a[k]) * tx;
        let bottom = c[k] + (d[k] - c[k]) * tx;
        top + (bottom - top) * ty
    });
    (msdf::median(v) - 0.5) * 2.0 * FIELD_RANGE
}

fn bilinear(alpha: &[f32], w: usize, h: usize, x: f32, y: f32) -> f32 {
    let (fx, fy) = (x - 0.5, y - 0.5);
    let (bx, by) = (fx.floor(), fy.floor());
    let (tx, ty) = (fx - bx, fy - by);
    let at = |i: f32, j: f32| {
        let i = (i as i64).clamp(0, w as i64 - 1) as usize;
        let j = (j as i64).clamp(0, h as i64 - 1) as usize;
        alpha[j * w + i]
    };
    let top = at(bx, by) + (at(bx + 1.0, by) - at(bx, by)) * tx;
    let bottom = at(bx, by + 1.0) + (at(bx + 1.0, by + 1.0) - at(bx, by + 1.0)) * tx;
    top + (bottom - top) * ty
}

/// True if a partly covered texel lies away from every edge (no 8-neighbour, or itself, on
/// the other side of one half than the rest).
fn is_soft(alpha: &[f32], w: usize, h: usize) -> bool {
    let at = |i: i64, j: i64| {
        alpha[(j.clamp(0, h as i64 - 1) as usize) * w + i.clamp(0, w as i64 - 1) as usize]
    };
    for j in 0..h as i64 {
        for i in 0..w as i64 {
            let a = at(i, j);
            if a <= PARTIAL.0 || a >= PARTIAL.1 {
                continue;
            }
            let side = a > 0.5;
            let edge = (-1..=1)
                .flat_map(|dj| (-1..=1).map(move |di| (di, dj)))
                .any(|(di, dj)| (at(i + di, j + dj) > 0.5) != side);
            if !edge {
                return true;
            }
        }
    }
    false
}

/// The field of one `w`×`h` rectangle of coverage (alpha 0–1, row-major), outside of which
/// the picture continues as its edge texels (the quad's sampling is clamped to it), or why
/// it keeps its bitmap.
pub fn rect_field(alpha: &[f32], w: usize, h: usize) -> Result<RectField, Verdict> {
    if w == 0 || h == 0 || alpha.len() != w * h {
        return Err(Verdict::NoEdge);
    }
    let soft = is_soft(alpha, w, h);
    let any_in = alpha.iter().any(|&a| a > 0.5);
    let any_out = alpha.iter().any(|&a| a <= 0.5);
    if !(any_in && any_out) {
        return Err(if soft { Verdict::Soft } else { Verdict::NoEdge });
    }
    if soft && w * h > MAX_SOFT_TEXELS {
        return Err(Verdict::Soft);
    }
    // Soft art with no hard edge, judged on the bitmap's own half-cut before any field is
    // built (the field's outline lies within a quarter texel of it).
    if soft {
        let cut = half_cut_share(alpha, w, h);
        let l = layers::solve(alpha, &cut, w, h);
        if layers::hardest_step(alpha, &l, w, h) < MIN_HARD_STEP {
            return Err(Verdict::Soft);
        }
    }
    let fits = |s: &FieldStats| s.max_area <= MAX_AREA_DIFF && s.max_layer <= MAX_LAYER_DIFF;
    let first = build(alpha, w, h, true, soft)?;
    if fits(&first.stats) {
        return Ok(first);
    }
    // Restored corners may not suit this art: try the outline as traced.
    let second = build(alpha, w, h, false, soft)?;
    if fits(&second.stats) {
        return Ok(second);
    }
    if soft {
        return Err(Verdict::Soft);
    }
    Err(Verdict::Mismatch(first.stats))
}

/// Each texel's share inside the bitmap's half-cut (bilinear alpha above one half, 4×4
/// samples).
fn half_cut_share(alpha: &[f32], w: usize, h: usize) -> Vec<f32> {
    let mut share = vec![0.0f32; w * h];
    for j in 0..h {
        for i in 0..w {
            let mut n = 0;
            for sj in 0..4 {
                for si in 0..4 {
                    let x = i as f32 + (si as f32 + 0.5) / 4.0;
                    let y = j as f32 + (sj as f32 + 0.5) / 4.0;
                    n += usize::from(bilinear(alpha, w, h, x, y) > 0.5);
                }
            }
            share[j * w + i] = n as f32 / 16.0;
        }
    }
    share
}

/// The field of a rectangle (with its layers if `soft`); `Err(Soft)` if soft art has no
/// hard edge.
fn build(
    alpha: &[f32],
    w: usize,
    h: usize,
    restore: bool,
    soft: bool,
) -> Result<RectField, Verdict> {
    // The grid: the rectangle padded by its edge texels, then an empty ring.
    let pad = FIELD_RANGE.ceil() as usize + 2;
    let (gw, gh) = (w + 2 * pad, h + 2 * pad);
    let mut grid = vec![0.0f32; gw * gh];
    for gj in 1..gh - 1 {
        for gi in 1..gw - 1 {
            let i = (gi as i64 - pad as i64).clamp(0, w as i64 - 1) as usize;
            let j = (gj as i64 - pad as i64).clamp(0, h as i64 - 1) as usize;
            grid[gj * gw + gi] = alpha[j * w + i];
        }
    }
    let loops: Vec<_> = contour::trace(&Grid {
        w: gw,
        h: gh,
        a: &grid,
    })
    .iter()
    .map(|l| contour::restore_corners(l, restore))
    .collect();
    let corners = loops.iter().flatten().filter(|v| v.corner).count() as u32;
    let segs = msdf::segments(&loops);
    let s = FIELD_SCALE as usize;
    let (fw, fh) = (w * s, h * s);
    let step = 1.0 / s as f32;
    let lattice = msdf::Lattice {
        origin: [pad as f32 + 0.5 * step, pad as f32 + 0.5 * step],
        step,
        w: fw,
        h: fh,
    };
    let (channels, plain) = msdf::build(&segs, &lattice, FIELD_RANGE);
    let rgb: Vec<[u8; 3]> = channels.iter().map(|c| c.map(encode)).collect();
    let mut stats = FieldStats {
        corners,
        plain: plain as u32,
        layered: soft,
        ..FieldStats::default()
    };
    // Each texel's share inside the field's outline (4×4 samples).
    let inside_at = |x: f32, y: f32| sample(&rgb, fw, fh, x * s as f32, y * s as f32) > 0.0;
    let mut share = vec![0.0f32; w * h];
    for j in 0..h {
        for i in 0..w {
            let mut n = 0;
            for sj in 0..4 {
                for si in 0..4 {
                    let x = i as f32 + (si as f32 + 0.5) / 4.0;
                    let y = j as f32 + (sj as f32 + 0.5) / 4.0;
                    n += usize::from(inside_at(x, y));
                }
            }
            share[j * w + i] = n as f32 / 16.0;
        }
    }
    let layers = if soft {
        let l = layers::solve(alpha, &share, w, h);
        if layers::hardest_step(alpha, &l, w, h) < MIN_HARD_STEP {
            return Err(Verdict::Soft);
        }
        let mut out = Vec::with_capacity(fw * fh);
        for j in 0..fh {
            for i in 0..fw {
                let (x, y) = ((i as f32 + 0.5) * step, (j as f32 + 0.5) * step);
                let at =
                    |v: &[f32]| (bilinear(v, w, h, x, y).clamp(0.0, 1.0) * 255.0).round() as u8;
                out.push([at(&l.inner), at(&l.outer)]);
            }
        }
        out
    } else {
        Vec::new()
    };
    // Compare with the bitmap.
    let (mut sum, mut max, mut area, mut cover) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    for j in 0..h {
        for i in 0..w {
            let a = alpha[j * w + i];
            let d = sample(
                &rgb,
                fw,
                fh,
                (i as f32 + 0.5) * s as f32,
                (j as f32 + 0.5) * s as f32,
            );
            let diff = ((d + 0.5).clamp(0.0, 1.0) - a).abs() * 255.0;
            sum += diff;
            max = max.max(diff);
            let mut differ = 0;
            let mut layered = 0.0;
            for sj in 0..4 {
                for si in 0..4 {
                    let x = i as f32 + (si as f32 + 0.5) / 4.0;
                    let y = j as f32 + (sj as f32 + 0.5) / 4.0;
                    let field_in = inside_at(x, y);
                    let bitmap_in = bilinear(alpha, w, h, x, y) > 0.5;
                    if field_in != bitmap_in {
                        differ += 1;
                    }
                    if soft {
                        let [inner, outer] =
                            sample_layers(&layers, fw, fh, x * s as f32, y * s as f32);
                        layered += if field_in { inner } else { outer };
                    }
                }
            }
            area = area.max(differ as f32 / 16.0);
            cover = cover.max((share[j * w + i] - a).abs());
            if soft {
                stats.max_layer = stats.max_layer.max((layered / 16.0 - a).abs());
            }
        }
    }
    stats.mean_1x = sum / (w * h) as f32;
    stats.max_1x = max;
    stats.max_area = area;
    stats.max_cover = cover;
    Ok(RectField { rgb, layers, stats })
}

/// Bilinear sample of a rectangle's layers at field coordinates (as [`sample`]), clamped
/// to the field: inner and outer alpha, 0–1.
pub fn sample_layers(layers: &[[u8; 2]], fw: usize, fh: usize, x: f32, y: f32) -> [f32; 2] {
    let (fx, fy) = (x - 0.5, y - 0.5);
    let (bx, by) = (fx.floor(), fy.floor());
    let (tx, ty) = (fx - bx, fy - by);
    let at = |i: f32, j: f32| {
        let i = (i as i64).clamp(0, fw as i64 - 1) as usize;
        let j = (j as i64).clamp(0, fh as i64 - 1) as usize;
        layers[j * fw + i].map(|c| f32::from(c) / 255.0)
    };
    let (a, b, c, d) = (
        at(bx, by),
        at(bx + 1.0, by),
        at(bx, by + 1.0),
        at(bx + 1.0, by + 1.0),
    );
    std::array::from_fn(|k| {
        let top = a[k] + (b[k] - a[k]) * tx;
        let bottom = c[k] + (d[k] - c[k]) * tx;
        top + (bottom - top) * ty
    })
}

/// The fields of one texture: its rectangles' verdicts and the fields of those drawn with
/// one, packed into one atlas ([`ShapeField::atlas`]).
#[derive(Debug, Clone, Default)]
pub struct ShapeField {
    entries: Vec<Entry>,
}

#[derive(Debug, Clone)]
struct Entry {
    rect: TexelRect,
    verdict: Verdict,
    rgb: Vec<[u8; 3]>,
    layers: Vec<[u8; 2]>,
}

/// A texture's fields packed for the GPU (`opensh_gfx::ui2d::UiField`).
#[derive(Debug, Clone, PartialEq)]
pub struct FieldAtlas {
    /// Width in field texels.
    pub width: u32,
    /// Height in field texels.
    pub height: u32,
    /// RGBA8: a field's three channels (alpha 255); a layers block's inner and outer
    /// alpha in red and green (blue 0, alpha 255).
    pub pixels: Vec<u8>,
    /// The source rectangles with a field.
    pub rects: Vec<AtlasRect>,
}

/// Where a source rectangle's field lies in its texture's [`FieldAtlas`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AtlasRect {
    /// The source rectangle.
    pub rect: TexelRect,
    /// The atlas texel of its field's top-left corner (the field is `FIELD_SCALE` times
    /// the rectangle's size).
    pub at: [u32; 2],
    /// Soft art: the top-left texel of its layers block, the field's size.
    pub layers: Option<[u32; 2]>,
}

impl ShapeField {
    /// Adds rectangles of a texture (`rgba`: level 0, `width` texels wide, straight alpha)
    /// not added yet, building their fields on all cores; each rectangle has its own field
    /// (overlapping crops of one cell included). The colour of the empty texels inside a
    /// rectangle with a field is filled in from their covered neighbours (the field can
    /// draw a sharp corner just past the covered texels; premultiplied sampling never sees
    /// the colour of empty texels, so the bitmap path is unchanged).
    pub fn add(&mut self, rgba: &mut [u8], width: u32, rects: &[TexelRect]) {
        let height = (rgba.len() / 4) as u32 / width.max(1);
        let mut new: Vec<TexelRect> = Vec::new();
        for r in rects {
            let fits = r.w > 0 && r.h > 0 && r.x + r.w <= width && r.y + r.h <= height;
            if fits && !new.contains(r) && !self.entries.iter().any(|e| e.rect == *r) {
                new.push(*r);
            }
        }
        if new.is_empty() {
            return;
        }
        let tex = &*rgba;
        let alpha_of = |r: &TexelRect| -> Vec<f32> {
            let mut a = Vec::with_capacity((r.w * r.h) as usize);
            for y in r.y..r.y + r.h {
                for x in r.x..r.x + r.w {
                    a.push(f32::from(tex[((y * width + x) * 4 + 3) as usize]) / 255.0);
                }
            }
            a
        };
        let tag = opensh_memtrack::current();
        let built =
            opensh_core::parallel::map(new.len(), opensh_core::parallel::all_cores(), |i| {
                let _tag = opensh_memtrack::scope(tag);
                let r = &new[i];
                rect_field(&alpha_of(r), r.w as usize, r.h as usize)
            });
        for (rect, result) in new.into_iter().zip(built) {
            let (verdict, rgb, layers) = match result {
                Ok(f) => (Verdict::Field(f.stats), f.rgb, f.layers),
                Err(v) => (v, Vec::new(), Vec::new()),
            };
            if verdict.is_field() {
                bleed(rgba, width, &rect);
            }
            self.entries.push(Entry {
                rect,
                verdict,
                rgb,
                layers,
            });
        }
    }

    /// Every rectangle added, with its verdict.
    pub fn verdicts(&self) -> impl Iterator<Item = (TexelRect, Verdict)> + '_ {
        self.entries.iter().map(|e| (e.rect, e.verdict))
    }

    /// The verdict of one rectangle, if added.
    pub fn verdict(&self, rect: &TexelRect) -> Option<Verdict> {
        self.entries
            .iter()
            .find(|e| e.rect == *rect)
            .map(|e| e.verdict)
    }

    /// The fields of the rectangles drawn with one and their layers blocks, packed in rows
    /// (tallest first) into an atlas about as wide as tall; `None` if there are none.
    pub fn atlas(&self) -> Option<FieldAtlas> {
        let s = FIELD_SCALE;
        // Blocks: (entry, true for its layers).
        let mut order: Vec<(&Entry, bool)> = self
            .entries
            .iter()
            .filter(|e| e.verdict.is_field())
            .flat_map(|e| {
                let soft = !e.layers.is_empty();
                std::iter::once((e, false)).chain(soft.then_some((e, true)))
            })
            .collect();
        if order.is_empty() {
            return None;
        }
        order.sort_by_key(|(e, _)| std::cmp::Reverse(e.rect.h));
        let area: u64 = order
            .iter()
            .map(|(e, _)| u64::from(e.rect.w * s) * u64::from(e.rect.h * s))
            .sum();
        let widest = order.iter().map(|(e, _)| e.rect.w * s).max().unwrap_or(1);
        let width = widest.max((area as f64).sqrt().ceil() as u32);
        let (mut x, mut y, mut row) = (0u32, 0u32, 0u32);
        let mut placed = Vec::with_capacity(order.len());
        for (e, _) in &order {
            let (w, h) = (e.rect.w * s, e.rect.h * s);
            if x + w > width {
                x = 0;
                y += row;
                row = 0;
            }
            placed.push([x, y]);
            x += w;
            row = row.max(h);
        }
        let height = y + row;
        let mut pixels = vec![0u8; (width * height * 4) as usize];
        let mut rects: Vec<AtlasRect> = Vec::new();
        for ((e, layers), at) in order.iter().zip(&placed) {
            let (fw, fh) = (e.rect.w * s, e.rect.h * s);
            for j in 0..fh {
                for i in 0..fw {
                    let t = (j * fw + i) as usize;
                    let c = if *layers {
                        let [inner, outer] = e.layers[t];
                        [inner, outer, 0]
                    } else {
                        e.rgb[t]
                    };
                    let k = (((at[1] + j) * width + at[0] + i) * 4) as usize;
                    pixels[k..k + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
                }
            }
            let slot = match rects.iter().position(|r| r.rect == e.rect) {
                Some(k) => k,
                None => {
                    rects.push(AtlasRect {
                        rect: e.rect,
                        at: [0, 0],
                        layers: None,
                    });
                    rects.len() - 1
                }
            };
            if *layers {
                rects[slot].layers = Some(*at);
            } else {
                rects[slot].at = *at;
            }
        }
        Some(FieldAtlas {
            width,
            height,
            pixels,
            rects,
        })
    }

    /// The field of a rectangle drawn with one, by its source window in level-0 texels
    /// (`[x, y, w, h]`, mirrored ones normalised) to 0.02 texel, as the GPU looks it up.
    pub fn find(&self, window: [f32; 4]) -> Option<FieldView<'_>> {
        self.entries
            .iter()
            .filter(|e| e.verdict.is_field())
            .find(|e| {
                let r = [e.rect.x, e.rect.y, e.rect.w, e.rect.h].map(|v| v as f32);
                r.iter().zip(&window).all(|(a, b)| (a - b).abs() < 0.02)
            })
            .map(|e| FieldView {
                rect: e.rect,
                rgb: &e.rgb,
                layers: &e.layers,
            })
    }

    /// Bytes of the fields held.
    pub fn bytes(&self) -> usize {
        self.entries
            .iter()
            .map(|e| e.rgb.len() * 3 + e.layers.len() * 2)
            .sum()
    }
}

/// Fills the colour of the empty texels of `r` from their covered neighbours (repeatedly,
/// so the whole rectangle gets a colour); alpha is left as it is.
fn bleed(rgba: &mut [u8], width: u32, r: &TexelRect) {
    let (w, h) = (r.w as usize, r.h as usize);
    let idx = |i: usize, j: usize| (((r.y as usize + j) * width as usize) + r.x as usize + i) * 4;
    let mut known: Vec<bool> = (0..w * h)
        .map(|k| rgba[idx(k % w, k / w) + 3] > 0)
        .collect();
    if !known.iter().any(|&k| k) {
        return;
    }
    loop {
        let mut fill: Vec<(usize, [u8; 3])> = Vec::new();
        for j in 0..h {
            for i in 0..w {
                if known[j * w + i] {
                    continue;
                }
                let mut sum = [0u32; 3];
                let mut n = 0;
                for (di, dj) in [(-1i64, 0i64), (1, 0), (0, -1), (0, 1)] {
                    let (ni, nj) = (i as i64 + di, j as i64 + dj);
                    if ni < 0 || nj < 0 || ni >= w as i64 || nj >= h as i64 {
                        continue;
                    }
                    if known[nj as usize * w + ni as usize] {
                        let at = idx(ni as usize, nj as usize);
                        for c in 0..3 {
                            sum[c] += u32::from(rgba[at + c]);
                        }
                        n += 1;
                    }
                }
                if n > 0 {
                    fill.push((j * w + i, sum.map(|v| ((v + n / 2) / n) as u8)));
                }
            }
        }
        if fill.is_empty() {
            return;
        }
        for (k, c) in fill {
            let at = idx(k % w, k / w);
            rgba[at..at + 3].copy_from_slice(&c);
            known[k] = true;
        }
    }
}
