//! The debug overlays of the units (`documentation/game/debug.md`): a label above every
//! unit within range in the 3D views, a line to where it steers, and the unit list (one
//! line each, nearest first), drawn with the overlay canvas in the debug panel's style.
//! The text is `opensh_player::unit_debug`'s; the states are the simulation's read-only
//! [`DebugView`]. Presentation only: the camera chooses what is shown, nothing here feeds
//! back into the game.

use glam::{DVec3, Mat4, Vec4};
use opensh_player::unit_debug::{Detail, flat_range, lines, list_line, range_text};
use opensh_render::Camera;
use opensh_render::overlay::{GLYPH, OverlayCanvas};
use opensh_sim::debug_view::{DebugView, Detection, UnitDebug};
use opensh_sim::state::Side;
use opensh_sim::{Snapshot, UnitId, UnitKind};

/// The labels' background.
const BACK: [u8; 4] = [0, 0, 0, 170];
/// Pixels between a label's bottom and its unit's point (at scale 1).
const GAP: i32 = 6;
/// Times a label moves up above one it would cover before it fades instead.
const STACK_TRIES: usize = 4;
/// The opacity of a label that found no free place.
const FADED: f32 = 0.35;

/// World → window pixels for one frame's camera.
#[derive(Debug, Clone, Copy)]
pub struct Projector {
    clip: Mat4,
    origin: DVec3,
    size: (f32, f32),
}

impl Projector {
    /// The projector of `camera` (placed relative to the render `origin`) in a window of
    /// `size` pixels.
    pub fn new(camera: &Camera, origin: DVec3, size: (u32, u32)) -> Self {
        let (w, h) = (size.0.max(1) as f32, size.1.max(1) as f32);
        Self {
            clip: camera.view_projection(w / h),
            origin,
            size: (w, h),
        }
    }

    /// Window pixels of mission-frame point `p` (x right, y down); `None` behind the eye.
    pub fn project(&self, p: DVec3) -> Option<(f32, f32)> {
        let rel = (p - self.origin).as_vec3();
        let c = self.clip * Vec4::new(rel.x, rel.y, rel.z, 1.0);
        if c.w <= 1e-4 {
            return None;
        }
        let (x, y) = (c.x / c.w, c.y / c.w);
        Some(((x + 1.0) * 0.5 * self.size.0, (1.0 - y) * 0.5 * self.size.1))
    }

    /// The window size.
    pub fn size(&self) -> (f32, f32) {
        self.size
    }
}

/// One unit to label.
#[derive(Debug, Clone, PartialEq)]
pub struct LabelUnit {
    /// The unit.
    pub id: UnitId,
    /// The point above it the label stands on (mission frame).
    pub anchor: DVec3,
    /// Where it steers for (a line is drawn to it).
    pub goal: Option<DVec3>,
    /// Range from the eye (m): nearest first.
    pub range: f64,
    /// The label's text.
    pub lines: Vec<String>,
    /// Text colour (by side, warmer as it has the player's boat).
    pub color: [u8; 4],
}

/// A label placed on screen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlacedLabel {
    /// Index into the units given.
    pub index: usize,
    /// Its rectangle (x, y, w, h; window pixels).
    pub rect: (i32, i32, i32, i32),
    /// The unit's point on screen.
    pub point: (f32, f32),
    /// Opacity 0..1 (faded when it found no free place).
    pub alpha: f32,
}

/// What the overlays take from the game.
pub struct UnitInput<'a> {
    /// The newest snapshot (names, classes, sides from the data).
    pub snap: &'a Snapshot,
    /// The simulation's debug view.
    pub view: &'a DebugView,
    /// Where each unit is shown now (interpolated poses; else the snapshot's).
    pub position_of: &'a dyn Fn(UnitId) -> Option<DVec3>,
    /// The point ranges are measured from.
    pub from: DVec3,
    /// Units farther than this are left out (m).
    pub range: f64,
}

impl std::fmt::Debug for UnitInput<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UnitInput")
            .field("tick", &self.snap.tick)
            .field("from", &self.from)
            .field("range", &self.range)
            .finish_non_exhaustive()
    }
}

/// A unit's name and id for another's line.
pub fn name_of(snap: &Snapshot, id: UnitId) -> String {
    snap.unit(id)
        .map_or_else(|| format!("#{}", id.0), |u| format!("{} #{}", u.name, id.0))
}

/// The text colour of a unit: its side's, orange to red as it has the player's boat.
pub fn color_of(side: Side, d: Option<&UnitDebug>) -> [u8; 4] {
    match d.and_then(|d| d.player) {
        Some(Detection::Tracking) => return [255, 90, 80, 255],
        Some(Detection::Aware) => return [255, 160, 60, 255],
        Some(Detection::Suspicious) => return [255, 230, 110, 255],
        _ => {}
    }
    match side {
        Side::Axis => [150, 230, 150, 255],
        Side::Allies => [170, 200, 255, 255],
        Side::Neutral => [220, 220, 220, 255],
    }
}

/// The labels' text scale for a window `height` high: the 8-pixel font doubled only from
/// 1440 lines (the labels are many; the list doubles from 1000 like the debug panel).
pub fn label_scale(height: u32) -> u32 {
    if height >= 1440 { 2 } else { 1 }
}

/// The units within range of `input.from` with their label text at `detail`, nearest
/// first. Spent torpedoes and units gone are left out; the player's own boat is labelled.
pub fn label_units(input: &UnitInput<'_>, detail: Detail) -> Vec<LabelUnit> {
    let snap = input.snap;
    let name = |id: UnitId| name_of(snap, id);
    let mut out: Vec<LabelUnit> = snap
        .units
        .iter()
        .filter(|u| u.alive || u.loss.is_some())
        .filter_map(|u| {
            let at = (input.position_of)(u.id).unwrap_or(u.position);
            let range = (at - input.from).length();
            if range > input.range {
                return None;
            }
            let d = input.view.unit(u.id);
            let lift = match u.kind {
                UnitKind::Aircraft => 6.0,
                UnitKind::Torpedo => 2.0,
                _ => (u.length * 0.15).max(6.0),
            };
            Some(LabelUnit {
                id: u.id,
                anchor: at + DVec3::Y * lift,
                goal: d.and_then(|d| d.goal),
                range,
                lines: lines(u, d, detail, &name),
                color: color_of(u.side, d),
            })
        })
        .collect();
    out.sort_by(|a, b| a.range.total_cmp(&b.range).then(a.id.cmp(&b.id)));
    out
}

fn overlaps(a: (i32, i32, i32, i32), b: (i32, i32, i32, i32)) -> bool {
    a.0 < b.0 + b.2 && b.0 < a.0 + a.2 && a.1 < b.1 + b.3 && b.1 < a.1 + a.3
}

/// The size of a label of `lines` at `scale` (w, h).
fn label_size(lines: &[String], scale: u32) -> (i32, i32) {
    let s = scale.max(1) as i32;
    let cols = lines.iter().map(|l| l.chars().count()).max().unwrap_or(0) as i32;
    let pad = 3 * s;
    (
        cols * GLYPH as i32 * s + 2 * pad,
        lines.len() as i32 * (GLYPH as i32 + 2) * s + 2 * pad,
    )
}

/// Places the labels (in the order given: nearest first) above their units: each stands
/// on its unit's point; one that would cover a label already placed moves up above it a
/// few times, then is drawn faded where it stood. Units behind the eye or off screen are
/// left out.
pub fn layout(units: &[LabelUnit], proj: &Projector, scale: u32) -> Vec<PlacedLabel> {
    let s = scale.max(1) as i32;
    let (sw, sh) = proj.size();
    let mut placed: Vec<PlacedLabel> = Vec::new();
    for (index, u) in units.iter().enumerate() {
        if u.lines.is_empty() {
            continue;
        }
        let Some(point) = proj.project(u.anchor) else {
            continue;
        };
        if point.0 < -0.5 * sw || point.0 > 1.5 * sw || point.1 < -0.5 * sh || point.1 > 1.5 * sh {
            continue;
        }
        let (w, h) = label_size(&u.lines, scale);
        let x = point.0.round() as i32 - w / 2;
        let base = (x, point.1.round() as i32 - GAP * s - h, w, h);
        let mut rect = base;
        let mut alpha = 1.0;
        for k in 0..=STACK_TRIES {
            match placed.iter().find(|p| overlaps(p.rect, rect)) {
                None => break,
                Some(_) if k == STACK_TRIES => {
                    rect = base;
                    alpha = FADED;
                }
                Some(p) => rect.1 = p.rect.1 - h - 2 * s,
            }
        }
        placed.push(PlacedLabel {
            index,
            rect,
            point,
            alpha,
        });
    }
    placed
}

fn faded(c: [u8; 4], alpha: f32) -> [u8; 4] {
    [c[0], c[1], c[2], (f32::from(c[3]) * alpha).round() as u8]
}

/// A line of single pixels from `a` to `b` (clipped by the canvas).
pub fn line(c: &mut OverlayCanvas, a: (f32, f32), b: (f32, f32), color: [u8; 4]) {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let n = dx.abs().max(dy.abs()).ceil().min(8192.0) as i32;
    if n <= 0 {
        return;
    }
    for k in 0..=n {
        let t = k as f32 / n as f32;
        c.blend(
            (a.0 + dx * t).round() as i32,
            (a.1 + dy * t).round() as i32,
            color,
        );
    }
}

/// Draws the labels placed by [`layout`]: a dashed-looking line from each unit to where
/// it steers (when both are in front of the eye), a tick from the label down to its unit,
/// then the label.
pub fn draw_labels(
    c: &mut OverlayCanvas,
    units: &[LabelUnit],
    placed: &[PlacedLabel],
    proj: &Projector,
    scale: u32,
) {
    let s = scale.max(1) as i32;
    for p in placed {
        let u = &units[p.index];
        if let Some(goal) = u.goal
            && let Some(g) = proj.project(goal)
        {
            line(c, p.point, g, faded(u.color, 0.45 * p.alpha));
            c.fill_rect(
                g.0 as i32 - s,
                g.1 as i32 - s,
                2 * s as u32,
                2 * s as u32,
                faded(u.color, 0.8 * p.alpha),
            );
        }
    }
    for p in placed {
        let u = &units[p.index];
        let (x, y, w, h) = p.rect;
        let bottom = ((x + w / 2) as f32, (y + h) as f32);
        line(c, bottom, p.point, faded(u.color, 0.7 * p.alpha));
        c.fill_rect(x, y, w as u32, h as u32, faded(BACK, p.alpha));
        let pad = 3 * s;
        let step = (GLYPH as i32 + 2) * s;
        for (k, text) in u.lines.iter().enumerate() {
            let color = if k == 0 {
                faded(u.color, p.alpha)
            } else {
                faded([225, 225, 225, 255], p.alpha)
            };
            c.text(x + pad, y + pad + k as i32 * step, text, color, scale);
        }
    }
}

/// The unit list's lines: a header and one line per unit within `range` of `from`,
/// nearest first, at most `rows`.
pub fn list_lines(input: &UnitInput<'_>, rows: usize) -> Vec<(String, [u8; 4])> {
    let snap = input.snap;
    let mut units: Vec<(f64, &opensh_sim::snapshot::UnitView)> = snap
        .units
        .iter()
        .filter(|u| u.kind != UnitKind::Torpedo || u.alive)
        .filter(|u| u.alive || u.loss.is_some())
        .map(|u| {
            let at = (input.position_of)(u.id).unwrap_or(u.position);
            (flat_range(at, input.from), u)
        })
        .filter(|(r, _)| *r <= input.range)
        .collect();
    units.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.id.cmp(&b.1.id)));
    let mut out = vec![(
        format!(
            "UNITS within {} ({}), nearest first",
            range_text(input.range),
            units.len()
        ),
        [255, 210, 90, 255],
    )];
    for (r, u) in units.iter().take(rows) {
        let d = input.view.unit(u.id);
        out.push((list_line(u, d, *r), color_of(u.side, d)));
    }
    if units.len() > rows {
        out.push((
            format!("... {} more", units.len() - rows),
            [180, 180, 180, 255],
        ));
    }
    out
}

/// Draws the unit list at (`x`, `y`) (the debug panel's style); returns its bottom.
pub fn draw_unit_list(
    c: &mut OverlayCanvas,
    lines: &[(String, [u8; 4])],
    (x, y): (i32, i32),
    scale: u32,
) -> i32 {
    let s = scale.max(1);
    let cell = (GLYPH * s) as i32;
    let line = cell + 3 * s as i32;
    let pad = 6 * s as i32;
    let cols = lines.iter().map(|l| l.0.chars().count()).max().unwrap_or(0) as i32;
    let w = (cols * cell + 2 * pad).min(c.width() as i32 - x);
    let h = lines.len() as i32 * line + 2 * pad;
    c.fill_rect(x, y, w.max(0) as u32, h.max(0) as u32, [0, 0, 0, 190]);
    for (i, (text, color)) in lines.iter().enumerate() {
        c.text(x + pad, y + pad + i as i32 * line, text, *color, s);
    }
    y + h
}

/// Draws the map reveal's banner (`opensh_map::REVEAL_BANNER`) at (`x`, `y`) in white on
/// red; returns its bottom.
pub fn draw_banner(c: &mut OverlayCanvas, (x, y): (i32, i32), scale: u32) -> i32 {
    let s = scale.max(1);
    let pad = 4 * s as i32;
    let text = opensh_map::REVEAL_BANNER;
    let w = OverlayCanvas::text_width(text, s) as i32 + 2 * pad;
    let h = (GLYPH * s) as i32 + 2 * pad;
    c.fill_rect(x, y, w as u32, h as u32, [170, 20, 20, 230]);
    c.text(x + pad, y + pad, text, [255, 255, 255, 255], s);
    y + h
}

/// Rows the list may show in a window `height` high at `scale` below `top`.
pub fn list_rows(height: u32, top: i32, scale: u32) -> usize {
    let line = ((GLYPH + 3) * scale.max(1)) as i32;
    let free = (height as i32 * 3 / 4 - top).max(0);
    (free / line - 3).clamp(3, 60) as usize
}

#[cfg(test)]
mod tests;
