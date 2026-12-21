//! Geometry of the original's widgets, shared by drawing ([`crate::draw`]) and pointer
//! handling ([`crate::state`]): bitmap stretch modes (`Display`), check boxes, list boxes
//! with their arrows, horizontal list boxes (value selectors), sliders, and dial needles;
//! the small animations' rules (a list's reveal, a selector's scrambled text, the ease of
//! moves, typed and counted texts) are in `widgets/motion.rs`.
//!
//! Readings and their confidence are in `notes/formats/menu-ini/README.md` ("Widgets at run time");
//! the short version:
//!
//! | `Display` | Label in the file | Drawn as |
//! |-----------|-------------------|----------|
//! | 0 | No stretch | 1:1 from the crop origin, item size (Likely) |
//! | 1 | Centered | the crop 1:1 (canvas pixels), centred in the item, cut to it (Likely) |
//! | 2 | Linear | the crop stretched over the item |
//! | 3 | Middle | three-slice along the long axis: both halves 1:1, the centre texel line stretched (Likely); a crop `u,v,1,1` from an inner origin is drawn as 0 (the sonar man's order buttons) |
//! | 4 | All directions | nine-slice: the four quadrants 1:1, the centre row and column stretched (Likely) |
//! | 5 | Linear&rotation | stretched, then turned about the item centre by a value (needles, knobs; Likely) |

use opensh_formats::ini::{parse_f64, split_list};
use opensh_formats::menu::{Item, ItemKind};

use crate::tree::Rect;

mod motion;
pub use motion::*;

/// The `Display` stretch mode of a bitmap.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Display {
    /// 0: texels 1:1 from the crop origin.
    NoStretch,
    /// 1: the crop 1:1, centred.
    Centered,
    /// 2: plain stretch (also the default when the key is missing).
    Linear,
    /// 3: three-slice along the long axis.
    Middle,
    /// 4: nine-slice.
    AllDirections,
    /// 5: stretch and rotate by the item's angle.
    Rotation,
}

impl Display {
    /// The mode of an item (`Display=` value; missing or unknown → [`Display::Linear`]).
    pub fn of(item: &Item) -> Display {
        match item.display {
            Some(0) => Display::NoStretch,
            Some(1) => Display::Centered,
            Some(3) => Display::Middle,
            Some(4) => Display::AllDirections,
            Some(5) => Display::Rotation,
            _ => Display::Linear,
        }
    }
}

/// One piece of a sliced bitmap: source texels → screen rectangle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Slice {
    /// Source in texels.
    pub src: Rect,
    /// Destination on screen.
    pub dst: Rect,
}

/// Splits one axis for slicing: (source start, source size, destination start, size)
/// for up to three parts. `s0..s0+sw` is the source span, `d0..d0+dw` the screen span,
/// `scale` canvas → screen. The two halves stay 1:1 (scaled with the canvas); the texel
/// line at the centre is stretched over what is left. When the destination is smaller
/// than the source the whole span is simply scaled.
fn axis_slices(s0: f32, sw: f32, d0: f32, dw: f32, scale: f32) -> Vec<(f32, f32, f32, f32)> {
    let full = sw * scale;
    if sw < 3.0 || dw <= full + 0.5 {
        return vec![(s0, sw, d0, dw)];
    }
    let lo = (sw * 0.5).floor();
    let hi = sw - lo - 1.0;
    let (dlo, dhi) = (lo * scale, hi * scale);
    vec![
        (s0, lo, d0, dlo),
        (s0 + lo, 1.0, d0 + dlo, dw - dlo - dhi),
        (s0 + lo + 1.0, hi, d0 + dw - dhi, dhi),
    ]
}

/// Nine-slice (`Display=4`): `src` (texels, positive size) over `dst` at `scale`.
pub fn nine_slice(src: Rect, dst: Rect, scale: f32) -> Vec<Slice> {
    let xs = axis_slices(src.x, src.w, dst.x, dst.w, scale);
    let ys = axis_slices(src.y, src.h, dst.y, dst.h, scale);
    let mut out = Vec::with_capacity(9);
    for &(sy, sh, dy, dh) in &ys {
        for &(sx, sw, dx, dw) in &xs {
            if dw > 0.0 && dh > 0.0 {
                out.push(Slice {
                    src: Rect::new(sx, sy, sw, sh),
                    dst: Rect::new(dx, dy, dw, dh),
                });
            }
        }
    }
    out
}

/// Three-slice (`Display=3`) along the long axis of `dst`; the short axis is stretched.
/// The halves keep the source's aspect at the destination's short size (a 32x16 track end
/// on a 16-high slider stays round).
pub fn three_slice(src: Rect, dst: Rect) -> Vec<Slice> {
    let horizontal = dst.w >= dst.h;
    let k = if horizontal {
        dst.h / src.h.max(1e-3)
    } else {
        dst.w / src.w.max(1e-3)
    };
    let parts = if horizontal {
        axis_slices(src.x, src.w, dst.x, dst.w, k)
    } else {
        axis_slices(src.y, src.h, dst.y, dst.h, k)
    };
    parts
        .into_iter()
        .filter(|p| p.3 > 0.0)
        .map(|(s0, sw, d0, dw)| {
            if horizontal {
                Slice {
                    src: Rect::new(s0, src.y, sw, src.h),
                    dst: Rect::new(d0, dst.y, dw, dst.h),
                }
            } else {
                Slice {
                    src: Rect::new(src.x, s0, src.w, sw),
                    dst: Rect::new(dst.x, d0, dst.w, dw),
                }
            }
        })
        .collect()
}

/// `Display=1`: the crop at 1:1 (times `scale`) centred in `dst`, cut to it.
pub fn centered(src: Rect, dst: Rect, scale: f32) -> Option<Slice> {
    let (w, h) = (src.w.abs() * scale, src.h.abs() * scale);
    let full = Rect::new(dst.x + (dst.w - w) * 0.5, dst.y + (dst.h - h) * 0.5, w, h);
    let shown = full.intersect(&dst)?;
    // The same fraction of the source.
    let fx0 = (shown.x - full.x) / w;
    let fy0 = (shown.y - full.y) / h;
    let fx1 = (shown.right() - full.x) / w;
    let fy1 = (shown.bottom() - full.y) / h;
    Some(Slice {
        src: Rect::new(
            src.x + fx0 * src.w,
            src.y + fy0 * src.h,
            (fx1 - fx0) * src.w,
            (fy1 - fy0) * src.h,
        ),
        dst: shown,
    })
}

/// A number key of an item (first value of a list), e.g. `VisibleItems`.
pub fn key_f32(item: &Item, key: &str) -> Option<f32> {
    item.get(key)
        .and_then(|v| split_list(v).first().copied().and_then(parse_f64))
        .map(|v| v as f32)
}

/// Check box parts: the box and the label area.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CheckBoxLayout {
    /// The box bitmap (the whole item when `CheckBoxWidth` is 0 or missing).
    pub check: Rect,
    /// The label.
    pub label: Rect,
}

/// Check box layout. `CheckBoxWidth` (canvas px) is the square box at the left; the label
/// follows to its right (`TextPosFlags=2`, the common case; 1 puts the box at the right,
/// our reading, Unknown); `TextOffsetY` moves the label down from the top when the text is
/// top-aligned (Likely: 8 on 32-high items centres a 16-px face). A `CheckBoxWidth` as
/// wide as the item makes the whole item the box (GWX's two switches over the HUD strip,
/// `Dials switch` 910x198 and `Icons switch` 942x130, whose pictures are the strip's dial
/// faces and icon plate: the observer's side-by-side screenshot with GWX, 2026-12-12).
pub fn check_box(item: &Item, rect: Rect, scale: f32) -> CheckBoxLayout {
    let cbw = key_f32(item, "CheckBoxWidth").unwrap_or(0.0);
    let offset = key_f32(item, "TextOffsetY").unwrap_or(0.0) * scale;
    let top_aligned = item.text_flags.unwrap_or(0) & 0xC == 0;
    let dy = if top_aligned { offset } else { 0.0 };
    if cbw <= 1.0 || cbw * scale >= rect.w - 0.5 {
        return CheckBoxLayout {
            check: rect,
            label: Rect::new(rect.x, rect.y + dy, rect.w, rect.h - dy),
        };
    }
    let bw = (cbw * scale).min(rect.w).min(rect.h);
    let bh = bw;
    let by = rect.y + (rect.h - bh) * 0.5;
    let gap = 4.0 * scale;
    if item.text_pos_flags == Some(1) {
        CheckBoxLayout {
            check: Rect::new(rect.right() - bw, by, bw, bh),
            label: Rect::new(rect.x, rect.y + dy, rect.w - bw - gap, rect.h - dy),
        }
    } else {
        CheckBoxLayout {
            check: Rect::new(rect.x, by, bw, bh),
            label: Rect::new(
                rect.x + bw + gap,
                rect.y + dy,
                (rect.w - bw - gap).max(0.0),
                rect.h - dy,
            ),
        }
    }
}

/// List box parts.
#[derive(Debug, Clone, PartialEq)]
pub struct ListLayout {
    /// Visible row rectangles, top to bottom.
    pub rows: Vec<Rect>,
    /// The scroll-up (or previous) arrow, if the item has arrow bitmaps.
    pub prev: Option<Rect>,
    /// The scroll-down (or next) arrow.
    pub next: Option<Rect>,
    /// The value area of a horizontal list box (between its arrows).
    pub body: Rect,
}

/// Arrow size of vertical list boxes in canvas pixels (the `vtarrow` bitmaps are 32x16).
const LIST_ARROW: (f32, f32) = (32.0, 16.0);

/// Layout of a list box (`1037`) or horizontal list box (`1041`).
///
/// Vertical lists show `VisibleItems` rows of equal height over the item; the arrows
/// (material slots 8/9 up, 10/11 down; Likely) sit at the right edge, up at the top and
/// down at the bottom (observed single-mission lists), and the rows leave room for them.
/// Horizontal lists (value selectors) show one value between a left arrow (slots 8/9)
/// and a right arrow (10/11), each a square of the item's height (observed options page).
pub fn list(item: &Item, rect: Rect, scale: f32) -> ListLayout {
    let has = |i: usize| item.materials.get(i).is_some_and(Option::is_some);
    let arrows = has(8) || has(10);
    if item.kind == ItemKind::HorizListBox {
        let a = rect.h.min(rect.w / 3.0);
        let (prev, next) = if arrows {
            (
                Some(Rect::new(rect.x, rect.y, a, rect.h)),
                Some(Rect::new(rect.right() - a, rect.y, a, rect.h)),
            )
        } else {
            (None, None)
        };
        let inset = if arrows { a } else { 0.0 };
        let body = Rect::new(rect.x + inset, rect.y, rect.w - 2.0 * inset, rect.h);
        return ListLayout {
            rows: vec![body],
            prev,
            next,
            body,
        };
    }
    let n = key_f32(item, "VisibleItems").unwrap_or(1.0).max(1.0) as usize;
    let (aw, ah) = (
        (LIST_ARROW.0 * scale).min(rect.w / 3.0),
        (LIST_ARROW.1 * scale).min(rect.h / 2.0),
    );
    let rows_w = if arrows { rect.w - aw } else { rect.w };
    let rh = rect.h / n as f32;
    ListLayout {
        rows: (0..n)
            .map(|i| Rect::new(rect.x, rect.y + i as f32 * rh, rows_w, rh))
            .collect(),
        prev: arrows.then(|| Rect::new(rect.right() - aw, rect.y, aw, ah)),
        next: arrows.then(|| Rect::new(rect.right() - aw, rect.bottom() - ah, aw, ah)),
        body: Rect::new(rect.x, rect.y, rows_w, rect.h),
    }
}

/// Slider parts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SliderLayout {
    /// The track.
    pub track: Rect,
    /// The thumb at the current value.
    pub thumb: Rect,
    /// The span the thumb centre travels (for pointer → value).
    pub travel: (f32, f32),
    /// True for vertical sliders (`Vertical=true`).
    pub vertical: bool,
}

/// Slider layout for a value fraction `f` (0..1): the thumb (slots 4..7, a square of the
/// track's short side) travels inside the track (slots 0..3, three-slice). Likely.
pub fn slider(item: &Item, rect: Rect, f: f32) -> SliderLayout {
    let vertical = item
        .get("Vertical")
        .and_then(opensh_formats::ini::parse_bool)
        .unwrap_or(false);
    let f = f.clamp(0.0, 1.0);
    if vertical {
        let t = rect.w;
        let (a, b) = (rect.bottom() - t * 0.5, rect.y + t * 0.5);
        let c = a + (b - a) * f;
        SliderLayout {
            track: rect,
            thumb: Rect::new(rect.x, c - t * 0.5, t, t),
            travel: (a, b),
            vertical,
        }
    } else {
        let t = rect.h;
        let (a, b) = (rect.x + t * 0.5, rect.right() - t * 0.5);
        let c = a + (b - a) * f;
        SliderLayout {
            track: rect,
            thumb: Rect::new(c - t * 0.5, rect.y, t, t),
            travel: (a, b),
            vertical,
        }
    }
}

impl SliderLayout {
    /// The value fraction at a pointer position.
    pub fn fraction_at(&self, x: f32, y: f32) -> f32 {
        let p = if self.vertical { y } else { x };
        let (a, b) = self.travel;
        if (b - a).abs() < 1e-3 {
            return 0.0;
        }
        ((p - a) / (b - a)).clamp(0.0, 1.0)
    }
}

/// The step count of a slider (`SliderNumSteps`, at least 1) and its value in the file
/// (`SliderValue`).
pub fn slider_steps(item: &Item) -> (u32, u32) {
    let steps = key_f32(item, "SliderNumSteps").unwrap_or(100.0).max(1.0) as u32;
    let value = key_f32(item, "SliderValue").unwrap_or(0.0).max(0.0) as u32;
    (steps, value.min(steps))
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_formats::menu::MenuLayout;

    fn item(body: &str) -> Item {
        let text = format!("[G0A I1]\r\nItemID=0xA000001\r\n{body}");
        MenuLayout::parse(text.as_bytes()).items.remove(0)
    }

    #[test]
    fn nine_slice_keeps_corners() {
        // 4x4 frame on a 40x42 item at scale 2: corners 2x2 texels -> 4x4 px.
        let s = nine_slice(
            Rect::new(0.0, 0.0, 4.0, 4.0),
            Rect::new(10.0, 10.0, 80.0, 84.0),
            2.0,
        );
        assert_eq!(s.len(), 9);
        assert_eq!(s[0].dst, Rect::new(10.0, 10.0, 4.0, 4.0));
        assert_eq!(s[1].src, Rect::new(2.0, 0.0, 1.0, 2.0));
        assert_eq!(s[1].dst.w, 80.0 - 4.0 - 2.0);
        assert_eq!(s[8].dst.right(), 90.0);
        assert_eq!(s[8].dst.bottom(), 94.0);
        // Smaller than the source: one stretched piece.
        assert_eq!(
            nine_slice(
                Rect::new(0.0, 0.0, 16.0, 16.0),
                Rect::new(0.0, 0.0, 8.0, 8.0),
                1.0
            )
            .len(),
            1
        );
    }

    #[test]
    fn three_slice_follows_the_long_axis() {
        let s = three_slice(
            Rect::new(0.0, 0.0, 32.0, 16.0),
            Rect::new(0.0, 0.0, 300.0, 16.0),
        );
        assert_eq!(s.len(), 3);
        assert_eq!(s[0].dst.w, 16.0);
        assert_eq!(s[2].dst.right(), 300.0);
        assert_eq!(s[1].src.w, 1.0);
        let v = three_slice(
            Rect::new(0.0, 0.0, 16.0, 32.0),
            Rect::new(0.0, 0.0, 16.0, 200.0),
        );
        assert_eq!(v[2].dst.bottom(), 200.0);
    }

    #[test]
    fn centred_crop_is_cut_to_the_item() {
        let s = centered(
            Rect::new(0.0, 0.0, 64.0, 64.0),
            Rect::new(0.0, 0.0, 83.0, 45.0),
            1.0,
        )
        .unwrap();
        assert_eq!(s.dst, Rect::new(9.5, 0.0, 64.0, 45.0));
        assert!((s.src.y - 9.5).abs() < 1e-4 && (s.src.h - 45.0).abs() < 1e-4);
    }

    #[test]
    fn list_and_check_box_layouts() {
        let lb =
            item("Type=1037\r\nMaterials=12\r\nMat 8=a.tga\r\nMat 10=b.tga\r\nVisibleItems=3\r\n");
        let l = list(&lb, Rect::new(0.0, 0.0, 300.0, 105.0), 1.0);
        assert_eq!(l.rows.len(), 3);
        assert_eq!(l.rows[1], Rect::new(0.0, 35.0, 268.0, 35.0));
        assert_eq!(l.next.unwrap(), Rect::new(268.0, 89.0, 32.0, 16.0));
        let hl = item("Type=1041\r\nMaterials=12\r\nMat 8=a.tga\r\nMat 10=b.tga\r\n");
        let l = list(&hl, Rect::new(0.0, 0.0, 350.0, 32.0), 1.0);
        assert_eq!(l.body, Rect::new(32.0, 0.0, 286.0, 32.0));
        let cb =
            item("Type=1033\r\nCheckBoxWidth=32\r\nTextPosFlags=0x2\r\nTextOffsetY=8,8,8,8\r\n");
        let c = check_box(&cb, Rect::new(0.0, 0.0, 600.0, 64.0), 2.0);
        assert_eq!(c.check, Rect::new(0.0, 0.0, 64.0, 64.0));
        assert_eq!(c.label.x, 72.0);
        assert_eq!(c.label.y, 16.0);
        // A box as wide as the item (a picture switch) covers the whole item.
        let wide = item("Type=1033\r\nCheckBoxWidth=910\r\n");
        let r = Rect::new(10.0, 20.0, 455.0, 99.0);
        assert_eq!(check_box(&wide, r, 0.5).check, r);
    }

    #[test]
    fn slider_maps_both_ways() {
        let s = item("Type=1034\r\nSliderValue=100\r\nSliderNumSteps=100\r\nVertical=false\r\n");
        assert_eq!(slider_steps(&s), (100, 100));
        let l = slider(&s, Rect::new(0.0, 0.0, 300.0, 16.0), 1.0);
        assert_eq!(l.thumb, Rect::new(284.0, 0.0, 16.0, 16.0));
        assert!((l.fraction_at(150.0, 0.0) - 0.5).abs() < 1e-4);
        assert_eq!(l.fraction_at(-50.0, 0.0), 0.0);
    }
}
