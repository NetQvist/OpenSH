//! The chart under the maps: where land is, from the world's rasters and terrain cells
//! (`opensh_world`, `documentation/world.md`).
//!
//! - The raster follows `TerMaps.cfg` by zoom ([`TerrainSource`]): `Map1` (12 samples per
//!   degree) zoomed far out, `Map2` (60 per degree, 2 km pixels; the observed chart's
//!   blocky coast, `notes/observed/stations.md`) in the middle, the terrain cells' 200 m
//!   land mask close in. A relief byte above 46 is land. `Map2` (233 MB) is read on a
//!   thread the first time it is needed, in chunks into one land bit per sample (29 MB,
//!   [`LandBits`]); until then `Map1` stands in.
//! - Cells come from the [`TerrainDatabase`], loaded on demand within a time budget per
//!   redraw (cells not loaded yet show as sea and the chart says it is incomplete, so the
//!   caller redraws). Cells the archive does not have are open sea. Zoomed in (a mask pixel
//!   wider than a screen pixel) the mask is sampled bilinearly and thresholded at ½, which
//!   follows the same edge midpoints as the cells' vector coastlines, drawn as "ink".
//! - The result is a land coverage and an ink layer per screen pixel ([`Coverage`]), built
//!   from 256-pixel tiles cached per scale (a pan reuses them; *our design*).

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use glam::DVec2;
use opensh_core::coords::GeoPos;
use opensh_vfs::Vfs;
use opensh_world::coast::Coastline;
use opensh_world::terrain::{MASK_PER_DEGREE, TerrainCell, TerrainDatabase};
use opensh_world::{CellId, LandBits, ReliefOverview, WorldError};

use crate::map_draw::Canvas;
use crate::map_style::TerrainSource;
use crate::map_view::{MapCamera, MapFrame};

/// Most cells drawn from the terrain database; more uses the rasters.
pub const MAX_CELLS: usize = 150;
/// Relief byte of sea level (`documentation/world.md`).
pub const SEA_LEVEL_RELIEF: u8 = 46;
/// Mask pixel size in map metres.
const MASK_METRES: f64 = 120_000.0 / MASK_PER_DEGREE as f64;
/// Mask row/column count.
const MASK_SIDE: usize = MASK_PER_DEGREE + 1;
/// Tile side in pixels.
pub const TILE: usize = 256;
/// Most tiles kept (two bytes per pixel: 128 KiB each).
const MAX_TILES: usize = 320;
/// Most decoded cells kept (about 0.45 MB each, so about 90 MB): a full screen of cells and
/// some of the last ones panned past. *Our choice* (`documentation/architecture.md`,
/// "Memory").
const MAX_KEPT_CELLS: usize = MAX_CELLS + 50;

#[derive(Debug)]
enum Slot {
    /// Not in the archive (or unreadable): open sea.
    Sea,
    /// A decoded cell and, once needed, its coastlines.
    Cell(Arc<TerrainCell>, Option<Arc<Vec<Coastline>>>),
}

/// `Map2`'s land bits, read on a thread.
#[derive(Debug, Default)]
enum Lazy {
    /// Not asked for (or no file).
    #[default]
    Idle,
    /// Being read.
    Loading(JoinHandle<Option<LandBits>>),
    /// Read (or failed).
    Ready(Option<Arc<LandBits>>),
}

/// Land and ink per screen pixel (0..=255), row-major.
#[derive(Debug, Clone, PartialEq)]
pub struct Coverage {
    /// Width in pixels.
    pub width: usize,
    /// Height in pixels.
    pub height: usize,
    /// Land share.
    pub land: Vec<u8>,
    /// Coastline ink.
    pub ink: Vec<u8>,
    /// Relief byte of the rasters (`Map2`, else `Map1`; [`SEA_LEVEL_RELIEF`] where there
    /// is none): sea depth and land height for the chart's shading.
    pub relief: Vec<u8>,
}

/// One cached tile.
#[derive(Debug)]
struct Tile {
    land: Vec<u8>,
    ink: Vec<u8>,
    relief: Vec<u8>,
    used: u64,
}

/// Tile key: scale bits, source, tile column and row of the global pixel grid.
type TileKey = (u64, u8, i64, i64);

/// The terrain behind the maps, loaded as needed.
#[derive(Debug, Default)]
pub struct Chart {
    db: Option<TerrainDatabase>,
    overview: Option<Arc<ReliefOverview>>,
    map2_file: Option<PathBuf>,
    map2: Lazy,
    cells: HashMap<CellId, Slot>,
    /// The redraw in which each cell was last on screen.
    cell_used: HashMap<CellId, u64>,
    tiles: HashMap<TileKey, Tile>,
    frame_no: u64,
}

impl Chart {
    /// Opens the terrain database and `Map1` of a data set and notes where `Map2` is;
    /// missing parts are logged and leave an all-sea chart.
    pub fn open(vfs: &Vfs) -> Self {
        let db = TerrainDatabase::open(vfs)
            .inspect_err(|e| tracing::warn!("map: no terrain database: {e}"))
            .ok();
        let overview = ReliefOverview::open_map1(vfs)
            .inspect_err(|e| tracing::warn!("map: no overview map: {e}"))
            .ok()
            .map(Arc::new);
        let map2_file = vfs
            .entry(opensh_world::overview::MAP2_PATH)
            .map(|e| e.real.clone());
        Self {
            db,
            overview,
            map2_file,
            ..Self::default()
        }
    }

    /// True if there is any terrain to draw.
    pub fn has_terrain(&self) -> bool {
        self.db.is_some() || self.overview.is_some()
    }

    /// `Map2` when read; starts reading it (waits for it when `wait`).
    fn map2(&mut self, wait: bool) -> Option<Arc<LandBits>> {
        if let Lazy::Idle = self.map2 {
            let Some(file) = self.map2_file.take() else {
                self.map2 = Lazy::Ready(None);
                return None;
            };
            self.map2 = Lazy::Loading(std::thread::spawn(move || {
                crate::memory::with_tag(crate::memory::Tag::MAP, || read_map2(&file))
            }));
        }
        if let Lazy::Loading(h) = &self.map2
            && (wait || h.is_finished())
            && let Lazy::Loading(h) = std::mem::take(&mut self.map2)
        {
            self.map2 = Lazy::Ready(h.join().ok().flatten().map(Arc::new));
        }
        match &self.map2 {
            Lazy::Ready(m) => m.clone(),
            _ => None,
        }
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

    /// Land and ink for a `width` × `height` view of `cam`, drawn from `source`. Loads
    /// missing cells until `budget` is spent (`None` = all, and waits for `Map2`); returns
    /// false if something is still missing (draw again soon).
    pub fn coverage(
        &mut self,
        cam: &MapCamera,
        frame: &MapFrame,
        (width, height): (usize, usize),
        source: TerrainSource,
        budget: Option<Duration>,
    ) -> (Coverage, bool) {
        self.frame_no += 1;
        if budget.is_none() {
            // Everything now: the relief shading waits for `Map2` too.
            let _ = self.map2(true);
        }
        let mpp = cam.mpp;
        let size = DVec2::new(width as f64, height as f64);
        let mut source = source;
        let mut complete = true;
        // The global pixel of the screen's top-left pixel and the tiles over the screen.
        let ox = (cam.centre.x / mpp - size.x * 0.5).round() as i64;
        let oy = (-cam.centre.y / mpp - size.y * 0.5).round() as i64;
        let t = TILE as i64;
        let (tx0, tx1) = (ox.div_euclid(t), (ox + width as i64 - 1).div_euclid(t));
        let (ty0, ty1) = (oy.div_euclid(t), (oy + height as i64 - 1).div_euclid(t));
        if source == TerrainSource::Cells {
            // The cells under the whole tiles (they reach past the screen's edges).
            let tiles_size = DVec2::new(((tx1 - tx0 + 1) * t) as f64, ((ty1 - ty0 + 1) * t) as f64);
            let tiles_cam = MapCamera {
                centre: DVec2::new(
                    (tx0 * t) as f64 * mpp + tiles_size.x * 0.5 * mpp,
                    -((ty0 * t) as f64 * mpp + tiles_size.y * 0.5 * mpp),
                ),
                mpp,
            };
            let (cells, n) = self.cells_on_screen(&tiles_cam, frame, tiles_size);
            if self.db.is_none() || n > MAX_CELLS {
                source = TerrainSource::Map2;
            } else {
                complete &= self.load_cells(cells, budget);
            }
        }
        if source == TerrainSource::Map2 && self.map2(budget.is_none()).is_none() {
            // Still reading (or no file): `Map1` stands in.
            complete &= matches!(self.map2, Lazy::Ready(_));
            source = TerrainSource::Map1;
        }
        let mut out = Coverage {
            width,
            height,
            land: vec![0; width * height],
            ink: vec![0; width * height],
            relief: vec![SEA_LEVEL_RELIEF; width * height],
        };
        for ty in ty0..=ty1 {
            for tx in tx0..=tx1 {
                let key = (mpp.to_bits(), source as u8, tx, ty);
                if !self.tiles.contains_key(&key) {
                    let (tile, done) = self.render_tile(frame, mpp, source, tx, ty);
                    if !done {
                        complete = false;
                        blit(&mut out, &tile, (tx * t - ox, ty * t - oy));
                        continue;
                    }
                    self.tiles.insert(key, tile);
                }
                let frame_no = self.frame_no;
                if let Some(tile) = self.tiles.get_mut(&key) {
                    tile.used = frame_no;
                    blit(&mut out, tile, (tx * t - ox, ty * t - oy));
                }
            }
        }
        self.evict();
        (out, complete)
    }

    /// Drops the least recently used tiles beyond [`MAX_TILES`] and cells beyond
    /// [`MAX_KEPT_CELLS`] (never one on screen now).
    fn evict(&mut self) {
        if self.cells.len() > MAX_KEPT_CELLS {
            let mut ages: Vec<(u64, CellId)> = self
                .cells
                .keys()
                .map(|id| (self.cell_used.get(id).copied().unwrap_or(0), *id))
                .filter(|(used, _)| *used < self.frame_no)
                .collect();
            ages.sort_unstable_by_key(|(used, _)| *used);
            let excess = self.cells.len() - MAX_KEPT_CELLS;
            for (_, id) in ages.into_iter().take(excess) {
                self.cells.remove(&id);
                self.cell_used.remove(&id);
            }
        }
        if self.tiles.len() <= MAX_TILES {
            return;
        }
        let mut ages: Vec<(u64, TileKey)> = self.tiles.iter().map(|(k, t)| (t.used, *k)).collect();
        ages.sort_unstable();
        for (_, k) in ages.iter().take(self.tiles.len() - MAX_TILES) {
            self.tiles.remove(k);
        }
    }

    /// The cells under a screen view, nearest the centre first, and their count.
    fn cells_on_screen(
        &self,
        cam: &MapCamera,
        frame: &MapFrame,
        size: DVec2,
    ) -> (Vec<CellId>, usize) {
        let (sw, ne) = cam.bounds(size);
        let (gsw, gne) = (frame.geo(sw), frame.geo(ne));
        let cols = (gne.lon.ceil() - gsw.lon.floor()).max(1.0);
        let rows = (gne.lat.ceil() - gsw.lat.floor()).max(1.0);
        let n = (cols * rows) as usize;
        if n > MAX_CELLS {
            return (Vec::new(), n);
        }
        let centre = frame.geo(cam.centre);
        let mut ids = Vec::with_capacity(n);
        for r in 0..rows as i64 {
            for c in 0..cols as i64 {
                let lon = gsw.lon.floor() + c as f64 + 0.5;
                let lat = gne.lat.ceil() - r as f64 - 0.5;
                ids.push(CellId::containing(lon, lat));
            }
        }
        let dist = |id: &CellId| {
            DVec2::new(
                f64::from(id.west) + 0.5 - centre.lon,
                f64::from(id.north) - 0.5 - centre.lat,
            )
            .length_squared()
        };
        ids.sort_by(|a, b| dist(a).total_cmp(&dist(b)));
        (ids, n)
    }

    /// Loads `ids` until `budget` is spent; false if some are left.
    fn load_cells(&mut self, ids: Vec<CellId>, budget: Option<Duration>) -> bool {
        let start = Instant::now();
        let mut all = true;
        for id in ids {
            self.cell_used.insert(id, self.frame_no);
            if self.cells.contains_key(&id) {
                continue;
            }
            if budget.is_some_and(|b| start.elapsed() >= b) {
                all = false;
                continue;
            }
            self.load(id);
        }
        all
    }

    /// Renders one tile; false if a cell it needs is not loaded (then it is not cached).
    fn render_tile(
        &mut self,
        frame: &MapFrame,
        mpp: f64,
        source: TerrainSource,
        tx: i64,
        ty: i64,
    ) -> (Tile, bool) {
        let n = TILE;
        let deg_per_px = mpp / frame.metres_per_degree();
        // Plane point of the tile's top-left pixel corner.
        let corner = DVec2::new(
            (tx * n as i64) as f64 * mpp,
            -((ty * n as i64) as f64) * mpp,
        );
        let top_left = frame.geo(corner);
        let (lon0, lat0) = (top_left.lon, top_left.lat);
        let mut land = vec![0u8; n * n];
        let mut complete = true;
        match source {
            TerrainSource::Cells => {
                let bilinear = mpp < MASK_METRES;
                let sharp = (MASK_METRES / mpp).max(1.0);
                for y in 0..n {
                    let lat = lat0 - (y as f64 + 0.5) * deg_per_px;
                    let mut current: Option<(CellId, Option<&TerrainCell>)> = None;
                    for x in 0..n {
                        let lon = lon0 + (x as f64 + 0.5) * deg_per_px;
                        let id = CellId::containing(lon, lat);
                        let cell = match current {
                            Some((cid, cell)) if cid == id => cell,
                            _ => {
                                let cell = match self.cells.get(&id) {
                                    Some(Slot::Cell(c, _)) => Some(c.as_ref()),
                                    Some(Slot::Sea) => None,
                                    None => {
                                        complete = false;
                                        None
                                    }
                                };
                                current = Some((id, cell));
                                cell
                            }
                        };
                        let cover =
                            cell.map_or(0.0, |c| mask_cover(c.mask(), lon, lat, bilinear, sharp));
                        land[y * n + x] = (cover * 255.0).round() as u8;
                    }
                }
            }
            TerrainSource::Map1 | TerrainSource::Map2 => {
                let map2 = match source {
                    TerrainSource::Map2 => self.map2(false),
                    _ => None,
                };
                let map1 = self.overview.clone().filter(|_| map2.is_none());
                if map2.is_some() || map1.is_some() {
                    for y in 0..n {
                        let lat = lat0 - (y as f64 + 0.5) * deg_per_px;
                        for x in 0..n {
                            let lon = lon0 + (x as f64 + 0.5) * deg_per_px;
                            let is_land = match (&map2, &map1) {
                                (Some(b), _) => b.is_land_at(lon, lat),
                                (None, Some(o)) => {
                                    o.relief_at(GeoPos::new(lon, lat, 0.0)) > SEA_LEVEL_RELIEF
                                }
                                (None, None) => false,
                            };
                            if is_land {
                                land[y * n + x] = 255;
                            }
                        }
                    }
                }
            }
        }
        // The relief for the shading: the overview raster (the finer raster is kept only as
        // land bits, `overview::LandBits`, to save memory).
        let mut relief = vec![SEA_LEVEL_RELIEF; n * n];
        let raster = self.overview.clone();
        if let Some(o) = raster {
            for y in 0..n {
                let lat = lat0 - (y as f64 + 0.5) * deg_per_px;
                for x in 0..n {
                    let lon = lon0 + (x as f64 + 0.5) * deg_per_px;
                    relief[y * n + x] = o.relief_at(GeoPos::new(lon, lat, 0.0));
                }
            }
        }
        let ink = if source == TerrainSource::Cells {
            let cam = MapCamera {
                centre: corner + DVec2::new(n as f64 * 0.5 * mpp, -(n as f64) * 0.5 * mpp),
                mpp,
            };
            self.coast_ink(&cam, frame, n)
        } else {
            vec![0; n * n]
        };
        (
            Tile {
                land,
                ink,
                relief,
                used: self.frame_no,
            },
            complete,
        )
    }

    /// The loaded cells' vector coastlines drawn into an `n` × `n` alpha layer.
    fn coast_ink(&mut self, cam: &MapCamera, frame: &MapFrame, n: usize) -> Vec<u8> {
        let size = DVec2::splat(n as f64);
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
        let mut c = Canvas::new(n as u32, n as u32, [0, 0, 0, 0]);
        let width = if cam.mpp < 50.0 { 1.6 } else { 1.1 };
        let white = [255, 255, 255, 255];
        for set in lines {
            for line in set.iter() {
                let pts: Vec<DVec2> = line
                    .points
                    .iter()
                    .map(|p| cam.to_screen(frame.plane(GeoPos::new(p.x, p.y, 0.0)), size))
                    .collect();
                c.polyline(&pts, width, white);
                if line.closed && pts.len() > 2 {
                    c.line(pts[pts.len() - 1], pts[0], width, white);
                }
            }
        }
        c.image().pixels.chunks_exact(4).map(|p| p[3]).collect()
    }
}

/// Reads `Map2`'s land bits from its file in chunks (the thread body).
fn read_map2(file: &std::path::Path) -> Option<LandBits> {
    let start = Instant::now();
    let name = opensh_world::overview::MAP2_PATH;
    let (w, h) = opensh_formats::raw::Raster::dimensions_from_name(name)?;
    let bits = std::fs::File::open(file)
        .and_then(|f| LandBits::read(f, w, h, SEA_LEVEL_RELIEF))
        .inspect_err(|e| tracing::warn!("map: {name}: {e}"))
        .ok()?;
    tracing::debug!(
        "map: {name} read in {:.2?} ({:.1} MB of land bits)",
        start.elapsed(),
        bits.bytes() as f64 / 1e6
    );
    Some(bits)
}

/// Copies a tile into the coverage with its top-left at `at` (screen pixels).
fn blit(out: &mut Coverage, tile: &Tile, at: (i64, i64)) {
    let n = TILE as i64;
    let (w, h) = (out.width as i64, out.height as i64);
    let x0 = at.0.max(0);
    let x1 = (at.0 + n).min(w);
    if x1 <= x0 {
        return;
    }
    for y in at.1.max(0)..(at.1 + n).min(h) {
        let src = ((y - at.1) * n + (x0 - at.0)) as usize;
        let dst = (y * w + x0) as usize;
        let len = (x1 - x0) as usize;
        out.land[dst..dst + len].copy_from_slice(&tile.land[src..src + len]);
        out.ink[dst..dst + len].copy_from_slice(&tile.ink[src..src + len]);
        out.relief[dst..dst + len].copy_from_slice(&tile.relief[src..src + len]);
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
    fn an_empty_chart_is_all_sea_and_tiles_are_reused() {
        let mut chart = Chart::default();
        let cam = MapCamera {
            centre: DVec2::new(1234.0, -987.0),
            mpp: 100.0,
        };
        let frame = MapFrame::new((48.0, -5.0));
        for source in [
            TerrainSource::Map1,
            TerrainSource::Map2,
            TerrainSource::Cells,
        ] {
            let (c, complete) = chart.coverage(&cam, &frame, (300, 200), source, None);
            assert!(complete);
            assert_eq!((c.width, c.height), (300, 200));
            assert!(c.land.iter().all(|&v| v == 0));
        }
        let tiles = chart.tiles.len();
        assert!(tiles > 0);
        // A small pan reuses the cached tiles.
        let moved = MapCamera {
            centre: cam.centre + DVec2::new(500.0, 0.0),
            ..cam
        };
        chart.coverage(&moved, &frame, (300, 200), TerrainSource::Map1, None);
        assert!(chart.tiles.len() <= tiles + 2);
    }

    #[test]
    fn blit_clips_at_the_edges() {
        let tile = Tile {
            land: vec![7; TILE * TILE],
            ink: vec![1; TILE * TILE],
            relief: vec![2; TILE * TILE],
            used: 0,
        };
        let mut out = Coverage {
            width: 10,
            height: 10,
            land: vec![0; 100],
            ink: vec![0; 100],
            relief: vec![0; 100],
        };
        blit(&mut out, &tile, (-250, 5));
        assert_eq!(out.land[5 * 10], 7);
        assert_eq!(out.land[5 * 10 + 6], 0, "the tile ends at x = 6");
        assert_eq!(out.land[4 * 10], 0, "the tile starts at y = 5");
    }
}
