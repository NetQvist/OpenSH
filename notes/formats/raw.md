# .raw — headerless 8-bit world rasters (relief maps, terrain types)

| | |
|-|-|
| **Status** | Confirmed (dimensions, element type, orientation, georeferencing); Likely (value meaning of the relief maps) |
| **Provenance** | File sizes factored and checked against `Terrain/TerMaps.cfg`, `Terrain/Terrain.cfg`, `Env/Env.cfg`; rendered as images and recognised the continents; cross-checked with the BFD (`bfd.md`) and with location coordinates in `Locations.cfg`. |
| **Files** | `Terrain/Maps/Map1/4320_2160.raw`, `Terrain/Maps/Map2/21600_10800.raw`, `Terrain/TerrainTypes.raw` (same names, same sizes in stock, OAE, GWX); `Env/SeaInf.raw` is described in `env.md`. |
| **OpenSH parser** | `opensh-formats::raw` (`Raster`, name-derived dimensions, lon/lat sampling); test `real_raw_maps`. |

## Common layout
No header, no padding; one unsigned byte per sample, row-major, **north row first**, columns
west (-180 deg) to east (+180 deg), rows 90 deg N to -90 deg S, equirectangular (plate carree).
Pixel (x, y) of a W x H raster covers longitude `x/W*360 - 180` .. +, latitude `90 - y/H*180` .. -.
The file name of the two maps is `<width>_<height>.raw`.

| File | Size (bytes) | W x H | px/degree | Notes |
|------|--------------|-------|-----------|-------|
| `Maps/Map1/4320_2160.raw` | 9,331,200 | 4320 x 2160 | 12 | `Map1`: 10,000 m per pixel in `TerMaps.cfg` |
| `Maps/Map2/21600_10800.raw` | 233,280,000 | 21600 x 10800 | 60 | `Map2`: 2,000 m per pixel |
| `TerrainTypes.raw` | 2,332,800 | 2160 x 1080 | 6 | `TypeImageDimX/Y=2160/1080` in `Terrain.cfg` |

All sizes equal W x H exactly (1 byte per sample). `TerMaps.cfg` lists `Format=raw` with
`Resolution=W,H,metres-per-pixel` and `Tiles=1,1` for both maps (single un-tiled file).

## Map1 / Map2 — relief
- Value meaning (Likely): 8-bit relief/elevation index. Rendered, Map2 shows the continents bright
  (Antarctica and Greenland nearly white = ice-cap height, Tibet bright) and oceans nearly black, with
  continental shelves slightly lighter than deep ocean. Land never below ~46: the value **46 is
  sea level** (spike of 21,090 of the 10-px-subsampled stock samples; and see `bfd.md`: coastal
  sea samples peak at 46, land at >= 48), values 0..45 are depth below it (0 = deep ocean = 58% of
  Map2), values 47..249 are land height (maximum seen 249). Histogram has additional spikes at
  49 (below-sea-level land, Caspian and ice shelves: see `bfd.md`, "Relief byte"). Metres per step: compressive, see `bfd.md`.
- Resampling: **`Map1[y][x] == Map2[5y+2][5x+2]` exactly** in the stock set (4320x2160 samples
  compared, 100% equal): `Map1` is a point sample at the centre of each 5x5 block. Not so in OAE
  (98.4% equal) or GWX (98.9%), see below.
- `Map2` is exactly what the 162 `Tile_RRR_CCC.RL` files in the same folder decode to (`rl.md`).
- The high-resolution data in the BFD (`bfd.md`) uses the same scale and averages 0.17 away from a
  1-degree block mean of `Map2`.

## TerrainTypes.raw — land cover / biome class
2160 x 1080 bytes. 36 distinct values (0..16, 18..26, 30..32, 34, 36, 37, 40, 45, 46, 48). They
are the *source indices* of `[IdxConversion]` in `Terrain.cfg` (`IDX n=t ; comment` lines map an
image index to one of 9 in-game terrain types 0..8, which then select the texture set per season
in `[TerrainTypeDefNN]` blocks). The comments name vegetation classes (e.g. 6..12 taiga/forest,
13 grasslands, 14..16 deserts, 20..26 forests, 30..32 savannas, 45 lakes, 46 glaciers, 48 polar ice cap); indices
present in the image but not listed in `[IdxConversion]` fall back to `DefaultTerrType=0` (not
verified).
- Rendered: continents show climate-zone bands (tundra north, taiga, grassland belt, desert belt
  etc.), the Antarctic ice sheet is 46 and the top/bottom ~14 rows (|lat| > ~83.5) are all 48.
- The ocean is not 0: oceans hold fill classes by latitude band: 22 (tropics, 639,395 of 1.55 M
  sea samples when sea is taken from `SeaInf.raw`), 10 (temperate bands), 37, 48 (polar). Sea samples also
  contain land classes near coasts (coastline dilation). So `TerrainTypes` must be combined with a
  land/sea mask (`SeaInf.raw` / BFD mask) to decide land.
- Georeferencing check: the location `Kiel` (Lat 54.34, Long 10.15 in `Locations.cfg`) falls on
  pixel (1140, 213) value 10 (data against data); the pixel changed by OAE sits at lon 7.83 E,
  lat 54.33 N (Helgoland island: a plausibility check after the fact only).

## Stock vs OAE vs GWX
| File | OAE | GWX |
|------|-----|-----|
| `Map1/4320_2160.raw` | 2,308,891 samples differ (24.7%), mostly by +-1 (e.g. 46->45, 39->40, 5->6), plus sea (0) -> 255 in 39,059 samples, 0 -> 28 in 20,942 etc. (re-processed relief and extra marked areas) | 81,889 samples differ, all increases (max +55, mean +17.6): zero (sea) -> 1..55, i.e. added shallow sea-floor relief around lon -154..178, lat -62..75 |
| `Map2/21600_10800.raw` | 56,321,739 differ (24.1%), over the whole globe | 855,804 differ, mean +23, max 54, lon -172..178, lat -64..87 (same bathymetry fill) |
| `TerrainTypes.raw` | 1 pixel: value 10 -> 54 (new index 54, a Helgoland rock-cliff terrain type added in OAE's `Terrain.cfg` as `TerrainTypeDef21` with extra textures, type 9) | identical to OAE |
| `Terrain.cfg` / `TerMaps.cfg` | OAE and GWX identical to each other; `TerMaps.cfg` adds a fourth `Map1` zoom level (7000 m); `Terrain.cfg` adds `IDX 54=9` and `[TerrainTypeDef21]` | same as OAE |

In OAE and GWX the `Map2` `.raw` no longer equals the (stock-identical) `.RL` tiles. GWX `Map1`
equals `Map2[2::5,2::5]` in only 98.9% of samples, OAE 98.4%: the two maps were edited
independently by the mod packs.

## Open questions
- Exact metres per relief step and the meaning of spikes at 46/49; why OAE changes interior
  values by +-1.
- Which map the engine uses at which zoom level (zoom lists in `TerMaps.cfg`: Map1 40000..10000 m/px, Map2 4000..500, Map3 200..1).
- Whether `TerrainTypes` pixels outside land are used at all (ocean classes).
- Meaning of OAE's 255 marks in `Map1`/`Map2` (39,059 samples 0 -> 255; also `SeaInf` uses 255 = land).
