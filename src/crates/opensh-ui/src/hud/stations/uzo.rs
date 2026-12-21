use super::*;

/// The UZO page's engine-drawn parts: the reticle, the scrolling bearing strip and the
/// lock mark. Observed (an agent playing the original stock game, 2026-12-12, 1024 × 768):
/// a dark reticle in the lens (a horizontal ruler at y 176 across the whole lens with ticks
/// down every 11.45 px, long every tenth; the centre line at x 388 from top to bottom; a
/// vertical ruler at x 216 with ticks to the right every 11.45 px, long every 25th from
/// y 176); the `Compass` strip in black, fading out towards its ends, centred on the aim's
/// bearing; after locking (L) a small green triangle under the crosshair. The reticle's
/// angular meaning is unobserved: it is drawn in layout pixels (fitted), like the strip.
#[derive(Debug, Default)]
pub(crate) struct UzoPage {
    pub(super) compass: Option<ItemId>,
    pub(super) background: Option<ItemId>,
}

/// UZO reticle geometry in layout pixels (1024 × 768), fitted to the observation.
pub(super) mod uzo_fit {
    pub const CX: f32 = 388.0;
    pub const RULER_Y: f32 = 176.0;
    pub const LEFT_X: f32 = 216.0;
    pub const STEP: f32 = 11.45;
    pub const LENS: (f32, f32, f32, f32) = (30.0, 120.0, 745.0, 580.0);
    pub const INK: [u8; 4] = [8, 8, 8, 235];
    pub const LOCK: [u8; 4] = [40, 190, 40, 255];
    /// The lock mark once a torpedo is running (observed: orange and pointing down after
    /// the shot; that it follows the running torpedo rather than the empty tube is *our
    /// reading*).
    pub const LOCK_FIRED: [u8; 4] = [230, 140, 30, 255];
}

impl UzoPage {
    /// Binds only the stock page's look (the `Compass` strip and the binocular picture
    /// `uzo.tga`); the mods' UZO pages bring their own reticle and scale.
    pub(super) fn bind(tree: &UiTree, page: NodeIndex) -> Option<UzoPage> {
        let background = find::node(tree, page, "Background")?;
        let stock = tree.layout.items[background]
            .materials
            .iter()
            .flatten()
            .any(|m| {
                m.path
                    .to_ascii_lowercase()
                    .replace('\\', "/")
                    .ends_with("/uzo.tga")
            });
        stock.then(|| UzoPage {
            compass: find::id(tree, page, "Compass"),
            background: Some(tree.layout.items[background].id),
        })
    }

    /// Adds the reticle under the page's frame (so the frame cuts it at the lens edge),
    /// scrolls and darkens the bearing strip, and draws the lock mark.
    pub(super) fn overlay(
        &self,
        ui: &Ui,
        placed: &[crate::state::Placed],
        model: &HudModel,
        marks: crate::hud::engine_reticle::EngineReticle,
        out: &mut Vec<DrawCmd>,
    ) {
        use uzo_fit::*;
        let place = |id: ItemId| {
            placed
                .iter()
                .rev()
                .find(|p| ui.tree.layout.items[p.node].id == id)
        };
        let Some(bg) = self.background.and_then(place) else {
            return;
        };
        let (x0, y0, k) = (bg.rect.x, bg.rect.y, bg.scale);
        let t = k.max(1.0).round();
        let px = |x: f32, y: f32, w: f32, h: f32| Rect::new(x0 + x * k, y0 + y * k, w * k, h * k);
        let mut reticle = Vec::new();
        let mut fill = |dst: Rect| reticle.push(DrawCmd::Fill { dst, color: INK });
        let (lx0, ly0, lx1, ly1) = LENS;
        if marks.graduations {
            // Horizontal ruler with ticks below, long every tenth (from the centre line).
            fill(Rect::new(
                x0 + lx0 * k,
                y0 + RULER_Y * k,
                (lx1 - lx0) * k,
                t,
            ));
            let n = ((CX - lx0) / STEP) as i32;
            for i in -n..=n {
                let x = CX + i as f32 * STEP;
                let long = i % 10 == 0;
                let r = px(x, RULER_Y, 0.0, if long { 8.0 } else { 6.0 });
                fill(Rect::new(r.x, r.y, if long { 2.0 * t } else { t }, r.h));
            }
        }
        if marks.centre {
            // Centre line, top to bottom.
            let r = px(CX, ly0, 0.0, ly1 - ly0);
            fill(Rect::new(r.x, r.y, t, r.h));
        }
        if marks.graduations {
            // Vertical ruler with ticks to the right, long every 25th from the ruler's row.
            let r = px(LEFT_X, ly0, 0.0, ly1 - ly0);
            fill(Rect::new(r.x, r.y, t, r.h));
            let m = ((ly1 - ly0) / STEP) as i32;
            for i in -m..=m {
                let y = RULER_Y + i as f32 * STEP;
                if !(ly0..=ly1).contains(&y) {
                    continue;
                }
                let long = i % 25 == 0;
                let r = px(LEFT_X, y, if long { 8.0 } else { 6.0 }, 0.0);
                fill(Rect::new(r.x, r.y, r.w, if long { 2.0 * t } else { t }));
            }
        }
        // Under the frame: before the background's picture.
        let bg_at = out.iter().position(|c| {
            matches!(c, DrawCmd::Image { dst, .. } if (dst.x - bg.rect.x).abs() < 1.0
                && (dst.y - bg.rect.y).abs() < 1.0
                && (dst.w - bg.rect.w).abs() < 1.0)
        });
        let at = bg_at.unwrap_or(out.len());
        out.splice(at..at, reticle);
        // The bearing strip: the aim's bearing at its centre, black, fading to the ends.
        if let (Some(look), Some(id)) = (model.optic_look, self.compass) {
            scroll_bearing_strip(ui, placed, id, look, StripInk::FadedBlack, out);
        }
        // Lock mark, tip at the crosshair (observed): locked, a small green triangle under
        // it pointing up; with a torpedo running, an orange one over it pointing down.
        if marks.lock && model.tdc.as_ref().is_some_and(|t| t.locked) {
            let fired = model.torpedoes_running > 0;
            let colour = if fired { LOCK_FIRED } else { LOCK };
            let (cx, cy) = (x0 + CX * k, y0 + ((ly0 + ly1) / 2.0 - 2.0) * k);
            for row in 0..7 {
                let half = (7 - row) as f32 * 0.6 * k;
                let y = if fired {
                    cy - (7 - row) as f32 * k
                } else {
                    cy + (6 - row) as f32 * k
                };
                out.push(DrawCmd::Fill {
                    dst: Rect::new(cx - half, y, 2.0 * half + t, k.max(1.0)),
                    color: colour,
                });
            }
        }
    }
}

/// How a scrolled bearing strip is inked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum StripInk {
    /// The layout's own tint (`Color`), unchanged along the strip.
    Layout,
    /// Black, fading out towards both ends (the stock UZO, observed).
    FadedBlack,
}

/// Number of pieces the faded strip is cut into (each with its own alpha).
pub(super) const STRIP_FADE_PIECES: usize = 13;

/// Replaces the layout's draw of bearing strip item `id` (a `Compass` static bitmap whose
/// texture spans 0–360° from its left edge, wrapping; all three sets) by the strip scrolled
/// so that `look` (degrees) sits at the item's centre.
pub(super) fn scroll_bearing_strip(
    ui: &Ui,
    placed: &[crate::state::Placed],
    id: ItemId,
    look: f32,
    ink: StripInk,
    out: &mut Vec<DrawCmd>,
) {
    let Some(c) = placed
        .iter()
        .rev()
        .find(|p| ui.tree.layout.items[p.node].id == id)
    else {
        return;
    };
    let found = out.iter().position(|cmd| {
        matches!(cmd, DrawCmd::Image { dst, .. } if (dst.x - c.rect.x).abs() < 1.0
            && (dst.y - c.rect.y).abs() < 1.0)
    });
    let Some(i) = found else {
        return;
    };
    let DrawCmd::Image {
        texture,
        src,
        dst,
        tint,
        clip,
    } = out[i]
    else {
        return;
    };
    let Some(tex) = ui.textures.get(texture) else {
        return;
    };
    let full = tex.levels[0].width as f32;
    let parts = match ink {
        StripInk::Layout => 1,
        StripInk::FadedBlack => STRIP_FADE_PIECES,
    };
    let strip = bearing_strip_pieces(full, src, dst, look, parts)
        .into_iter()
        .map(|(src, dst, (a, b))| DrawCmd::Image {
            texture,
            src,
            dst,
            tint: match ink {
                StripInk::Layout => tint,
                StripInk::FadedBlack => {
                    let d = ((a + b) - 1.0).abs();
                    [0, 0, 0, ((1.0 - d * d).clamp(0.0, 1.0) * 255.0) as u8]
                }
            },
            clip,
        })
        .collect::<Vec<_>>();
    out.splice(i..=i, strip);
}

/// The pieces (source texels, screen rectangle, the fractions `a..b` of the strip they
/// belong to) that draw a wrapping 360° strip of `full` texels into `dst` with `look`
/// (degrees) at the centre; `src` is the layout's window (its width is the span shown, its
/// rows are kept). The strip is cut into `parts` equal parts (for an ink that varies
/// along it), each split again where the texture wraps.
pub(super) fn bearing_strip_pieces(
    full: f32,
    src: Rect,
    dst: Rect,
    look: f32,
    parts: usize,
) -> Vec<(Rect, Rect, (f32, f32))> {
    let full = full.max(1.0);
    let sw = src.w.abs().max(1.0);
    let n = parts.max(1);
    let start = look.rem_euclid(360.0) / 360.0 * full - sw / 2.0;
    let mut pieces = Vec::new();
    for j in 0..n {
        let (a, b) = (j as f32 / n as f32, (j + 1) as f32 / n as f32);
        let mut s0 = (start + a * sw).rem_euclid(full);
        let mut left = (b - a) * sw;
        let mut x = dst.x + a * dst.w;
        while left > 0.01 {
            let piece = left.min(full - s0);
            let w = piece / sw * dst.w;
            pieces.push((
                Rect::new(s0, src.y, piece, src.h),
                Rect::new(x, dst.y, w, dst.h),
                (a, b),
            ));
            x += w;
            left -= piece;
            s0 = 0.0;
        }
    }
    pieces
}
