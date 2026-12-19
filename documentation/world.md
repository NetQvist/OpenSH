# The world crate (`opensh-world`)

Layer 2 (ADR 0006): the world from the original data. It has the terrain database,
coastlines, sea regions and low-resolution overview maps. It depends on `opensh-core`
(coordinates), `opensh-formats` (parsers) and `opensh-vfs` (file lookup). It has no GPU and
no simulation. Coordinates follow ADR 0014 (`opensh_core::coords`). Format details are in
`notes/formats/bfd.md`, `raw.md`, `rl.md` and `env.md`.

## Coordinates (`opensh_core::coords`, ADR 0014)
- `WorldPos(DVec3)`: `f64` map metres in engine axes:
  - `x` east = lon × 120,000;
  - `y` up = height in metres;
  - `z` south = −lat × 120,000.
- Conversions: `from_geo` / `to_geo` (degrees) and `from_mission` / `to_mission` (mission
  `Long`/`Lat`/`Height`).
- Helpers: `delta_to` (wraps at the date line), `horizontal_distance`, `bearing_to`
  (clockwise from north), `travel`, `offset`, `wrapped`.
- `LocalFrame`: the `f32` engine frame around an origin. Methods: `to_local`, `to_world`,
  `rebase`, `shift_to`.
- `GeoPos`: degrees plus height. Also: `wrap_lon`, `great_circle_distance` (comparisons
  only) and the visual-curvature helpers `horizon_distance` and `curvature_drop` on the
  map sphere (`MAP_RADIUS`).

## Terrain database (`terrain`)
- `TerrainDatabase::open(&Vfs)`:
  - parses `data/Terrain/Data/TerrainData.BFI` (3.5 MB, about 15–40 ms);
  - checks that the entry sizes add up to the size of the `.BFD`;
  - keeps the `.BFD` open read-only.
- `load_cell(CellId)` reads the two entries of the cell with **positional reads**. There is
  no shared cursor, so the database is `Send + Sync` and any number of worker threads can
  decode cells at once (ADR 0010). A cell takes about 0.1–0.5 ms to read and decode.
- `TerrainCell` is immutable; share it with `Arc`. It holds:
  - `mask()`: 601 × 601 bytes, north row first, pixel `(x, y)` at
    `lon = west + x/600`, `lat = north − y/600`. The last row and column repeat the
    neighbour's first.
  - `relief()`: the raw 126 × 126 relief bytes.
  - `heights()`: the cell's own 121 × 121 relief samples, converted to metres. Relief index
    `i` lies at `(i − 3)/120` degrees from the west or north edge (Likely; see "Heights").
  - `mask_at` (nearest pixel), `relief_at` (bilinear, bytes), `height_at` (metres),
    `land_fraction`, `coastlines`.
- Land is any **non-zero** mask value. Stock, GWX and most OAE cells use 0 and 1. In OAE,
  15 cells hold 255: the land around western Lake Ontario and Lake Erie (where OAE turned
  the lakes into water, `bfd.md`), plus a few pixels elsewhere. `MaskClass` keeps the raw
  value.
- `CellCache`: an LRU of `Arc<TerrainCell>` with a single observer (e.g. the streaming thread;
  workers decode and `insert`). One decoded cell is about 0.45 MB.
- `cells_around(center, radius)`: the cells of a square ring, nearest first, in a fixed
  order. It wraps at the date line and skips rows beyond the poles. Use it to order
  streaming requests.

## Heights (`relief`)
The relief byte is mapped through one table, `relief::metres` (`metres_f` for fractional
bytes, linear between table entries). Evidence and the fits are in
`notes/formats/bfd.md`, "Relief heights":
- **46 = sea level** (Confirmed).
- **Land** (bytes above 46): a piecewise table, log-linear between knots taken from lake
  surfaces of known elevation (the mode of the relief over each lake; 21 lakes, stock) and
  checked against the mission editor's `Height` of 1,913 land units in the three sets
  (median error 3 m). Confidence **Likely** up to about 2,000 m (byte 206); above that
  only one knot (byte 232) and the end of the range.
- **Sea floor** (bytes below 46): `depth = 90 m · (exp((46 − v)/30) − 1)`, fitted to the
  bytes of shelf seas of known depth (Dogger Bank, North Sea, Channel, Baltic, Gulf);
  byte 0 is the deep ocean (`DEEP_OCEAN`, −1,000 m: deeper than any shelf and enough for
  the renderer, which hides it under the sea). Confidence **Low** (the mods re-made the
  shelf, `bfd.md`).
- **Under the sea mask** the floor is `relief::sea_floor_f`: the byte's sea depth plus
  `SEA_FILL` (15 m), bytes 46 and above counting as 46. Inner waters carry no bathymetry
  (whole sounds and bays hold exactly 46, **Likely**, `bfd.md`, "Sea floor"); the fill depth
  is fitted to side-by-side screenshot of the original stock game (the floor 10–20 m under the surfaced boat's keel at the start of the academy navigation
  course; we give 20 m, 14 m under the keel), **Low**. `metres` keeps the raw byte scale (sea
  level 0 m at 46) for maps and other users.

**Sample positions**: relief index `i` lies at `(i − 3)/120` degrees from the west or
north edge (`terrain::RELIEF_FIRST`, **Likely**: the unit heights fit offset 3 best,
median error 3.1 m against 7.8 m for offset 2). `TerrainCell::relief_at` interpolates
bilinearly in byte space (fits the unit heights better than metre space) and
`height_at` converts the result.

All height users go through `relief::metres`, so a better mapping changes one place.
Byte 49 is a fill for land at or below sea level (Caspian, depressions, ice shelves) and
maps to about 6 m. The mask, not the relief, decides land or water at the coast: the mask
is 200 m (nominal), the relief 1 km; see "Terrain tiles" for how the two are combined.

## Terrain tiles (`tiles`)
The land the renderer draws is a quadtree of square tiles (CDLOD-like), built from the
cells on demand:
- `LodSettings`: level-0 vertex spacing 50 m, 64 quads per tile side (65 × 65 vertices),
  8 levels (tile size 3.2 km at level 0, 410 km at level 7), range 120 km, split factor
  2.5 (a tile splits while the eye's 3D distance is below 2.5 × its size). Engine choices.
- `TileKey { level, x, z }` (`id()` packs it into a `u64` for the renderer),
  `select_tiles(eye, settings)` gives the tiles of a view (no overlaps, finest first);
  `select_tiles_with_margin` also how far the eye may move with the same tiles selected
  (the smallest gap between a tile's distance and the range or split distance it was
  tested against: both distances change by at most the eye's move),
  `LodSettings::morph_range(level)` the distances over which a tile morphs to its
  parent's grid (no cracks or pops between levels).
- `build_tile(source, cover, key, settings) -> TileMesh`: heights, the parent-grid
  (`coarse`) heights for the morph, normals, per-vertex land-cover blend and coverage, the
  tile's two main terrain types, and its height range. About 0.6–0.9 ms per tile.
- **Waterline**: `shape_height(relief, coverage)` combines the 1 km relief with the 200 m
  mask. `coverage` is the bilinear land fraction of the mask (box-filtered on coarse
  levels), `d = (coverage − 0.5) · 200 m` the signed distance to the coast. Land is the
  positive relief faded in over the first 100 m inland plus a 2 % beach slope; sea is the
  sea floor (`relief::sea_floor_f`, at least 15 m deep) faded in over 100 m plus a 5 %
  shelf slope, so open water is at least 20 m deep. So the 0 m line follows the
  mask exactly and the ocean (0 m) meets the land there. Engine choice (the original's own
  rule is unknown).
- `height_at(source, x, z)`: the same heights at a point (placement of objects).
- Missing cells (outside the database) are deep sea.

## Tile streaming (`streamer`)
`TerrainStreamer::spawn(db, cover, settings, workers)` builds tiles on worker threads
(sharing one `CellCache` of 48 cells, about 22 MB, locked only for look-ups and inserts;
the database reads are lock-free):
- `update(eye) -> StreamEvents { loaded, evicted }`: requests the tiles of the view
  (coarse ancestors first, so something is always drawn), returns tiles built since the
  last call and keys evicted (LRU beyond `RESIDENT_BYTES`, 48 MB of tile data: about 470
  tiles of the default size, at least 256; never a tile wanted now). Call once per frame;
  while the eye stays within the last selection's margin and no tile arrived, the
  selection, requests and draw list stand and the call only polls the workers (a ship's
  or a room's eye reselects every few seconds, a still eye never).
- `draw_list()`: the tiles to draw: each wanted tile, or its nearest resident ancestor
  while it is still being built; no overlaps; in key order (it does not depend on the
  eye's exact place). `draw_generation()` changes whenever it does (the app's
  `TerrainStream` makes its draw ids again only then, or after an upload or eviction).
- `wait(timeout)` (headless: everything built), `stats()` (wanted, resident, pending,
  drawn, mean build time). Dropping the streamer stops and joins the workers.

Memory: a tile is 65 × 65 vertices; CPU about 0.2 MB, GPU 0.15 MB (36-byte vertices).
A coastal view at 120 km range resides 300–370 tiles: about 45–56 MB of vertex data.

## Land cover (`landcover`)
`LandCover::open(vfs)` reads the texturing rules (`Terrain.cfg`: textures per kilometre,
detail factor, low-ground height limit, slope start and end) and the terrain-type raster
(class per pixel → terrain type, by season with `MMDD` ranges that may wrap the year). It
gives `type_at(pos)`, `def_for(type, mmdd)` (the type's four textures: low, plain, slope,
detail) and `max_type()`. See `notes/formats/env.md` and `notes/formats/raw.md`.

## Locations (`locations`)
`Locations::open(vfs)` parses the harbour and settlement list (`notes/formats/locations.md`):
position, heading, on-land flag, placement file, name, map flag; plus the building rules
(`MinBuildingTerrainHeight`, `MaxBuildingSlope`). `find(query)` (exact name, then
substring), `near(centre, radius)`. The placement files hold instances of library pieces;
the viewer's `harbour` module assembles them (to move to a shared crate for the game).

## Using the terrain in a frame
What a client calls; `opensh_app::coast` has the glue (`TerrainStream` does steps 1–2
with an upload cap) and the game's `land` module is the reference client
(`game/rendering.md`, "Land and harbours"):
1. Once: `TerrainDatabase::open`, `LandCover::open`, `TerrainStreamer::spawn(db, cover,
   LodSettings::default(), workers)`; build the ground textures (`coast::terrain_look`)
   and call `Renderer::set_terrain_look`.
2. Each frame, with the camera's world position `eye` (f64) and the frame's origin:
   - `let ev = streamer.update(eye)`;
   - for each `ev.loaded` tile: `renderer.add_terrain_tile(&coast::tile_desc(t, &lod))`
     (tiles entirely below −40 m can be skipped while the eye is above the sea);
   - for each `ev.evicted` key: `renderer.remove_terrain_tile(key.id())`;
   - `renderer.set_terrain(Some(&TerrainFrame { origin, tiles: &ids }))` with the ids of
     `streamer.draw_list()`.
   Upload cost: about 0.1–0.4 ms per tile on the render thread; cap the uploads per frame
   (e.g. 16) when streaming while moving, and draw a tile not uploaded yet as its nearest
   uploaded ancestor (`coast::draw_ids`).
3. Harbours: the locations near the player, assembled into scene instances
   (`opensh_app::harbour::HarbourKit::build`, on a worker thread), uploaded once and
   placed in the frame like units; each library file's morphing parts are listed in its
   model's `morphs` for the morph runtime (`rendering/animation.md`, "Vertex morphs").

## Coastlines (`coast`)
Coastlines are extracted by marching squares on the mask (land = non-zero):
- contours run through edge midpoints;
- **land is on the left**, so islands run counter-clockwise and lakes clockwise;
- at a saddle the land samples are kept apart, so diagonal channels stay navigable;
- collinear points are removed (exact test);
- the output order is deterministic.

The open lines end on the cell border. They meet the neighbour's lines exactly, because
the mask edges are shared (checked on a real cell edge). Points come in degrees, and
`WorldPos::from_geo` converts them to map metres. Extraction takes about 2.5 ms for a
coastal cell. Do it once per cell and cache the result with the cell if it is needed
often.

## Sea regions (`regions`)
`SeaRegions::open` loads `data/Env/SeaInf.raw` (12 px per degree). `region_at` gives one
of:
- `Atlantic` (0, the default sea everywhere else, Pacific and Black Sea included);
- `Mediterranean` (80);
- `Arctic` (150, north of about 66 N);
- `Land` (255).

The id selects the environment colour and sky tables (`env.md`).

## Environment colours and sea constants (`environment`)
- `EnvColors::load(vfs, region)` reads `data/Env/EnvColors_{Atl,Med,Arct}.dat` (land and
  unknown ids: the Atlantic table): per weather type (3) the colour sets keyed by sun
  altitude (stock 7, OAE/GWX 6; with changing weather the game blends the water looks of the
  two weather types around the weather now, `opensh::sky::weather_index`). `sample(weather, sun_altitude_deg)` blends the two sets
  around the altitude (the end sets beyond the keys). Colours are the file's bytes as
  sRGB `0..1`, red first.
- `SeaConstants::load(vfs)` reads `EnvData` (water colours, `FresnelCoef`, `ReflIntensity`,
  `ReflBias`) and `EnvSim.Wind.WavesProperties` (four wind bands) from `data/scene.dat`;
  `wave_band(wind)` is the band in force.
- The renderer's water look is made from both by `opensh_app::sea::WaterTables`
  (`rendering/ocean/water-look.md`, "Water look").

## Overview (`overview`)
`ReliefOverview::open_map1` (12 samples per degree, 9.3 MB) and `open_map2` (60 per
degree, 233 MB) give the whole-world relief, with `relief_at` and `height_at`. Uses:
- the strategic map;
- the placeholder where a cell is not loaded yet (ADR 0010).

## Tests
- Unit tests: synthetic grids (coastline orientation, saddles, open and closed lines, LRU,
  ring order, geometry and sampling).
- `real_world` (`tests/it/real_world.rs`, `#[ignore]`):
  - decodes the Brest and Kiel cells, the cell east of Brest and the Lake Ontario cell in
    each set;
  - writes PNGs (mask and relief colours, coastlines in red) to `tools/local/world/`;
  - checks that coastline ends agree on the shared cell edge;
  - times cold, cached and 4-thread decoding;
  - checks sea regions at known places.
- `real_world_environment_colours` (`#[ignore]`): loads the three colour tables and the sea
  constants of each set, checks 3 weather types of at least 6 sets and some wave bands, and
  prints every set (fog, water, sun, ambient and wake colours).
- `real_world_relief_survey` (`#[ignore]`): writes the mission land units with their
  relief neighbourhoods to `tools/local/analysis/relief/<set>_units.csv` and prints the
  relief byte over lakes and seas of known level (the evidence for "Heights").
- Format tests are in `opensh-formats` (`real_bfd`).

## Open
- Relief metres above 2,000 m and the sea floor (black-box: observed terrain heights and
  depths; the fill depth of water without bathymetry from one observation). The remaining height residual at cliffs (1 km relief).
- How the original combines mask and relief at the coast (our rule: "Terrain tiles").
- Whether the mods' 255 mask value means anything beyond "land".
- The gameplay metric (ADR 0014, Open).
