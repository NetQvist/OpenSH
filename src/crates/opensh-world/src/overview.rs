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

/// Land or sea per sample of an overview raster, one bit each: what the charts need of
/// `Map2` in an eighth of its size. Built from the file in chunks, so the whole raster is
/// never held (`documentation/architecture.md`, "Memory").
#[derive(Debug, Clone)]
pub struct LandBits {
    width: u32,
    height: u32,
    bits: Vec<u64>,
}

impl LandBits {
    /// Reads a `width` × `height` relief raster (north row first) from `reader`; a sample
    /// above `sea_level` is land.
    pub fn read(
        mut reader: impl std::io::Read,
        width: u32,
        height: u32,
        sea_level: u8,
    ) -> std::io::Result<Self> {
        let total = width as usize * height as usize;
        let mut out = LandBits {
            width,
            height,
            bits: vec![0; total.div_ceil(64)],
        };
        let mut chunk = vec![0u8; 1 << 20];
        let mut at = 0;
        while at < total {
            let want = chunk.len().min(total - at);
            reader.read_exact(&mut chunk[..want])?;
            for (i, &v) in chunk[..want].iter().enumerate() {
                if v > sea_level {
                    let k = at + i;
                    out.bits[k / 64] |= 1 << (k % 64);
                }
            }
            at += want;
        }
        Ok(out)
    }

    /// From a raster already in memory.
    pub fn from_raster(raster: &Raster, sea_level: u8) -> Self {
        let total = raster.width as usize * raster.height as usize;
        let mut bits = vec![0u64; total.div_ceil(64)];
        for (k, &v) in raster.data.iter().take(total).enumerate() {
            if v > sea_level {
                bits[k / 64] |= 1 << (k % 64);
            }
        }
        LandBits {
            width: raster.width,
            height: raster.height,
            bits,
        }
    }

    /// True if the nearest sample at a position in degrees is land (the same sample as
    /// [`Raster::sample_lon_lat`]: longitude wraps, latitude is clamped).
    pub fn is_land_at(&self, lon: f64, lat: f64) -> bool {
        let w = i64::from(self.width);
        let h = i64::from(self.height);
        let fx = ((lon + 180.0) / 360.0 * f64::from(self.width)).floor();
        let fy = ((90.0 - lat) / 180.0 * f64::from(self.height)).floor();
        let x = (fx as i64).rem_euclid(w);
        let y = (fy as i64).clamp(0, h - 1);
        let k = (y * w + x) as usize;
        self.bits[k / 64] & (1 << (k % 64)) != 0
    }

    /// Bytes held.
    pub fn bytes(&self) -> usize {
        self.bits.len() * 8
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

    #[test]
    fn land_bits_match_the_raster() {
        let raster =
            Raster::new((0..=200u8).step_by(2).cycle().take(30 * 7).collect(), 30, 7).unwrap();
        let bits = LandBits::from_raster(&raster, 46);
        let read = LandBits::read(raster.data.as_slice(), 30, 7, 46).unwrap();
        assert_eq!(read.bits, bits.bits);
        assert!(LandBits::read(&raster.data[..100], 30, 7, 46).is_err());
        for y in 0..7 {
            for x in 0..30 {
                let (lon, lat) = raster.pixel_center_lon_lat(x, y);
                assert_eq!(
                    bits.is_land_at(lon, lat),
                    raster.sample_lon_lat(lon, lat) > 46,
                    "{x},{y}"
                );
            }
        }
        assert!(bits.is_land_at(200.0, -95.0) == (raster.sample_lon_lat(200.0, -95.0) > 46));
        assert_eq!(bits.bytes(), (30 * 7usize).div_ceil(64) * 8);
    }
}
