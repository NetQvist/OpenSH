//! The periscope pages' up/down lever, sliding cover and stock reticle.
//!
//! - **Lever** (`Periscope move`, the tooltip area, and `Periscope btn`, the handle with
//!   three frames: 0 level, 1 tipped up, 2 tipped down): held on the upper half it raises
//!   the periscope for as long as it is held, on the lower half it lowers it; let go, the
//!   handle springs back level and the periscope stops where it is. A click does nothing.
//! - **Cover** (`Cover`: `Top cover`, a black sheet fading out upwards from `Fade.tga`, over
//!   `Bottom cover`, solid black, which covers the view at rest): slid down off the view by
//!   [`HudModel::periscope_cover`], so the view opens from the top with a soft edge while
//!   the periscope leaves its well and darkens from the bottom up when it goes back. It is
//!   drawn first on its page, under the frame art, whatever its place in the layout.
//! - **Reticle** (stock pages on `Periscope.tga`; the layout carries only its `10` labels in
//!   `Marking lines`): the engine draws a cross-hair and two rulers in dark ink over the view
//!   and over the cover, fitted to the observation in layout pixels ([`fit`]).

use opensh_formats::menu::ItemId;

use super::find;
use super::model::HudModel;
use crate::Ui;
use crate::draw::DrawCmd;
use crate::state::{Placed, UiState};
use crate::tree::{NodeIndex, Rect, UiTree};

/// The lever's direction for a press at screen height `y` on the lever item `rect`: 1 on
/// the upper half (raise), -1 on the lower half (lower).
pub(crate) fn lever_direction(rect: Rect, y: f32) -> i8 {
    if y < rect.y + rect.h * 0.5 { 1 } else { -1 }
}

/// The lever handle's frame (`BmpState` slot) for a lever state (1 up, -1 down, 0 rest).
pub(crate) fn lever_frame(lever: i8) -> usize {
    match lever.signum() {
        1 => 1,
        -1 => 2,
        _ => 0,
    }
}

/// One piece of the cover: its item, rest rectangle (canvas pixels, top-down) and picture.
#[derive(Debug, Clone)]
struct CoverPiece {
    id: ItemId,
    rect: Rect,
    path: String,
    crop: [f32; 4],
}

/// The periscope page's sliding cover.
#[derive(Debug, Clone)]
pub(crate) struct ScopeCover {
    group: ItemId,
    /// The group's node, drawn under the page's frame ([`ScopeCover::update`]).
    node: NodeIndex,
    /// Top to bottom.
    pieces: Vec<CoverPiece>,
    /// Where the cover shows: from the top piece's top to the lowest piece's bottom at
    /// rest (the pieces slide out at its bottom). GWX's fade overlaps its black sheet and
    /// shades the lens top above it; stock's lies above the lens, under the frame.
    window: Rect,
}

/// What of a piece shows with the cover slid down by `shift` pixels, clipped to `window`:
/// the visible rectangle and the matching crop of its picture.
fn slid_piece(rect: Rect, crop: [f32; 4], shift: f32, window: Rect) -> Option<(Rect, [f32; 4])> {
    let top = (rect.y + shift).max(window.y);
    let bottom = (rect.bottom() + shift).min(window.bottom());
    if bottom - top < 0.5 || rect.h <= 0.0 {
        return None;
    }
    let f0 = (top - rect.y - shift) / rect.h;
    let f1 = (bottom - rect.y - shift) / rect.h;
    Some((
        Rect::new(rect.x, top, rect.w, bottom - top),
        [
            crop[0],
            crop[1] + crop[3] * f0,
            crop[2],
            crop[3] * (f1 - f0),
        ],
    ))
}

impl ScopeCover {
    /// The page's `Cover` group with its pictured pieces; `None` without one.
    pub(crate) fn bind(tree: &UiTree, page: NodeIndex) -> Option<ScopeCover> {
        let group = find::node(tree, page, "Cover")?;
        let mut pieces: Vec<CoverPiece> = find::children(tree, group)
            .into_iter()
            .filter_map(|(n, id, _)| {
                let item = &tree.layout.items[n];
                let mat = item.materials.first()?.as_ref()?;
                Some(CoverPiece {
                    id,
                    rect: tree.nodes[n].rect?,
                    path: mat.path.clone(),
                    crop: mat.crop.unwrap_or([0.0, 0.0, 1.0, 1.0]),
                })
            })
            .collect();
        pieces.sort_by(|a, b| a.rect.y.total_cmp(&b.rect.y));
        let (top, low) = (pieces.first()?.rect, pieces.last()?.rect);
        let window = Rect::new(low.x, top.y, low.w, low.bottom() - top.y);
        Some(ScopeCover {
            group: tree.layout.items[group].id,
            node: group,
            pieces,
            window,
        })
    }

    /// Slides the cover off the view by `open` (0 closed ..= 1 gone), or shows it whole or
    /// not at all by `covered` when the game gives no share.
    ///
    /// The cover is the closed view, so it lies under the page's frame art, which shows it
    /// only through its opening: stock and OAE list `Cover` first on their periscope pages,
    /// GWX lists it after the panel with sheets 1500 px wide that reach under the torpedo
    /// panel (drawn in list order they blacked out the panel and the frame around the lens).
    pub(crate) fn update(&self, state: &mut UiState, model: &HudModel) {
        state.lower(self.node);
        let Some(open) = model.periscope_cover else {
            state.set_visible(self.group, !model.periscope_raised);
            for p in &self.pieces {
                state.set_visible(p.id, true);
                state.set_canvas_rect(p.id, None);
                state.set_image(p.id, None);
                state.set_image_crop(p.id, None);
            }
            return;
        };
        let open = open.clamp(0.0, 1.0);
        state.set_visible(self.group, open < 1.0);
        let travel: f32 = self.pieces.iter().map(|p| p.rect.h).sum();
        for p in &self.pieces {
            match slid_piece(p.rect, p.crop, open * travel, self.window) {
                Some((rect, crop)) => {
                    state.set_visible(p.id, true);
                    state.set_canvas_rect(p.id, Some(rect));
                    state.set_image(p.id, Some(p.path.clone()));
                    state.set_image_crop(p.id, Some(crop));
                }
                None => state.set_visible(p.id, false),
            }
        }
    }

    /// The cover's pieces (to find their draw commands).
    fn pieces(&self) -> impl Iterator<Item = ItemId> + '_ {
        self.pieces.iter().map(|p| p.id)
    }
}

/// The stock periscope reticle in layout pixels (1024 × 768), fitted to the observation
/// (an agent playing the original stock game, 2026-12-13, the attack periscope at 1.5×):
/// a cross-hair through the lens centre (x 362, y 340), a horizontal ruler at y 122 with
/// ticks downwards every 14.3 px (the `10` labels at ±10 ticks), long (10 px) every tenth,
/// short (6 px) else, ticks from −11 to +11; a vertical ruler at x 144 with ticks to the
/// right, −10 to +10 about the centre row; dark ink, about 70 % over the water (17,24,30
/// over 57,82,94), so it vanishes over the black of the cover. Lines end at the lens
/// circle (radius about 290 px).
mod fit {
    pub const CX: f32 = 362.0;
    pub const CY: f32 = 340.0;
    pub const RULER_Y: f32 = 122.0;
    pub const RULER_X: f32 = 144.0;
    pub const STEP: f32 = 14.3;
    pub const LONG: f32 = 10.0;
    pub const SHORT: f32 = 6.0;
    pub const H_TICKS: i32 = 11;
    pub const V_TICKS: i32 = 10;
    pub const RADIUS: f32 = 290.0;
    pub const INK: [u8; 4] = [0, 0, 0, 180];
}

/// The stock periscope page's engine-drawn reticle.
#[derive(Debug, Clone)]
pub(crate) struct ScopeReticle {
    background: ItemId,
}

impl ScopeReticle {
    /// Binds the stock look only: the page's `Background` is `Periscope.tga` and the page has
    /// the reticle's labels but no reticle picture (`Reticule`, OAE).
    pub(crate) fn bind(tree: &UiTree, page: NodeIndex) -> Option<ScopeReticle> {
        let bg = find::node(tree, page, "Background")?;
        let stock = tree.layout.items[bg].materials.iter().flatten().any(|m| {
            m.path
                .to_ascii_lowercase()
                .replace('\\', "/")
                .ends_with("/periscope.tga")
        });
        let labels = find::node(tree, page, "DegHL").is_some();
        let own = find::node(tree, page, "Reticule").is_some();
        (stock && labels && !own).then(|| ScopeReticle {
            background: tree.layout.items[bg].id,
        })
    }

    /// Adds the reticle over the view and the cover (after the cover's pieces, else after
    /// the page's frame).
    pub(crate) fn overlay(
        &self,
        ui: &Ui,
        placed: &[Placed],
        cover: Option<&ScopeCover>,
        marks: super::engine_reticle::EngineReticle,
        out: &mut Vec<DrawCmd>,
    ) {
        if !marks.centre && !marks.graduations {
            return;
        }
        let place = |id: ItemId| {
            placed
                .iter()
                .rev()
                .find(|p| ui.tree.layout.items[p.node].id == id)
        };
        let Some(bg) = place(self.background) else {
            return;
        };
        let lines = reticle_lines(bg.rect.x, bg.rect.y, bg.scale, marks);
        let same = |a: &Rect, b: &Rect| {
            (a.x - b.x).abs() < 1.0 && (a.y - b.y).abs() < 1.0 && (a.w - b.w).abs() < 1.0
        };
        let mut rects: Vec<Rect> = vec![bg.rect];
        if let Some(c) = cover {
            rects.extend(c.pieces().filter_map(|id| place(id).map(|p| p.rect)));
        }
        let at = out
            .iter()
            .rposition(
                |c| matches!(c, DrawCmd::Image { dst, .. } if rects.iter().any(|r| same(dst, r))),
            )
            .map_or(out.len(), |i| i + 1);
        out.splice(
            at..at,
            lines.into_iter().map(|dst| DrawCmd::Fill {
                dst,
                color: fit::INK,
            }),
        );
    }
}

/// The reticle's strokes in screen pixels for a page placed at `(x0, y0)` with scale `k`:
/// the centre lines with `marks.centre`, the rulers and their ticks with
/// `marks.graduations`.
pub(crate) fn reticle_lines(
    x0: f32,
    y0: f32,
    k: f32,
    marks: super::engine_reticle::EngineReticle,
) -> Vec<Rect> {
    use fit::*;
    let t = k.max(1.0).round();
    let at = |x: f32, y: f32| (x0 + x * k, y0 + y * k);
    // Half the chord of the lens circle at a distance `d` (layout px) from its centre.
    let half = |d: f32| (RADIUS * RADIUS - d * d).max(0.0).sqrt();
    let mut out = Vec::new();
    let mut hline = |y: f32, x_from: f32, x_to: f32| {
        let (a, ya) = at(x_from, y);
        let (b, _) = at(x_to, y);
        if b > a {
            out.push(Rect::new(a, ya, b - a, t));
        }
    };
    // The horizontal centre line and the ruler, each across the lens.
    let rows = [(CY, marks.centre), (RULER_Y, marks.graduations)];
    for (y, _) in rows.into_iter().filter(|r| r.1) {
        let h = half(y - CY);
        hline(y, CX - h, CX + h);
    }
    let mut vline = |x: f32, y_from: f32, y_to: f32| {
        let (xa, a) = at(x, y_from);
        let (_, b) = at(x, y_to);
        if b > a {
            out.push(Rect::new(xa, a, t, b - a));
        }
    };
    let columns = [(CX, marks.centre), (RULER_X, marks.graduations)];
    for (x, _) in columns.into_iter().filter(|c| c.1) {
        let h = half(x - CX);
        vline(x, CY - h, CY + h);
    }
    if !marks.graduations {
        return out;
    }
    // Ticks: down from the horizontal ruler, right of the vertical one; long every tenth.
    for i in -H_TICKS..=H_TICKS {
        let len = if i % 10 == 0 { LONG } else { SHORT };
        let (x, y) = at(CX + i as f32 * STEP, RULER_Y);
        out.push(Rect::new(x, y, t, len * k));
    }
    for i in -V_TICKS..=V_TICKS {
        let len = if i % 10 == 0 { LONG } else { SHORT };
        let (x, y) = at(RULER_X, CY + i as f32 * STEP);
        out.push(Rect::new(x, y, len * k, t));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lever_halves_raise_and_lower() {
        let r = Rect::new(10.0, 100.0, 60.0, 80.0);
        assert_eq!(lever_direction(r, 100.0), 1);
        assert_eq!(lever_direction(r, 139.0), 1);
        assert_eq!(lever_direction(r, 140.0), -1);
        assert_eq!(lever_direction(r, 179.0), -1);
        assert_eq!(lever_frame(1), 1);
        assert_eq!(lever_frame(-1), 2);
        assert_eq!(lever_frame(0), 0);
    }

    #[test]
    fn cover_slides_off_from_the_top() {
        // The stock pieces: a 295 px fade above a 590 px black sheet over the view.
        let window = Rect::new(65.0, 340.0, 590.0, 590.0);
        let fade = Rect::new(65.0, 45.0, 590.0, 295.0);
        let crop = [0.0, 0.125, 1.0, 0.625];
        // Closed: the fade lies above the view, the black sheet covers it.
        assert!(slid_piece(fade, crop, 0.0, window).is_none());
        let (r, c) = slid_piece(window, [0.0, 0.75, 1.0, 0.125], 0.0, window).unwrap();
        assert_eq!(r, window);
        assert_eq!(c, [0.0, 0.75, 1.0, 0.125]);
        // A third of the way: the fade's lower part shows at the top of the view.
        let (r, c) = slid_piece(fade, crop, 295.0 * 0.5, window).unwrap();
        assert_eq!((r.y, r.h), (340.0, 147.5));
        assert!((c[1] - (0.125 + 0.3125)).abs() < 1e-6 && (c[3] - 0.3125).abs() < 1e-6);
        // All the way: nothing left in the view.
        assert!(slid_piece(fade, crop, 885.0, window).is_none());
        assert!(slid_piece(window, crop, 885.0, window).is_none());
    }

    #[test]
    fn reticle_fits_the_observed_lines() {
        use crate::hud::engine_reticle::EngineReticle;
        let lines = reticle_lines(0.0, 0.0, 1.0, EngineReticle::ALL);
        let has = |x: f32, y: f32| lines.iter().any(|r| r.contains(x, y));
        // Centre lines and rulers where the observation has them.
        assert!(has(362.0, 200.0) && has(200.0, 340.0));
        assert!(has(300.0, 122.0) && has(144.0, 300.0));
        // Long ticks at ±10 (the labels), short ones between.
        assert!(has(362.0 - 143.0, 131.0) && has(362.0 + 143.0, 131.0));
        assert!(has(362.0 - 14.3, 127.0) && !has(362.0 - 14.3, 130.0));
        assert!(has(153.0, 340.0 - 143.0) && !has(153.0, 340.0 - 14.3));
        // Nothing outside the lens circle.
        assert!(!has(362.0, 40.0) && !has(60.0, 340.0));
        // The profile's parts: the centre lines alone, the rulers and ticks alone, none.
        let only = |marks: EngineReticle| {
            let lines = reticle_lines(0.0, 0.0, 1.0, marks);
            let has = |x: f32, y: f32| lines.iter().any(|r| r.contains(x, y));
            (
                has(362.0, 200.0),
                has(300.0, 122.0),
                has(362.0 - 143.0, 131.0),
            )
        };
        let centre = EngineReticle {
            centre: true,
            ..EngineReticle::NONE
        };
        let graduations = EngineReticle {
            graduations: true,
            ..EngineReticle::NONE
        };
        assert_eq!(only(centre), (true, false, false));
        assert_eq!(only(graduations), (false, true, true));
        assert!(reticle_lines(0.0, 0.0, 1.0, EngineReticle::NONE).is_empty());
    }
}
