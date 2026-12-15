//! The navigation map's grids: the naval grid squares (`opensh_campaign::grid`,
//! `notes/content/world/naval-grid.md`), the fine net of the close zooms and the prime meridian
//! and equator.
//!
//! As observed on the original's navigation map (an agent playing the original stock game,
//! 2026-12-12; `notes/observed/ui/navigation-map.md`):
//! - Thin dark green lines, one pixel wide, in three strengths: the two-digit squares
//!   faint (about a quarter of the green), the blocks of nine (first digit) about half, the
//!   large squares' outlines solid.
//! - From `Maps.cfg` `KriegZoom` up (stock 2000; "krieg labels are separated displayed from
//!   this zoom up") the two letters stand once per large square (black) and the two-digit
//!   squares carry only their digits (grey, `45`); below it each square carries its whole
//!   name (`AN95`). Labels that do not fit their square are left out (at 10 000 m per layout
//!   pixel only the letters show).
//! - Below 50 m per layout pixel (observed: 50 shows the squares' labels, 20 the net; *the
//!   threshold between is ours*) no squares: a fine net of thin dark lines 50 layout pixels
//!   apart (`Maps.cfg` `PixPerUnit`), every fifth darker (`MinorSqrs`), which moves with the
//!   chart and keeps its spacing on screen at every zoom.
//! - The prime meridian in blue and the equator in red, translucent, at every zoom.

use glam::DVec2;
use opensh_campaign::grid::GridSquare;
use opensh_core::coords::GeoPos;

use crate::draw::{Canvas, Rgba};
use crate::font::{ChartFont, chart_text, chart_text_height, chart_text_width};
use crate::view::{MapCamera, MapFrame};

/// Grid line colour (measured: the large squares' solid outline, 40/108/80).
pub const GRID_LINE: Rgba = [40, 108, 80, 255];
/// Line strengths: two-digit squares, blocks, large squares (measured: a quarter, half and
/// all of the green over the chart).
pub const GRID_ALPHA: [f64; 3] = [0.25, 0.48, 1.0];
/// Two-digit labels (grey, as observed).
pub const GRID_LABEL: Rgba = [80, 86, 82, 190];
/// The large squares' letters (black, as observed).
pub const SQUARE_LABEL: Rgba = [10, 10, 10, 255];
/// The fine net (measured: a dark slate at 23 % for the thin lines, 54 % every fifth).
pub const NET: Rgba = [30, 40, 45, 255];
/// Fine net strengths: thin, every fifth line.
pub const NET_ALPHA: [f64; 2] = [0.23, 0.54];
/// The prime meridian (measured on the world view: a dark blue at about 50 %).
pub const MERIDIAN: Rgba = [20, 24, 160, 128];
/// The equator (measured on the world view: a dark red at about 47 %).
pub const EQUATOR: Rgba = [160, 14, 16, 120];
/// Large squares the grid table knows but the original's chart does not draw (observed at the
/// world scale: only AD..AG in the arctic row, no Black Sea squares).
pub const NOT_DRAWN: &[&str] = &["AA", "AB", "AC", "AP", "AQ", "AR", "AS", "CL", "CM"];
/// Large squares drawn as outline and letters only, without the net of two-digit squares
/// (observed: the land squares BG and BH next to AN).
pub const OUTLINE_ONLY: &[&str] = &["BG", "BH"];
/// Below this zoom (metres per layout pixel) the fine net replaces the squares (observed:
/// squares with labels at 50, the net at 20).
pub const NET_BELOW: f64 = 50.0;

/// How the grid is drawn at a zoom.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GridDetail {
    /// From `KriegZoom` up: the letters once per large square, digits per square.
    Separated,
    /// Below `KriegZoom`: each square's whole name.
    Cells,
    /// Close in: the fine net, no squares.
    Net,
}

impl GridDetail {
    /// The detail at `zoom` metres per layout pixel with `KriegZoom` `krieg`.
    pub fn at(zoom: f64, krieg: f64) -> GridDetail {
        if zoom >= krieg * 0.99 {
            GridDetail::Separated
        } else if zoom < NET_BELOW * 0.99 {
            GridDetail::Net
        } else {
            GridDetail::Cells
        }
    }
}

/// How strong a grid line is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineWeight {
    /// Between two-digit squares of one block.
    Cell = 0,
    /// Between blocks of one large square.
    Block = 1,
    /// A large square's outline.
    Square = 2,
}

/// What a label names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LabelKind {
    /// A large square's two letters.
    Square,
    /// A two-digit square (its digits or its whole name).
    Cell,
}

/// One label: its text and the plane point of its centre.
#[derive(Debug, Clone, PartialEq)]
pub struct GridLabel {
    /// Name, digits or letters.
    pub text: String,
    /// Plane point of the label's centre.
    pub at: DVec2,
    /// The square's size on the plane (metres, east × north); zero for the letters.
    pub size: DVec2,
    /// The large square the label belongs to (`AN`).
    pub square: String,
    /// What it names.
    pub kind: LabelKind,
}

/// The large square, block and square names of the place just outside `cell`'s edge
/// from `a` to `b` (degrees) compared with the cell's: how strong the edge is.
fn edge_weight(cell: &GridSquare, own: (&str, &str), a: (f64, f64), b: (f64, f64)) -> LineWeight {
    let (mx, my) = ((a.0 + b.0) * 0.5, (a.1 + b.1) * 0.5);
    let centre = cell.centre();
    let (cx, cy) = (centre.lon, centre.lat);
    // A step outward of a hundredth of the square.
    let step = 0.01 * (cell.east - cell.west).min(cell.north - cell.south);
    let (dx, dy) = (mx - cx, my - cy);
    let len = dx.hypot(dy).max(1e-12);
    let out = GeoPos::new(mx + dx / len * step, my + dy / len * step, 0.0);
    match GridSquare::name_at(out, 0) {
        Some(n) if n == own.0 => {}
        _ => return LineWeight::Square,
    }
    match GridSquare::name_at(out, 1) {
        Some(n) if n == own.1 => LineWeight::Cell,
        _ => LineWeight::Block,
    }
}

/// The grid lines (plane segments with their strength) and labels for the view `(sw, ne)`
/// (degrees) at `detail` (none for [`GridDetail::Net`]).
pub fn naval_grid(
    frame: &MapFrame,
    (gsw, gne): (GeoPos, GeoPos),
    detail: GridDetail,
) -> (Vec<(DVec2, DVec2, LineWeight)>, Vec<GridLabel>) {
    let mut lines = Vec::new();
    let mut labels = Vec::new();
    if detail == GridDetail::Net {
        return (lines, labels);
    }
    let to = |lon: f64, lat: f64| frame.plane(GeoPos::new(lon, lat, 0.0));
    for cell in GridSquare::cells_in(gsw, gne) {
        let centre = cell.centre();
        let (Some(square), Some(block)) = (
            GridSquare::name_at(centre, 0),
            GridSquare::name_at(centre, 1),
        ) else {
            continue;
        };
        if NOT_DRAWN.contains(&square.as_str()) {
            continue;
        }
        let outline_only = OUTLINE_ONLY.contains(&square.as_str());
        let (n, s, w, e) = (cell.north, cell.south, cell.west, cell.east);
        for (a, b) in [
            ((w, n), (e, n)),
            ((e, n), (e, s)),
            ((e, s), (w, s)),
            ((w, s), (w, n)),
        ] {
            let weight = edge_weight(&cell, (&square, &block), a, b);
            if outline_only && weight != LineWeight::Square {
                continue;
            }
            lines.push((to(a.0, a.1), to(b.0, b.1), weight));
        }
        if outline_only {
            continue;
        }
        let text = match detail {
            GridDetail::Separated => cell.name[square.len()..].to_string(),
            _ => cell.name.clone(),
        };
        labels.push(GridLabel {
            text,
            at: frame.plane(centre),
            size: DVec2::new(e - w, n - s) * frame.metres_per_degree(),
            square: square.clone(),
            kind: LabelKind::Cell,
        });
    }
    if detail == GridDetail::Separated {
        for (name, at) in GridSquare::squares_in(gsw, gne) {
            if NOT_DRAWN.contains(&name.as_str()) {
                continue;
            }
            labels.push(GridLabel {
                square: name.clone(),
                text: name,
                at: frame.plane(at),
                size: DVec2::ZERO,
                kind: LabelKind::Square,
            });
        }
    }
    (lines, labels)
}

/// The naval grid's line layers (one per strength), kept between redraws and left clear
/// after each, so a redraw neither allocates nor clears full-screen layers (*ours*: that
/// was most of a redraw's grid time at 2560 × 1440).
#[derive(Debug, Default)]
pub struct GridScratch {
    layers: Vec<Canvas>,
}

impl GridScratch {
    /// The three clear layers at `width` × `height`.
    fn layers(&mut self, width: u32, height: u32) -> &mut [Canvas] {
        if self.layers.len() != 3
            || self.layers[0].width() != width
            || self.layers[0].height() != height
        {
            self.layers = (0..3)
                .map(|_| Canvas::new(width, height, [0, 0, 0, 0]))
                .collect();
        }
        &mut self.layers
    }
}

/// What part of the chart the grid is drawn for: the camera, the chart's frame, the
/// screen size, the grid's detail and the screen pixels per layout pixel.
#[derive(Debug, Clone, Copy)]
pub struct GridView<'a> {
    /// The chart camera.
    pub cam: &'a MapCamera,
    /// The chart's frame (plane to and from geographic positions).
    pub frame: &'a MapFrame,
    /// The screen size, pixels.
    pub size: DVec2,
    /// How much of the grid is drawn.
    pub detail: GridDetail,
    /// Screen pixels per layout pixel.
    pub layout_scale: f64,
}

/// The grid's lettering: the chart font (`None`: the built-in one), its scale, and the
/// large squares whose two-digit squares carry their digits.
#[derive(Debug, Clone, Copy)]
pub struct GridText<'a> {
    /// The chart font.
    pub font: Option<&'a ChartFont>,
    /// The text scale.
    pub scale: f64,
    /// The large squares labelled.
    pub labelled: &'a [String],
}

/// Draws the naval grid of the view (or the fine net close in) and the prime meridian and
/// equator. The two-digit squares carry their digits (or names) only in the large squares
/// of `text.labelled` (observed: the square the boat lies in; the neighbours' nets show
/// without numbers).
pub fn draw_naval_grid(
    c: &mut Canvas,
    view: &GridView,
    text: &GridText,
    scratch: &mut GridScratch,
) {
    let (cam, size) = (view.cam, view.size);
    let (sw, ne) = cam.bounds(size);
    let (gsw, gne) = (view.frame.geo(sw), view.frame.geo(ne));
    if view.detail == GridDetail::Net {
        draw_net(c, cam, size, view.layout_scale);
    }
    let (lines, labels) = naval_grid(view.frame, (gsw, gne), view.detail);
    if !lines.is_empty() {
        draw_grid_lines(c, view, lines, scratch);
    }
    draw_zero_lines(c, view, (sw, ne));
    draw_grid_labels(c, view, text, labels);
}

/// The grid's lines, each strength on its own layer of `scratch`, blended onto `c`.
fn draw_grid_lines(
    c: &mut Canvas,
    view: &GridView,
    lines: Vec<(DVec2, DVec2, LineWeight)>,
    scratch: &mut GridScratch,
) {
    let (cam, size, layout_scale) = (view.cam, view.size, view.layout_scale);
    // One layer per strength, so shared edges and crossings do not darken.
    let (cw, ch) = (c.width(), c.height());
    let layers = scratch.layers(cw, ch);
    let width = layout_scale.max(1.0);
    // The lines are axis-aligned; each sits on one row or column of pixels (observed:
    // crisp one-pixel lines).
    let snap = |p: DVec2, q: DVec2| {
        let (mut p, mut q) = (p, q);
        if (p.x - q.x).abs() < 1e-6 {
            p.x = p.x.floor() + 0.5;
            q.x = p.x;
        } else if (p.y - q.y).abs() < 1e-6 {
            p.y = p.y.floor() + 0.5;
            q.y = p.y;
        }
        (p, q)
    };
    // The pixels each line may touch (x0, y0, x1, y1; on the canvas).
    let mut boxes: Vec<[i64; 4]> = Vec::with_capacity(lines.len());
    let reach = width + 2.0;
    for (a, b, weight) in lines {
        let (sa, sb) = snap(cam.to_screen(a, size), cam.to_screen(b, size));
        layers[weight as usize].line(sa, sb, width, [255, 255, 255, 255]);
        let lo = sa.min(sb) - DVec2::splat(reach);
        let hi = sa.max(sb) + DVec2::splat(reach);
        if lo.is_finite() && hi.is_finite() {
            boxes.push([
                (lo.x.floor() as i64).max(0),
                (lo.y.floor() as i64).max(0),
                (hi.x.ceil() as i64 + 1).min(i64::from(cw)),
                (hi.y.ceil() as i64 + 1).min(i64::from(ch)),
            ]);
        }
    }
    // Each line pixel blended once with the strongest layer, and the layers cleared
    // again for the next redraw (only where lines may lie).
    let w = cw as usize;
    let [l0, l1, l2] = layers else {
        unreachable!("three layers")
    };
    let (l0, l1, l2) = (
        &mut l0.image_mut().pixels,
        &mut l1.image_mut().pixels,
        &mut l2.image_mut().pixels,
    );
    for [x0, y0, x1, y1] in boxes {
        for y in y0..y1 {
            for x in x0..x1 {
                let i = (y as usize * w + x as usize) * 4;
                let alpha = [l0[i + 3], l1[i + 3], l2[i + 3]];
                if alpha == [0, 0, 0] {
                    continue;
                }
                let a = alpha
                    .iter()
                    .zip(GRID_ALPHA)
                    .map(|(&v, k)| f64::from(v) / 255.0 * k)
                    .fold(0.0, f64::max);
                if a > 0.0 {
                    c.blend(x as i32, y as i32, GRID_LINE, a);
                }
                for l in [&mut *l0, &mut *l1, &mut *l2] {
                    l[i..i + 4].fill(0);
                }
            }
        }
    }
}

/// The prime meridian and the equator where they cross the view (`sw`, `ne`: its corners
/// on the plane).
fn draw_zero_lines(c: &mut Canvas, view: &GridView, (sw, ne): (DVec2, DVec2)) {
    let (cam, size, frame) = (view.cam, view.size, view.frame);
    // Prime meridian and equator: the chart is flat map space, so they are straight lines
    // at the plane's x and y of longitude and latitude 0.
    let zero = frame.plane(GeoPos::new(0.0, 0.0, 0.0));
    if sw.x <= zero.x && zero.x <= ne.x {
        c.line(
            cam.to_screen(DVec2::new(zero.x, sw.y), size),
            cam.to_screen(DVec2::new(zero.x, ne.y), size),
            1.0,
            MERIDIAN,
        );
    }
    if sw.y <= zero.y && zero.y <= ne.y {
        c.line(
            cam.to_screen(DVec2::new(sw.x, zero.y), size),
            cam.to_screen(DVec2::new(ne.x, zero.y), size),
            1.0,
            EQUATOR,
        );
    }
}

/// The grid's labels: the large squares' names, and the two-digit squares' digits in the
/// labelled squares where their cells are big enough.
fn draw_grid_labels(c: &mut Canvas, view: &GridView, text: &GridText, labels: Vec<GridLabel>) {
    let (cam, size) = (view.cam, view.size);
    let (font, text_scale, labelled) = (text.font, text.scale, text.labelled);
    let th = chart_text_height(font, text_scale);
    for l in labels {
        let w = chart_text_width(font, &l.text, text_scale);
        let s = cam.to_screen(l.at, size);
        let color = match l.kind {
            LabelKind::Square => SQUARE_LABEL,
            LabelKind::Cell => {
                if !labelled.contains(&l.square) {
                    continue;
                }
                let cell_px = l.size / cam.mpp;
                if cell_px.x < w * 1.3 || cell_px.y < th * 1.5 {
                    continue;
                }
                GRID_LABEL
            }
        };
        chart_text(
            c,
            font,
            s - DVec2::new(w * 0.5, th * 0.5),
            &l.text,
            color,
            text_scale,
        );
    }
}

/// The fine net: lines 50 layout pixels apart on the plane's own grid, every fifth darker.
fn draw_net(c: &mut Canvas, cam: &MapCamera, size: DVec2, layout_scale: f64) {
    let step = 50.0 * layout_scale * cam.mpp;
    if !(step.is_finite() && step > 0.0) {
        return;
    }
    let (sw, ne) = cam.bounds(size);
    let color = |k: i64| {
        let a = if k.rem_euclid(5) == 0 {
            NET_ALPHA[1]
        } else {
            NET_ALPHA[0]
        };
        [NET[0], NET[1], NET[2], (a * 255.0).round() as u8]
    };
    let mut k = (sw.x / step).floor() as i64;
    while (k as f64) * step <= ne.x {
        let x = cam
            .to_screen(DVec2::new(k as f64 * step, 0.0), size)
            .x
            .round()
            + 0.5;
        c.line(DVec2::new(x, 0.0), DVec2::new(x, size.y), 1.0, color(k));
        k += 1;
    }
    let mut k = (sw.y / step).floor() as i64;
    while (k as f64) * step <= ne.y {
        let y = cam
            .to_screen(DVec2::new(0.0, k as f64 * step), size)
            .y
            .round()
            + 0.5;
        c.line(DVec2::new(0.0, y), DVec2::new(size.x, y), 1.0, color(k));
        k += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn squares_near_wilhelmshaven_are_named_as_the_grid_names_them() {
        let frame = MapFrame::new((53.5, 8.0));
        let view = (GeoPos::new(6.0, 51.5, 0.0), GeoPos::new(10.0, 55.0, 0.0));
        let (lines, labels) = naval_grid(&frame, view, GridDetail::Cells);
        assert!(!lines.is_empty());
        for l in &labels {
            let g = frame.geo(l.at);
            assert_eq!(GridSquare::name_at(g, 2).as_deref(), Some(l.text.as_str()));
        }
        for name in ["AN95", "AN96", "AN97", "AN98", "AN99", "AN09"] {
            assert!(labels.iter().any(|l| l.text == name), "{name} labelled");
        }
        // AN's east edge at 9.5 E is a large square's outline, 8.0 E between AN97 and AN98
        // a thin line, 6.5 E between the blocks AN8 and AN9 a block line.
        let weight_at = |lon: f64| {
            lines
                .iter()
                .filter(|(a, b, _)| {
                    let (ga, gb) = (frame.geo(*a), frame.geo(*b));
                    (ga.lon - lon).abs() < 1e-6
                        && (gb.lon - lon).abs() < 1e-6
                        && ga.lat.min(gb.lat) >= 52.79
                        && ga.lat.max(gb.lat) <= 53.71
                })
                .map(|l| l.2)
                .max_by_key(|w| *w as u8)
        };
        assert_eq!(weight_at(9.5), Some(LineWeight::Square));
        assert_eq!(weight_at(8.0), Some(LineWeight::Cell));
        assert_eq!(weight_at(6.5), Some(LineWeight::Block));
    }

    #[test]
    fn far_out_the_letters_once_and_close_in_the_net() {
        let frame = MapFrame::new((45.0, -30.0));
        let view = (GeoPos::new(-50.0, 35.0, 0.0), GeoPos::new(-10.0, 60.0, 0.0));
        let (_, labels) = naval_grid(&frame, view, GridDetail::Separated);
        let squares: Vec<&GridLabel> = labels
            .iter()
            .filter(|l| l.kind == LabelKind::Square)
            .collect();
        assert!(squares.iter().any(|l| l.text == "BE"));
        assert_eq!(squares.iter().filter(|l| l.text == "BE").count(), 1);
        assert!(
            labels
                .iter()
                .filter(|l| l.kind == LabelKind::Cell)
                .all(|l| l.text.len() == 2)
        );
        assert_eq!(GridDetail::at(2000.0, 2000.0), GridDetail::Separated);
        assert_eq!(GridDetail::at(500.0, 2000.0), GridDetail::Cells);
        assert_eq!(GridDetail::at(50.0, 2000.0), GridDetail::Cells);
        assert_eq!(GridDetail::at(20.0, 2000.0), GridDetail::Net);
        let (lines, labels) = naval_grid(&frame, view, GridDetail::Net);
        assert!(lines.is_empty() && labels.is_empty());
    }

    #[test]
    fn reused_layers_are_left_clear_and_draw_as_new_ones() {
        let frame = MapFrame::new((53.5, 8.0));
        let size = DVec2::new(320.0, 200.0);
        let draw = |scratch: &mut GridScratch, centre: DVec2| {
            let mut c = Canvas::new(320, 200, [200, 210, 220, 255]);
            let cam = MapCamera { centre, mpp: 700.0 };
            let detail = GridDetail::Cells;
            let view = GridView {
                cam: &cam,
                frame: &frame,
                size,
                detail,
                layout_scale: 1.0,
            };
            let text = GridText {
                font: None,
                scale: 1.0,
                labelled: &[],
            };
            draw_naval_grid(&mut c, &view, &text, scratch);
            c.into_image()
        };
        let mut kept = GridScratch::default();
        let first = draw(&mut kept, DVec2::ZERO);
        assert_ne!(
            first,
            Canvas::new(320, 200, [200, 210, 220, 255]).into_image()
        );
        assert!(
            kept.layers
                .iter()
                .all(|l| l.image().pixels.iter().all(|&b| b == 0)),
            "the layers are clear after a redraw"
        );
        let moved = DVec2::new(12_345.0, -6_789.0);
        assert_eq!(
            draw(&mut kept, moved),
            draw(&mut GridScratch::default(), moved)
        );
    }
}
