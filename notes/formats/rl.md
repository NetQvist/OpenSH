# .RL / .RL2 — run-length packed byte grids (and the world map tiles)

| | |
|-|-|
| **Status** | Confirmed (codec and tile layout); Likely (meaning of the data in the BFD payloads, see `bfd.md`) |
| **Provenance** | Bytes of `data/Terrain/Maps/Map2/Tile_*.RL` and of the entries inside `data/Terrain/Data/TerrainData.BFD` (`bfd.md`), decoded and compared with the uncompressed `Map2/21600_10800.raw`. Config text `TerMaps.cfg`. No other source. |
| **Files** | Stock: 162 tile files `Maps/Map2/Tile_RRR_CCC.RL` (RRR 000..008, CCC 000..017), 59,293,078 bytes in total (56.5 MiB). The same codec also fills the 129,600 payload entries inside the BFD (`bfd.md`). OAE: 162 identical tile files. GWX: 162 identical tile files. |
| **OpenSH parser** | `opensh-formats::rl` (`decode_rl`, `decode_rl2`, strict: no zero token, no overrun, no trailing bytes); test `real_rl_map2_tiles`. |

## Naming and tile grid (Map2)

The world map `Map2` is 21600 x 10800 samples (8 bit each, equirectangular, 60 samples per degree).
`Tile_RRR_CCC.RL` holds the 1200 x 1200 block whose top-left sample is at row `RRR*1200`,
column `CCC*1200` of the full map: **first number = tile row (0..8, north to south),
second number = tile column (0..17, west to east)**. Verified: all 162 tiles decode to exactly the
same bytes as the corresponding block of `21600_10800.raw` in the stock set (162/162, 0 differing
samples). The commented-out `Tiles=9,18` / `File=...Tile_%03d_%03d.rl` lines in `TerMaps.cfg` describe
this set (an alternative to the single `.raw`; the file's active line uses the `.raw`). Note that
`Tiles=9,18` is (rows, columns) here whereas `Tiles=360,180` for `Map3` is (columns, rows)
(`bfd.md`): the field order is not consistent between maps.

## Layout (byte codec, `.RL`)

Little-endian.

| Offset | Size | Type | Meaning | Confidence |
|--------|------|------|---------|------------|
| 0 | 4 | u32 | Number of decoded samples (1,440,000 = 1200 x 1200 in all 162 tiles; 15,876 = 126 x 126 in all 64,800 BFD `RS.RL` entries). | Confirmed |
| 4 | ... | tokens | Token stream up to end of file, one token after another, no padding. | Confirmed |

Token (first byte `n`, read as **signed** 8 bit):

| `n` | Following bytes | Decoded |
|-----|-----------------|---------|
| `1 .. 127` | 1 byte `v` | `n` copies of `v` (a run) |
| `-1 .. -128` | `-n` bytes | those bytes verbatim (a literal block) |
| `0` | - | never occurs (0 occurrences in 162 tiles + 64,800 BFD entries) |

Evidence: with this rule the decoded length equals the header count and the stream ends exactly at
the end of the file/entry in 162/162 tiles and 64,800/64,800 BFD `RS.RL` entries; decoded tile
bytes equal the raw map byte-for-byte (162/162). A literal block of exactly 128 never occurs; the
maximum run is 127 (e.g. a flat sea tile is 6591 pairs `7f 00` = 127 zeros each, plus a short tail).

Compression: tiles average 366 KB for 1.44 MB; all-sea regions collapse to a few bytes per 127
samples; mountainous land is nearly all literal blocks with short runs of 2-3 (typical stream
`... 62 03 65 f7 69 6d ...` = literal block, run of 3 x `0x65`, literal block of 9 bytes).

## Variant `.RL2` (16-bit run counts, only inside the BFD)

Used for the `MK.RL2` entries of the BFD (`bfd.md`). Same idea, but the count is a **signed 16 bit
little-endian** value and a run's value is one byte:

| `n` (i16) | Following | Decoded |
|-----------|-----------|---------|
| `1 .. 32767` | 1 byte `v` | `n` copies of `v` (3-byte token) |
| `-1 .. -32768` | `-n` bytes | literal bytes |
| `0` | - | never occurs |

Header u32 = decoded sample count = 361,201 (601 x 601) in 64,800/64,800 entries. Verified
decode length == header and stream end == entry end for 64,800/64,800. Run values in the data are only
0 and 1 (6.4 M runs); literal blocks (155,301, longest 14 bytes) contain only 0/1 as well.

## Stock vs OAE vs GWX
The 162 `Map2/*.RL` tiles are byte-identical in all three sets (md5 compared).
The accompanying `.raw` (see `raw.md`) is *not* identical: OAE's and GWX's `21600_10800.raw` differ
from stock (and thus from their own `.RL` tiles), so the `.RL` tiles equal the stock raw only.
Because the engine config selects the `.raw` format (`TerMaps.cfg`), the tile set seems to be
leftover/alternative data.

Tiles vs raw map in the mod packs (parser real-data test, 2026-12-11): the 162 tiles are
byte-identical to stock in OAE and GWX (162/162 each), but both mods changed
`21600_10800.raw`, so the tiles equal the corresponding raw block in only 4/162 (OAE) and
86/162 (GWX) tiles. In the mods the tiles are therefore stale; the raw map (the active line
of `TerMaps.cfg`) is the data to use (Likely).

## Open questions
- Is `Tiles=9,18` really (rows, columns), or does the (commented) loader use another order?
- Whether the game's loader treats `n = -128` or `n = 0` specially (never occurs in data).
