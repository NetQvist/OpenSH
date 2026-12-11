//! Sea regions from `data/Env/SeaInf.raw` (`notes/formats/env.md`): a 4320 × 2160 raster
//! (12 px per degree) whose value is a sea-type id selecting the environment colour and
//! sky tables (`Env.cfg`): 0 Atlantic/default, 80 Mediterranean, 150 Arctic, 255 land.

use opensh_core::coords::GeoPos;
use opensh_formats::raw::Raster;
use opensh_vfs::Vfs;

use crate::WorldError;

/// Virtual path of the sea-region map.
pub const SEA_INF_PATH: &str = "data/Env/SeaInf.raw";
const WIDTH: u32 = 4320;
const HEIGHT: u32 = 2160;

/// The sea region at a place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeaRegion {
    /// Sea type 0: the default sea, everywhere south of ~66 N outside the Mediterranean
    /// (Pacific, Black Sea and Caspian included).
    Atlantic,
    /// Sea type 80.
    Mediterranean,
    /// Sea type 150: all sea north of ~66 N.
    Arctic,
    /// 255 (`LandIDX`): land, including large lakes.
    Land,
    /// Any other id (none in known data).
    Other(u8),
}

impl SeaRegion {
    /// Classifies a sea-type id.
    pub fn from_id(id: u8) -> Self {
        match id {
            0 => SeaRegion::Atlantic,
            80 => SeaRegion::Mediterranean,
            150 => SeaRegion::Arctic,
            255 => SeaRegion::Land,
            v => SeaRegion::Other(v),
        }
    }

    /// The sea-type id (`SeaType` in missions, `SeaTypeNN` in `Env.cfg`).
    pub fn id(self) -> u8 {
        match self {
            SeaRegion::Atlantic => 0,
            SeaRegion::Mediterranean => 80,
            SeaRegion::Arctic => 150,
            SeaRegion::Land => 255,
            SeaRegion::Other(v) => v,
        }
    }
}

/// The sea-region map (9.3 MB, loaded whole).
#[derive(Debug, Clone)]
pub struct SeaRegions {
    raster: Raster,
}

impl SeaRegions {
    /// Loads `data/Env/SeaInf.raw`.
    pub fn open(vfs: &Vfs) -> Result<Self, WorldError> {
        let raster = Raster::new(vfs.read(SEA_INF_PATH)?, WIDTH, HEIGHT)
            .map_err(|e| WorldError::format(SEA_INF_PATH, e))?;
        Ok(SeaRegions { raster })
    }

    /// From an already loaded raster (any size covering the globe).
    pub fn from_raster(raster: Raster) -> Self {
        SeaRegions { raster }
    }

    /// The region at a position (nearest pixel; longitude wraps).
    pub fn region_at(&self, pos: GeoPos) -> SeaRegion {
        SeaRegion::from_id(self.raster.sample_lon_lat(pos.lon, pos.lat))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_and_lookup() {
        for id in [0, 80, 150, 255, 7] {
            assert_eq!(SeaRegion::from_id(id).id(), id);
        }
        // 4 x 2 globe: north row Arctic/land, south row Atlantic/Med.
        let r = Raster::new(vec![150, 150, 255, 150, 0, 80, 0, 0], 4, 2).unwrap();
        let s = SeaRegions::from_raster(r);
        assert_eq!(s.region_at(GeoPos::new(10.0, 45.0, 0.0)), SeaRegion::Land);
        assert_eq!(
            s.region_at(GeoPos::new(-10.0, -45.0, 0.0)),
            SeaRegion::Mediterranean
        );
        assert_eq!(
            s.region_at(GeoPos::new(-170.0, 80.0, 0.0)),
            SeaRegion::Arctic
        );
    }
}
