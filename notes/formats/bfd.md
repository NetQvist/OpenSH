# .BFD / .BFI — tiled world terrain archive (index + data)

| | |
|-|-|
| **Status** | Confirmed (container, packing, tile addressing, grid sizes); Likely (data semantics: relief byte and land mask) |
| **Provenance** | Bytes of `data/Terrain/Data/TerrainData.BFI` and `.BFD` in all three data sets; decoded entries cross-checked with `Maps/Map2/21600_10800.raw`, with each other (tile overlaps) and with `Terrain/TerMaps.cfg`. Rendered decoded world and a Brittany cell and recognised the coastline. |
| **Files** | One pair per set: stock `Terrain/Data/TerrainData.{BFD,BFI}` (247,354,382 + 3,564,004 bytes); GWX same path (247,370,280 + 3,564,004); OAE `Terrain/data/TerrainData.{BFD,BFI}` (lower-case `data` folder; 252,843,013 + 3,564,004). Directory `Terrain/Pal/` exists but is empty in all sets. |
| **OpenSH parser** | not yet |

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
shift of one cell; 64,800 cells) and by recognising the Brest/Brittany coast in `W005N049`:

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
Confidence: Confirmed (data), Likely (that it is *the* land/sea mask; it is 0/1 only).

### RS.RL — relief (126 x 126)
Decoded with the `.RL` byte codec (`rl.md`): 15,876 = 126 x 126 bytes, row-major, north first.
- Scale: the same 8-bit relief scale as `Map2`/`Map1` (`raw.md`). Cell means equal 1-degree block means of
  `Map2` to 0.17 on average; sea level is value ~46 (sea pixels peak at 46, 208,811 of the sampled
  sea samples; land mostly >= 48), values below 46 are sea floor depth (continental shelf 20-45),
  0 is deep ocean; land rises to 249. Mapping to metres: unknown (probably non-linear).
- Sample spacing: **5 mask pixels** (= 120 samples per degree). Adjacent cells overlap by **6
  samples** (columns 120..125 of a cell equal columns 0..5 of the east neighbour; same for rows
  to the south; 396/396 random pairs identical). The best alignment against the mask puts sample
  index *r* at mask coordinate 5 x (r - 2) (agreement 99.87% of coastal samples vs 99.6% for offset 3);
  so the cell's own samples are indices 2..122 (121 samples, west/north edge to east/south edge)
  with 2 apron samples before and 3 after. Likely, off-by-one not excluded.
- A sea-only cell is 256 bytes (header 4 + 125 runs of 127 zeros + one literal zero): 33,881 stock cells.

Compared with `Map2` (60 samples/degree) the RS grid is twice as fine but is not a point
sampling of it (mean abs diff 0.7 after 2x2 averaging); `Map2` is probably a separately
resampled product.

### Scale
`TerMaps.cfg` gives pixel sizes in metres: `Map1` 4320 px x 10,000 m = 43,200 km, `Map2` 21600 x
2,000 m and `Map3` 216000 x 200 m all give 43,200 km for 360 degrees, i.e. a nominal **120 km per
degree** in both axes (not the physical ~111 km). Whether the engine converts world metres from
degrees with this 120,000 m/deg constant is not verified here.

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
- Exact height-to-metres mapping of the relief byte (and why 46 and 49 spike); how `RS` and `MK`
  are combined at runtime (mask used as a cut-out of the relief mesh?).
- Exact placement of RS sample 0 relative to the cell edge (offset 2 vs 3).
- Whether the nominal 120 km/degree is what the engine's world coordinates use.
- The mask is strictly 0/1 in the sampled and token-level checks, although the `.RL2` codec could
  carry 0..255; whether other values are ever meant (e.g. lakes) is unknown.
