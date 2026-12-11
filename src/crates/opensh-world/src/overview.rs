//! Low-resolution whole-world relief (`notes/formats/raw.md`): `Map1` (12 samples per
//! degree, 9.3 MB) and `Map2` (60 per degree, 233 MB), the same relief byte scale as the
//! terrain cells. The overview layer for the strategic map and the fallback where no cell
//! is loaded yet (ADR 0010: placeholders instead of stalls).

use opensh_core::coords::GeoPos;
use opensh_formats::raw::Raster;
use opensh_vfs::Vfs;

use crate::{WorldError, relief};

/// Virtual path of `Map1`.
pub const MAP1_PATH: &str = "data/Terrain/Maps/Map1/4320_2160.raw";
/// Virtual path of `Map2`.
pub const MAP2_PATH: &str = "data/Terrain/Maps/Map2/21600_10800.raw";

/// A whole-world relief raster.
#[derive(Debug, Clone)]
pub struct ReliefOverview {
    raster: Raster,
}

impl ReliefOverview {
    /// Loads `Map1` (the small one).
    pub fn open_map1(vfs: &Vfs) -> Result<Self, WorldError> {
        Self::open(vfs, MAP1_PATH)
    }

    /// Loads `Map2` (233 MB).
    pub fn open_map2(vfs: &Vfs) -> Result<Self, WorldError> {
        Self::open(vfs, MAP2_PATH)
    }

    fn open(vfs: &Vfs, path: &str) -> Result<Self, WorldError> {
        let (w, h) = Raster::dimensions_from_name(path)
            .ok_or_else(|| WorldError::Inconsistent(format!("{path}: no size in the name")))?;
        let raster = Raster::new(vfs.read(path)?, w, h).map_err(|e| WorldError::format(path, e))?;
        Ok(ReliefOverview { raster })
    }

    /// From an already loaded raster.
    pub fn from_raster(raster: Raster) -> Self {
        ReliefOverview { raster }
    }

    /// The raster.
    pub fn raster(&self) -> &Raster {
        &self.raster
    }

    /// The relief byte at a position (nearest sample).
    pub fn relief_at(&self, pos: GeoPos) -> u8 {
        self.raster.sample_lon_lat(pos.lon, pos.lat)
    }

    /// Height in metres at a position (nearest sample, provisional scale).
    pub fn height_at(&self, pos: GeoPos) -> f32 {
        relief::metres(self.relief_at(pos))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sampling() {
        let o = ReliefOverview::from_raster(Raster::new(vec![0, 46, 100, 46], 2, 2).unwrap());
        assert_eq!(o.relief_at(GeoPos::new(-90.0, 45.0, 0.0)), 0);
        assert_eq!(o.height_at(GeoPos::new(90.0, 45.0, 0.0)), 0.0);
        assert!(o.height_at(GeoPos::new(-90.0, -45.0, 0.0)) > 0.0);
        assert_eq!(o.raster().width, 2);
    }
}
