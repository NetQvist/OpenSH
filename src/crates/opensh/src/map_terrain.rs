//! The chart under the maps: sea, land and coastlines from the terrain database
//! (`opensh_world`, `documentation/world.md`).
//!
//! - Land is any non-zero pixel of a cell's land mask (200 m pixels). Zoomed in (a mask
//!   pixel wider than a screen pixel) the mask is sampled bilinearly and thresholded at ½,
//!   which follows the same edge midpoints as the marching-squares coastlines; zoomed out it
//!   is sampled nearest (blocky, like the original's chart, `notes/observed/stations.md`).
//! - Cells come from the [`TerrainDatabase`], loaded on demand within a time budget per
//!   redraw (cells not loaded yet show as sea and the chart says it is incomplete, so the
//!   caller redraws). Cells the archive does not have are open sea.
//! - Beyond [`MAX_CELLS`] cells on screen, the whole-world overview raster (`Map1`, 12
//!   samples per degree, relief byte above sea level = land) is used instead.
//! - Coastlines: the cells' vector coastlines when few cells are on screen, otherwise the
//!   outline of the land pixels.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use glam::DVec2;
use opensh_core::coords::GeoPos;
use opensh_vfs::Vfs;
use opensh_world::coast::Coastline;
use opensh_world::terrain::{MASK_PER_DEGREE, TerrainCell, TerrainDatabase};
use opensh_world::{CellId, ReliefOverview, WorldError};

use crate::map_draw::{Canvas, Rgba};
use crate::map_view::{MapCamera, MapFrame};

/// Most cells drawn from the terrain database; more uses the overview raster.
pub const MAX_CELLS: usize = 150;
/// Most cells whose vector coastlines are drawn.
pub const MAX_COAST_CELLS: usize = 30;
/// Relief byte of sea level (`documentation/world.md`).
const SEA_LEVEL_RELIEF: u8 = 46;
/// Mask pixel size in map metres.
const MASK_METRES: f64 = 120_000.0 / MASK_PER_DEGREE as f64;
/// Mask row/column count.
const MASK_SIDE: usize = MASK_PER_DEGREE + 1;

/// Chart colours.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChartStyle {
    /// Open sea.
    pub sea: Rgba,
    /// Land.
    pub land: Rgba,
    /// Coastline.
    pub coast: Rgba,
}

#[derive(Debug)]
enum Slot {
    /// Not in the archive (or unreadable): open sea.
    Sea,
    /// A decoded cell and, once needed, its coastlines.
    Cell(Arc<TerrainCell>, Option<Arc<Vec<Coastline>>>),
}

/// The terrain behind the maps, loaded as needed.
#[derive(Debug, Default)]
pub struct Chart {
    db: Option<TerrainDatabase>,
    overview: Option<ReliefOverview>,
    cells: HashMap<CellId, Slot>,
}

impl Chart {
    /// Opens the terrain database and the overview raster of a data set; missing parts
    /// are logged and leave an all-sea chart.
    pub fn open(vfs: &Vfs) -> Self {
        let db = TerrainDatabase::open(vfs)
            .inspect_err(|e| tracing::warn!("map: no terrain database: {e}"))
            .ok();
        let overview = ReliefOverview::open_map1(vfs)
            .inspect_err(|e| tracing::warn!("map: no overview map: {e}"))
            .ok();
        Self {
            db,
            overview,
            cells: HashMap::new(),
        }
    }

    /// True if there is any terrain to draw.
    pub fn has_terrain(&self) -> bool {
        self.db.is_some() || self.overview.is_some()
    }

    /// Loads the cell `id` if not known yet.
    fn load(&mut self, id: CellId) {
        if self.cells.contains_key(&id) {
            return;
        }
        let slot = match self.db.as_ref().map(|db| db.load_cell(id)) {
            Some(Ok(cell)) => Slot::Cell(Arc::new(cell), None),
            Some(Err(WorldError::MissingCell(_))) | None => Slot::Sea,
            Some(Err(e)) => {
                tracing::warn!("map: terrain cell {}: {e}", id.label());
                Slot::Sea
            }
        };
        self.cells.insert(id, slot);
    }

    /// Draws sea, land and coastlines for `cam` over the whole canvas. Loads missing
    /// cells until `budget` is spent (`None` = all); returns false if cells are missing.
    pub fn draw(
        &mut self,
        canvas: &mut Canvas,
        cam: &MapCamera,
        frame: &MapFrame,
        style: &ChartStyle,
        budget: Option<Duration>,
    ) -> bool {
        let size = DVec2::new(f64::from(canvas.width()), f64::from(canvas.height()));
        let (w, h) = (canvas.width() as usize, canvas.height() as usize);
        // Degrees at the top-left pixel corner and per pixel (map space is linear).
        let top_left = frame.geo(cam.to_plane(DVec2::ZERO, size));
        let deg_per_px = cam.mpp / frame.metres_per_degree();
        let (lon0, lat0) = (top_left.lon, top_left.lat);
        let cols = ((lon0 + w as f64 * deg_per_px).ceil() - lon0.floor()).max(1.0);
        let rows = (lat0.ceil() - (lat0 - h as f64 * deg_per_px).floor()).max(1.0);
        let n_cells = (cols * rows) as usize;
        let use_cells = self.db.is_some() && n_cells <= MAX_CELLS;

        let mut complete = true;
        if use_cells {
            let start = Instant::now();
            let centre = frame.geo(cam.centre);
            let mut ids: Vec<CellId> = Vec::with_capacity(n_cells);
            for r in 0..rows as i64 {
                for c in 0..cols as i64 {
                    let lon = lon0.floor() + c as f64 + 0.5;
                    let lat = lat0.ceil() - r as f64 - 0.5;
                    ids.push(CellId::containing(lon, lat));
                }
            }
            let dist = |id: &CellId| {
                let d = DVec2::new(
                    f64::from(id.west) + 0.5 - centre.lon,
                    f64::from(id.north) - 0.5 - centre.lat,
                );
                d.length_squared()
            };
            ids.sort_by(|a, b| dist(a).total_cmp(&dist(b)));
            for id in ids {
                if self.cells.contains_key(&id) {
                    continue;
                }
                if budget.is_some_and(|b| start.elapsed() >= b) {
                    complete = false;
                    continue;
                }
                self.load(id);
            }
        }

        // Land coverage per pixel (0..=255).
        let mut land = vec![0u8; w * h];
        let bilinear = use_cells && cam.mpp < MASK_METRES;
        let sharp = (MASK_METRES / cam.mpp).max(1.0);
        for y in 0..h {
            let lat = lat0 - (y as f64 + 0.5) * deg_per_px;
            let mut current: Option<(CellId, Option<&TerrainCell>)> = None;
            for x in 0..w {
                let lon = lon0 + (x as f64 + 0.5) * deg_per_px;
                let cover = if use_cells {
                    let id = CellId::containing(lon, lat);
                    let cell = match current {
                        Some((cid, cell)) if cid == id => cell,
                        _ => {
                            let cell = match self.cells.get(&id) {
                                Some(Slot::Cell(c, _)) => Some(c.as_ref()),
                                _ => None,
                            };
                            current = Some((id, cell));
                            cell
                        }
                    };
                    match cell {
                        Some(cell) => mask_cover(cell.mask(), lon, lat, bilinear, sharp),
                        None => 0.0,
                    }
                } else if let Some(o) = &self.overview {
                    if o.relief_at(GeoPos::new(lon, lat, 0.0)) > SEA_LEVEL_RELIEF {
                        1.0
                    } else {
                        0.0
                    }
                } else {
                    0.0
                };
                land[y * w + x] = (cover * 255.0).round() as u8;
            }
        }
        for y in 0..h {
            for x in 0..w {
                let t = f64::from(land[y * w + x]) / 255.0;
                canvas.put(x as i32, y as i32, mix(style.sea, style.land, t));
            }
        }

        let vector_coast = use_cells && n_cells <= MAX_COAST_CELLS;
        if vector_coast {
            self.draw_coast_vectors(canvas, cam, frame, size, style.coast);
        } else {
            for y in 0..h {
                for x in 0..w {
                    let here = land[y * w + x] >= 128;
                    let edge = here
                        && [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|&(dx, dy)| {
                            let (nx, ny) = (x as i64 + dx, y as i64 + dy);
                            nx >= 0
                                && ny >= 0
                                && (nx as usize) < w
                                && (ny as usize) < h
                                && land[ny as usize * w + nx as usize] < 128
                        });
                    if edge {
                        canvas.put(x as i32, y as i32, style.coast);
                    }
                }
            }
        }
        complete
    }

    /// Draws the vector coastlines of the loaded cells on screen.
    fn draw_coast_vectors(
        &mut self,
        canvas: &mut Canvas,
        cam: &MapCamera,
        frame: &MapFrame,
        size: DVec2,
        color: Rgba,
    ) {
        let (sw, ne) = cam.bounds(size);
        let (gsw, gne) = (frame.geo(sw), frame.geo(ne));
        let mut lines = Vec::new();
        for slot in self.cells.values_mut() {
            let Slot::Cell(cell, coast) = slot else {
                continue;
            };
            let (lo, hi) = cell.bounds();
            if hi.x < gsw.lon || lo.x > gne.lon || hi.y < gsw.lat || lo.y > gne.lat {
                continue;
            }
            let coast = coast.get_or_insert_with(|| Arc::new(cell.coastlines()));
            lines.push(Arc::clone(coast));
        }
        let width = if cam.mpp < 50.0 { 2.0 } else { 1.2 };
        for set in lines {
            for line in set.iter() {
                let pts: Vec<DVec2> = line
                    .points
                    .iter()
                    .map(|p| cam.to_screen(frame.plane(GeoPos::new(p.x, p.y, 0.0)), size))
                    .collect();
                canvas.polyline(&pts, width, color);
                if line.closed && pts.len() > 2 {
                    canvas.line(pts[pts.len() - 1], pts[0], width, color);
                }
            }
        }
    }
}

/// Land coverage 0..1 of a cell's mask at a position inside it.
fn mask_cover(mask: &[u8], lon: f64, lat: f64, bilinear: bool, sharp: f64) -> f64 {
    let per = MASK_PER_DEGREE as f64;
    let fx = (lon - lon.floor()) * per;
    let fy = (lat.ceil() - lat) * per;
    let at = |x: usize, y: usize| {
        let i = y.min(MASK_SIDE - 1) * MASK_SIDE + x.min(MASK_SIDE - 1);
        f64::from(u8::from(mask.get(i).is_some_and(|&v| v != 0)))
    };
    if !bilinear {
        return at(fx.round() as usize, fy.round() as usize);
    }
    let (x0, y0) = (fx.floor(), fy.floor());
    let (tx, ty) = (fx - x0, fy - y0);
    let (x0, y0) = (x0 as usize, y0 as usize);
    let top = at(x0, y0) * (1.0 - tx) + at(x0 + 1, y0) * tx;
    let bottom = at(x0, y0 + 1) * (1.0 - tx) + at(x0 + 1, y0 + 1) * tx;
    let v = top * (1.0 - ty) + bottom * ty;
    ((v - 0.5) * sharp + 0.5).clamp(0.0, 1.0)
}

/// Linear mix of two opaque colours.
fn mix(a: Rgba, b: Rgba, t: f64) -> Rgba {
    let t = t.clamp(0.0, 1.0);
    let c = |i: usize| (f64::from(a[i]) * (1.0 - t) + f64::from(b[i]) * t).round() as u8;
    [c(0), c(1), c(2), 255]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mask_sampling_is_land_on_the_land_side() {
        // West half of the cell is land.
        let mut mask = vec![0u8; MASK_SIDE * MASK_SIDE];
        for y in 0..MASK_SIDE {
            for x in 0..300 {
                mask[y * MASK_SIDE + x] = 1;
            }
        }
        assert_eq!(mask_cover(&mask, -4.9, 48.5, false, 1.0), 1.0);
        assert_eq!(mask_cover(&mask, -4.1, 48.5, false, 1.0), 0.0);
        // Bilinear: the edge between pixel 299 and 300 is at 299.5 / 600 degrees.
        let edge = -5.0 + 299.5 / 600.0;
        assert!((mask_cover(&mask, edge, 48.5, true, 1.0) - 0.5).abs() < 1e-6);
        assert_eq!(mask_cover(&mask, edge - 0.01, 48.5, true, 10.0), 1.0);
    }

    #[test]
    fn an_empty_chart_draws_sea() {
        let mut chart = Chart::default();
        let mut c = Canvas::new(40, 30, [0, 0, 0, 255]);
        let style = ChartStyle {
            sea: [10, 20, 30, 255],
            land: [200, 200, 100, 255],
            coast: [0, 0, 0, 255],
        };
        let cam = MapCamera {
            centre: DVec2::ZERO,
            mpp: 100.0,
        };
        assert!(chart.draw(&mut c, &cam, &MapFrame::new((48.0, -5.0)), &style, None));
        assert_eq!(&c.image().pixels[0..4], &[10, 20, 30, 255]);
    }
}
