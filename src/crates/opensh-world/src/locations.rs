//! Ports and settlements placed on the globe: `data/Terrain/Locations.cfg`
//! (`notes/formats/locations.md`).
//!
//! Each `[Location N]` block places a model file of `data/Terrain/Locations/` (a kit-bash of
//! library pieces, see the note) at a position in degrees with a heading. Harbour entries
//! (`OnLand=false`) carry a display name; settlement and industry blocks (`OnLand=true`)
//! follow their harbour. The loader is tolerant (the mods have commented-out blocks, glued
//! numbers, a latitude typo, `True`/`False` spellings): blocks without a usable position are
//! skipped and counted.

use opensh_core::coords::{GeoPos, WorldPos};
use opensh_formats::ini::{Comments, Ini, parse_bool};
use opensh_vfs::Vfs;

use crate::WorldError;

/// Virtual path of the configuration.
pub const LOCATIONS_CFG_PATH: &str = "data/Terrain/Locations.cfg";
/// Virtual folder of the placement files.
pub const LOCATIONS_DIR: &str = "data/Terrain/Locations";

/// One placed location.
#[derive(Debug, Clone, PartialEq)]
pub struct Location {
    /// `N` of the `[Location N]` header.
    pub index: u32,
    /// Position in degrees (height 0).
    pub pos: GeoPos,
    /// Rotation about the vertical axis in degrees as stored (0..360; convention Likely
    /// clockwise from north, see [`Location::yaw`]).
    pub heading: f64,
    /// `true` for a settlement / industry block on land, `false` for a harbour.
    pub on_land: bool,
    /// Base name of the placement file (`data/Terrain/Locations/<name>.dat`), if set.
    pub file: Option<String>,
    /// Display name (harbours only).
    pub name: Option<String>,
    /// Shown on the map.
    pub show_on_map: bool,
}

impl Location {
    /// The position in world metres.
    pub fn world(&self) -> WorldPos {
        WorldPos::from_geo(self.pos)
    }

    /// The virtual path of the placement file, if any.
    pub fn dat_path(&self) -> Option<String> {
        self.file
            .as_ref()
            .map(|f| format!("{LOCATIONS_DIR}/{f}.dat"))
    }

    /// The engine-frame rotation about +Y in radians for the stored heading, read as
    /// clockwise from north (a model's +Z/bow, engine −Z, points along the heading).
    /// Convention Likely: harbour quays then follow the land mask's coastline.
    pub fn yaw(&self) -> f64 {
        -self.heading.to_radians()
    }
}

/// All locations of a data set.
#[derive(Debug, Clone, Default)]
pub struct Locations {
    /// Minimum terrain height for buildings on land (`MinBuildingTerrainHeight`, metres).
    pub min_building_height: f64,
    /// Maximum terrain slope for buildings on land (`MaxBuildingSlope`, 0..1).
    pub max_building_slope: f64,
    /// Locations in file order.
    pub locations: Vec<Location>,
    /// Blocks skipped for lack of a usable position (commented out or malformed).
    pub skipped: usize,
}

impl Locations {
    /// Loads `Locations.cfg`.
    pub fn open(vfs: &Vfs) -> Result<Self, WorldError> {
        Ok(Self::parse(&vfs.read(LOCATIONS_CFG_PATH)?))
    }

    /// Parses the configuration text (tolerant, see the module docs).
    pub fn parse(bytes: &[u8]) -> Self {
        let ini = Ini::parse(bytes, Comments::Inline);
        let config = ini.section("Config");
        let get = |k: &str, d: f64| config.and_then(|s| s.get_f64(k)).unwrap_or(d);
        let mut out = Locations {
            min_building_height: get("MinBuildingTerrainHeight", 0.0),
            max_building_slope: get("MaxBuildingSlope", 1.0),
            ..Default::default()
        };
        for s in &ini.sections {
            let Some(index) = s
                .name
                .strip_prefix("Location")
                .and_then(|n| n.trim().parse::<u32>().ok())
            else {
                continue;
            };
            let (lon, lat) = (s.get_f64("Long"), s.get_f64("Lat"));
            let (Some(lon), Some(lat)) = (lon, lat) else {
                out.skipped += 1;
                continue;
            };
            if !(-180.0..=180.0).contains(&lon) || !(-90.0..=90.0).contains(&lat) {
                out.skipped += 1;
                continue;
            }
            let text = |k: &str| {
                s.get(k)
                    .map(|v| v.trim().to_string())
                    .filter(|v| !v.is_empty())
            };
            let flag = |k: &str| s.get(k).and_then(|v| parse_bool(v.trim()));
            out.locations.push(Location {
                index,
                pos: GeoPos::new(lon, lat, 0.0),
                heading: s.get_f64("Heading").unwrap_or(0.0),
                on_land: flag("OnLand").unwrap_or(false),
                file: text("FileName"),
                name: text("LocationName"),
                show_on_map: flag("ShowOnMap").unwrap_or(false),
            });
        }
        out
    }

    /// The first harbour whose name contains `query` (case-insensitive; an exact match
    /// wins).
    pub fn find(&self, query: &str) -> Option<&Location> {
        let q = query.trim().to_lowercase();
        let named = || {
            self.locations
                .iter()
                .filter_map(|l| l.name.as_ref().map(|n| (l, n.to_lowercase())))
        };
        named()
            .find(|(_, n)| *n == q)
            .or_else(|| named().find(|(_, n)| n.contains(&q)))
            .map(|(l, _)| l)
    }

    /// Locations with a placement file within `radius` metres (map metres) of
    /// `centre`, nearest first.
    pub fn near(&self, centre: WorldPos, radius: f64) -> Vec<&Location> {
        let mut v: Vec<(f64, &Location)> = self
            .locations
            .iter()
            .filter(|l| l.file.is_some())
            .map(|l| (centre.horizontal_distance(l.world()), l))
            .filter(|(d, _)| *d <= radius)
            .collect();
        v.sort_by(|a, b| a.0.total_cmp(&b.0));
        v.into_iter().map(|(_, l)| l).collect()
    }
}

/// Side of the land's cells (m), counted from the world's origin.
const CELL_M: f64 = 5000.0;
/// The land around a boat: the cell she is in and this many each way.
const CELLS_AROUND: i64 = 3;

/// The cells of the land that hold a port or settlement: what holds the wind near it
/// (`documentation/simulation/sensors-light-weather.md`).
#[derive(Debug, Clone, Default)]
pub struct PortCells(std::collections::HashSet<(i64, i64)>);

impl PortCells {
    /// The cells of the locations with a placement file.
    pub fn new(locations: &Locations) -> Self {
        let placed = locations.locations.iter().filter(|l| l.file.is_some());
        Self(placed.map(|l| Self::cell(l.world())).collect())
    }

    fn cell(at: WorldPos) -> (i64, i64) {
        let n = |v: f64| (v / CELL_M).floor() as i64;
        (n(at.0.x), n(at.0.z))
    }

    /// True if a port or settlement stands in the 7 × 7 cells around `at`.
    pub fn near(&self, at: WorldPos) -> bool {
        let (x, z) = Self::cell(at);
        let around = -CELLS_AROUND..=CELLS_AROUND;
        around
            .clone()
            .any(|i| around.clone().any(|j| self.0.contains(&(x + i, z + j))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CFG: &str = "[Config]\nMinBuildingTerrainHeight=3 ;[m]\nMaxBuildingSlope=0.25\n\
        [Location 1]\nLong=10.152396\nLat=54.344944\nHeading=50\nOnLand=false\nShowOnMap=true\n\
        FileName=Kiel\nLocationName=Kiel\n\
        [Location 2] ; Kiel Industry 01\nLong=10.147802\nLat=54.343952\nHeading=76\nOnLand=True\n\
        FileName=Industry\n\
        [Location 3]\n;Long=1\n;Lat=2\n\
        [Location 4]\nLong=1.0\nLat=50.8739.66\n\
        [Location 5]\nLong=-4.49\nLat=48.38\nOnLand=false\nFileName=Brest\nLocationName=Brest\n";

    #[test]
    fn tolerant_parse_and_lookup() {
        let l = Locations::parse(CFG.as_bytes());
        assert_eq!(l.min_building_height, 3.0);
        assert_eq!(l.max_building_slope, 0.25);
        assert_eq!(l.locations.len(), 3);
        assert_eq!(l.skipped, 2);
        let kiel = &l.locations[0];
        assert_eq!(kiel.index, 1);
        assert_eq!(kiel.dat_path().unwrap(), "data/Terrain/Locations/Kiel.dat");
        assert!(!kiel.on_land && kiel.show_on_map);
        assert!(l.locations[1].on_land && l.locations[1].name.is_none());
        assert_eq!(l.find("brest").unwrap().index, 5);
        assert_eq!(l.find("KIE").unwrap().index, 1);
        assert!(l.find("Narvik").is_none());
        let near = l.near(kiel.world(), 5_000.0);
        assert_eq!(near.len(), 2);
        assert_eq!(near[0].index, 1);
        assert!((kiel.yaw() + 50f64.to_radians()).abs() < 1e-12);
    }

    #[test]
    fn a_port_is_near_within_three_cells() {
        let l = Locations::parse(CFG.as_bytes());
        let ports = PortCells::new(&l);
        let kiel = l.find("Kiel").unwrap().world();
        let at = |x: f64, z: f64| ports.near(WorldPos(kiel.0 + glam::DVec3::new(x, 0.0, z)));
        assert!(at(0.0, 0.0) && at(14_900.0, -14_900.0) && at(-14_900.0, 0.0));
        assert!(
            !at(20_100.0, 0.0) && !at(0.0, -20_100.0),
            "the fourth cell is out"
        );
        // A name without a placement file is no port.
        let bare = b"[Location 1]\nLong=1\nLat=2\nLocationName=Nowhere\n";
        let bare = Locations::parse(bare);
        assert!(!PortCells::new(&bare).near(bare.locations[0].world()));
    }
}
