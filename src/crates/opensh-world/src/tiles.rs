//! Terrain tiles for rendering: a quadtree of square tiles in map metres (ADR 0014) around
//! the camera, finer near it (`documentation/world.md`, "Terrain tiles").
//!
//! - [`select_tiles`] picks the tiles for an eye position: top-level tiles cover a square
//!   of `range` around the eye; a tile is split into four while the eye is closer than
//!   `split` × its size, down to level 0. Neighbouring tiles then differ by at most one
//!   level for `split` ≥ 2 (the renderer hides the remaining cracks with skirts).
//! - [`build_tile`] samples the terrain database on a `(quads + 1)²` vertex grid: relief
//!   heights (bilinear in byte space, `relief`), the land mask shaping the waterline, normals,
//!   the morph heights of the parent grid and the land-cover blend. Plain CPU data; the
//!   renderer uploads it (`opensh_render::terrain`).
//!
//! The waterline: the mask (200 m) is finer than the relief (1 km), so the mask decides
//! where the coast is (as in the coastline extraction): the bilinear land coverage `c` of the
//! mask gives a signed distance proxy `d = (c − 0.5) · 200 m` (±100 m at most); land rises
//! from 0 m at `d = 0` to the relief height over 100 m (plus a 2 % beach slope), sea falls
//! to the sea floor the same way (plus a 5 % shelf slope; the floor is the relief's depth
//! plus the fill for water without bathymetry, `relief::sea_floor_f`). The 0 m contour of the mesh is
//! therefore the mask's coastline (OpenSH choice for the shape across the coast; the data
//! says only where the coast is).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use glam::{DVec2, DVec3};
use opensh_core::coords::{GeoPos, METRES_PER_DEGREE};
use opensh_formats::bfd::{CellId, MASK_SIDE};

use crate::landcover::LandCover;
use crate::relief;
use crate::terrain::{CellCache, MASK_PER_DEGREE, TerrainCell, TerrainDatabase};

/// Mask pixel size in map metres (200 m).
pub const MASK_PIXEL: f64 = METRES_PER_DEGREE / MASK_PER_DEGREE as f64;
/// Relief sample spacing in map metres (1 km).
pub const RELIEF_SPACING: f64 = METRES_PER_DEGREE / 120.0;
/// Land slope next to the waterline (2 %: 2 m over the 100 m ramp; OpenSH choice).
const BEACH_SLOPE: f64 = 0.02;
/// Sea-floor slope next to the waterline (5 %; OpenSH choice).
const SHELF_SLOPE: f64 = 0.05;
/// Width of the ramp from the waterline to the relief height (metres; OpenSH choice, one
/// half mask pixel, the most the bilinear coverage resolves).
const COAST_RAMP: f64 = 0.5 * MASK_PIXEL;

/// Level-of-detail parameters. Defaults: 50 m vertex spacing at level 0, 64 quads per tile
/// side (3.2 km tiles), 8 levels (top tiles 409.6 km), 120 km range, split at 2.5 × size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LodSettings {
    /// Vertex spacing of level 0 in metres.
    pub base_spacing: f64,
    /// Quads per tile side (even; vertices per side = quads + 1).
    pub quads: u32,
    /// Number of levels (level `levels − 1` is the top).
    pub levels: u8,
    /// Tiles farther than this from the eye (horizontally) are not selected.
    pub range: f64,
    /// A tile splits while the eye is closer than `split` × its size.
    pub split: f64,
}

impl Default for LodSettings {
    fn default() -> Self {
        LodSettings {
            base_spacing: 50.0,
            quads: 64,
            levels: 8,
            range: 120_000.0,
            split: 2.5,
        }
    }
}

impl LodSettings {
    /// Clamped to workable values (quads even, 2..=256; 1..=16 levels; positive sizes).
    pub fn sanitized(self) -> Self {
        let quads = (self.quads.clamp(2, 256) / 2) * 2;
        LodSettings {
            base_spacing: if self.base_spacing.is_finite() {
                self.base_spacing.clamp(1.0, 10_000.0)
            } else {
                50.0
            },
            quads,
            levels: self.levels.clamp(1, 16),
            range: if self.range.is_finite() {
                self.range.clamp(1_000.0, 2_000_000.0)
            } else {
                120_000.0
            },
            split: if self.split.is_finite() {
                self.split.clamp(1.0, 8.0)
            } else {
                2.5
            },
        }
    }

    /// Tile edge length of `level` in metres.
    pub fn tile_size(&self, level: u8) -> f64 {
        self.base_spacing * f64::from(self.quads) * f64::from(1u32 << level)
    }

    /// Vertex spacing of `level` in metres.
    pub fn spacing(&self, level: u8) -> f64 {
        self.base_spacing * f64::from(1u32 << level)
    }

    /// Camera distances where a tile of `level` starts and ends morphing towards its
    /// parent's grid: the coarser neighbour begins at `2 · split · size` (see
    /// [`select_tiles`]), the morph runs over the last quarter before it.
    pub fn morph_range(&self, level: u8) -> [f32; 2] {
        let end = 2.0 * self.split * self.tile_size(level);
        [(0.75 * end) as f32, end as f32]
    }
}

/// A tile of the quadtree: level and integer position (tile `x` spans
/// `[x · size, (x + 1) · size)` in world `x`, likewise `z`; `z` grows southwards).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TileKey {
    /// LOD level, 0 = finest.
    pub level: u8,
    /// Column (world x / size).
    pub x: i32,
    /// Row (world z / size).
    pub z: i32,
}

impl TileKey {
    /// World (x, z) of the tile's north-west corner (minimum x and z).
    pub fn origin(&self, s: &LodSettings) -> DVec2 {
        let size = s.tile_size(self.level);
        DVec2::new(f64::from(self.x) * size, f64::from(self.z) * size)
    }

    /// The tile one level up that contains this one.
    pub fn parent(&self) -> TileKey {
        TileKey {
            level: self.level + 1,
            x: self.x.div_euclid(2),
            z: self.z.div_euclid(2),
        }
    }

    /// The four tiles one level down.
    pub fn children(&self) -> [TileKey; 4] {
        let (l, x, z) = (self.level.saturating_sub(1), self.x * 2, self.z * 2);
        [
            TileKey { level: l, x, z },
            TileKey {
                level: l,
                x: x + 1,
                z,
            },
            TileKey {
                level: l,
                x,
                z: z + 1,
            },
            TileKey {
                level: l,
                x: x + 1,
                z: z + 1,
            },
        ]
    }

    /// True if `self` is `other` or lies inside it.
    pub fn within(&self, other: &TileKey) -> bool {
        if self.level > other.level {
            return false;
        }
        let shift = other.level - self.level;
        (self.x >> shift) == other.x && (self.z >> shift) == other.z
    }

    /// A unique 64-bit id (level in the top byte, then 28 bits each for x and z).
    pub fn id(&self) -> u64 {
        let m = (1u64 << 28) - 1;
        (u64::from(self.level) << 56) | ((self.x as u64 & m) << 28) | (self.z as u64 & m)
    }

    /// Horizontal distance from `p` (world x, z) to the tile's square.
    pub fn distance(&self, s: &LodSettings, p: DVec2) -> f64 {
        let o = self.origin(s);
        let size = s.tile_size(self.level);
        let dx = (o.x - p.x).max(p.x - (o.x + size)).max(0.0);
        let dz = (o.y - p.y).max(p.y - (o.y + size)).max(0.0);
        (dx * dx + dz * dz).sqrt()
    }
}

/// The tiles to draw for an eye at world position `eye` (x, height, z), finest first then
/// by distance. The eye's height counts in the split distance, so a high eye uses coarser
/// tiles.
pub fn select_tiles(eye: DVec3, s: &LodSettings) -> Vec<TileKey> {
    select_tiles_with_margin(eye, s).0
}

/// [`select_tiles`] and how far the eye may move (metres, in any direction) with the same
/// tiles selected: the smallest gap between a tile's distance and the range or split
/// distance it was tested against. Both distances change by at most the eye's move (the
/// distance to a box, and its hypotenuse with the height), so an eye less than the margin
/// from this one selects the same set (the order by distance may differ).
pub fn select_tiles_with_margin(eye: DVec3, s: &LodSettings) -> (Vec<TileKey>, f64) {
    let s = s.sanitized();
    let top = s.levels - 1;
    let size = s.tile_size(top);
    let p = DVec2::new(eye.x, eye.z);
    let height = eye.y.abs();
    // One more top tile on each side than can be in range: they fail the range test and
    // bound the margin until a new column or row could come in.
    let (x0, x1) = (
        ((p.x - s.range) / size).floor() as i32 - 1,
        ((p.x + s.range) / size).floor() as i32 + 1,
    );
    let (z0, z1) = (
        ((p.y - s.range) / size).floor() as i32 - 1,
        ((p.y + s.range) / size).floor() as i32 + 1,
    );
    let mut out = Vec::new();
    let mut stack = Vec::new();
    let mut margin = f64::INFINITY;
    for z in z0..=z1 {
        for x in x0..=x1 {
            stack.push(TileKey { level: top, x, z });
        }
    }
    while let Some(t) = stack.pop() {
        let d = t.distance(&s, p);
        margin = margin.min((d - s.range).abs());
        if d > s.range {
            continue;
        }
        let d3 = (d * d + height * height).sqrt();
        if t.level > 0 {
            let split = s.split * s.tile_size(t.level);
            margin = margin.min((d3 - split).abs());
            if d3 < split {
                stack.extend(t.children());
                continue;
            }
        }
        out.push(t);
    }
    out.sort_by(|a, b| {
        a.level
            .cmp(&b.level)
            .then(a.distance(&s, p).total_cmp(&b.distance(&s, p)))
            .then(a.cmp(b))
    });
    (out, margin)
}

/// Keeps the tiles none of whose ancestors is in `covers` (a tile is not its own
/// ancestor); the order is kept. A walk up each tile's ancestors (a few levels) instead of
/// testing every pair.
pub fn drop_covered(keys: &mut Vec<TileKey>, covers: &HashSet<TileKey>) {
    let Some(top) = covers.iter().map(|c| c.level).max() else {
        return;
    };
    keys.retain(|k| {
        let mut a = *k;
        while a.level < top {
            a = a.parent();
            if covers.contains(&a) {
                return false;
            }
        }
        true
    });
}

/// Where cells come from: the database through a cache, or (tests) a fixed set.
pub trait CellSource {
    /// The decoded cell, or `None` if the archive has no such cell (treated as deep sea).
    fn cell(&mut self, id: CellId) -> Option<Arc<TerrainCell>>;
}

/// Cells from a database through an LRU cache (the streaming worker's source).
#[derive(Debug)]
pub struct DbCells<'a> {
    /// The archive.
    pub db: &'a TerrainDatabase,
    /// The worker's cache.
    pub cache: &'a mut CellCache,
}

impl CellSource for DbCells<'_> {
    fn cell(&mut self, id: CellId) -> Option<Arc<TerrainCell>> {
        match self.cache.get_or_load(self.db, id) {
            Ok(c) => Some(c),
            Err(e) => {
                tracing::debug!("terrain cell {}: {e}", id.label());
                None
            }
        }
    }
}

impl CellSource for HashMap<CellId, Arc<TerrainCell>> {
    fn cell(&mut self, id: CellId) -> Option<Arc<TerrainCell>> {
        self.get(&id).cloned()
    }
}

/// Point sampling of relief and land mask across cells (remembers the last cell).
struct Sampler<'s, S: CellSource> {
    source: &'s mut S,
    last: Option<(CellId, Option<Arc<TerrainCell>>)>,
}

impl<S: CellSource> Sampler<'_, S> {
    fn cell(&mut self, id: CellId) -> Option<Arc<TerrainCell>> {
        if let Some((last, cell)) = &self.last
            && *last == id
        {
            return cell.clone();
        }
        let cell = self.source.cell(id);
        self.last = Some((id, cell.clone()));
        cell
    }

    /// (relief byte, land coverage 0..1) at world (x, z).
    fn point(&mut self, x: f64, z: f64) -> (f32, f32) {
        let lon = opensh_core::coords::wrap_lon(x / METRES_PER_DEGREE);
        let lat = (-z / METRES_PER_DEGREE).clamp(-89.999_999, 89.999_999);
        let id = CellId::containing(lon, lat);
        let Some(cell) = self.cell(id) else {
            return (0.0, 0.0);
        };
        let pos = GeoPos::new(lon, lat, 0.0);
        let relief = cell.relief_at(pos);
        // Bilinear land coverage between mask pixels (pixel (x, y) at west + x / 600).
        let mx = (opensh_core::coords::wrap_lon(lon - f64::from(id.west)) * MASK_PER_DEGREE as f64)
            .clamp(0.0, (MASK_SIDE - 1) as f64);
        let my = ((f64::from(id.north) - lat) * MASK_PER_DEGREE as f64)
            .clamp(0.0, (MASK_SIDE - 1) as f64);
        let (x0, y0) = (
            (mx as usize).min(MASK_SIDE - 2),
            (my as usize).min(MASK_SIDE - 2),
        );
        let (tx, ty) = ((mx - x0 as f64) as f32, (my - y0 as f64) as f32);
        let m = cell.mask();
        let l = |x: usize, y: usize| f32::from(u8::from(m[y * MASK_SIDE + x] != 0));
        let top = l(x0, y0) + (l(x0 + 1, y0) - l(x0, y0)) * tx;
        let bottom = l(x0, y0 + 1) + (l(x0 + 1, y0 + 1) - l(x0, y0 + 1)) * tx;
        (relief, top + (bottom - top) * ty)
    }

    /// Relief and coverage averaged over a square footprint of `size` metres (box filter
    /// with up to 4 × 4 taps, so coarse tiles do not alias islands and peaks).
    fn area(&mut self, x: f64, z: f64, size: f64) -> (f32, f32) {
        let taps = ((size / MASK_PIXEL).ceil() as usize).clamp(1, 4);
        if taps == 1 {
            return self.point(x, z);
        }
        let (mut r, mut c) = (0.0, 0.0);
        let step = size / taps as f64;
        for j in 0..taps {
            for i in 0..taps {
                let (a, b) = self.point(
                    x - size / 2.0 + (i as f64 + 0.5) * step,
                    z - size / 2.0 + (j as f64 + 0.5) * step,
                );
                r += a;
                c += b;
            }
        }
        let n = (taps * taps) as f32;
        (r / n, c / n)
    }
}

/// The terrain height in metres at world (x, z) as the tiles shape it (relief and the
/// waterline rule, point-sampled; level-0 tiles interpolate these values linearly).
pub fn height_at<S: CellSource>(source: &mut S, x: f64, z: f64) -> f32 {
    let (r, c) = Sampler { source, last: None }.point(x, z);
    shape_height(r, c)
}

/// Height in metres from relief and land coverage (the waterline rule of the module docs).
/// On the sea side the floor is [`relief::sea_floor_f`] (the relief's depth plus the fill
/// for water without bathymetry), faded in over the coastal ramp.
pub fn shape_height(relief: f32, coverage: f32) -> f32 {
    let d = (f64::from(coverage) - 0.5) * MASK_PIXEL;
    let ramp = |d: f64| {
        let t = (d / COAST_RAMP).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let out = if d >= 0.0 {
        let h = f64::from(relief::metres_f(relief));
        h.max(0.0) * ramp(d) + BEACH_SLOPE * d
    } else {
        let h = f64::from(relief::sea_floor_f(relief));
        h * ramp(-d) + SHELF_SLOPE * d
    };
    out as f32
}

/// A built tile: a `side × side` vertex grid, row-major (rows along +z, columns along +x).
#[derive(Debug, Clone, PartialEq)]
pub struct TileMesh {
    /// The tile.
    pub key: TileKey,
    /// World (x, z) of vertex (0, 0) (the north-west corner).
    pub origin: DVec2,
    /// Metres between neighbouring vertices.
    pub spacing: f32,
    /// Vertices per side (`quads + 1`).
    pub side: u32,
    /// Heights in metres above sea level.
    pub heights: Vec<f32>,
    /// Heights of the parent level's grid at each vertex (equal on even/even vertices), for
    /// morphing towards the coarser neighbour (CDLOD).
    pub coarse: Vec<f32>,
    /// Unit normals (engine frame, +Y up).
    pub normals: Vec<[f32; 3]>,
    /// Per vertex: [blend towards `types[1]` (0..255), land coverage of the mask (0..255),
    /// 0, 0].
    pub attributes: Vec<[u8; 4]>,
    /// The two most common game terrain types on the tile's land (primary, secondary).
    pub types: [u8; 2],
    /// Lowest and highest height.
    pub min_height: f32,
    /// Highest height.
    pub max_height: f32,
}

impl TileMesh {
    /// True if no part of the tile reaches above `level` metres (e.g. open sea that the
    /// ocean covers).
    pub fn below(&self, level: f32) -> bool {
        self.max_height < level
    }
}

/// Builds one tile (see the module docs). `cover` adds the land-cover types (else type 0).
pub fn build_tile<S: CellSource>(
    source: &mut S,
    cover: Option<&LandCover>,
    key: TileKey,
    settings: &LodSettings,
) -> TileMesh {
    let s = settings.sanitized();
    let side = s.quads as usize + 1;
    let spacing = s.spacing(key.level);
    let origin = key.origin(&s);
    let mut sampler = Sampler { source, last: None };
    // Heights with a one-vertex border for the normals.
    let ext = side + 2;
    let mut ext_h = vec![0.0f32; ext * ext];
    let mut coverage = vec![0.0f32; side * side];
    for j in 0..ext {
        for i in 0..ext {
            let x = origin.x + (i as f64 - 1.0) * spacing;
            let z = origin.y + (j as f64 - 1.0) * spacing;
            let (r, c) = sampler.area(x, z, spacing);
            ext_h[j * ext + i] = shape_height(r, c);
            if (1..=side).contains(&i) && (1..=side).contains(&j) {
                coverage[(j - 1) * side + (i - 1)] = c;
            }
        }
    }
    let h = |i: usize, j: usize| ext_h[(j + 1) * ext + (i + 1)];
    let mut heights = Vec::with_capacity(side * side);
    let mut normals = Vec::with_capacity(side * side);
    let two_s = (2.0 * spacing) as f32;
    for j in 0..side {
        for i in 0..side {
            heights.push(h(i, j));
            let (ex, ez) = (i + 1, j + 1);
            let dx = (ext_h[ez * ext + ex + 1] - ext_h[ez * ext + ex - 1]) / two_s;
            let dz = (ext_h[(ez + 1) * ext + ex] - ext_h[(ez - 1) * ext + ex]) / two_s;
            let n = glam::Vec3::new(-dx, 1.0, -dz).normalize();
            normals.push(n.to_array());
        }
    }
    let coarse = coarse_heights(&heights, side);
    // Land cover: the two most common types on land, blended by a bilinear indicator.
    let mut types = [0u8, 0u8];
    let mut blend = vec![0u8; side * side];
    if let Some(cover) = cover {
        let type_at = |x: f64, z: f64| {
            cover.type_at(GeoPos::new(
                opensh_core::coords::wrap_lon(x / METRES_PER_DEGREE),
                -z / METRES_PER_DEGREE,
                0.0,
            ))
        };
        let mut counts = [0u32; 256];
        let step = (side / 8).max(1);
        for j in (0..side).step_by(step) {
            for i in (0..side).step_by(step) {
                let t = type_at(origin.x + i as f64 * spacing, origin.y + j as f64 * spacing);
                counts[usize::from(t)] += 1 + 3 * u32::from(coverage[j * side + i] > 0.5);
            }
        }
        let mut order: Vec<usize> = (0..256).filter(|&t| counts[t] > 0).collect();
        order.sort_by_key(|&t| (std::cmp::Reverse(counts[t]), t));
        types[0] = order.first().copied().unwrap_or(0) as u8;
        types[1] = order.get(1).copied().unwrap_or(usize::from(types[0])) as u8;
        if types[1] != types[0] {
            // Indicator of the secondary type, bilinear between land-cover pixel centres.
            let px = METRES_PER_DEGREE / 6.0;
            for j in 0..side {
                for i in 0..side {
                    let x = origin.x + i as f64 * spacing;
                    let z = origin.y + j as f64 * spacing;
                    let (fx, fz) = (x / px - 0.5, z / px - 0.5);
                    let (x0, z0) = (fx.floor(), fz.floor());
                    let (tx, tz) = (fx - x0, fz - z0);
                    let ind = |a: f64, b: f64| {
                        f64::from(u8::from(
                            type_at((a + 0.5) * px, (b + 0.5) * px) == types[1],
                        ))
                    };
                    let v = (ind(x0, z0) * (1.0 - tx) + ind(x0 + 1.0, z0) * tx) * (1.0 - tz)
                        + (ind(x0, z0 + 1.0) * (1.0 - tx) + ind(x0 + 1.0, z0 + 1.0) * tx) * tz;
                    blend[j * side + i] = (v * 255.0).round() as u8;
                }
            }
        }
    }
    let attributes = blend
        .iter()
        .zip(&coverage)
        .map(|(&b, &c)| [b, (c * 255.0).round() as u8, 0, 0])
        .collect();
    let (min_height, max_height) = heights
        .iter()
        .fold((f32::MAX, f32::MIN), |(a, b), &v| (a.min(v), b.max(v)));
    TileMesh {
        key,
        origin,
        spacing: spacing as f32,
        side: side as u32,
        heights,
        coarse,
        normals,
        attributes,
        types,
        min_height,
        max_height,
    }
}

/// The parent grid's heights at every vertex: odd rows/columns interpolate their even
/// neighbours (bilinear on the twice coarser grid).
fn coarse_heights(h: &[f32], side: usize) -> Vec<f32> {
    let at = |i: usize, j: usize| h[j * side + i];
    let mut out = Vec::with_capacity(h.len());
    for j in 0..side {
        for i in 0..side {
            let v = match (i % 2 == 1, j % 2 == 1) {
                (false, false) => at(i, j),
                (true, false) => 0.5 * (at(i - 1, j) + at(i + 1, j)),
                (false, true) => 0.5 * (at(i, j - 1) + at(i, j + 1)),
                (true, true) => {
                    0.25 * (at(i - 1, j - 1)
                        + at(i + 1, j - 1)
                        + at(i - 1, j + 1)
                        + at(i + 1, j + 1))
                }
            };
            out.push(v);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_formats::bfd::RELIEF_SIDE;

    fn settings() -> LodSettings {
        LodSettings {
            base_spacing: 100.0,
            quads: 8,
            levels: 6,
            range: 40_000.0,
            split: 2.0,
        }
    }

    #[test]
    fn keys_and_hierarchy() {
        let s = settings();
        assert_eq!(s.tile_size(0), 800.0);
        assert_eq!(s.tile_size(3), 6_400.0);
        let k = TileKey {
            level: 1,
            x: -3,
            z: 5,
        };
        assert_eq!(
            k.parent(),
            TileKey {
                level: 2,
                x: -2,
                z: 2
            }
        );
        assert!(k.children().iter().all(|c| c.within(&k) && c.parent() == k));
        assert!(k.within(&k.parent().parent()));
        assert!(!k.within(&TileKey {
            level: 2,
            x: -1,
            z: 2
        }));
        assert_eq!(k.origin(&s), DVec2::new(-4_800.0, 8_000.0));
        assert_ne!(k.id(), k.parent().id());
        assert_ne!(
            k.id(),
            TileKey {
                level: 1,
                x: 5,
                z: -3
            }
            .id()
        );
        assert_eq!(k.distance(&s, DVec2::new(-4_000.0, 8_500.0)), 0.0);
        assert_eq!(k.distance(&s, DVec2::new(-3_000.0, 8_000.0)), 200.0);
    }

    #[test]
    fn selection_covers_without_overlap() {
        let s = settings();
        let eye = DVec3::new(1_234.0, 10.0, -5_678.0);
        let tiles = select_tiles(eye, &s);
        assert!(!tiles.is_empty());
        // The tile under the eye is level 0; levels grow with distance.
        assert_eq!(tiles[0].level, 0);
        assert_eq!(tiles[0].distance(&s, DVec2::new(eye.x, eye.z)), 0.0);
        // No tile lies inside another.
        for a in &tiles {
            for b in &tiles {
                assert!(a == b || !a.within(b), "{a:?} in {b:?}");
            }
        }
        // Area: the tiles cover the range disc (sum of areas >= disc area).
        let area: f64 = tiles.iter().map(|t| s.tile_size(t.level).powi(2)).sum();
        assert!(area >= std::f64::consts::PI * s.range * s.range);
        // Neighbours differ by at most one level along the eye's row.
        let high = select_tiles(DVec3::new(eye.x, 30_000.0, eye.z), &s);
        assert!(high.iter().map(|t| t.level).min() > Some(0));
        // Finest first, then nearest.
        let p = DVec2::new(eye.x, eye.z);
        assert!(
            tiles
                .windows(2)
                .all(|w| (w[0].level, w[0].distance(&s, p)) <= (w[1].level, w[1].distance(&s, p)))
        );
    }

    #[test]
    fn an_eye_moved_less_than_the_margin_selects_the_same_tiles() {
        let s = settings();
        let sorted = |mut v: Vec<TileKey>| {
            v.sort();
            v
        };
        for (k, eye) in [
            DVec3::new(1_234.0, 10.0, -5_678.0),
            DVec3::new(-40_000.0, 3.0, 22_222.0),
            DVec3::new(0.0, 500.0, 0.0),
        ]
        .into_iter()
        .enumerate()
        {
            let (tiles, margin) = select_tiles_with_margin(eye, &s);
            assert_eq!(tiles, select_tiles(eye, &s));
            assert!(margin.is_finite() && margin >= 0.0, "{margin}");
            let base = sorted(tiles);
            for dir in [
                DVec3::X,
                DVec3::NEG_X,
                DVec3::Z,
                DVec3::new(0.6, 0.0, -0.8),
                DVec3::new(0.0, 1.0, 0.0),
                DVec3::new(-0.5, 0.5, 0.7),
            ] {
                let moved = eye + dir.normalize() * margin * 0.999;
                assert_eq!(
                    sorted(select_tiles(moved, &s)),
                    base,
                    "eye {k} towards {dir}"
                );
            }
        }
    }

    #[test]
    fn dropping_covered_tiles_matches_the_pairwise_test() {
        // Tiles of several levels round the origin, negative coordinates included, and
        // covers among them (ancestors of some, unrelated others).
        let mut keys = Vec::new();
        for level in 0..4u8 {
            for x in -5..5 {
                for z in -4..4 {
                    if (x * 7 + z * 3 + i32::from(level)) % 3 == 0 {
                        keys.push(TileKey { level, x, z });
                    }
                }
            }
        }
        let covers: HashSet<TileKey> = keys.iter().copied().filter(|k| k.x % 2 == 0).collect();
        let pairwise: Vec<TileKey> = keys
            .iter()
            .copied()
            .filter(|k| !covers.iter().any(|c| c != k && k.within(c)))
            .collect();
        let mut fast = keys.clone();
        drop_covered(&mut fast, &covers);
        assert_eq!(fast, pairwise);
        assert!(fast.len() < keys.len() && !fast.is_empty());
    }

    /// A cell with land west of the middle column and relief rising eastwards inland.
    fn cells() -> HashMap<CellId, Arc<TerrainCell>> {
        let id = CellId::new(0, 1).unwrap(); // lon 0..1, lat 0..1
        let mut mask = vec![0u8; MASK_SIDE * MASK_SIDE];
        for y in 0..MASK_SIDE {
            for x in 0..300 {
                mask[y * MASK_SIDE + x] = 1;
            }
        }
        let mut relief = vec![0u8; RELIEF_SIDE * RELIEF_SIDE];
        for y in 0..RELIEF_SIDE {
            for x in 0..RELIEF_SIDE {
                relief[y * RELIEF_SIDE + x] = if x < 63 { 120 - x as u8 } else { 30 };
            }
        }
        let cell = TerrainCell::from_grids(id, mask, relief).unwrap();
        HashMap::from([(id, Arc::new(cell))])
    }

    #[test]
    fn waterline_follows_the_mask() {
        assert!(shape_height(150.0, 1.0) > 300.0);
        assert!(shape_height(20.0, 0.0) < -50.0);
        assert_eq!(shape_height(150.0, 0.5), 0.0);
        assert!(shape_height(150.0, 0.55) > 0.0 && shape_height(150.0, 0.55) < 50.0);
        assert!(shape_height(30.0, 0.45) < 0.0);
        // Land with a sea-floor relief keeps a low beach; sea over land relief stays wet.
        assert!((0.0..3.0).contains(&shape_height(20.0, 1.0)));
        // Sea over land relief or the sea-level byte is the fill depth plus the shelf.
        let fill = -(relief::SEA_FILL + 5.0);
        assert!((shape_height(120.0, 0.0) - fill).abs() < 1e-3);
        assert!((shape_height(46.0, 0.0) - fill).abs() < 1e-3);
        // Graded sea bytes lie below the fill; the 100 m ramp starts at the waterline.
        assert!(shape_height(40.0, 0.0) < fill);
        assert!(shape_height(46.0, 0.45) > fill && shape_height(46.0, 0.45) < 0.0);

        let mut source = cells();
        let s = settings();
        // A level-0 tile straddling the coast at lon 0 + 299.5 / 600 (x = 59,900 m).
        let key = TileKey {
            level: 0,
            x: 74,
            z: -1_000,
        };
        let size = s.tile_size(0);
        let key = TileKey {
            z: (-0.5 * METRES_PER_DEGREE / size).floor() as i32,
            ..key
        };
        let t = build_tile(&mut source, None, key, &s);
        assert_eq!(t.side, 9);
        assert_eq!(t.heights.len(), 81);
        let coast_x = 299.5 * MASK_PIXEL;
        for (n, &h) in t.heights.iter().enumerate() {
            let x = t.origin.x + (n % 9) as f64 * f64::from(t.spacing);
            if x < coast_x - 1.0 {
                assert!(h > 0.0, "land at x {x}: {h}");
            } else if x > coast_x + 1.0 {
                assert!(h < 0.0, "sea at x {x}: {h}");
            }
        }
        for n in &t.normals {
            let v = glam::Vec3::from_array(*n);
            assert!((v.length() - 1.0).abs() < 1e-4 && v.y > 0.0);
        }
        assert!(t.min_height < 0.0 && t.max_height > 0.0);
        assert_eq!(t.coarse[0], t.heights[0]);
        assert_eq!(t.coarse[1], 0.5 * (t.heights[0] + t.heights[2]));
        // Missing cells are deep sea.
        let far = TileKey {
            level: 0,
            x: 2_000,
            z: 0,
        };
        let t = build_tile(&mut source, None, far, &s);
        assert!(t.below(-100.0));
    }
}
