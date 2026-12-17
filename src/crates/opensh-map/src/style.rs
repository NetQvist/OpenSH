//! The navigation map's settings and art from the data:
//!
//! - `data/Menu/cfg/Maps.cfg` `[Map0]` (navigation map): the chart's size in layout pixels
//!   (`Resolution`, stock 1024 × 656, OAE 1920 × 1057, GWX 1920 × 950), the zoom levels in
//!   metres per layout pixel (stock 1 … 40 000, initial 500) and the zooms at which unit
//!   symbols, groups, city names, grid labels and harbours change (`SymbolZoom`,
//!   `GroupsZoom`, `CityZoom`, `KriegZoom`, `HarborZoom`; their comments in the file say
//!   what each does). `[Map1]` holds the attack map's levels.
//! - `data/Terrain/TerMaps.cfg`: which world raster serves which zoom (`Map1` 10 km pixels
//!   from 10 000 m per pixel, `Map2` 2 km pixels from 500, the terrain cells below).
//! - Art: the chart paper `Gui/StrTactMap.tga` (a pale sea-chart sheet with a printed
//!   header and compass rose, stretched over the chart as observed), the unit symbols of
//!   `Gui/Units` named by `Maps.cfg` `MatSymb<type><size>` (white outlines: warship
//!   diamond, merchant square, submarine circle, aircraft triangle, land unit; sizes for
//!   groups), the city dot, the destroyed-ship and destroyed-aircraft marks, the selection
//!   ring, and the fonts (`super::font`).
//!
//! Everything is optional: without data the map uses built-in defaults and plain shapes.

use std::collections::HashMap;

use opensh_campaign::world::ContactSize;
use opensh_formats::ini::{Comments, Ini, parse_f64, split_list};
use opensh_render::RgbaImage;
use opensh_vfs::Vfs;

use crate::font::{CHART_FONT, ChartFont, PENCIL_FONT};

/// `Maps.cfg` path.
pub const MAPS_CFG: &str = "data/Menu/cfg/Maps.cfg";
/// `TerMaps.cfg` path.
pub const TERMAPS_CFG: &str = "data/Terrain/TerMaps.cfg";
/// Chart paper path.
pub const PAPER: &str = "data/Menu/Gui/StrTactMap.tga";

/// One map's settings from `Maps.cfg` (zooms in metres per layout pixel).
#[derive(Debug, Clone, PartialEq)]
pub struct MapConfig {
    /// Chart size in layout pixels.
    pub resolution: (f64, f64),
    /// The drawn chart inside it, in layout pixels: `MajorSqrs × MinorSqrs × PixPerUnit`
    /// on each axis, centred; "the rest is considered map border" (the file's own comment;
    /// stock 1000 × 600 in 1024 × 656, observed: the chart's frame at x 12..1011,
    /// y 28..627).
    pub chart_area: (f64, f64),
    /// Layout pixels per map unit (`PixPerUnit`; a minor square is one unit): the attack
    /// map's scale bar is one unit long (observed "100 m" over 50 px at zoom 2).
    pub pix_per_unit: f64,
    /// Zoom levels, ascending.
    pub zoom_levels: Vec<f64>,
    /// Starting zoom.
    pub initial_zoom: f64,
    /// Units are drawn as symbols from this zoom up (closer: as hulls).
    pub symbol_zoom: f64,
    /// Units are drawn in groups from this zoom up.
    pub groups_zoom: f64,
    /// City names are shown from this zoom down.
    pub city_zoom: f64,
    /// Grid ("Krieg") labels are shown separately from this zoom up.
    pub krieg_zoom: f64,
    /// Harbours are shown from this zoom up.
    pub harbor_zoom: f64,
}

impl MapConfig {
    /// Stock `[Map0]` (the navigation map) as the default.
    pub fn stock_navigation() -> MapConfig {
        MapConfig {
            resolution: (1024.0, 656.0),
            chart_area: (1000.0, 600.0),
            pix_per_unit: 50.0,
            zoom_levels: vec![
                1.0, 2.0, 5.0, 10.0, 20.0, 50.0, 100.0, 200.0, 500.0, 1000.0, 2000.0, 4000.0,
                10000.0, 20000.0, 40000.0,
            ],
            initial_zoom: 500.0,
            symbol_zoom: 10.0,
            groups_zoom: 100.0,
            city_zoom: 10000.0,
            krieg_zoom: 2000.0,
            harbor_zoom: 50.0,
        }
    }

    /// Stock `[Map1]` (the attack map).
    pub fn stock_attack() -> MapConfig {
        MapConfig {
            resolution: (1024.0, 768.0),
            chart_area: (1024.0, 768.0),
            zoom_levels: vec![1.0, 2.0, 5.0, 10.0, 20.0],
            initial_zoom: 2.0,
            symbol_zoom: 10.0,
            groups_zoom: 20.0,
            ..Self::stock_navigation()
        }
    }

    /// Reads `[Map<index>]` of a `Maps.cfg`, missing keys from `fallback`.
    pub fn parse(bytes: &[u8], index: u32, fallback: &MapConfig) -> MapConfig {
        let ini = Ini::parse(bytes, Comments::Inline);
        let Some(s) = ini.section(&format!("Map{index}")) else {
            return fallback.clone();
        };
        let num = |key: &str, d: f64| s.get(key).and_then(parse_f64).unwrap_or(d);
        let resolution = s
            .get("Resolution")
            .map(split_list)
            .and_then(|v| Some((parse_f64(v.first()?)?, parse_f64(v.get(1)?)?)))
            .filter(|(w, h)| *w > 0.0 && *h > 0.0)
            .unwrap_or(fallback.resolution);
        let mut zoom_levels: Vec<f64> = s
            .get("ZoomLevels")
            .map(|v| {
                split_list(v)
                    .into_iter()
                    .filter_map(parse_f64)
                    .filter(|z| *z > 0.0)
                    .collect()
            })
            .unwrap_or_default();
        if zoom_levels.is_empty() {
            zoom_levels = fallback.zoom_levels.clone();
        }
        zoom_levels.sort_by(f64::total_cmp);
        zoom_levels.dedup();
        let pair = |key: &str| {
            s.get(key)
                .map(split_list)
                .and_then(|v| Some((parse_f64(v.first()?)?, parse_f64(v.get(1)?)?)))
        };
        let pix_per_unit = Some(num("PixPerUnit", 0.0))
            .filter(|p| *p > 0.0)
            .unwrap_or(fallback.pix_per_unit);
        let chart_area = match (pair("MajorSqrs"), pair("MinorSqrs"), num("PixPerUnit", 0.0)) {
            (Some(major), Some(minor), px) if px > 0.0 => {
                (major.0 * minor.0 * px, major.1 * minor.1 * px)
            }
            _ => fallback.chart_area,
        };
        let chart_area = if chart_area.0 > 0.0 && chart_area.1 > 0.0 {
            (
                chart_area.0.min(resolution.0),
                chart_area.1.min(resolution.1),
            )
        } else {
            resolution
        };
        MapConfig {
            resolution,
            chart_area,
            pix_per_unit,
            zoom_levels,
            initial_zoom: num("InitialZoom", fallback.initial_zoom),
            symbol_zoom: num("SymbolZoom", fallback.symbol_zoom),
            groups_zoom: num("GroupsZoom", fallback.groups_zoom),
            city_zoom: num("CityZoom", fallback.city_zoom),
            krieg_zoom: num("KriegZoom", fallback.krieg_zoom),
            harbor_zoom: num("HarborZoom", fallback.harbor_zoom),
        }
    }

    /// Index of the level nearest `zoom` (log scale).
    pub fn nearest_level(&self, zoom: f64) -> usize {
        self.zoom_levels
            .iter()
            .enumerate()
            .min_by(|a, b| {
                (a.1.ln() - zoom.ln())
                    .abs()
                    .total_cmp(&(b.1.ln() - zoom.ln()).abs())
            })
            .map_or(0, |(i, _)| i)
    }
}

/// Which world raster draws the chart at a zoom (`TerMaps.cfg`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TerrainSource {
    /// `Map1` (12 samples per degree).
    Map1,
    /// `Map2` (60 samples per degree).
    Map2,
    /// The terrain cells (200 m land mask).
    Cells,
}

/// The smallest zoom (metres per layout pixel) of `Map1` and `Map2` in `TerMaps.cfg`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TerrainLevels {
    /// `Map1` from this zoom up.
    pub map1_from: f64,
    /// `Map2` from this zoom up (below: the cells).
    pub map2_from: f64,
}

impl Default for TerrainLevels {
    /// Stock `TerMaps.cfg`.
    fn default() -> Self {
        TerrainLevels {
            map1_from: 10_000.0,
            map2_from: 500.0,
        }
    }
}

impl TerrainLevels {
    /// From `TerMaps.cfg` (the smallest of each map's `ZoomLevels`).
    pub fn parse(bytes: &[u8]) -> TerrainLevels {
        let ini = Ini::parse(bytes, Comments::Inline);
        let least = |name: &str| {
            ini.get(name, "ZoomLevels").and_then(|v| {
                split_list(v)
                    .into_iter()
                    .filter_map(parse_f64)
                    .filter(|z| *z > 0.0)
                    .min_by(f64::total_cmp)
            })
        };
        let d = TerrainLevels::default();
        TerrainLevels {
            map1_from: least("Map1").unwrap_or(d.map1_from),
            map2_from: least("Map2").unwrap_or(d.map2_from),
        }
    }

    /// The raster for `zoom` metres per layout pixel.
    pub fn source(&self, zoom: f64) -> TerrainSource {
        // A small margin so a level computed from a screen size still picks its map.
        if zoom >= self.map1_from * 0.99 {
            TerrainSource::Map1
        } else if zoom >= self.map2_from * 0.99 {
            TerrainSource::Map2
        } else {
            TerrainSource::Cells
        }
    }
}

/// Unit symbol kinds (`MatSymb<X>`: 0 warship, 1 merchant, 2 submarine, 3 aircraft, 4
/// land unit).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SymbolKind {
    /// Warship.
    Warship,
    /// Merchant.
    Merchant,
    /// Submarine.
    Submarine,
    /// Aircraft.
    Aircraft,
}

impl SymbolKind {
    fn digit(self) -> u32 {
        match self {
            SymbolKind::Warship => 0,
            SymbolKind::Merchant => 1,
            SymbolKind::Submarine => 2,
            SymbolKind::Aircraft => 3,
        }
    }
}

/// An art image (RGBA, straight alpha).
pub type Art = RgbaImage;

/// The map's art from the data (any part may be missing).
#[derive(Debug, Default)]
pub struct MapArt {
    /// Chart paper.
    pub paper: Option<Art>,
    /// Unit symbols by kind and group size slot (0..=3, `MatSymb<X><Y>`).
    pub symbols: HashMap<(SymbolKind, u32), Art>,
    /// City dot.
    pub city: Option<Art>,
    /// Destroyed ship mark.
    pub ship_destroyed: Option<Art>,
    /// Destroyed aircraft mark.
    pub air_destroyed: Option<Art>,
    /// Selection ring.
    pub selection: Option<Art>,
    /// Chart label face.
    pub font: Option<ChartFont>,
    /// Pencil face of the tools.
    pub pencil: Option<ChartFont>,
    /// The tools' mouse pictures by name (`Line`, `Compass`, ...) with their hot spots
    /// (`Menu/MouseCurs/Mouse.cfg` `XO`/`YO`).
    pub cursors: HashMap<String, (Art, (f64, f64))>,
}

/// The mouse pictures' folder and table.
const MOUSE_DIR: &str = "data/Menu/MouseCurs";

impl MapArt {
    /// Loads the art named by `Maps.cfg` (materials `Mat8` city, `Mat6`/`Mat7` destroyed,
    /// `Mat5` selection, `MatSymb..`) and the paper and fonts.
    pub fn load(vfs: &Vfs) -> MapArt {
        let tga = |path: &str| -> Option<Art> {
            let bytes = vfs.read(path).ok()?;
            let img = opensh_formats::tga::decode(&bytes)
                .inspect_err(|e| tracing::warn!("map: {path}: {e}"))
                .ok()?;
            Some(RgbaImage {
                width: img.width,
                height: img.height,
                pixels: img.rgba,
            })
        };
        let cfg = vfs
            .read(MAPS_CFG)
            .map(|b| Ini::parse(&b, Comments::Inline))
            .ok();
        // `Mat<n>=flags,flags,path`: the path of a material, if any.
        let material = |key: &str| -> Option<String> {
            let v = cfg.as_ref()?.get("MAPS", key)?;
            split_list(v).get(2).map(|p| p.to_string())
        };
        let by_key = |key: &str| material(key).and_then(|p| tga(&p));
        let mut symbols = HashMap::new();
        for kind in [
            SymbolKind::Warship,
            SymbolKind::Merchant,
            SymbolKind::Submarine,
            SymbolKind::Aircraft,
        ] {
            for size in 0..4 {
                if let Some(img) = by_key(&format!("MatSymb{}{size}", kind.digit())) {
                    symbols.insert((kind, size), img);
                }
            }
        }
        MapArt {
            paper: tga(PAPER),
            symbols,
            city: by_key("Mat8"),
            ship_destroyed: by_key("Mat6"),
            air_destroyed: by_key("Mat7"),
            selection: by_key("Mat5"),
            font: ChartFont::load(vfs, CHART_FONT),
            pencil: ChartFont::load(vfs, PENCIL_FONT),
            cursors: load_cursors(vfs, &tga),
        }
    }

    /// The symbol for `kind` and a group of size class `size` (`MatSymb<X><Y>`: the single
    /// and small classes share the small slot, the medium class the medium slot, the large
    /// class the large slot; the class limits are the data's `Contacts.cfg` group sizes,
    /// the slot of each class *our reading* of `Maps.cfg`'s "small, medium, large").
    pub fn symbol(&self, kind: SymbolKind, size: ContactSize) -> Option<&Art> {
        let slot = match size {
            ContactSize::Single | ContactSize::Small => 1,
            ContactSize::Medium => 2,
            ContactSize::Large => 3,
        };
        self.symbols
            .get(&(kind, slot))
            .or_else(|| self.symbols.get(&(kind, 0)))
    }
}

/// The mouse pictures of `Mouse.cfg`: `[Cursor N]` `Name` (the TGA's name), `XO`, `YO`.
fn load_cursors(
    vfs: &Vfs,
    tga: &dyn Fn(&str) -> Option<Art>,
) -> HashMap<String, (Art, (f64, f64))> {
    let mut out = HashMap::new();
    let Ok(bytes) = vfs.read(&format!("{MOUSE_DIR}/Mouse.cfg")) else {
        return out;
    };
    let cfg = Ini::parse(&bytes, Comments::Inline);
    for k in 1..=64 {
        let section = format!("Cursor {k}");
        let Some(name) = cfg.get(&section, "Name") else {
            continue;
        };
        let num = |key: &str| {
            cfg.get(&section, key)
                .and_then(|v| v.trim().parse::<f64>().ok())
                .unwrap_or(0.0)
        };
        if let Some(img) = tga(&format!("{MOUSE_DIR}/{}.tga", name.trim())) {
            out.insert(name.trim().to_string(), (img, (num("XO"), num("YO"))));
        }
    }
    out
}

/// The navigation and attack map settings of a data set (defaults without data).
#[derive(Debug, Clone, PartialEq)]
pub struct MapSettings {
    /// Navigation map (`[Map0]`).
    pub nav: MapConfig,
    /// Attack map (`[Map1]`).
    pub attack: MapConfig,
    /// World rasters by zoom.
    pub terrain: TerrainLevels,
}

impl Default for MapSettings {
    fn default() -> Self {
        MapSettings {
            nav: MapConfig::stock_navigation(),
            attack: MapConfig::stock_attack(),
            terrain: TerrainLevels::default(),
        }
    }
}

impl MapSettings {
    /// Reads `Maps.cfg` and `TerMaps.cfg` (stock defaults for what is missing).
    pub fn load(vfs: &Vfs) -> MapSettings {
        let d = MapSettings::default();
        let (nav, attack) = match vfs.read(MAPS_CFG) {
            Ok(b) => (
                MapConfig::parse(&b, 0, &d.nav),
                MapConfig::parse(&b, 1, &d.attack),
            ),
            Err(e) => {
                tracing::warn!("map: {MAPS_CFG}: {e}");
                (d.nav, d.attack)
            }
        };
        let terrain = vfs
            .read(TERMAPS_CFG)
            .map(|b| TerrainLevels::parse(&b))
            .unwrap_or_default();
        MapSettings {
            nav,
            attack,
            terrain,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_cfg_sections_parse_with_comments() {
        let text = b"[MAPS]\r\nMapsNb=2\r\n[Map0]\r\nResolution=1920,1057\r\n\
            ZoomLevels=1,2,5,500,10000   ;meters per pixel\r\nInitialZoom=500\r\n\
            KriegZoom=2000;krieg labels\r\n";
        let c = MapConfig::parse(text, 0, &MapConfig::stock_navigation());
        assert_eq!(c.resolution, (1920.0, 1057.0));
        assert_eq!(c.zoom_levels, vec![1.0, 2.0, 5.0, 500.0, 10000.0]);
        assert_eq!(c.krieg_zoom, 2000.0);
        assert_eq!(c.city_zoom, 10000.0, "missing: the fallback's");
        assert_eq!(c.nearest_level(480.0), 3);
        let a = MapConfig::parse(text, 1, &MapConfig::stock_attack());
        assert_eq!(a, MapConfig::stock_attack(), "no section: the fallback");
    }

    #[test]
    fn terrain_levels_pick_the_raster() {
        let t = TerrainLevels::parse(
            b"[Map1]\r\nZoomLevels=40000,20000,10000; m\r\n[Map2]\r\nZoomLevels=4000,2000,1000,500\r\n",
        );
        assert_eq!(t, TerrainLevels::default());
        assert_eq!(t.source(20000.0), TerrainSource::Map1);
        assert_eq!(t.source(500.0), TerrainSource::Map2);
        assert_eq!(t.source(200.0), TerrainSource::Cells);
    }
}
