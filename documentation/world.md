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
    `i` lies at `(i − 2)/120` degrees from the west or north edge (Likely; an offset of 3
    is not excluded).
  - `mask_at` (nearest pixel), `height_at` (bilinear), `land_fraction`, `coastlines`.
- Land is any **non-zero** mask value. Stock, GWX and most OAE cells use 0 and 1. In OAE,
  15 cells hold 255: the land around western Lake Ontario and Lake Erie (where OAE turned
  the lakes into water, `bfd.md`), plus a few pixels elsewhere. `MaskClass` keeps the raw
  value.
- `CellCache`: an LRU of `Arc<TerrainCell>` with a single owner (e.g. the streaming thread;
  workers decode and `insert`). One decoded cell is about 0.45 MB.
- `cells_around(center, radius)`: the cells of a square ring, nearest first, in a fixed
  order. It wraps at the date line and skips rows beyond the poles. Use it to order
  streaming requests.

## Heights (`relief`), provisional
The relief byte is mapped through one table, `relief::metres`:
- **46 = sea level** (Confirmed);
- **land** (bytes above 46): `h = 50 m · (exp((v − 46)/40) − 1)`, the note's fit of the
  compressive scale (confidence **Low**);
- **sea floor** (bytes below 46): the same shape with a steeper scale, so that byte 0 is
  about −4,000 m. This is an assumption with no data evidence.

All height users go through `relief::metres`, so a better mapping changes one place.
Byte 49 is a fill for land at or below sea level (Caspian, depressions, ice shelves) and
currently maps to about 4 m. The mask, not the height, decides land or water at the coast:
the mask is 200 m (nominal), the relief 1 km.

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

## Overview (`overview`)
`ReliefOverview::open_map1` (12 samples per degree, 9.3 MB) and `open_map2` (60 per
degree, 233 MB) give the whole-world relief, with `relief_at` and `height_at`. Uses:
- the strategic map;
- the placeholder where a cell is not loaded yet (ADR 0010).

## Tests
- Unit tests: synthetic grids (coastline orientation, saddles, open and closed lines, LRU,
  ring order, geometry and sampling).
- `real_world` (`tests/real_world.rs`, `#[ignore]`):
  - decodes the Brest and Kiel cells, the cell east of Brest and the Lake Ontario cell in
    each set;
  - writes PNGs (mask and relief colours, coastlines in red) to `tools/local/world/`;
  - checks that coastline ends agree on the shared cell edge;
  - times cold, cached and 4-thread decoding;
  - checks sea regions at known places.
- Format tests are in `opensh-formats` (`real_bfd`).

## Open
- Relief metres (black-box: observed terrain heights). The RS sample offset (2 or 3).
- How the original combines mask and relief at the coast (a cut-out of the relief mesh?).
- Whether the mods' 255 mask value means anything beyond "land".
- The gameplay metric (ADR 0014, Open).
