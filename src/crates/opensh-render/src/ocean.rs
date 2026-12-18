//! Ocean surface input and its CPU preparation (ADR 0009 "Ocean", ADR 0015 wave model;
//! `documentation/rendering/ocean/README.md`, "Ocean").
//!
//! The renderer knows nothing about the wave model: the caller hands it, per frame, the
//! evaluated grids of each periodic cascade (texel layouts as in `documentation/ocean.md`)
//! as plain slices in an [`OceanFrame`], plus the world `(x, z)` of the render frame's local
//! origin. The renderer reduces the camera's world position modulo each patch size in `f64`
//! (ADR 0013/0014), so the `f32` shader math stays exact far from the world origin.
//!
//! Preparing a grid set ([`OceanSet`], on the caller's sea worker; or at once in
//! [`crate::Renderer::set_ocean`]) builds each grid's mip chain (2×2 box) and, per mip
//! level, the slope variance that the level no longer resolves. The shader turns that variance into the
//! sun glint's roughness, so filtered (distant) waves keep their glitter instead of
//! aliasing (after E. Bruneton, F. Neyret, N. Holzschuch, "Real-time Realistic Ocean
//! Lighting using Seamless Transitions from Geometry to BRDF", Eurographics 2010).

use glam::DVec2;
use opensh_core::color::{luminance, luminance_rgb, srgb_to_linear, srgb_to_linear_rgb};
use opensh_core::math::smoothstep;
use thiserror::Error;

/// Most cascades the ocean pass samples.
pub const MAX_OCEAN_CASCADES: usize = 4;

/// Largest grid resolution (cells per side) accepted.
pub const MAX_OCEAN_RESOLUTION: u32 = 4096;

/// Radius of the map sphere (ADR 0014: circumference 43,200 km), for the visual curvature
/// drop `d² / 2R` (`opensh_core::coords::curvature_drop`).
pub const MAP_RADIUS: f64 = 43_200_000.0 / std::f64::consts::TAU;

/// Mip levels of the variance table per cascade (enough for [`MAX_OCEAN_RESOLUTION`]).
pub(crate) const VARIANCE_LEVELS: usize = 16;

/// Smallest sub-grid slope variance (calm-water capillaries; keeps the glint finite).
const MIN_MICRO_SLOPE_VARIANCE: f32 = 0.002;

/// One evaluated cascade: a periodic patch of `resolution²` cells, row-major (cell `(ix, iz)`
/// at index `iz · resolution + ix`, reference point `(ix, iz) · patch_size / resolution`).
#[derive(Debug, Clone, Copy)]
pub struct OceanCascade<'a> {
    /// Patch side in metres (the patch tiles the plane).
    pub patch_size: f64,
    /// Cells per side: a power of two, 4 … [`MAX_OCEAN_RESOLUTION`].
    pub resolution: u32,
    /// `(Dx, h, Dz, ∂Dx/∂z)` per cell (metres; dimensionless).
    pub displacement: &'a [[f32; 4]],
    /// `(∂h/∂x, ∂h/∂z, ∂Dx/∂x, ∂Dz/∂z)` per cell.
    pub derivatives: &'a [[f32; 4]],
}

/// The sea surface for the frames that follow ([`crate::Renderer::set_ocean`]).
#[derive(Debug, Clone)]
pub struct OceanFrame<'a> {
    /// Cascades, largest patch first (1 … [`MAX_OCEAN_CASCADES`], equal resolutions).
    pub cascades: Vec<OceanCascade<'a>>,
    /// World `(x, z)` (ADR 0014, metres, `f64`) of the render frame's local origin: the
    /// local point `(x, y, z)` lies at world `(origin.x + x, origin.y + z)`.
    pub origin: DVec2,
    /// Local `y` of the mean sea surface (usually 0).
    pub sea_level: f32,
    /// Wind speed `U₁₀` in m/s, for the slope variance of the ripples shorter than the
    /// grids (Cox–Munk; see [`cox_munk_slope_variance`]).
    pub wind_speed: f32,
}

/// Invalid [`OceanFrame`] input.
#[derive(Debug, Clone, PartialEq, Error)]
pub enum OceanInputError {
    /// No cascade, or more than [`MAX_OCEAN_CASCADES`].
    #[error("ocean: {0} cascades (1 to {MAX_OCEAN_CASCADES} supported)")]
    CascadeCount(usize),
    /// Resolution not a power of two in range, or different between cascades.
    #[error(
        "ocean: cascade {cascade} has resolution {resolution} (power of two 4..=4096, equal for all)"
    )]
    Resolution {
        /// Cascade index.
        cascade: usize,
        /// Its resolution.
        resolution: u32,
    },
    /// A grid has the wrong number of texels.
    #[error("ocean: cascade {cascade} has {len} texels, expected {expected}")]
    GridLength {
        /// Cascade index.
        cascade: usize,
        /// Texels given.
        len: usize,
        /// `resolution²`.
        expected: usize,
    },
    /// Non-positive or non-finite patch size, origin or sea level.
    #[error("ocean: invalid value for {0}")]
    BadValue(&'static str),
}

impl OceanFrame<'_> {
    /// Checks counts, sizes and values.
    pub fn validate(&self) -> Result<(), OceanInputError> {
        let count = self.cascades.len();
        if count == 0 || count > MAX_OCEAN_CASCADES {
            return Err(OceanInputError::CascadeCount(count));
        }
        let n = self.cascades[0].resolution;
        for (i, c) in self.cascades.iter().enumerate() {
            if !c.resolution.is_power_of_two()
                || !(4..=MAX_OCEAN_RESOLUTION).contains(&c.resolution)
                || c.resolution != n
            {
                return Err(OceanInputError::Resolution {
                    cascade: i,
                    resolution: c.resolution,
                });
            }
            let expected = (n as usize).pow(2);
            for len in [c.displacement.len(), c.derivatives.len()] {
                if len != expected {
                    return Err(OceanInputError::GridLength {
                        cascade: i,
                        len,
                        expected,
                    });
                }
            }
            if !(c.patch_size.is_finite() && c.patch_size > 0.0) {
                return Err(OceanInputError::BadValue("patch_size"));
            }
        }
        if !self.origin.is_finite() {
            return Err(OceanInputError::BadValue("origin"));
        }
        if !self.sea_level.is_finite() {
            return Err(OceanInputError::BadValue("sea_level"));
        }
        if !(self.wind_speed.is_finite() && self.wind_speed >= 0.0) {
            return Err(OceanInputError::BadValue("wind_speed"));
        }
        Ok(())
    }
}

/// Ocean quality ([`crate::Renderer::set_ocean_settings`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OceanSettings {
    /// Angular segments of the camera-centred grid (64 … 4096; 512 default, 256 cheap,
    /// 1024 high). The ring count follows from it and `max_distance`.
    pub segments: u32,
    /// Radius of the grid in metres (beyond the horizon from any ship's height).
    pub max_distance: f32,
    /// Drop the surface by `d² / 2R` on the map sphere (ADR 0014), so the sea ends at the
    /// true horizon.
    pub curvature: bool,
    /// Foam strength multiplier (0 = no foam).
    pub foam: f32,
}

impl Default for OceanSettings {
    fn default() -> Self {
        Self {
            segments: 512,
            max_distance: 100_000.0,
            curvature: true,
            foam: 1.0,
        }
    }
}

impl OceanSettings {
    /// Clamped to supported values.
    pub fn sanitized(self) -> Self {
        Self {
            segments: self.segments.clamp(64, 4096),
            max_distance: if self.max_distance.is_finite() {
                self.max_distance.clamp(100.0, 1.0e6)
            } else {
                100_000.0
            },
            curvature: self.curvature,
            foam: if self.foam.is_finite() {
                self.foam.clamp(0.0, 4.0)
            } else {
                1.0
            },
        }
    }
}

pub(crate) mod set;
pub(crate) use set::texel_offset;
pub use set::{OceanBlend, OceanSet, OceanTexels, OceanUploader};

mod foam;
pub use foam::WhitecapFoam;
pub(crate) use foam::*;
mod grid;
pub(crate) use grid::*;
mod look;
pub use look::*;
mod prepared;
pub(crate) use prepared::*;
mod probe;
pub(crate) use probe::*;
mod stats;
pub use stats::*;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod mesh_tests;
