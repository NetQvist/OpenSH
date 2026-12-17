//! Shape fields (ADR 0008 preferences 1 and 2, `documentation/ui/pipeline.md`, "Shape
//! fields"): multi-channel signed distance fields of the outlines in the data's 2D art (font
//! glyphs, dial needles and other turning pieces), made at load from the pictures' alpha,
//! so the GPU draws those outlines sharp at any magnification while the colours inside
//! still come from the data's texels.
//!
//! The data's fonts and needles are bitmaps with anti-aliased edges, not vector outlines;
//! the outline is the half-coverage line of the alpha (`contour`), with the corners the
//! anti-aliasing cut off restored where two straight runs meet; the field is built from
//! it (`msdf`). A rectangle gets a field only if the field gives back the bitmap: every
//! partly covered texel must be an edge texel (no fades, glows or see-through strokes), and
//! the field's outline must cover each texel as the bitmap's own half-cut does to within
//! [`MAX_AREA_DIFF`]; otherwise it keeps its bitmap ([`Verdict`]). Drawn 1:1 the GPU always
//! uses the bitmap; the field only replaces the alpha of magnified quads
//! (`opensh_gfx::ui2d::UiBackend::set_ui_texture_field`, the renderer's).

mod contour;
mod msdf;
#[cfg(test)]
mod tests;

use std::collections::HashMap;

use contour::Grid;
use opensh_formats::menu::MenuLayout;

use crate::widgets::Display;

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
}

/// Whether a rectangle is drawn with a field, and why not.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Verdict {
    /// Drawn with its field.
    Field(FieldStats),
    /// No outline inside (all covered or all empty): nothing to sharpen.
    NoEdge,
    /// Partly covered texels away from any edge (fades, glows, see-through strokes).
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
    if is_soft(alpha, w, h) {
        return Err(Verdict::Soft);
    }
    let any_in = alpha.iter().any(|&a| a > 0.5);
    let any_out = alpha.iter().any(|&a| a <= 0.5);
    if !(any_in && any_out) {
        return Err(Verdict::NoEdge);
    }
    let first = build(alpha, w, h, true);
    if first.stats.max_area <= MAX_AREA_DIFF {
        return Ok(first);
    }
    // Restored corners may not suit this art: try the outline as traced.
    let second = build(alpha, w, h, false);
    if second.stats.max_area <= MAX_AREA_DIFF {
        return Ok(second);
    }
    Err(Verdict::Mismatch(first.stats))
}

fn build(alpha: &[f32], w: usize, h: usize, restore: bool) -> RectField {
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
        ..FieldStats::default()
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
            let mut covered = 0;
            for sj in 0..4 {
                for si in 0..4 {
                    let x = i as f32 + (si as f32 + 0.5) / 4.0;
                    let y = j as f32 + (sj as f32 + 0.5) / 4.0;
                    let field_in = sample(&rgb, fw, fh, x * s as f32, y * s as f32) > 0.0;
                    covered += usize::from(field_in);
                    let bitmap_in = bilinear(alpha, w, h, x, y) > 0.5;
                    if field_in != bitmap_in {
                        differ += 1;
                    }
                }
            }
            area = area.max(differ as f32 / 16.0);
            cover = cover.max((covered as f32 / 16.0 - a).abs());
        }
    }
    stats.mean_1x = sum / (w * h) as f32;
    stats.max_1x = max;
    stats.max_area = area;
    stats.max_cover = cover;
    RectField { rgb, stats }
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
}

/// A texture's fields packed for the GPU (`opensh_gfx::ui2d::UiField`).
#[derive(Debug, Clone, PartialEq)]
pub struct FieldAtlas {
    /// Width in field texels.
    pub width: u32,
    /// Height in field texels.
    pub height: u32,
    /// RGBA8: the three channels (alpha 255).
    pub pixels: Vec<u8>,
    /// Each source rectangle with a field and the atlas texel of its field's top-left
    /// corner (the field is `FIELD_SCALE` times the rectangle's size).
    pub rects: Vec<(TexelRect, [u32; 2])>,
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
            let (verdict, rgb) = match result {
                Ok(f) => (Verdict::Field(f.stats), f.rgb),
                Err(v) => (v, Vec::new()),
            };
            if verdict.is_field() {
                bleed(rgba, width, &rect);
            }
            self.entries.push(Entry { rect, verdict, rgb });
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

    /// The fields of the rectangles drawn with one, packed in rows (tallest first) into an
    /// atlas about as wide as tall; `None` if there are none.
    pub fn atlas(&self) -> Option<FieldAtlas> {
        let s = FIELD_SCALE;
        let mut order: Vec<&Entry> = self
            .entries
            .iter()
            .filter(|e| e.verdict.is_field())
            .collect();
        if order.is_empty() {
            return None;
        }
        order.sort_by_key(|e| std::cmp::Reverse(e.rect.h));
        let area: u64 = order
            .iter()
            .map(|e| u64::from(e.rect.w * s) * u64::from(e.rect.h * s))
            .sum();
        let widest = order.iter().map(|e| e.rect.w * s).max().unwrap_or(1);
        let width = widest.max((area as f64).sqrt().ceil() as u32);
        let (mut x, mut y, mut row) = (0u32, 0u32, 0u32);
        let mut placed = Vec::with_capacity(order.len());
        for e in &order {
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
        for (e, at) in order.iter().zip(&placed) {
            let (fw, fh) = (e.rect.w * s, e.rect.h * s);
            for j in 0..fh {
                for i in 0..fw {
                    let c = e.rgb[(j * fw + i) as usize];
                    let k = (((at[1] + j) * width + at[0] + i) * 4) as usize;
                    pixels[k..k + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
                }
            }
        }
        Some(FieldAtlas {
            width,
            height,
            pixels,
            rects: order.iter().map(|e| e.rect).zip(placed).collect(),
        })
    }

    /// Bytes of the fields held.
    pub fn bytes(&self) -> usize {
        self.entries.iter().map(|e| e.rgb.len() * 3).sum()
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
