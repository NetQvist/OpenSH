//! Terrain input (`documentation/rendering/terrain.md`, "Terrain"): height-grid tiles in world
//! space, drawn camera-relative with their LOD morph, ground textures by height and slope,
//! the sun, shadows and the sky's aerial perspective. The renderer knows nothing about the
//! original data: the caller builds tiles (e.g. `opensh_world::tiles`) and the ground
//! textures (e.g. `opensh_world::landcover`).
//!
//! Retained: [`crate::Renderer::add_terrain_tile`] uploads a tile under the caller's id,
//! [`crate::Renderer::set_terrain`] names the tiles to draw each frame and where the local
//! frame sits in the world (`f64`, ADR 0014), [`crate::Renderer::set_terrain_look`] sets the
//! texture layers and the table of terrain types.

use glam::{DVec2, DVec3};

use crate::scene::{SceneError, TextureData};

/// Most terrain types in a [`TerrainLook`].
pub const MAX_TERRAIN_TYPES: usize = 16;
/// Most texture layers in a [`TerrainLook`].
pub const MAX_TERRAIN_LAYERS: usize = 64;
/// Largest texture layer edge after resampling (larger layers are scaled down).
pub const MAX_LAYER_SIZE: u32 = 1024;

/// One tile: a `side × side` grid of heights, row-major (rows along +z, columns along +x).
#[derive(Debug, Clone, Copy)]
pub struct TerrainTileDesc<'a> {
    /// The caller's id (replaces a tile with the same id).
    pub id: u64,
    /// World (x, z) of vertex (0, 0), map metres (ADR 0014).
    pub origin: DVec2,
    /// Metres between neighbouring vertices.
    pub spacing: f32,
    /// Vertices per side (at least 2).
    pub side: u32,
    /// Heights above sea level (metres).
    pub heights: &'a [f32],
    /// Heights of the next coarser grid at each vertex (morph target near the far edge of
    /// the tile's LOD range); `heights` again for no morph.
    pub coarse: &'a [f32],
    /// Unit normals.
    pub normals: &'a [[f32; 3]],
    /// Per vertex: [blend from `types[0]` to `types[1]` (0..255), land coverage (0..255,
    /// 128 at the waterline), unused, unused].
    pub attributes: &'a [[u8; 4]],
    /// Terrain types (rows of [`TerrainLook::types`]) the tile blends between.
    pub types: [u8; 2],
    /// Camera distance (metres) where the morph towards `coarse` starts and where it is
    /// complete.
    pub morph: [f32; 2],
}

impl TerrainTileDesc<'_> {
    /// Checks sizes and finiteness.
    pub fn validate(&self) -> Result<(), SceneError> {
        let label = || format!("terrain tile {:#x}", self.id);
        let n = (self.side as usize).pow(2);
        if self.side < 2 || !(self.spacing.is_finite() && self.spacing > 0.0) {
            return Err(SceneError::EmptyMesh { label: label() });
        }
        for (attribute, len) in [
            ("heights", self.heights.len()),
            ("coarse", self.coarse.len()),
            ("normals", self.normals.len()),
            ("attributes", self.attributes.len()),
        ] {
            if len != n {
                return Err(SceneError::AttributeLength {
                    label: label(),
                    attribute,
                    len,
                    expected: n,
                });
            }
        }
        let bad = self
            .heights
            .iter()
            .chain(self.coarse)
            .chain(self.normals.iter().flatten())
            .position(|v| !v.is_finite());
        if let Some(vertex) = bad {
            return Err(SceneError::NonFinite {
                label: label(),
                attribute: "heights/normals",
                vertex: vertex % n,
            });
        }
        if !(self.origin.is_finite() && self.morph.iter().all(|m| m.is_finite())) {
            return Err(SceneError::NonFinite {
                label: label(),
                attribute: "origin/morph",
                vertex: 0,
            });
        }
        Ok(())
    }
}

/// The texture layers of one terrain type (indices into [`TerrainLook::layers`]) with tints
/// (linear RGB multipliers; 1 with real textures).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TerrainTypeLook {
    /// Low ground near the water (sand), up to [`TerrainLook::low_max_height`].
    pub low: u32,
    /// Plain ground (grass; snow in winter).
    pub plain: u32,
    /// Slopes (rock).
    pub slope: u32,
    /// Tints of `low`, `plain`, `slope`.
    pub tints: [[f32; 3]; 3],
}

impl Default for TerrainTypeLook {
    fn default() -> Self {
        TerrainTypeLook {
            low: 0,
            plain: 0,
            slope: 0,
            tints: [[1.0; 3]; 3],
        }
    }
}

/// Ground textures and texturing rules (`opensh_world::landcover` fills it from the data).
#[derive(Debug, Clone, PartialEq)]
pub struct TerrainLook {
    /// Texture layers (sRGB colour; any sizes, resampled to a common size).
    pub layers: Vec<TextureData>,
    /// Per terrain type (index = type id).
    pub types: Vec<TerrainTypeLook>,
    /// Detail texture layer (multiplies the ground around its mean), if any.
    pub detail: Option<u32>,
    /// Ground texture repeats per kilometre.
    pub tiles_per_km: f32,
    /// Detail repeats per ground repeat (rounded to a whole number).
    pub detail_factor: f32,
    /// Ground up to this height (m) uses the `low` layer.
    pub low_max_height: f32,
    /// Slope (sine of the angle: 0 level, 1 vertical) where the slope layer starts.
    pub slope_start: f32,
    /// Slope where the slope layer is complete.
    pub slope_end: f32,
}

impl Default for TerrainLook {
    /// No textures: flat colours for sand, grass and rock (tints on a white layer).
    fn default() -> Self {
        TerrainLook {
            layers: vec![TextureData {
                label: "terrain white".into(),
                width: 4,
                height: 4,
                pixels: vec![255; 64],
                color_space: crate::ColorSpace::Srgb,
            }],
            types: vec![TerrainTypeLook {
                tints: [[0.55, 0.48, 0.33], [0.10, 0.16, 0.06], [0.22, 0.20, 0.18]],
                ..Default::default()
            }],
            detail: None,
            tiles_per_km: 3.0,
            detail_factor: 2.0,
            low_max_height: 5.0,
            slope_start: 0.15,
            slope_end: 0.3,
        }
    }
}

/// A [`TerrainLook`] with its layers resampled to their common size and their mip chains
/// made ([`TerrainLook::prepare`], any thread): the CPU half of
/// [`crate::Renderer::set_terrain_look`], which made the loading screen wait.
#[derive(Debug, Clone)]
pub struct PreparedTerrainLook {
    /// The look without its layers' pixels.
    pub(crate) look: TerrainLook,
    /// The layers' common size (square).
    pub(crate) size: u32,
    /// Per layer: level 0 and its mips (width, height, RGBA8 pixels).
    pub(crate) levels: Vec<Vec<crate::mipmap::MipLevel>>,
    /// Mean of the detail layer in linear light (0.5 without one).
    pub(crate) detail_mean: f32,
}

impl TerrainLook {
    /// Checks the layer references and textures.
    pub fn validate(&self) -> Result<(), SceneError> {
        if self.layers.is_empty() || self.layers.len() > MAX_TERRAIN_LAYERS {
            return Err(SceneError::TextureSize {
                label: "terrain layers".into(),
                width: self.layers.len() as u32,
                height: 0,
                len: 0,
            });
        }
        for t in &self.layers {
            t.validate()?;
        }
        let n = self.layers.len() as u32;
        let bad = self
            .types
            .iter()
            .flat_map(|t| [t.low, t.plain, t.slope])
            .chain(self.detail)
            .find(|&l| l >= n);
        if let Some(l) = bad {
            return Err(SceneError::BadIndex {
                what: "terrain layer",
                index: l as usize,
                count: n as usize,
            });
        }
        Ok(())
    }
}

/// What to draw this frame.
#[derive(Debug, Clone, Copy)]
pub struct TerrainFrame<'a> {
    /// World position of the render frame's local origin (camera and instances are
    /// relative to it), map metres (ADR 0014).
    pub origin: DVec3,
    /// Ids of uploaded tiles to draw (unknown ids are skipped).
    pub tiles: &'a [u64],
}

/// Terrain quality.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TerrainSettings {
    /// Drop the terrain by `d² / 2R` on the map sphere like the sea (ADR 0014).
    pub curvature: bool,
    /// Morph tiles towards their coarser neighbour (no popping between levels).
    pub morph: bool,
    /// Skirt depth as a multiple of the vertex spacing (hides cracks between levels).
    pub skirt: f32,
    /// Extra fine texture detail near the camera (OpenSH addition; 0 = off, 1 = full).
    pub micro_detail: f32,
}

impl Default for TerrainSettings {
    fn default() -> Self {
        TerrainSettings {
            curvature: true,
            morph: true,
            skirt: 0.5,
            micro_detail: 1.0,
        }
    }
}

impl TerrainSettings {
    /// Clamped values.
    pub fn sanitized(self) -> Self {
        TerrainSettings {
            skirt: if self.skirt.is_finite() {
                self.skirt.clamp(0.0, 4.0)
            } else {
                0.5
            },
            micro_detail: if self.micro_detail.is_finite() {
                self.micro_detail.clamp(0.0, 1.0)
            } else {
                1.0
            },
            ..self
        }
    }
}

/// Indices of a `side × side` grid plus its skirt (vertices `side²..side² + 4(side − 1)`,
/// see [`skirt_vertices`]): counter-clockwise seen from above.
pub fn grid_indices(side: u32) -> Vec<u32> {
    let s = side;
    let mut out = Vec::with_capacity(((s - 1) * (s - 1) * 6 + 4 * (s - 1) * 6) as usize);
    let v = |i: u32, j: u32| j * s + i;
    for j in 0..s - 1 {
        for i in 0..s - 1 {
            out.extend([v(i, j), v(i, j + 1), v(i + 1, j)]);
            out.extend([v(i + 1, j), v(i, j + 1), v(i + 1, j + 1)]);
        }
    }
    let ring = skirt_vertices(side);
    let base = s * s;
    let n = ring.len() as u32;
    for k in 0..n {
        let (a, b) = (ring[k as usize], ring[((k + 1) % n) as usize]);
        let (sa, sb) = (base + k, base + (k + 1) % n);
        out.extend([a, sa, b, b, sa, sb]);
    }
    out
}

/// The perimeter vertices of a `side × side` grid in ring order (each once); the skirt
/// repeats them, lowered.
pub fn skirt_vertices(side: u32) -> Vec<u32> {
    let s = side;
    let mut ring = Vec::with_capacity(4 * (s as usize - 1));
    ring.extend(0..s - 1); // north edge, west → east
    ring.extend((0..s - 1).map(|j| j * s + s - 1)); // east edge, north → south
    ring.extend((1..s).rev().map(|i| (s - 1) * s + i)); // south edge, east → west
    ring.extend((1..s).rev().map(|j| j * s)); // west edge, south → north
    ring
}

/// The fractional position of `origin` in a texture repeating every `period` metres
/// (computed in `f64`, so the shader's `f32` texture coordinates stay exact anywhere).
pub fn texture_phase(origin: DVec2, period: f64) -> [f32; 2] {
    let f = |v: f64| (v / period).rem_euclid(1.0) as f32;
    [f(origin.x), f(origin.y)]
}

/// Bilinear resampling of an RGBA8 image (for texture layers of unequal size).
pub fn resample(t: &TextureData, width: u32, height: u32) -> Vec<u8> {
    if (t.width, t.height) == (width, height) {
        return t.pixels.clone();
    }
    let mut out = vec![0u8; (width * height * 4) as usize];
    let (src_w, src_h) = (t.width as f32, t.height as f32);
    for y in 0..height {
        for x in 0..width {
            let fx = ((x as f32 + 0.5) * src_w / width as f32 - 0.5).clamp(0.0, src_w - 1.0);
            let fy = ((y as f32 + 0.5) * src_h / height as f32 - 0.5).clamp(0.0, src_h - 1.0);
            let (x0, y0) = (fx as u32, fy as u32);
            let (x1, y1) = ((x0 + 1).min(t.width - 1), (y0 + 1).min(t.height - 1));
            let (tx, ty) = (fx - x0 as f32, fy - y0 as f32);
            for c in 0..4 {
                let p =
                    |px: u32, py: u32| f32::from(t.pixels[((py * t.width + px) * 4 + c) as usize]);
                let v = (p(x0, y0) * (1.0 - tx) + p(x1, y0) * tx) * (1.0 - ty)
                    + (p(x0, y1) * (1.0 - tx) + p(x1, y1) * tx) * ty;
                out[((y * width + x) * 4 + c) as usize] = v.round() as u8;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_topology() {
        let idx = grid_indices(3);
        // 4 quads, 8 skirt quads.
        assert_eq!(idx.len(), (4 + 8) * 6);
        assert!(idx.iter().all(|&i| i < 9 + 8));
        let ring = skirt_vertices(3);
        assert_eq!(ring, [0, 1, 2, 5, 8, 7, 6, 3]);
        // First triangle faces up (+Y) with x east, z south.
        let p = |i: u32| glam::Vec3::new((i % 3) as f32, 0.0, (i / 3) as f32);
        let (a, b, c) = (p(idx[0]), p(idx[1]), p(idx[2]));
        assert!((b - a).cross(c - a).y > 0.0);
    }

    #[test]
    fn phase_and_validation() {
        let p = texture_phase(DVec2::new(20_000_000.25, -1_000.0), 0.5);
        assert_eq!(p, [0.5, 0.0]);
        let h = vec![0.0; 4];
        let n = vec![[0.0, 1.0, 0.0]; 4];
        let a = vec![[0u8; 4]; 4];
        let mut t = TerrainTileDesc {
            id: 1,
            origin: DVec2::ZERO,
            spacing: 10.0,
            side: 2,
            heights: &h,
            coarse: &h,
            normals: &n,
            attributes: &a,
            types: [0, 0],
            morph: [100.0, 200.0],
        };
        assert!(t.validate().is_ok());
        t.side = 3;
        assert!(t.validate().is_err());
        t.side = 2;
        let bad = vec![0.0, f32::NAN, 0.0, 0.0];
        t.heights = &bad;
        assert!(t.validate().is_err());
        let look = TerrainLook::default();
        assert!(look.validate().is_ok());
        let wrong = TerrainLook {
            detail: Some(3),
            ..TerrainLook::default()
        };
        assert!(wrong.validate().is_err());
    }

    #[test]
    fn resample_keeps_flat_colour() {
        let t = TextureData {
            label: "x".into(),
            width: 2,
            height: 2,
            pixels: [10u8, 20, 30, 255].repeat(4),
            color_space: crate::ColorSpace::Srgb,
        };
        let r = resample(&t, 5, 3);
        assert_eq!(r.len(), 60);
        assert!(r.chunks(4).all(|p| p == [10, 20, 30, 255]));
    }
}
