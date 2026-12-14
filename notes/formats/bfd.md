# .BFD / .BFI — tiled world terrain archive (index + data)

| | |
|-|-|
| **Status** | Confirmed (container, packing, tile addressing, grid sizes); Likely (data semantics: relief byte and land mask) |
| **Provenance** | Bytes of `data/Terrain/Data/TerrainData.BFI` and `.BFD` in all three data sets; decoded entries cross-checked with `Maps/Map2/21600_10800.raw`, with each other (tile overlaps) and with `Terrain/TerMaps.cfg`. Rendered decoded world and a Brittany cell; the recognisable coastline is a plausibility check only, not evidence for the layout. |
| **Files** | One pair per set: stock `Terrain/Data/TerrainData.{BFD,BFI}` (247,354,382 + 3,564,004 bytes); GWX same path (247,370,280 + 3,564,004); OAE `Terrain/data/TerrainData.{BFD,BFI}` (lower-case `data` folder; 252,843,013 + 3,564,004). Directory `Terrain/Pal/` exists but is empty in all sets. |
| **OpenSH parser** | `opensh-formats::bfd` (`BfdIndex`, `CellId`, `decode_mask`, `decode_relief`; index only, cells decoded on demand from byte ranges); `opensh-world::TerrainDatabase` (positional reads, `TerrainCell`, coastlines). Tests `real_bfd`, `real_world`. |

This is the high resolution `Map3` of `TerMaps.cfg` (`Format=data`, 216000 x 108000 samples,
`Tiles=360,180`, zoom levels 200 down to 1). The `Map1`/`Map2` low resolution rasters are `raw.md`;
the packing codecs are in `rl.md`.

## .BFI (index)

Little-endian. No magic.

| Offset | Size | Type | Meaning | Confidence |
|--------|------|------|---------|------------|
| 0 | 4 | u32 | Number of entries (129,600 = 2 x 64,800) | Confirmed |
| 4 | ... | entry[] | Entries back to back until end of file | Confirmed |

Entry: NUL-terminated ASCII relative path (`CELL/CELLxx.ext`, 23 or 22 chars) followed directly by a
**u32 size in bytes of that entry in the BFD**. Path form: `E001N000/E001N000MK.RL2`, then
`E001N000/E001N000RS.RL` (every cell has exactly one `MK.RL2` and one `RS.RL`, in that order).
The file is exactly consumed (3,564,004 bytes) in all three sets; names are identical in all
three sets (129,600/129,600).

## .BFD (data)

No header. It is the plain concatenation of the entries in index order: sum of all sizes in the BFI
= file size exactly (247,354,382 stock; 252,843,013 OAE; 247,370,280 GWX), so the offset of entry
*k* is the sum of the sizes before it. (Sizes only; there are no offsets in the index.) Totals,
stock: 64,800 `MK.RL2` = 19,899,582 bytes (min 40, 58,171 of them are exactly 40), 64,800 `RS.RL`
= 227,454,800 bytes (min 256, max 15,978, mean 3,510).

### Cell naming and world position

64,800 cells = 360 x 180 one-degree cells (equals `Tiles=360,180`). Name `[EW]lll[NS]bbb`:
`lll`/`bbb` are 3-digit degrees. Verified by comparing every cell's mean relief with the 1-degree block
means of `Map2` (mean abs diff 0.17 on a 0..255 scale for the correct placement vs >= 5.0 for any
shift of one cell; 64,800 cells). Plausibility check after the fact only: the Brest/Brittany
coast is recognisable in `W005N049`.

- **Longitude**: the label is the signed *west edge* of the cell in whole degrees: `E001` covers
  1..2 deg E, `E179` covers 179..180 deg E, `W000` covers 0..1 deg E, `W001` covers -1..0, ...,
  `W180` covers -180..-179. (There is no `E000`/`E180`.) Column index in a 360-wide grid = west edge + 180.
- **Latitude**: the label is the signed *north edge*: `N090` covers 89..90 deg N, `N001` covers 0..1
  N, `N000` covers -1..0, `S001` covers -2..-1, `S089` covers -90..-89. Row index (north = 0) = 90 - north edge.
  Labels present: N000..N090 (91) and S001..S089 (89) = 180 per longitude.
- **Order in the index**: longitude-major: E001..E179, then W000..W180 (360 longitudes, the W
  ones counting down); within a longitude N000..N090 (counting up), then S001..S089 (counting
  down). Position is therefore best taken from the name, not from the order.

Each cell nominally spans 600 x 600 pixels of `Map3` (216000/360 = 600) at 200 "metres" per
pixel; see "Scale" below.

### MK.RL2 — land mask (601 x 601)
Decoded with the `.RL2` codec (`rl.md`): 361,201 = 601 x 601 bytes, row-major, north row first,
values 0 (sea) and 1 (land) only. 601 = 600 pixels + 1: the last column/row duplicates the first
column/row of the east/south neighbour (396/396 random neighbour pairs identical). Cell mask
statistics (stock): 38,789 all-sea, 19,382 all-land, 6,629 mixed (coast). A rendered Brittany cell
(`W005N049`) shows the coast with rias and islands clearly at ~200 m (nominal) resolution.
Confidence: Confirmed (data), Likely (that it is *the* land/sea mask).
**OAE uses a third value, 255** (parser check of all cells, 2026-12-11; stock and GWX: 0/1
only). It occurs in 15 OAE cells. Nine cells around western Lake Ontario and eastern Lake Erie
(lon -81..-78, north edge 43..45) hold 130,096..361,201 pixels of 255 each. Rendered, the 255
pixels are exactly the land there, while the lakes, the Welland canal and rivers are 0. In
stock and GWX that cell is all land (lakes are land in stock). So OAE turned the lakes into
water and wrote their surroundings with 255 instead of 1. The other six cells have 1..282
pixels of 255 (17 and 282 near Brest). Meaning: land (Likely); the loader treats any
non-zero value as land.

### RS.RL — relief (126 x 126)
Decoded with the `.RL` byte codec (`rl.md`): 15,876 = 126 x 126 bytes, row-major, north first.
- Scale: the same 8-bit relief scale as `Map2`/`Map1` (`raw.md`). Cell means equal 1-degree block means of
  `Map2` to 0.17 on average; sea level is value ~46 (sea pixels peak at 46, 208,811 of the sampled
  sea samples; land mostly >= 48), values below 46 are sea floor depth (continental shelf 20-45),
  0 is deep ocean; land rises to 255 (see below). Mapping to metres: see "Relief heights".
- Sample spacing: **5 mask pixels** (= 120 samples per degree). Adjacent cells overlap by **6
  samples** (columns 120..125 of a cell equal columns 0..5 of the east neighbour; same for rows
  to the south; 396/396 random pairs identical). Sample index *r* lies at mask coordinate
  5 x (r - 3), so the cell's own samples are indices 3..123 (121 samples, west/north edge to
  east/south edge) with 3 apron samples before and 2 after (**Likely**). Evidence: the
  mission editor's `Height` of land units (see "Relief heights") fits offset 3 best on both axes
  (median error 3.1 m vs 7.8 m for offset 2; offset 2.5 and mixed offsets are worse). An earlier
  mask-agreement statistic slightly favoured offset 2 (99.87% vs 99.6% of coastal samples), but
  the mask and relief are separate rasters and their coasts need not align exactly.
- A sea-only cell is 256 bytes (header 4 + 125 runs of 127 zeros + one literal zero).
  Parser count over all stock cells (`real_bfd`, 2026-12-11): 34,767 relief entries are 256
  bytes long and 33,876 decode to all zeros (an earlier count gave 33,881); 34,636 cells have one value
  throughout (e.g. all 46 or a flat land value). OAE: 34,732 / 33,841.
- **Values reach 255** in the fine grid (stock): 49 samples of 255 and 39 of 254, all in
  Himalaya/Karakoram cells (255 in the cells with west edge 83..88 E and north edge 28..29, and in
  the cell 76 E / north edge 36);
  `Map1` stops at 252 because of its averaging. So the byte saturates at the highest
  peaks (Confirmed).

Compared with `Map2` (60 samples/degree) the RS grid is twice as fine but is not a point
sampling of it (mean abs diff 0.7 after 2x2 averaging); `Map2` is probably a separately
resampled product.

### Scale and the world coordinate system (settled)
`TerMaps.cfg` gives pixel sizes in metres: `Map1` 4320 px x 10,000 m, `Map2` 21600 x 2,000 m and `Map3`
216000 x 200 m all give 43,200 km for 360 degrees: a nominal **120,000 m per degree in both axes**
(not the physical ~111 km; no cos(latitude) term, the world is a plain equirectangular grid of
43,200 km x 21,600 km).

**Mission positions use exactly this scale** (this corrects an earlier Mercator reading in
`mis/README.md`): mission `Long`/`Lat` values = degrees x 120,000 (plate carree, origin 0 E / 0 N).
Evidence: (1) 209 `Locations.cfg` positions (degrees, `locations.md`) were compared with all
mission unit positions of the three sets: scanning the scale s in `Long x s`, the number of
locations with a mission position within 300 m peaks sharply at s = 120,000 (50 of 209; 0-5 at
119,000..119,750 and 120,250..121,000), each axis alone peaks the same way; the nearest mission
position is within 1 km for 144/209 locations (median 682 m). The Mercator formula (R =
6,378,137 m) and the 111.3 km/deg scale give 0 (<= 500 m) and 1. (2) Player start positions
fall on a sea pixel of `SeaInf.raw` for 96.6 % of stock mission positions (799 distinct points) when read as
degrees x 120,000 versus 71.5 % for Mercator and 64.5 % for 111.3 km/deg. (3) The coordinate range seen in
missions (-18.95 M .. 21.05 M / -8.8 M .. 10.2 M) corresponds to -158..+175 deg and -73..+85 deg
(inside the map). Confidence: Confirmed for missions and the terrain grid. Whether model
units are 10 m remains separate (`dat/README.md`; here: harbour kit houses are 1.2-2.5 units wide, 1.0-1.4 high, which
only makes sense at ~10 m/unit).

### Relief byte: what the data says (46 / 49 spikes, scale)
Histogram of `Map1` (stock, 9.3 M samples): 0 = 5.40 M (deep ocean), 49 = 114,227, 46 = 83,400,
then a broad land continuum with a peak around 218..230. The readings below rest on `SeaInf`
(sea vs land) and the value statistics; the places named (from a map plot, scratch `spikes.jpg`)
are only a plausibility check after the fact:
- **46 = sea level / shallowest water**: 80,135 of the 83,400 are sea pixels (`SeaInf` != 255) in
  shallow shelf seas: Baltic and Bothnia margins, Wadden/Danish waters, Kara and Siberian shelf,
  Sunda/Arafura shelf, Persian Gulf, Yellow Sea. Values 0..45 are deeper shelf/slope, 47..48 are
  the lowest land.
- **49 = below-sea-level land and ice shelves, clamped**: 102,823 of 114,227 are `SeaInf` != 255
  pixels; they form compact regions: the **Caspian Sea** (SeaInf says sea), the **Ross and Ronne ice
  shelves** (SeaInf says sea), and, as land pixels, depressions (Dutch/German coast, Qattara
  Depression, Dead Sea, Chott regions). So 49 is a fill value ("at/below sea level, not ocean"), not a
  height.
- Large lakes are land (255) with their surface height as value (e.g. Lake Superior 109,
  Michigan-Huron 108, Great Bear 104, Baikal 145, Tanganyika 164, Victoria 182, Titicaca 232).
- Highest values: max 252 (Himalaya/Karakoram; area maxima: Himalaya 251, Aconcagua area 241, Alps
  228, Kilimanjaro 239); polar plateau 221, Greenland ice 226. Nothing above 252.
- **Metres per step: Unknown from the bytes.** The data give no metre scale for the land bytes
  above the mission units' range (next section). A stand-in fitted to general geography (a
  roughly logarithmic, strongly compressive scale) is listed with its values in
  `documentation/open-values.md` ("Format-note fits"); it is a fit, not an identification.
  The 10 km `Map1` pixel averaging blurs peaks. Settling this needs the engine's own terrain
  heights (black-box: land heights in a harbour scene, not yet observed; `Locations.cfg`
  `MinBuildingTerrainHeight` = 3 m is a game-unit height).

### Relief heights (metres per byte)
Two data sources, no recalled values:
- **Mission land units.** Land units (`.mis` sections of `Type` 403..408: coastal guns, radars,
  buildings) carry the editor's `Height` (metres) and their position. Survey test
  `real_world_relief_survey` (opensh-world, `#[ignore]`) writes them with the 4 x 4 relief
  neighbourhood to `tools/local/analysis/relief/<set>_units.csv`: 391 stock, 2,112 OAE, 2,616
  GWX units; 1,913 usable (heights 4.0 / 5.0 and <= 0 are editor defaults or sea and are
  excluded). Bilinear interpolation in byte space at offset 3, then a fit of `h(v)` for
  bytes 46..~110 (formula and error in `documentation/open-values.md`, "Format-note fits").
- **Lake surfaces.** The relief over large lakes is flat at the lake's surface level; the mode
  of a 7 x 7 block (stock): Ladoga 48, Neagh 53, Onega 60, Ontario 83, Erie 108, Michigan 109,
  Superior 110, Winnipeg 115, Geneva 135, Constance 138, Baikal 144, Malawi 146, Victoria 182,
  Great Salt Lake 187, Kivu 192, Issyk-Kul 197, Van 198, Tana 202, Sevan and Tahoe 206,
  Titicaca 232 (weak modes: Vänern 71, Garda 81, Balaton 90). The flat modes are data; the
  lakes' real surface elevations are general geography, used only as knots of a stand-in
  table, not to identify the byte's meaning.
- **Table** (`opensh_world::relief`, log-linear in `ln(1 + h/50 m)` between knots): a fit;
  its knots are listed in `documentation/open-values.md` ("Format-note fits").
- **Sea floor.** The sea bytes fall from 46 (shallowest water) towards 0 (deep ocean, from
  `SeaInf` and the value statistics above). OAE re-made the shelf bytes; GWX equals stock at
  the points sampled. No metre scale is in the data: the depth curve OpenSH uses is a fit to
  general geography at points of known shelf depth (a plausibility-level stand-in, Low),
  listed with its sample bytes in `documentation/open-values.md` ("Format-note fits").
- **46 under the sea mask is a fill, not a depth (Likely).** Inner waters often carry no
  bathymetry: around the start of the stock naval-academy navigation course (55.27 N,
  9.71 E) a sound about 10 km across holds exactly 46 in every sample, while the channel
  south of it falls 46 → 44 → 39 → 33 within 2–3 km (25 × 25 samples printed by
  `real_seabed_academy_navigation_start`, opensh). The same course orders periscope depth
  (its zone 2, height −6 to −22 m) over that 46 water and 25 m over bytes 34–36, so the
  original's floor there is well below sea level; the observer's side-by-side screenshot of the
  original stock game (2026-12-12) shows the floor about 10–20 m under the surfaced boat's
  keel at the start. OpenSH puts the floor under the sea mask a fill depth below the byte's
  own depth (`relief::sea_floor_f`, `SEA_FILL` 15 m plus the tiles' 5 m shelf: 20 m at the
  start; fill depth Low, one observation).

## Terrain configs

### TerMaps.cfg (stock; OAE/GWX identical to each other)
`[TerrainMaps]` `MapsNo=3`, `InitialZoom=40000` (metres per pixel, the world-map zoom at start).
Per map `[Map1]..[Map3]`: `Format` (`raw`, `rle` commented, `data`), `Resolution=W,H,mpp`, `ZoomLevels`
(list of metres-per-pixel levels, coarsest first: Map1 40000,20000,10000; Map2 4000,2000,1000,500;
Map3 200,100,50,20,10,5,2,1), `Tiles` (`1,1`; Map2 alt `9,18`; Map3 `360,180`), `File`. So: each
raster serves a range of zoom levels (our note): Map1 for the whole-world strategic map, Map2 for
regional zoom down to 500 m/px, Map3 (the BFD) from 200 m/px (map) down to 1 m/px (3D terrain
detail: the BFD relief samples are 1/120 deg ~ 1 km apart and the mask 200 m, so lower levels are
interpolated; Likely). OAE/GWX add a fourth Map1 zoom level, 7000. `Map1`/`Map2` files: `raw.md`.

### Terrain.cfg (stock; OAE == GWX)
`[Terrain]` keys: `TypeImageDimX/Y=2160/1080` (`TerrainTypes.raw`), `DefaultTerrType=0`,
`TerrTypesNo=11` (declared; 9 types are defined in stock, 10 in OAE/GWX: the count does not match),
`TexTilesPerKM=3` (terrain texture repeats 3 per km, i.e. one 256 px tile per ~333 m),
`DetailTextureTileFactor=2` (the detail texture `Tex04` tiles twice as often as the ground
tiles), `MaxHeightForTex01=5` (vertices up to this height use Tex01, higher use Tex02; units
metres, Likely), `MinGradientValue=0.15` / `MaxGradientValue=0.3` (slope 0 = horizontal .. 1 =
vertical: below 0.15 pure level texture, between the two blend to the slope texture Tex03, above
0.3 pure slope texture), `TransparencyStart=0.7`, `TransparencyEnd=0.9` (0..1; presumably the
fraction of the terrain draw distance over which the terrain fades out; Unknown).
`[IdxConversion]`: `IDX n=t` maps a `TerrainTypes.raw` value to a game terrain type 0..8 (33 entries
in stock: 1-2 -> 2 polar, 3-5 -> 3 tundra, 6-12 and 24-26 -> 0 temperate, 13 and 45 -> 4 grass,
14-16 -> 5 desert, 20-23 and 36 -> 6 tropical, 30-32 -> 7 savanna, 37 and 40 -> 1 alpine,
46 -> 2 glacier, 48 -> 8 ice cap); the comment text names vegetation classes. OAE/GWX add `IDX 54=9`.
`[TerrainTypeDefNN]` blocks (20 in stock, 21 in OAE/GWX): `TerrainType`, `StartDate`/`EndDate`
(MMDD; a season window, windows of one type tile the year without gaps: e.g. type 0 Jan-Feb winter,
Mar-Aug summer, Sep-Nov autumn, Dec winter; 31 is used for every month end, e.g. `0231`, `1131`),
optional `ForestName` (a file in `Forests/`, `forests.md`), `Tex01..Tex04` (relative paths in
`data/Terrain/Textures/`). Roles (confirmed by the cfg comments and keys): Tex01 sand/stone at low
height, Tex02 plain texture (grass; snow in winter), Tex03 slope/rock, Tex04 the detail texture
`Detaile.tga` for every type. Seasons: types 0, 1, 2, 3, 4 have 3-4 seasonal defs, 5-8 one each.
`ForestName`: type 0 Forest/Forest_autumn/Forest_winter, 1 Alpine/Alpine_winter, 3 Alpine_winter, 6 and 7
Jungle, none for 2, 4, 5, 8.

Terrain textures (`Textures/`, 29 files stock): 256 x 256 uncompressed TGAs (24 of 16 bit, 4 of 24
bit) plus `Detaile.tga` 512 x 512 16 bit; families Grass, Ice, Rock (01-12), Sand (01-04),
Snow, Stone (01-05). OAE: 32 files (adds `HSand01`, `HRock01`, `HRock02` for terrain type 9),
26 of the stock files re-made as 512 x 512 24 bit; GWX: 32 files, mixed sizes (mostly
256 x 256), all differ from stock except `Grass.tga`. `Pal/` and `Tmp/` are empty in all sets.

## Stock vs OAE vs GWX
- Same index names and cell grid in all three.
- GWX: BFI differs from stock (same size, 3,564,004) because entry sizes changed; BFD +15,898
  bytes. 35 cells changed (27 `RS.RL`, 28 `MK.RL2` entries; all other entries byte-identical),
  cell labels lie between lon -81..33, north edge 9..60: the Helgoland/German Bight cells
  (`E007N055`, `E008N054..056`, ...) and others.
- OAE: BFD +5,488,631 bytes. 1,435 changed cells (1,429 `RS.RL` and 538 `MK.RL2` entries differ),
  lon -93..50, north edge 9..72 (the Atlantic/European coast and Caribbean/US east coast bands).
  Stored under a lower-case `data` folder, so a case-sensitive loader needs care.
- All entry headers (126x126 / 601x601) are the same in all sets.

## Open questions
- Relief metres above ~2,000 m and the sea-floor scale (see "Relief heights"); how `RS` and
  `MK` are combined at runtime (OpenSH's rule: `documentation/world.md`, "Terrain tiles").
- The remaining residual of the unit heights (cliffs and steep coasts at 1 km resolution).
- Meaning of `TransparencyStart/End`; exact use of each `ZoomLevels` entry.
- The mask is strictly 0/1 in stock and GWX. OAE also uses 255 for land (see the land mask
  section). Does the original engine treat 255 differently from 1?
