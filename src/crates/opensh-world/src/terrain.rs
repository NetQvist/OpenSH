//! The terrain database: one-degree cells of land mask and relief from the BFI/BFD archive
//! (`notes/formats/bfd.md`), decoded on demand.
//!
//! [`TerrainDatabase`] holds only the parsed index and an open file handle; it reads one
//! cell's entries with positional reads (no shared cursor), so it is `Send + Sync` and many
//! worker threads can decode cells at once (ADR 0010). [`CellCache`] is a small LRU of
//! decoded cells for a single owner (e.g. the streaming thread), handing out `Arc`s.
//!
//! Cell geometry (degrees; `x` east, rows north first):
//! - Mask: 601 × 601 pixels, pixel `(x, y)` at `lon = west + x / 600`,
//!   `lat = north - y / 600` (the last row/column is the neighbour's first).
//! - Heights: the cell's own 121 × 121 relief samples, 1/120 degree apart, from the west /
//!   north edge to the east / south edge inclusive: relief index `i` lies at
//!   `(i - 3) / 120` degrees from the edge (Likely, `bfd.md`: the mission editor's land-unit
//!   heights fit offset 3 on both axes clearly better than 2; the land mask agrees slightly
//!   better with 2).

use std::collections::HashMap;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use glam::DVec2;
use opensh_core::coords::GeoPos;
use opensh_formats::bfd::{self, BfdIndex, CellId, EntryRange, MASK_SIDE, RELIEF_SIDE};
use opensh_vfs::Vfs;

use crate::coast::{self, Coastline};
use crate::{WorldError, relief};

/// Virtual path of the index.
pub const BFI_PATH: &str = "data/Terrain/Data/TerrainData.BFI";
/// Virtual path of the data.
pub const BFD_PATH: &str = "data/Terrain/Data/TerrainData.BFD";

/// Mask pixels per degree.
pub const MASK_PER_DEGREE: usize = MASK_SIDE - 1;
/// Height samples per side of a cell (120 per degree + the shared edge).
pub const HEIGHT_SIDE: usize = 121;
/// Index in the relief grid of the sample on the cell's west / north edge (Likely, see the
/// module docs).
pub const RELIEF_FIRST: usize = 3;

/// What a land-mask pixel says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MaskClass {
    /// 0: sea.
    Sea,
    /// 1: land.
    Land,
    /// Any other value. Only OAE has one: 255, in 15 cells (all land around western Lake
    /// Ontario / Lake Erie, where OAE made the lakes water, and a few pixels near Brest). It
    /// behaves as land there (Likely, `bfd.md`), so [`MaskClass::is_land`] counts it as land.
    Other(u8),
}

impl MaskClass {
    /// Classifies a mask byte.
    pub fn from_byte(v: u8) -> Self {
        match v {
            0 => MaskClass::Sea,
            1 => MaskClass::Land,
            v => MaskClass::Other(v),
        }
    }

    /// True for land: any non-zero mask value (see [`MaskClass::Other`]).
    pub fn is_land(self) -> bool {
        self != MaskClass::Sea
    }
}

/// One decoded one-degree cell. Immutable; share it with `Arc`.
#[derive(Debug, Clone)]
pub struct TerrainCell {
    id: CellId,
    mask: Vec<u8>,
    relief: Vec<u8>,
    heights: Vec<f32>,
}

impl TerrainCell {
    /// Builds a cell from decoded grids (`MASK_SIDE²` mask bytes, `RELIEF_SIDE²` relief
    /// bytes), as returned by `opensh_formats::bfd`.
    pub fn from_grids(id: CellId, mask: Vec<u8>, relief: Vec<u8>) -> Result<Self, WorldError> {
        if mask.len() != MASK_SIDE * MASK_SIDE || relief.len() != RELIEF_SIDE * RELIEF_SIDE {
            return Err(WorldError::Inconsistent(format!(
                "cell {}: grids of {} / {} samples",
                id.label(),
                mask.len(),
                relief.len()
            )));
        }
        let mut heights = Vec::with_capacity(HEIGHT_SIDE * HEIGHT_SIDE);
        for y in 0..HEIGHT_SIDE {
            let row = (y + RELIEF_FIRST) * RELIEF_SIDE + RELIEF_FIRST;
            heights.extend(
                relief[row..row + HEIGHT_SIDE]
                    .iter()
                    .map(|&v| relief::metres(v)),
            );
        }
        Ok(TerrainCell {
            id,
            mask,
            relief,
            heights,
        })
    }

    /// The cell's id (west and north edge).
    pub fn id(&self) -> CellId {
        self.id
    }

    /// South-west and north-east corners in degrees (lon, lat).
    pub fn bounds(&self) -> (DVec2, DVec2) {
        let (w, n) = (f64::from(self.id.west), f64::from(self.id.north));
        (DVec2::new(w, n - 1.0), DVec2::new(w + 1.0, n))
    }

    /// The raw mask, `MASK_SIDE²` bytes, north row first.
    pub fn mask(&self) -> &[u8] {
        &self.mask
    }

    /// The raw relief grid, `RELIEF_SIDE²` bytes, north row first, including the aprons.
    pub fn relief(&self) -> &[u8] {
        &self.relief
    }

    /// Heights in metres of the cell's own samples, `HEIGHT_SIDE²`, north row first
    /// (provisional scale, see [`relief`]).
    pub fn heights(&self) -> &[f32] {
        &self.heights
    }

    /// The mask class of pixel (`x`, `y`), clamped into the grid.
    pub fn mask_class(&self, x: usize, y: usize) -> MaskClass {
        let (x, y) = (x.min(MASK_SIDE - 1), y.min(MASK_SIDE - 1));
        MaskClass::from_byte(self.mask[y * MASK_SIDE + x])
    }

    /// Fraction of mask pixels that are land (non-zero).
    pub fn land_fraction(&self) -> f64 {
        let land = self.mask.iter().filter(|&&v| v != 0).count();
        land as f64 / self.mask.len() as f64
    }

    /// Fractional mask coordinates of a position (not clamped).
    fn mask_coords(&self, lon: f64, lat: f64) -> DVec2 {
        let dlon = opensh_core::coords::wrap_lon(lon - f64::from(self.id.west));
        let dlat = f64::from(self.id.north) - lat;
        DVec2::new(dlon, dlat) * MASK_PER_DEGREE as f64
    }

    /// The mask class at a position in degrees (nearest pixel; positions outside the cell
    /// are clamped to its border).
    pub fn mask_at(&self, pos: GeoPos) -> MaskClass {
        let p = self.mask_coords(pos.lon, pos.lat).round();
        let max = (MASK_SIDE - 1) as f64;
        self.mask_class(p.x.clamp(0.0, max) as usize, p.y.clamp(0.0, max) as usize)
    }

    /// The relief value at a position in degrees, bilinear between the cell's own relief
    /// samples (fractional byte; positions outside the cell are clamped to its border).
    pub fn relief_at(&self, pos: GeoPos) -> f32 {
        let p = self.mask_coords(pos.lon, pos.lat) / 5.0; // 5 mask pixels per relief step
        let max = (HEIGHT_SIDE - 1) as f64;
        let (fx, fy) = (p.x.clamp(0.0, max), p.y.clamp(0.0, max));
        let (x0, y0) = (
            (fx as usize).min(HEIGHT_SIDE - 2),
            (fy as usize).min(HEIGHT_SIDE - 2),
        );
        let (tx, ty) = ((fx - x0 as f64) as f32, (fy - y0 as f64) as f32);
        let r = |x: usize, y: usize| {
            f32::from(self.relief[(y + RELIEF_FIRST) * RELIEF_SIDE + x + RELIEF_FIRST])
        };
        let top = r(x0, y0) + (r(x0 + 1, y0) - r(x0, y0)) * tx;
        let bottom = r(x0, y0 + 1) + (r(x0 + 1, y0 + 1) - r(x0, y0 + 1)) * tx;
        top + (bottom - top) * ty
    }

    /// Height in metres at a position in degrees: the relief bilinear in byte space, then
    /// converted ([`relief::metres_f`]; the engine's own heights behave so, `bfd.md`).
    pub fn height_at(&self, pos: GeoPos) -> f32 {
        relief::metres_f(self.relief_at(pos))
    }

    /// Coastlines of the land mask (land = non-zero), land on the left, in degrees. Lines
    /// that are not closed end on the cell border and continue in the neighbour.
    pub fn coastlines(&self) -> Vec<Coastline> {
        let (w, n) = (f64::from(self.id.west), f64::from(self.id.north));
        let scale = 1.0 / MASK_PER_DEGREE as f64;
        coast::contours(MASK_SIDE, MASK_SIDE, |x, y| {
            self.mask[y * MASK_SIDE + x] != 0
        })
        .into_iter()
        .map(|c| Coastline {
            points: c
                .points
                .iter()
                .map(|p| DVec2::new(w + p.x * scale, n - p.y * scale))
                .collect(),
            closed: c.closed,
        })
        .collect()
    }
}

/// The terrain archive of one data set, opened through the VFS.
#[derive(Debug)]
pub struct TerrainDatabase {
    index: BfdIndex,
    file: File,
    path: PathBuf,
}

impl TerrainDatabase {
    /// Opens the index and the data file (read-only). Reads only the index (~3.5 MB).
    pub fn open(vfs: &Vfs) -> Result<Self, WorldError> {
        let index =
            BfdIndex::parse(&vfs.read(BFI_PATH)?).map_err(|e| WorldError::format(BFI_PATH, e))?;
        let entry = vfs
            .entry(BFD_PATH)
            .ok_or_else(|| opensh_vfs::VfsError::NotFound(BFD_PATH.to_string()))?;
        if entry.size != index.data_len() {
            return Err(WorldError::Inconsistent(format!(
                "{BFD_PATH} has {} bytes, the index lists {}",
                entry.size,
                index.data_len()
            )));
        }
        let path = entry.real.clone();
        let file = File::open(&path).map_err(|source| WorldError::Io {
            path: path.clone(),
            source,
        })?;
        tracing::debug!(cells = index.cells().count(), "terrain database opened");
        Ok(TerrainDatabase { index, file, path })
    }

    /// The parsed index.
    pub fn index(&self) -> &BfdIndex {
        &self.index
    }

    /// Reads and decodes one cell.
    pub fn load_cell(&self, id: CellId) -> Result<TerrainCell, WorldError> {
        let entries = self
            .index
            .cell(id)
            .ok_or_else(|| WorldError::MissingCell(id.label()))?;
        let what = |kind: &str| format!("{BFD_PATH} {} {kind}", id.label());
        let mask = bfd::decode_mask(&self.read_entry(entries.mask)?)
            .map_err(|e| WorldError::format(what("mask"), e))?;
        let relief = bfd::decode_relief(&self.read_entry(entries.relief)?)
            .map_err(|e| WorldError::format(what("relief"), e))?;
        TerrainCell::from_grids(id, mask, relief)
    }

    /// Reads the cell containing a position.
    pub fn load_cell_at(&self, pos: GeoPos) -> Result<TerrainCell, WorldError> {
        self.load_cell(CellId::containing(pos.lon, pos.lat))
    }

    /// The raw bytes of one entry.
    pub fn read_entry(&self, entry: EntryRange) -> Result<Vec<u8>, WorldError> {
        let mut buf = vec![0; entry.size as usize];
        read_exact_at(&self.file, &mut buf, entry.offset).map_err(|source| WorldError::Io {
            path: self.path.clone(),
            source,
        })?;
        Ok(buf)
    }

    /// The real file behind the data.
    pub fn data_path(&self) -> &Path {
        &self.path
    }
}

/// Positional read that does not move a shared cursor (safe from many threads).
#[cfg(windows)]
fn read_exact_at(file: &File, mut buf: &mut [u8], mut offset: u64) -> std::io::Result<()> {
    use std::os::windows::fs::FileExt;
    while !buf.is_empty() {
        match file.seek_read(buf, offset)? {
            0 => return Err(std::io::ErrorKind::UnexpectedEof.into()),
            n => {
                buf = &mut buf[n..];
                offset += n as u64;
            }
        }
    }
    Ok(())
}

/// Positional read that does not move a shared cursor (safe from many threads).
#[cfg(unix)]
fn read_exact_at(file: &File, buf: &mut [u8], offset: u64) -> std::io::Result<()> {
    std::os::unix::fs::FileExt::read_exact_at(file, buf, offset)
}

/// A least-recently-used cache of decoded cells, owned by one thread (e.g. the terrain
/// streamer). Cells are handed out as `Arc` so other threads can keep using them after
/// eviction.
#[derive(Debug)]
pub struct CellCache {
    capacity: usize,
    tick: u64,
    cells: HashMap<CellId, (Arc<TerrainCell>, u64)>,
}

impl CellCache {
    /// A cache holding at most `capacity` cells (at least 1). A decoded cell takes about
    /// 0.45 MB.
    pub fn new(capacity: usize) -> Self {
        CellCache {
            capacity: capacity.max(1),
            tick: 0,
            cells: HashMap::new(),
        }
    }

    /// Number of cached cells.
    pub fn len(&self) -> usize {
        self.cells.len()
    }

    /// True if nothing is cached.
    pub fn is_empty(&self) -> bool {
        self.cells.is_empty()
    }

    /// A cached cell (marks it as recently used).
    pub fn get(&mut self, id: CellId) -> Option<Arc<TerrainCell>> {
        self.tick += 1;
        let tick = self.tick;
        self.cells.get_mut(&id).map(|(cell, used)| {
            *used = tick;
            Arc::clone(cell)
        })
    }

    /// Adds a decoded cell (e.g. from a worker), evicting the least recently used one if
    /// full.
    pub fn insert(&mut self, cell: Arc<TerrainCell>) {
        self.tick += 1;
        if !self.cells.contains_key(&cell.id()) && self.cells.len() >= self.capacity {
            // Ties cannot happen: every access has its own tick.
            if let Some(oldest) = self
                .cells
                .iter()
                .min_by_key(|(_, (_, t))| *t)
                .map(|(k, _)| *k)
            {
                self.cells.remove(&oldest);
            }
        }
        self.cells.insert(cell.id(), (cell, self.tick));
    }

    /// The cell from the cache, or loaded from `db` and cached.
    pub fn get_or_load(
        &mut self,
        db: &TerrainDatabase,
        id: CellId,
    ) -> Result<Arc<TerrainCell>, WorldError> {
        if let Some(cell) = self.get(id) {
            return Ok(cell);
        }
        let cell = Arc::new(db.load_cell(id)?);
        self.insert(Arc::clone(&cell));
        Ok(cell)
    }
}

/// The cells within `radius` cells (Chebyshev distance) of the cell containing `center`,
/// nearest first (ties in a fixed order), for streaming. Wraps across the date line; rows
/// beyond the poles are skipped.
pub fn cells_around(center: GeoPos, radius: u16) -> Vec<CellId> {
    let c = CellId::containing(center.lon, center.lat);
    let r = i32::from(radius);
    let mut out = Vec::new();
    for dy in -r..=r {
        for dx in -r..=r {
            let north = i32::from(c.north) - dy;
            let west = (i32::from(c.west) + dx + 180).rem_euclid(360) - 180;
            if let Some(id) = CellId::new(west as i16, north as i16) {
                out.push((dx.abs().max(dy.abs()), dx * dx + dy * dy, id));
            }
        }
    }
    out.sort_by_key(|&(ring, d2, id)| (ring, d2, id));
    // A radius over 180 reaches columns twice; keep the nearest.
    let mut seen = std::collections::HashSet::new();
    out.into_iter()
        .filter_map(|(_, _, id)| seen.insert(id).then_some(id))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cell(mask: impl Fn(usize, usize) -> u8, relief: impl Fn(usize, usize) -> u8) -> TerrainCell {
        let mut m = Vec::with_capacity(MASK_SIDE * MASK_SIDE);
        for y in 0..MASK_SIDE {
            m.extend((0..MASK_SIDE).map(|x| mask(x, y)));
        }
        let mut r = Vec::with_capacity(RELIEF_SIDE * RELIEF_SIDE);
        for y in 0..RELIEF_SIDE {
            r.extend((0..RELIEF_SIDE).map(|x| relief(x, y)));
        }
        TerrainCell::from_grids(CellId::new(-5, 49).unwrap(), m, r).unwrap()
    }

    #[test]
    fn geometry_and_sampling() {
        // Land in the west half of the mask; relief rises eastwards by column.
        let c = cell(|x, _| u8::from(x < 300), |x, _| 46 + x as u8);
        assert_eq!(c.bounds(), (DVec2::new(-5.0, 48.0), DVec2::new(-4.0, 49.0)));
        assert_eq!(c.mask_at(GeoPos::new(-4.9, 48.5, 0.0)), MaskClass::Land);
        assert_eq!(c.mask_at(GeoPos::new(-4.1, 48.5, 0.0)), MaskClass::Sea);
        assert_eq!(c.mask_at(GeoPos::new(100.0, -60.0, 0.0)), MaskClass::Sea); // clamped
        // West edge sample = relief index 3 (value 49); halfway between samples the byte
        // interpolates before conversion.
        let west = c.height_at(GeoPos::new(-5.0, 48.5, 0.0));
        assert_eq!(west, relief::metres(49));
        let mid = GeoPos::new(-5.0 + 0.5 / 120.0, 48.5, 0.0);
        assert!((c.relief_at(mid) - 49.5).abs() < 1e-4);
        assert_eq!(c.height_at(mid), relief::metres_f(49.5));
        let east = c.height_at(GeoPos::new(-4.0, 48.5, 0.0));
        assert_eq!(east, relief::metres(46 + 123));
        assert_eq!(c.heights().len(), HEIGHT_SIDE * HEIGHT_SIDE);
        assert!((c.land_fraction() - 300.0 / 601.0).abs() < 1e-9);
        assert_eq!(MaskClass::from_byte(255), MaskClass::Other(255));
        assert!(MaskClass::Other(255).is_land() && !MaskClass::Sea.is_land());
        assert!(TerrainCell::from_grids(c.id(), vec![0; 3], vec![0; 3]).is_err());
    }

    #[test]
    fn coastline_in_degrees() {
        let c = cell(|x, _| u8::from(x < 300), |_, _| 46);
        let lines = c.coastlines();
        assert_eq!(lines.len(), 1);
        let l = &lines[0];
        assert!(!l.closed);
        let lon = -5.0 + 299.5 / 600.0;
        // Land (west) on the left: the line runs north.
        assert_eq!(l.points, [DVec2::new(lon, 48.0), DVec2::new(lon, 49.0)]);
    }

    #[test]
    fn cache_evicts_least_recently_used() {
        let mut cache = CellCache::new(2);
        let mk = |w: i16| {
            let mut c = cell(|_, _| 0, |_, _| 0);
            c.id = CellId::new(w, 0).unwrap();
            Arc::new(c)
        };
        cache.insert(mk(1));
        cache.insert(mk(2));
        assert!(cache.get(CellId::new(1, 0).unwrap()).is_some()); // 1 is now newer than 2
        cache.insert(mk(3));
        assert_eq!(cache.len(), 2);
        assert!(cache.get(CellId::new(2, 0).unwrap()).is_none());
        assert!(cache.get(CellId::new(1, 0).unwrap()).is_some());
        assert!(cache.get(CellId::new(3, 0).unwrap()).is_some());
        cache.insert(mk(3)); // re-insert does not evict
        assert_eq!(cache.len(), 2);
    }

    #[test]
    fn streaming_ring_order() {
        let ids = cells_around(GeoPos::new(179.5, 89.5, 0.0), 1);
        assert_eq!(ids[0].label(), "E179N090");
        // Wraps east to -180, skips the row beyond the north pole: 2 rows x 3 columns.
        assert_eq!(ids.len(), 6);
        assert!(ids.iter().any(|c| c.west == -180));
        assert_eq!(cells_around(GeoPos::new(0.5, 0.5, 0.0), 2).len(), 25);
        assert_eq!(
            cells_around(GeoPos::new(0.5, 0.5, 0.0), 200).len(),
            360 * 180
        );
    }

    #[test]
    fn database_is_send_and_sync() {
        fn check<T: Send + Sync>() {}
        check::<TerrainDatabase>();
        check::<TerrainCell>();
        check::<CellCache>();
    }
}
