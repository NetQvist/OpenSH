//! Headerless 8-bit world rasters, `.raw` (`notes/formats/raw.md`).
//!
//! One byte per sample, row-major, north row first, west column first, covering the
//! whole globe in an equirectangular projection (longitude -180..180, latitude 90..-90).

use crate::FormatError;

/// An 8-bit raster covering the whole globe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Raster {
    /// Width in samples (west to east).
    pub width: u32,
    /// Height in samples (north to south).
    pub height: u32,
    /// `width * height` samples, north row first.
    pub data: Vec<u8>,
}

impl Raster {
    /// Wraps raw bytes. The length must equal `width * height`, both non-zero.
    pub fn new(data: Vec<u8>, width: u32, height: u32) -> Result<Raster, FormatError> {
        let expected = u64::from(width) * u64::from(height);
        if width == 0 || height == 0 || data.len() as u64 != expected {
            return Err(FormatError::invalid(
                0,
                format!(
                    "raster of {width}x{height} needs {expected} bytes (non-zero sides), got {}",
                    data.len()
                ),
            ));
        }
        Ok(Raster {
            width,
            height,
            data,
        })
    }

    /// Dimensions from a file name of the form `<width>_<height>.raw` (any case; a
    /// directory part is ignored).
    pub fn dimensions_from_name(file_name: &str) -> Option<(u32, u32)> {
        let name = file_name.rsplit(['/', '\\']).next()?;
        let lower = name.to_ascii_lowercase();
        let stem = lower.strip_suffix(".raw")?;
        let (w, h) = stem.split_once('_')?;
        let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
        if !digits(w) || !digits(h) {
            return None;
        }
        let (w, h) = (w.parse().ok()?, h.parse().ok()?);
        (w > 0 && h > 0).then_some((w, h))
    }

    /// The sample at column `x`, row `y`, or `None` outside the raster.
    pub fn get(&self, x: u32, y: u32) -> Option<u8> {
        if x >= self.width || y >= self.height {
            return None;
        }
        self.data
            .get(y as usize * self.width as usize + x as usize)
            .copied()
    }

    /// Longitude and latitude in degrees of the centre of pixel (`x`, `y`).
    pub fn pixel_center_lon_lat(&self, x: u32, y: u32) -> (f64, f64) {
        let lon = (f64::from(x) + 0.5) / f64::from(self.width) * 360.0 - 180.0;
        let lat = 90.0 - (f64::from(y) + 0.5) / f64::from(self.height) * 180.0;
        (lon, lat)
    }

    /// Nearest sample at a position in degrees. Longitude wraps around, latitude is
    /// clamped to the poles.
    pub fn sample_lon_lat(&self, lon: f64, lat: f64) -> u8 {
        let w = i64::from(self.width);
        let h = i64::from(self.height);
        let fx = ((lon + 180.0) / 360.0 * f64::from(self.width)).floor();
        let fy = ((90.0 - lat) / 180.0 * f64::from(self.height)).floor();
        // Float-to-int casts saturate and map NaN to 0, so this cannot panic.
        let x = (fx as i64).rem_euclid(w);
        let y = (fy as i64).clamp(0, h - 1);
        self.data[(y * w + x) as usize]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r4x2() -> Raster {
        Raster::new(vec![0, 1, 2, 3, 4, 5, 6, 7], 4, 2).unwrap()
    }

    #[test]
    fn new_checks_size() {
        assert!(Raster::new(vec![0; 7], 4, 2).is_err());
        assert!(Raster::new(vec![0; 9], 4, 2).is_err());
        assert!(Raster::new(vec![], 0, 0).is_err());
        assert!(Raster::new(vec![0; 8], 4, 2).is_ok());
    }

    #[test]
    fn names() {
        let d = Raster::dimensions_from_name;
        assert_eq!(d("21600_10800.raw"), Some((21600, 10800)));
        assert_eq!(d("Terrain/Maps/Map1/4320_2160.RAW"), Some((4320, 2160)));
        assert_eq!(d("a\\10_20.Raw"), Some((10, 20)));
        assert_eq!(d("TerrainTypes.raw"), None);
        assert_eq!(d("10_20.tga"), None);
        assert_eq!(d("10_.raw"), None);
        assert_eq!(d("0_5.raw"), None);
        assert_eq!(d("1_2_3.raw"), None);
        assert_eq!(d("+1_2.raw"), None);
        assert_eq!(d("99999999999_2.raw"), None);
    }

    #[test]
    fn get_and_centres() {
        let r = r4x2();
        assert_eq!(r.get(0, 0), Some(0));
        assert_eq!(r.get(3, 1), Some(7));
        assert_eq!(r.get(4, 0), None);
        assert_eq!(r.get(0, 2), None);
        assert_eq!(r.pixel_center_lon_lat(0, 0), (-135.0, 45.0));
        assert_eq!(r.pixel_center_lon_lat(3, 1), (135.0, -45.0));
    }

    #[test]
    fn sampling() {
        let r = r4x2();
        assert_eq!(r.sample_lon_lat(-135.0, 45.0), 0);
        assert_eq!(r.sample_lon_lat(135.0, -45.0), 7);
        assert_eq!(r.sample_lon_lat(-180.0, 90.0), 0);
        assert_eq!(r.sample_lon_lat(180.0, -90.0), 4); // wraps to column 0, clamps to last row
        assert_eq!(r.sample_lon_lat(225.0, 45.0), 0); // wraps
        assert_eq!(r.sample_lon_lat(-100.0 - 360.0, 10.0), 0);
        assert_eq!(r.sample_lon_lat(0.0, 200.0), 2); // clamps to the north row
        assert_eq!(r.sample_lon_lat(f64::NAN, f64::NAN), 0);
        for y in 0..2 {
            for x in 0..4 {
                let (lon, lat) = r.pixel_center_lon_lat(x, y);
                assert_eq!(Some(r.sample_lon_lat(lon, lat)), r.get(x, y));
            }
        }
    }
}
