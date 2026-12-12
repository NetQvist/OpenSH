//! The navigation map's grids: the naval grid squares (`opensh_campaign::grid`,
//! `notes/content/naval-grid.md`) and the latitude/longitude graticule.
//!
//! Observed at 500 m per layout pixel (`notes/observed/stations.md`): thin translucent green
//! lines one two-digit cell apart (a ninth of a large square each way) and grey labels such
//! as `AN95` at the cells' centres. From `Maps.cfg` `KriegZoom` up (stock 2000; "krieg
//! labels are separated displayed from this zoom up") the lines and labels are the large
//! squares' (two letters) instead (*our reading* of that comment). Cells too small for
//! their label on screen go unlabelled. The graticule is ours: faint lines at a round
//! step with their values along the chart's left and top edges.

use glam::DVec2;
use opensh_campaign::grid::{BANDS, Band, GridSquare};
use opensh_core::coords::{GeoPos, wrap_lon};

use crate::map_draw::{Canvas, Rgba};
use crate::map_font::{ChartFont, chart_text, chart_text_height, chart_text_width};
use crate::map_view::{MapCamera, MapFrame, angle_label, grid_step};

/// Second letters in order (no `I`, `notes/content/naval-grid.md`).
const LETTERS: &str = "ABCDEFGHJKLMNOPQRSTUVWXYZ";
/// Grid line colour (measured on the observed chart: about 23 % of a dark green).
pub const GRID_LINE: Rgba = [0, 120, 60, 70];
/// Grid label colour (grey, as observed).
pub const GRID_LABEL: Rgba = [80, 86, 82, 190];
/// Graticule colour (*ours*).
pub const GRATICULE: Rgba = [70, 90, 110, 45];
/// Graticule label colour (*ours*).
pub const GRATICULE_LABEL: Rgba = [70, 90, 110, 170];

/// How the naval grid is drawn at a zoom.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GridDetail {
    /// Large squares (two letters).
    Squares,
    /// Two-digit cells (`AN95`).
    Cells,
}

impl GridDetail {
    /// The detail at `zoom` metres per layout pixel with `KriegZoom` `krieg`.
    pub fn at(zoom: f64, krieg: f64) -> GridDetail {
        if zoom >= krieg * 0.99 {
            GridDetail::Squares
        } else {
            GridDetail::Cells
        }
    }

    /// Lines per square side.
    fn divisions(self) -> usize {
        match self {
            GridDetail::Squares => 1,
            GridDetail::Cells => 9,
        }
    }
}

/// One label: its text and the plane point of its centre.
#[derive(Debug, Clone, PartialEq)]
pub struct GridLabel {
    /// Name of the cell or square.
    pub text: String,
    /// Plane point of the cell's centre.
    pub at: DVec2,
    /// The cell's size on the plane (metres, east × north).
    pub size: DVec2,
}

/// The squares of a band: (name, west edge) for each.
fn band_squares(b: &Band) -> Vec<(String, f64)> {
    let (Some(first), Some(last)) = (LETTERS.find(b.second), LETTERS.find(b.last)) else {
        return Vec::new();
    };
    (first..=last)
        .enumerate()
        .filter_map(|(i, k)| {
            let second = LETTERS[k..].chars().next()?;
            Some((format!("{}{second}", b.first), b.west + i as f64 * b.width))
        })
        .collect()
}

/// The grid lines (plane segments) and labels for the view `(sw, ne)` (degrees).
pub fn naval_grid(
    frame: &MapFrame,
    (gsw, gne): (GeoPos, GeoPos),
    detail: GridDetail,
) -> (Vec<(DVec2, DVec2)>, Vec<GridLabel>) {
    let n = detail.divisions();
    let mut lines = Vec::new();
    let mut labels = Vec::new();
    let to = |lon: f64, lat: f64| frame.plane(GeoPos::new(lon, lat, 0.0));
    for b in BANDS {
        let squares = band_squares(b);
        let Some(east) = squares.last().map(|s| s.1 + b.width) else {
            continue;
        };
        if b.south > gne.lat || b.north < gsw.lat || b.west > gne.lon || east < gsw.lon {
            continue;
        }
        let (dlon, dlat) = (b.width / n as f64, (b.north - b.south) / n as f64);
        let (lat0, lat1) = (b.south.max(gsw.lat), b.north.min(gne.lat));
        let (lon0, lon1) = (b.west.max(gsw.lon), east.min(gne.lon));
        // Verticals across the band, horizontals along it.
        for k in 0..=squares.len() * n {
            let lon = b.west + k as f64 * dlon;
            if lon >= gsw.lon && lon <= gne.lon {
                lines.push((to(lon, lat0), to(lon, lat1)));
            }
        }
        for k in 0..=n {
            let lat = b.south + k as f64 * dlat;
            if lat >= gsw.lat && lat <= gne.lat {
                lines.push((to(lon0, lat), to(lon1, lat)));
            }
        }
        for (name, west) in &squares {
            for r in 0..n {
                for c in 0..n {
                    let lon = west + (c as f64 + 0.5) * dlon;
                    let lat = b.north - (r as f64 + 0.5) * dlat;
                    if lon < gsw.lon - dlon || lon > gne.lon + dlon {
                        continue;
                    }
                    if lat < gsw.lat - dlat || lat > gne.lat + dlat {
                        continue;
                    }
                    let centre = GeoPos::new(lon, lat, 0.0);
                    let text = match detail {
                        GridDetail::Squares => name.clone(),
                        // The name the grid gives the centre (overlapping rows: the first).
                        GridDetail::Cells => match GridSquare::name_at(centre, 2) {
                            Some(t) if t.starts_with(name.as_str()) => t,
                            _ => continue,
                        },
                    };
                    labels.push(GridLabel {
                        text,
                        at: to(lon, lat),
                        size: DVec2::new(dlon, dlat) * frame.metres_per_degree(),
                    });
                }
            }
        }
    }
    (lines, labels)
}

/// Draws the naval grid of the view: lines (one layer, so crossing and shared edges do
/// not darken) and the labels that fit their cells.
#[allow(clippy::too_many_arguments)]
pub fn draw_naval_grid(
    c: &mut Canvas,
    cam: &MapCamera,
    frame: &MapFrame,
    size: DVec2,
    detail: GridDetail,
    font: Option<&ChartFont>,
    text_scale: f64,
    line_width: f64,
) {
    let (sw, ne) = cam.bounds(size);
    let (lines, labels) = naval_grid(frame, (frame.geo(sw), frame.geo(ne)), detail);
    let mut layer = Canvas::new(c.width(), c.height(), [0, 0, 0, 0]);
    for (a, b) in lines {
        layer.line(
            cam.to_screen(a, size),
            cam.to_screen(b, size),
            line_width,
            [GRID_LINE[0], GRID_LINE[1], GRID_LINE[2], 255],
        );
    }
    let w = c.width() as usize;
    for (i, p) in layer.image().pixels.chunks_exact(4).enumerate() {
        if p[3] > 0 {
            let (x, y) = ((i % w) as i32, (i / w) as i32);
            c.blend(x, y, GRID_LINE, f64::from(p[3]) / 255.0);
        }
    }
    let th = chart_text_height(font, text_scale);
    for l in labels {
        let w = chart_text_width(font, &l.text, text_scale);
        let cell_px = l.size / cam.mpp;
        if cell_px.x < w * 1.3 || cell_px.y < th * 1.5 {
            continue;
        }
        let s = cam.to_screen(l.at, size);
        chart_text(
            c,
            font,
            s - DVec2::new(w * 0.5, th * 0.5),
            &l.text,
            GRID_LABEL,
            text_scale,
        );
    }
}

/// The graticule: lines every round step at least `min_px` apart, values along the left
/// and top edges of `rect` (screen x, y, w, h).
#[allow(clippy::too_many_arguments)]
pub fn draw_graticule(
    c: &mut Canvas,
    cam: &MapCamera,
    frame: &MapFrame,
    size: DVec2,
    rect: (f64, f64, f64, f64),
    min_px: f64,
    font: Option<&ChartFont>,
    text_scale: f64,
) {
    let step = grid_step(cam.mpp, min_px);
    let (sw, ne) = cam.bounds(size);
    let (gsw, gne) = (frame.geo(sw), frame.geo(ne));
    let th = chart_text_height(font, text_scale);
    let (rx, ry, rw, rh) = rect;
    let mut lat = (gsw.lat / step).floor() * step;
    while lat <= gne.lat + step {
        let y = cam
            .to_screen(frame.plane(GeoPos::new(gsw.lon, lat, 0.0)), size)
            .y;
        if y > ry && y < ry + rh {
            c.line(DVec2::new(rx, y), DVec2::new(rx + rw, y), 1.0, GRATICULE);
            let text = angle_label(lat, ['N', 'S']);
            chart_text(
                c,
                font,
                DVec2::new(rx + 4.0, y - th - 1.0),
                &text,
                GRATICULE_LABEL,
                text_scale,
            );
        }
        lat += step;
    }
    let mut lon = (gsw.lon / step).floor() * step;
    while lon <= gne.lon + step {
        let x = cam
            .to_screen(frame.plane(GeoPos::new(lon, gsw.lat, 0.0)), size)
            .x;
        if x > rx && x < rx + rw {
            c.line(DVec2::new(x, ry), DVec2::new(x, ry + rh), 1.0, GRATICULE);
            let text = angle_label(wrap_lon(lon), ['E', 'W']);
            chart_text(
                c,
                font,
                DVec2::new(x + 3.0, ry + 2.0),
                &text,
                GRATICULE_LABEL,
                text_scale,
            );
        }
        lon += step;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cells_near_wilhelmshaven_are_named_as_the_grid_names_them() {
        let frame = MapFrame::new((53.5, 8.0));
        let view = (GeoPos::new(6.0, 52.9, 0.0), GeoPos::new(10.0, 55.0, 0.0));
        let (lines, labels) = naval_grid(&frame, view, GridDetail::Cells);
        assert!(!lines.is_empty());
        // Every label is the grid's own name of its centre.
        for l in &labels {
            let g = frame.geo(l.at);
            assert_eq!(GridSquare::name_at(g, 2).as_deref(), Some(l.text.as_str()));
        }
        let wilhelmshaven = GeoPos::new(8.1, 53.5, 0.0);
        let name = GridSquare::name_at(wilhelmshaven, 2).unwrap();
        assert!(labels.iter().any(|l| l.text == name), "{name} labelled");
    }

    #[test]
    fn far_out_only_the_large_squares() {
        let frame = MapFrame::new((45.0, -30.0));
        let view = (GeoPos::new(-50.0, 35.0, 0.0), GeoPos::new(-10.0, 60.0, 0.0));
        let (_, labels) = naval_grid(&frame, view, GridDetail::Squares);
        assert!(labels.iter().all(|l| l.text.len() == 2));
        assert!(labels.iter().any(|l| l.text == "BE"));
        assert_eq!(GridDetail::at(2000.0, 2000.0), GridDetail::Squares);
        assert_eq!(GridDetail::at(500.0, 2000.0), GridDetail::Cells);
    }
}
