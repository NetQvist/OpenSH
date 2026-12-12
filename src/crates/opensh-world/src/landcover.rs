//! Land cover: the terrain type of a place and the ground textures of each type by season
//! (`notes/formats/bfd.md`, "Terrain.cfg"; `notes/formats/raw.md`, "TerrainTypes.raw").
//!
//! `TerrainTypes.raw` (2160 × 1080, 6 px per degree) holds a vegetation class per pixel;
//! `[IdxConversion]` maps a class to a game terrain type (0..9), classes not listed fall back
//! to `DefaultTerrType` (not verified). Each type has date windows (`[TerrainTypeDefNN]`,
//! `StartDate`/`EndDate` as MMDD) with four textures: `Tex01` low ground (sand, used up to
//! `MaxHeightForTex01` metres), `Tex02` plain ground (grass, snow in winter), `Tex03` slopes
//! (blended in between `MinGradientValue` and `MaxGradientValue`), `Tex04` the detail
//! texture; and an optional vegetation patch (`ForestName`, `forests.md`).

use opensh_core::coords::GeoPos;
use opensh_formats::ini::{Comments, Ini, Section};
use opensh_formats::raw::Raster;
use opensh_vfs::Vfs;

use crate::WorldError;

/// Virtual path of the terrain configuration.
pub const TERRAIN_CFG_PATH: &str = "data/Terrain/Terrain.cfg";
/// Virtual path of the land-cover raster.
pub const TERRAIN_TYPES_PATH: &str = "data/Terrain/TerrainTypes.raw";

/// The global texturing parameters of `[Terrain]` (values as in the data; defaults are the
/// stock values, used when a key is missing).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TerrainTexturing {
    /// Ground texture repeats per kilometre (`TexTilesPerKM`, 3).
    pub tiles_per_km: f32,
    /// The detail texture repeats this many times per ground tile (`DetailTextureTileFactor`, 2).
    pub detail_factor: f32,
    /// Ground up to this height (metres, Likely) uses `Tex01` (`MaxHeightForTex01`, 5).
    pub low_max_height: f32,
    /// Slope (0 level .. 1 vertical) where the slope texture starts (`MinGradientValue`, 0.15).
    pub slope_start: f32,
    /// Slope where the slope texture is complete (`MaxGradientValue`, 0.3).
    pub slope_end: f32,
}

impl Default for TerrainTexturing {
    fn default() -> Self {
        TerrainTexturing {
            tiles_per_km: 3.0,
            detail_factor: 2.0,
            low_max_height: 5.0,
            slope_start: 0.15,
            slope_end: 0.3,
        }
    }
}

/// One `[TerrainTypeDefNN]` block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TerrainTypeDef {
    /// Game terrain type.
    pub terrain_type: u8,
    /// First day as MMDD.
    pub start: u16,
    /// Last day as MMDD (month ends are written as 31).
    pub end: u16,
    /// Vegetation patch name (`data/Terrain/Forests/<name>.dat`).
    pub forest: Option<String>,
    /// `Tex01`..`Tex04` virtual paths (low ground, plain ground, slope, detail).
    pub textures: [String; 4],
}

impl TerrainTypeDef {
    /// True if the window contains day `mmdd`.
    pub fn contains(&self, mmdd: u16) -> bool {
        if self.start <= self.end {
            (self.start..=self.end).contains(&mmdd)
        } else {
            mmdd >= self.start || mmdd <= self.end
        }
    }
}

/// Land cover of one data set: the class raster, the class → type table and the type
/// definitions.
#[derive(Debug, Clone)]
pub struct LandCover {
    raster: Raster,
    /// Class (raster value) → game type.
    conversion: [u8; 256],
    /// Global texturing values.
    pub texturing: TerrainTexturing,
    /// All type definitions in file order.
    pub defs: Vec<TerrainTypeDef>,
}

impl LandCover {
    /// Loads `Terrain.cfg` and `TerrainTypes.raw`.
    pub fn open(vfs: &Vfs) -> Result<Self, WorldError> {
        let cfg = Ini::parse(&vfs.read(TERRAIN_CFG_PATH)?, Comments::Inline);
        let (w, h) = (
            cfg.get("Terrain", "TypeImageDimX")
                .and_then(|v| v.trim().parse().ok())
                .unwrap_or(2160),
            cfg.get("Terrain", "TypeImageDimY")
                .and_then(|v| v.trim().parse().ok())
                .unwrap_or(1080),
        );
        let raster = Raster::new(vfs.read(TERRAIN_TYPES_PATH)?, w, h)
            .map_err(|e| WorldError::format(TERRAIN_TYPES_PATH, e))?;
        Ok(Self::from_parts(&cfg, raster))
    }

    /// Builds the land cover from a parsed `Terrain.cfg` and the class raster.
    pub fn from_parts(cfg: &Ini, raster: Raster) -> Self {
        let default = cfg
            .section("Terrain")
            .and_then(|s| s.get_i64("DefaultTerrType"))
            .and_then(|v| u8::try_from(v).ok())
            .unwrap_or(0);
        let mut conversion = [default; 256];
        if let Some(s) = cfg.section("IdxConversion") {
            for e in &s.entries {
                let class = e
                    .key
                    .trim()
                    .strip_prefix("IDX")
                    .and_then(|n| n.trim().parse::<u8>().ok());
                let ty = e.value.trim().parse::<u8>().ok();
                if let (Some(c), Some(t)) = (class, ty) {
                    conversion[usize::from(c)] = t;
                }
            }
        }
        let texturing = cfg
            .section("Terrain")
            .map(|s| {
                let d = TerrainTexturing::default();
                let f = |k: &str, v: f32| s.get_f64(k).map_or(v, |x| x as f32);
                TerrainTexturing {
                    tiles_per_km: f("TexTilesPerKM", d.tiles_per_km),
                    detail_factor: f("DetailTextureTileFactor", d.detail_factor),
                    low_max_height: f("MaxHeightForTex01", d.low_max_height),
                    slope_start: f("MinGradientValue", d.slope_start),
                    slope_end: f("MaxGradientValue", d.slope_end),
                }
            })
            .unwrap_or_default();
        let defs = cfg
            .sections
            .iter()
            .filter(|s| s.name.starts_with("TerrainTypeDef"))
            .filter_map(parse_def)
            .collect();
        LandCover {
            raster,
            conversion,
            texturing,
            defs,
        }
    }

    /// The raster class at a place.
    pub fn class_at(&self, pos: GeoPos) -> u8 {
        self.raster.sample_lon_lat(pos.lon, pos.lat)
    }

    /// The game terrain type at a place.
    pub fn type_at(&self, pos: GeoPos) -> u8 {
        self.conversion[usize::from(self.class_at(pos))]
    }

    /// The game terrain type of a raster class.
    pub fn type_of_class(&self, class: u8) -> u8 {
        self.conversion[usize::from(class)]
    }

    /// The definition of `terrain_type` whose date window contains `mmdd` (else the first
    /// definition of the type, else the first of type 0).
    pub fn def_for(&self, terrain_type: u8, mmdd: u16) -> Option<&TerrainTypeDef> {
        let mut of_type = self.defs.iter().filter(|d| d.terrain_type == terrain_type);
        of_type
            .clone()
            .find(|d| d.contains(mmdd))
            .or_else(|| of_type.next())
            .or_else(|| self.defs.iter().find(|d| d.terrain_type == 0))
    }

    /// The highest game terrain type defined (types are 0..=max).
    pub fn max_type(&self) -> u8 {
        self.defs.iter().map(|d| d.terrain_type).max().unwrap_or(0)
    }
}

fn parse_def(s: &Section) -> Option<TerrainTypeDef> {
    let terrain_type = u8::try_from(s.get_i64("TerrainType")?).ok()?;
    let date = |k: &str| s.get(k).and_then(|v| v.trim().parse::<u16>().ok());
    let tex = |k: &str| s.get(k).map(|v| v.trim().replace('\\', "/"));
    Some(TerrainTypeDef {
        terrain_type,
        start: date("StartDate").unwrap_or(101),
        end: date("EndDate").unwrap_or(1231),
        forest: s
            .get("ForestName")
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty()),
        textures: [tex("Tex01")?, tex("Tex02")?, tex("Tex03")?, tex("Tex04")?],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const CFG: &str = "[Terrain]\nDefaultTerrType=0\nTexTilesPerKM=3\nMaxHeightForTex01=5 ; c\n\
        [IdxConversion]\nIDX 1=2 ;Polar\nIDX 13=4\n\
        [TerrainTypeDef01]\nTerrainType=0\nStartDate=1201\nEndDate=0231\nForestName=Forest_winter\n\
        Tex01=a.tga\nTex02=snow.tga\nTex03=c.tga\nTex04=d.tga\n\
        [TerrainTypeDef02]\nTerrainType=0\nStartDate=0301\nEndDate=1131\n\
        Tex01=a.tga\nTex02=grass.tga\nTex03=c.tga\nTex04=d.tga\n\
        [TerrainTypeDef03]\nTerrainType=4\nStartDate=0101\nEndDate=1231\n\
        Tex01=a.tga\nTex02=meadow.tga\nTex03=c.tga\nTex04=d.tga\n";

    fn cover() -> LandCover {
        // 4 x 2 raster (90 degrees per pixel): class 13 in the north-west pixel, 1 next to it.
        let raster = Raster::new(vec![13, 1, 0, 0, 0, 0, 0, 0], 4, 2).unwrap();
        LandCover::from_parts(&Ini::parse_str(CFG, Comments::Inline), raster)
    }

    #[test]
    fn classes_types_and_seasons() {
        let c = cover();
        assert_eq!(c.texturing.low_max_height, 5.0);
        assert_eq!(c.texturing.slope_end, 0.3); // default kept
        assert_eq!(c.type_at(GeoPos::new(-170.0, 80.0, 0.0)), 4);
        assert_eq!(c.type_at(GeoPos::new(-80.0, 80.0, 0.0)), 2);
        assert_eq!(c.type_at(GeoPos::new(10.0, -10.0, 0.0)), 0);
        assert_eq!(c.def_for(0, 115).unwrap().textures[1], "snow.tga"); // wraps the year
        assert_eq!(c.def_for(0, 1225).unwrap().textures[1], "snow.tga");
        assert_eq!(c.def_for(0, 701).unwrap().textures[1], "grass.tga");
        assert_eq!(c.def_for(4, 701).unwrap().forest, None);
        assert_eq!(c.def_for(7, 701).unwrap().terrain_type, 0); // fallback
        assert_eq!(c.max_type(), 4);
    }
}
