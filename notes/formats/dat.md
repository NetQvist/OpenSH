# .dat — shared chunk container; 3D scenes (meshes, materials, node tree, controllers)

| | |
|-|-|
| **Status** | Container: Confirmed. `.dat` geometry, materials, nodes, names, index: Confirmed (field meanings partly Likely). Coordinate frame, units, Euler convention, winding, texture lookup: Confirmed (see "Rendering a model"). Normal generation: Likely. Controller payloads: partly. |
| **Provenance** | Byte inspection only (2026-12-11): every file with the extensions `.dat .sim .zon .dsd .val .cam .anm` under `assets/{stock,oae,gwx}/data` was walked and checked with throw-away inline Python. Geometry round 2 (2026-12-11): whole models assembled (nodes + `.eqp` mounts) and rendered textured with a throw-away software rasteriser under 48 candidate rotation conventions; checked numerically across all three sets and against the user's museum screenshots (`notes/observed/museum.md`) and unit `.cfg` dimensions. No community documentation, no recalled knowledge. |
| **Files** | `.dat` stock 293 / OAE 622 / GWX 630 (OAE and GWX each have one 0-byte `.dat`). The same container is used by `.sim`, `.zon`, `.dsd`, `.val`, `.cam`, `.anm` (see their notes). |
| **OpenSH parser** | `opensh-formats::container`, `opensh-formats::scene` (unit assembly: `opensh-assets::{model,unit}`) — parses every non-empty file of all three sets (stock 736, OAE 1906, GWX 1921); real-data test `real_scene_all_files` reproduces the stock counts below |

The container is shared by seven extensions; it is documented here once. Payload notes:
[sim.md](sim.md), [zon.md](zon.md), [dsd.md](dsd.md), [val.md](val.md), [cam.md](cam.md),
[anm.md](anm.md).

All integers little-endian, floats IEEE-754 32-bit LE. "id" = 8 opaque bytes (64-bit object id).

## Layout

### Record framing (Confirmed)

A file is nothing but a flat sequence of records, back to back, from offset 0 to EOF. There
is no separate file header: the "magic" is itself the first record.

| Offset | Size | Type | Meaning | Confidence | Evidence |
|--------|------|------|---------|------------|----------|
| 0 | 4 | u32 | record type | Confirmed | see catalogue |
| 4 | 4 | u32 | record subtype / variant | Confirmed | per-type value sets below |
| 8 | 4 | u32 | payload size `n` (bytes after this header) | Confirmed | walk ends exactly at EOF in every file |
| 12 | n | bytes | payload | Confirmed | |

Walk: `o = 0; while o < len: (type, sub, n) = u32×3 at o; o += 12 + n` — must end with
`o == len`. Verified:

| Data set | .dat | .sim | .zon | .dsd | .val | .cam | .anm | 0-byte files (skipped) |
|----------|-----:|-----:|-----:|-----:|-----:|-----:|-----:|------------------------|
| stock | 293/293 | 117/117 | 108/108 | 98/98 | 70/70 | 32/32 | 18/18 | 0 |
| OAE | 621/621 | 347/347 | 338/338 | 289/289 | 238/238 | 45/45 | 28/28 | 4 (1 dat, 1 sim, 2 cam) |
| GWX | 629/629 | 352/352 | 355/355 | 304/304 | 221/221 | 30/30 | 30/30 | 4 (1 dat, 1 sim, 2 cam) |

A stricter check (only known types, markers with empty payload, every mesh/node/name/index
record parses exactly as described below) passes for **stock 736/736, GWX 1921/1921, OAE
1897/1906**. The 9 OAE failures are mod-made files whose framing goes wrong locally while the
walk still reaches EOF: 6 `.dat` where an index record is 8 bytes off and is followed by
~1000 zero bytes (yielding garbage type ids), 1 `.dat` with a 1-byte shift near the end
(type 0 with sub 256), 1 `.sim` with a type-0 record of size 778. A reader should tolerate
unknown types by skipping them.

### First record: signature (Confirmed)

Type `0x716D0DA4` (bytes `a4 0d 6d 71`), payload size 0, in 4563/4563 non-empty files. Its
subtype is a format variant:

| Subtype | Bytes 4–7 | Where | Observed differences |
|---------|-----------|-------|----------------------|
| `0x00000002` | `02 00 00 00` | all `.sim .zon .dsd .val .cam` (except 1 OAE `.sim`), most `.dat` (stock 190), 3 OAE `.anm` | Normal "scene" files: header record, type-0 markers, `.dat` usually end with index. |
| `0x01000002` | `02 00 00 01` | all stock `.anm` (18), `.dat` under `Animations/`, `Library/`, `Terrain/`, `Crew/` (stock 103) | Often **no** header record (type 1000 present in 70/121 stock files), often no type-0 markers (69/121), no index; contain animation tracks, terrain object placements (type 11), state-machine and lip-sync data. |
| `0x00010002` | `02 00 01 00` | mod packs only: OAE 74, GWX 37 `.dat` | Structure identical to `0x00000002` meshes files (meshes, index). Every one of them (111/111) has a 1000 header and ends with the type-31 trailer, so it is a marker written by a mod tool (Likely); a reader treats it like `0x00000002`. |

### File grammar (Confirmed for variant 2)

```
0x716D0DA4  (signature, n=0)
1000        header (author/tool text)
0 / sub 0   begin-of-objects marker (n=0)
[5]         optional empty record (35 stock files, all under Terrain/ and Crew/)
...object records (1, 2, 3, 13, 4, 8, 10, 6, 11)...
0 / sub 1   end-of-objects marker (n=0)
[102]       6 floats (.dat only)
[1001]      id → offset index (.dat only)
[1002]      end-of-index marker (n=0)
[31]        mod packs only: sub 0xFFFF, n=0, always the very last record
```
Stock pattern counts: `.dat` with full tail `0,102,1001,1002`: 187; `.sim/.zon/.dsd/.val/.cam`
end with the type-0 sub-1 marker in 117/108/98/70/32 files. Type 31 is never in stock and is
the last record in OAE/GWX files that have it (OAE 1488, GWX 1591 files, all extensions) —
probably a mod tool's save marker.

### Record catalogue

Counts: records (files) over stock / OAE / GWX, all extensions. Sizes are payload bytes.

| Type | Sub | Name (ours) | Extensions | Stock recs | Payload size | Confidence |
|------|-----|-------------|------------|-----------:|--------------|------------|
| 0x716D0DA4 | variant | signature | all | 736 | 0 | Confirmed |
| 1000 | 0 | header | all | 615+70 | 30–472 | Confirmed (layout Likely) |
| 0 | 0 / 1 | begin / end of objects | all | 1334 | 0 | Confirmed |
| 5 | 0 | flag record (meaning Unknown; always directly after the begin-of-objects marker) | .dat | 35 | 0 | Unknown |
| 1 | 101 | mesh | .dat (1 GWX .sim) | 6535 | 21 B – 2.4 MB | Confirmed |
| 2 | 0 | material | .dat, mod .sim/.val | 1511 | 28–81 | Confirmed (fields partly Likely) |
| 3 | 0 | embedded texture (a complete .tga file) | .dat, mod .sim/.val | 711 | 0 – 12.6 MB | Confirmed |
| 13 | 0 | extra texture map of a material | .dat | 258 | 51–80 | Confirmed (channel Likely) |
| 4 | 100 / 2 / 3 | node (plain / light / room box) | .dat, mod .sim/.val/.cam | 10641 | 66–5274 | Confirmed |
| 8 | 0 | name of an object id | all | 62313 | 10–82 | Confirmed |
| 10 | see below | controller header (class name, target) | all | 17732 | 17–43 | Confirmed |
| 6 | 0 / 0xFFFFFFFF | controller data | all | 46836 | 28 B – 8.5 MB | Confirmed (framing); payloads per class |
| 11 | 1 | instance of a node defined in another file | .dat | 50435 | 48 | Confirmed (fields Likely) |
| 102 | 0 | saved viewer camera (position, yaw, pitch, roll) | .dat | 189 | 24 | Likely |
| 1001 | 1 | id → file-offset index | .dat | 187 | 12·k | Confirmed |
| 1002 | 0 | end of index | .dat | 187 | 0 | Confirmed |
| 31 | 0xFFFF | mod-tool trailer | all (mods only) | 0 | 0 | Likely |

### Object ids and references (Confirmed)

Uniqueness (parser run 2026-12-11, all three sets): mesh, material, node and type-11 ids
are unique within a file. **Type-13 ids are not**: the same map definition (same id, kind
and file name) is repeated under every material that uses it (stock 13 files, e.g. interior
light maps, a torpedo specular map). **Type-10 ids repeat** where a controller block was
copied (stock 2 library files: particle and gun libraries); each type-6 record directly
follows its own header, so data belongs to the latest header with that id.

Records of types 1, 2, 4, 6, 10, 11, 13 start with their own 8-byte id; type 8 starts with
the id it names. References are by id, also **across files**:

- Every type-8 name in stock refers to an id defined in the same file (62313/62313 names; they
  name nodes 10641, type-11 instances 48759, materials 1510, controllers 1402 (.anm), type 13: 1).
  A name record follows the record it names (or the type-3 texture after a material).
- Type-10 targets in `.sim/.zon/.dsd/.val/.cam` are node ids of **`.dat`** files: stock
  1737/1737, 1661/1661, 1238/1238, 1149/1149, 1048/1048. These side files attach behaviour
  (controllers) to the nodes of the matching model.
- The third id in type 11 resolves to a node in some other stock `.dat` in 50429/50435.
- Related ids often differ only in one byte (e.g. consecutive values), suggesting a counter-
  based id generator (Likely).

### 1000 — header (Likely)

| Offset | Size | Type | Meaning | Confidence | Evidence |
|--------|------|------|---------|------------|----------|
| 0 | 8 | bytes | zero (498 stock) or a small number of recurring non-zero values (178 stock share one value) | Unknown | |
| 8 | var | zstrings | NUL-terminated text: a person's name (author), and a tool credit string or a `Date: … Time: …` text; sometimes trailing zero padding | Likely | read in sample files |

Not needed for rendering.

### 1 — mesh (Confirmed)

Parses exactly to the end of payload in **6535/6535 stock, 11581/11581 OAE, 10709/10709 GWX**
mesh records.

| Offset | Size | Type | Meaning | Confidence | Evidence |
|--------|------|------|---------|------------|----------|
| 0 | 8 | id | mesh id (referenced by node offset 16) | Confirmed | node→mesh refs resolve |
| 8 | 1 | u8 | Unknown; values 0, 2, 4, 6, 8, 14 (stock), also 1, 3, 5, 7 in mods. Stock: 0 on 1327/1328 `SHD_` shadow-mesh nodes (and 133 other mesh nodes); 6 on all 658 `reflect_` meshes; ordinary visible meshes 2, 4 or 6 | Unknown | no correlation with `TMAP`, vertex colours or UVs; not needed to draw |
| 9 | 4 | u32 | vertex count `nv` (max 24 711 stock, 58 760 OAE) | Confirmed | |
| 13 | 12·nv | f32×3 | vertex positions | Confirmed | all face indices < nv (0 violations) |
| … | 4 | u32 | face count `nf` | Confirmed | |
| … | 13·nf | face | `u16 v0,v1,v2; u16 t0,t1,t2; u8 m` | Confirmed | see below |
| … | 4 | u32 | UV count `nt` | Confirmed | |
| … | 8·nt | f32×2 | UV coordinates | Confirmed | t-indices < nt except 38 faces stock / 26 OAE / 38 GWX |
| … | | sections | zero or more tagged sections until payload end | Confirmed | |

Face: `v0..v2` vertex indices, `t0..t2` UV indices (separate index into the UV array, so a
vertex may have several UVs), `m` = index into the owning node's material list (Confirmed:
max(m) < material count for 6804/6805 stock mesh nodes). Stock: 4 431 278 faces, 44 with a
repeated vertex. UV values range −498…600 in stock (values outside 0…1 imply wrapping/tiling).
UV (0,0) is the **top-left** of the image as displayed (after applying the TGA origin bit);
u to the right, v downwards, repeat addressing (Confirmed by textured renders: limber holes,
waterline paint, deck planks and camouflage land where they belong on every model tried).

Winding (Confirmed): the outward face normal is `(v2 − v0) × (v1 − v0)` (standard cross
product on the raw coordinates). Evidence: in mod meshes with `NORM`, the stored normals
agree in sign with that formula for 4 135 912 / 4 389 834 OAE faces (94 %) and 3 989 279 /
4 095 606 GWX faces (97 %; per mesh: 1988/2035 and 1935/1977 meshes mostly agree); in stock
closed-ish meshes (Sea/Submarine/Air/Objects) the signed volume under that orientation is
positive (outward) for 1407 meshes and inverted for 18.

Tagged sections (4-byte ASCII tag, no length field):

| Tag | Layout | Meaning | Confidence | Evidence |
|-----|--------|---------|------------|----------|
| `TMAP` | `u8 count`, then `count ×` (`u8 channel`, `nf × u16[3]` UV indices) | Additional UV channels: per-face UV indices into the same UV array | Confirmed (layout), channel = map channel Likely | channels seen: 2, 3, 4; stock: (2) 2768, (3) 270, (2,3,4) 1375, (2,4) 78, (4) 36, (2,3) 2 meshes |
| `NORM` | `nv × f32[3]` | per-vertex normals | Confirmed | mods only (OAE 2035, GWX 1978 meshes, 0 stock); 4 658 125/4 681 835 OAE normals within 1e-3 of unit length (rest mostly zero vectors) |

Order when both are present: `TMAP` then `NORM`. Stock meshes carry no normals: the engine
presumably computes them (our inference).

Smoothing (Likely): there are no smoothing groups or per-face smoothing bits; smoothing is
encoded by **vertex sharing**. Hard edges are made by splitting vertices (same position,
different index): in four stock models (submarine, battleship, corvette, aircraft) 80–99 %
of edges between split vertices are sharper than 30° (median 90°), while edges between
shared indices have a median dihedral angle of 0.3–13°. Per-vertex normal = **angle-weighted
average of the unit face normals of all faces using that vertex index**. In 195 mod meshes
with `NORM` this rule reproduces the stored normal within 1° for 94.8 % of 517 434 vertices
(area weighting: 61.5 %, plain average 64.2 %), so the mod tool that wrote `NORM` used it;
for stock (no `NORM`) it is the obvious choice and renders smooth, crease-correct hulls. No
angle threshold is needed.

Coordinate system: see "Rendering a model" below (Confirmed).

### 2 — material (Confirmed layout; colour semantics Likely)

| Offset | Size | Type | Meaning | Confidence | Evidence |
|--------|------|------|---------|------------|----------|
| 0 | 8 | id | material id | Confirmed | referenced by node material lists |
| 8 | 1 | u8 | opacity (255 in 1497/1511 stock; 0x23 in 13, 0xFC once) | Likely | |
| 9 | 3 | u8×3 | diffuse colour R, G, B (stock: `95 95 95` 556, `96 96 96` 454, `FF FF FF` 263, a few real colours such as dark red or blue on harbour buildings) | Likely (RGB order not verified visually) | used as the colour of untextured faces in our renders |
| 12 | 1 | u8 | flag: 0 (576+580 stock), 1 (185), 255 (3); 1 almost only together with texture-flag bit 15 (176/185) | Unknown | |
| 13 | 3 | u8×3 | specular colour (`E5 E5 E5` in nearly all) | Likely | |
| 16 | 1 | u8 | specular level (0–178; commonest 0, 38, 51, 76, 115) | Likely | |
| 17 | 1 | u8 | glossiness (commonest 25, 12, 63, 128, 64) | Likely | value pairs (16,17) recur as authoring presets |
| 18 | 1 | u8 | 0, or 255 in 37 stock materials (all opaque-texture materials: texture-flag bits 0, 1, 8 clear, bit 9 set; mostly interiors) | Unknown (self-illumination?) | |
| 19 | 1 | u8 | 0 | Confirmed | |
| 20 | 4 | u32 | texture flags (bit field; 0 when no texture) — see below | Likely | 0 in 151/167 stock untextured materials |
| 24 | 4 | u32 | **size in bytes of the texture file** | Confirmed for embedded | equals the following type-3 payload size in 636/636 stock embedded cases |
| 28 | 4 | u32 | checksum/hash of the texture? (same value for same file name) | Likely | |
| 32 | 4 | u32 | 0 | Confirmed | 1344/1344 stock |
| 36 | var | zstring | texture file name (`.tga`) | Confirmed | 1344/1344 stock names end in `.tga` |

Payload of 28 bytes = no texture (stock 167). If the next record is type 3, the texture is
embedded; otherwise the name refers to an external file. For external files the size field
usually does not match the file on disk.

**Texture-flag bits** (stock, 1344 textured materials; all inferred from correlations):

| Bits | Observation | Reading |
|------|-------------|---------|
| 2, 3, 4 | set in 1235 / 1342 / 1336 | Unknown (filtering/mip-like defaults) |
| 0 | 197; texture has 8 alpha bits in 189/196 (vs 430/1135 without) | "texture has an alpha channel" (Likely) |
| 1 | 141; with bit 15 clear (74 materials) the textures are trees, bushes, palms, chains, nets, crane lattices, scaffolding, propeller blur discs | **alpha cut-out** when bit 1 set and bit 15 clear (Likely; rendering this way gives correct trees/propeller discs and leaves ship hulls, turrets and boats solid) |
| 15 | 759; the alpha channel of such textures is a continuous grey map (e.g. a battleship's hull atlas), not a mask | alpha is used as a gloss/specular mask, not transparency (Likely) |
| 8–11 | a 4-bit field: 2 (1138, opaque), 5 (153), 9 (43), 8 (8), 7 (2); values 5/9/8/7 occur almost only with 8-bit-alpha textures | blend mode (Likely; exact modes Unknown) |
| 5 | 39; never on materials whose faces use UVs outside 0…1 (0/39) | UV clamp (Likely) |
| 6 | 63 | Unknown |
| 7, 12–14 | never set | — |

**External texture lookup** (Confirmed by resolution counts): names are bare file names
(no folders), matched case-insensitively, in this order:
1. the folder of the `.dat` itself (stock 10, OAE 12, GWX 13 references),
2. `data/Textures/TNormal/tex/` (OAE 718, GWX 715),
3. `data/Textures/TLowRes/tex/` (stock 328, GWX 393). Stock ships only 3 files in `TNormal`
   (2 identical, 1 at a higher resolution than its `TLowRes` twin) and 266 in `TLowRes`, so
   `TNormal` is the preferred set and `TLowRes` the fallback (order Likely),
4. a texture **embedded under the same name** in any `.dat` (often the same file: one
   material embeds it, other materials just name it): stock 551 references, OAE 938, GWX 1232.
   The engine therefore keeps a global name-keyed texture cache (Likely).

A name with blanks round its stem (a GWX iceberg names `iceberg .tga`; the texture folder
has `iceberg.tga`) is looked up as stored, then trimmed (OpenSH, Likely: the trimmed file is
the only candidate in the data).

With these rules **891/891 stock** external references resolve (2 more stock references
name crew textures that live in a crew sub-folder `…/OFF_TGA/`; crew textures are evidently
swapped at runtime). OAE 40 and GWX 47 references stay unresolved (mod slips, mostly
`_AO`/`_LM` maps). The stock install's own `data/` holds the same 1127 `.tga` files as
`assets/stock`, so nothing is missing from our copy.

### 3 — embedded texture (Confirmed)

The payload is a complete TGA file (standard 18-byte header, `TRUEVISION-XFILE` footer).
Typical sizes are `w·h·bpp + 44` (e.g. 1024×1024×3 + 44). It belongs to the material record
directly before it. Payload size 0 occurs in OAE. In mods the material's size field often
differs from the embedded size (OAE 1223, GWX 1494 cases) — mod tools replaced textures
without updating it.

### 13 — extra texture map (Confirmed)

| Offset | Size | Type | Meaning | Confidence |
|--------|------|------|---------|------------|
| 0 | 8 | id | own id | Confirmed |
| 8 | 8 | id | parent material id (258/258 stock resolve to a type 2) | Confirmed |
| 16 | 8 | char[8] | map kind, not NUL-terminated if 8 chars: `selfillu` (243), `specular` (14), `bump` (GWX) | Confirmed |
| 24 | 4 | u32 | UV channel (2 in 257/258 stock; 1 once) — matches `TMAP` channel numbers | Likely |
| 28 | 16 | | same as material offsets 20–35 (flags, file size, checksum, 0) | Confirmed |
| 44 | var | zstring | texture file name | Confirmed |

May be followed by a type-3 embedded texture (stock 73/258). External names resolve with the
same lookup as materials. `selfillu` maps are mostly baked light maps (names end in `_LM`,
interiors) sampled with the second UV set (`TMAP` channel 2); `specular` maps (stock 14) are
greyscale masks. How they are combined with the base texture is Unknown (our note: a
multiply of the light map onto the base colour is the natural reading of a baked light map).
Not every mesh using a light-mapped material carries the map's `TMAP` channel: in the
interiors some do not (counts in [interior.md](interior.md), "Materials"); the atlas cannot be
placed on them (Confirmed, survey 2026-12-12).

### 4 — node (Confirmed)

Common part (all subtypes):

| Offset | Size | Type | Meaning | Confidence | Evidence |
|--------|------|------|---------|------------|----------|
| 0 | 8 | id | node id | Confirmed | |
| 8 | 8 | id | parent node id, 0 = root | Confirmed | non-zero parents resolve to a type-4 node in the same file in all stock nodes |
| 16 | 8 | id | mesh id, 0 = none | Confirmed | stock all resolve to a type-1 record |
| 24 | 1 | u8 | flags: 0 in 10 633 stock nodes; 64 on the sky and sun nodes of `scene.dat`, 128 on four event-camera nodes, 2 on a net's collision node and a mine | Unknown (special-object kind) | |
| 25 | 1 | u8 | **initially visible** (the node's own mesh only, not its subtree): 0 on 1308/1328 `SHD_` shadow meshes, 657/658 `reflect_` meshes, and on 139 other meshes that are switched in at runtime (ship fore/aft hull halves `_F`/`_B`, aircraft real propellers while the blur disc is shown, debris pieces, particle material templates `$mat_…`, a collision mesh); 1 otherwise | Likely | |
| 26 | 12 | f32×3 | translation relative to parent | Confirmed | |
| 38 | 12 | f32×3 | rotation, Euler angles in radians (rx, ry, rz) — convention in "Rendering a model" | Confirmed | stock components: 23 690 zero, 6502 multiples of π/2, 1640 other values in [−π, π], 91 outside |
| 50 | 4 | u32 | material count N | Confirmed | |
| 54 | 8·max(N,1) | id[] | material ids (an all-zero slot when N = 0) | Confirmed | size formula holds for 10 611/10 611 stock subtype-100 nodes |
| … | 4 | u32 | K = count of per-vertex colours (0 or = mesh vertex count) | Confirmed | K = nv in 63/63 stock nodes with K > 0 |
| … | 4·K | u32[] | per-vertex colours (byte order Unknown) | Likely | |

Subtype-specific tail after that:

| Sub | Stock | Tail | Meaning | Confidence |
|-----|------:|------|---------|------------|
| 100 | 10 611 | none | plain node / mesh instance | Confirmed |
| 2 | 19 | `u32 kind`, 4-byte colour, `f32` intensity, and for kind 2 one more `f32` (range?) | light: kind 0 = ambient, 1 = directional, 2 = point (names "Ambient…", "SunLight", "…_omni…") | Likely |
| 3 | 11 | `u8 0`, `f32[3]` min, `f32[3]` max, `u32 0` | room/area box (names are interior compartment names) | Likely |

### 8 — name (Confirmed)

`id(8)` + NUL-terminated name filling the rest of the payload exactly (stock 62313/62313).
Mod-written files sometimes drop the final NUL of a string that ends a record (OAE: one
name record, five materials whose 36-byte payload ends after the zero word with no name at
all); read such strings up to NUL **or** the record end.

### 10 — controller header (Confirmed)

| Offset | Size | Type | Meaning | Confidence |
|--------|------|------|---------|------------|
| 0 | 8 | id | controller id | Confirmed |
| 8 | 8 | id | target: node (mostly), material, mesh, another controller, or 0 | Confirmed |
| 16 | 1 | u8 | 0 in 17732/17732 stock | Confirmed |
| 17 | var | zstring | class name (may be empty) | Confirmed |

Animation-track headers (stock: 70 sub 4, 17 sub 5, 1 sub 0) have a 17-byte payload: the
record ends after byte 16, with **no class name and no NUL** (Confirmed, parser run
2026-12-11).

Subtype: `0xFFFFFFFF` = named behaviour controller (class name set); `1, 2, 4, 5` = animation
tracks (empty class name, see [anm.md](anm.md)); `1000` (`StaticObject`), `1001`
(`ParticleGenerator`), `0` (empty name) occur rarely in `.dat`. The 17 empty-name sub-0
controllers (stock 5) are kind-0 scalar animation tracks ([anm.md](anm.md)).

### 6 — controller data (Confirmed framing)

| Offset | Size | Type | Meaning | Confidence |
|--------|------|------|---------|------------|
| 0 | 8 | id | id of the owning type-10 controller | Confirmed (usually the record directly before) |
| 8 | 8 | | 0 (46836/46836 stock) | Confirmed |
| 16 | var | | class-specific body | |

Body kinds:

1. **Property tree** (most classes): `u32 L0 = n − 20`, `u32 L1 = L0 − 4`, class name
   (zstring, equal to the type-10 class name), then a sequence of properties. Each property is
   `u32 len` + `name\0` + value, `len` counting name and value. A value is either raw bytes
   (sizes seen: 1 = bool, 4 = float/int/enum, 8 = an id link, 12 = vec3, zstring) or itself
   a sequence of properties (a struct). Array elements are `u32 len` + content without a
   name. The format is not self-describing (a leaf value can look like a nested sequence), so
   a reader needs a per-class schema; generic parsing is heuristic. Verified (header + full
   sequence parse) for stock `.sim` 1733/1733, `.zon` 1661/1661, `.dsd` 1238/1238, `.val`
   1149/1149, `.cam` 1048/1048, `.dat` 5499.
2. **Animation tracks** (type-10 sub 1/2/4/5): see [anm.md](anm.md).
3. **Other binary bodies**: `LipsSyncMng` (29155 records in stock, several type-6 records per
   controller), `AnimationObject` (bone/node list), `StateMachineClass` (record subtype
   0xFFFFFFFF, large). Layouts Unknown.

Most frequent stock `.dat` classes: `DynamicShadowCast`, `WaterReflection`,
`ParticleGenerator`, `Fog`, `VisibleUnderWater`, `RayTracedHalo`, `Caustics`,
`DynamicShadow`, `StateMachineCtl`, `LookAt`, `ConfigureBumpMap`, `MinRenderDim`,
`MeshAnimation`, `BumpMap` (93 classes in stock `.dat`, 127 OAE, 124 GWX).

### 11 — node instance / placement (Likely)

48 bytes: `id(8)` own id, `id(8)` parent node (local type 4 in 50435/50435 stock), `id(8)`
the instanced node, defined in another `.dat` (resolves in 50429/50435 stock),
`f32[3]` translation, `f32[3]` rotation (radians, same Euler convention as nodes). Used
heavily in `Terrain/` (vegetation and object placement on land tiles, large translations)
and `Library/` files. Named by type 8. The rotations are almost all pure headings written in
the form the convention below produces when Y is the middle angle: in stock, 49 615 / 50 435
placements have x and z both 0 or both ±π, and every placement has |y| ≤ π/2 (a heading ψ
beyond ±90° is stored as (π, π − ψ, π)); the terrain analysis found the same in 49 584 /
50 402 `Terrain/Locations` placements (terrain analysis, 2026-12-11). This independently
supports an order with the Y rotation in the middle (XYZ or ZYX), consistent with the choice
below.

### 102 — saved viewer camera (Likely)

24 bytes, `f32[6]`, after the end-of-objects marker in `.dat` (stock 189): **camera position
(x, y, z), yaw, pitch, roll** of the authoring tool's view, stored with the model. Not a
bounding box (0/163 stock files match a bbox in either min/max or centre/half-size form).
Evidence: the view direction `(−sin yaw·cos pitch, sin pitch, cos yaw·cos pitch)` points from
the stored position to the centre of the model's geometry within 15° in 119/163 stock files
(median 3.8°) and 266/432 GWX files (median 8.2°); several aircraft files share the same six
values (a copied scene). Roll was 0 / −0.0 in the files inspected. Not needed for rendering.

### 1001 — index (Confirmed)

Array of 12-byte entries `id(8), u32 file offset`. Every entry points to the start of a record
whose id equals the entry id: stock 25 620/25 620 (targets: 10 167 nodes, 6534 meshes, 6126
controllers, 1676 type-11, 1117 materials). OAE/GWX: a few hundred entries point to nowhere
(mod-edited files whose index was not rebuilt) — a reader should not rely on the index.

### Other models in `.dat` form

`data/Env/SkyColors_*.dat` are `.dat` scenes too (a polar-UV sky dome with embedded
textures and environment controllers); see [env.md](env.md).

## Rendering a model

Everything a renderer needs, verified by assembling and rendering whole stock models
(submarines with conning towers and deck guns mounted from `.eqp`, battleship, carrier,
corvette, aircraft, interior panels) and comparing with the user's museum screenshots.

### Frame and units (Confirmed)
- **+X = starboard (right), +Y = up, +Z = forward (bow / aircraft nose).** Viewed from behind
  with Y up, X points right and Z away from the viewer: a **left-handed** frame.
  Evidence: part names with left/right tokens (rudder, propeller, wing, wheel, guns) sit at
  −X for "L/left" and +X for "R/right" (e.g. all stock submarine rudders/propellers);
  bow planes, torpedo-door nodes `…F…` and deck guns are at +Z, propellers at −Z; the escort
  carrier's island is at +X and appears on the starboard side in the museum screenshot
  (19-22-53, bow to the right, island on the near side), so +X is starboard with no mirroring.
- **1 unit = 10 m.** Stock `Sea`+`Submarine` units: the main mesh's Z extent × 10 equals the
  unit `.cfg` `Length` within 5 % in 52/57 units (median ratio 1.001); `Mast` (highest vertex
  × 10) within 5 % in 33/49 (median 1.010); `Width` median 1.006. Examples: KGV battleship
  24.7 units vs 244 m, escort carrier 15.2 vs 152 m, Flower corvette 6.03 vs 60.6 m, Type VIIC
  hull 6.74 vs 67.1 m (manual) / 67.4 m (cfg). Kit houses (~1.3 units) and depots (~6 units)
  in harbour files fit the same scale.
- **Waterline at y = 0** for ships and boats (draft ≈ −min y × 10, median ratio 1.04).
  Interiors are modelled far above the origin (e.g. a control room around y ≈ 300).
- **Propeller nodes** (Likely; 103 nodes of the stock boats and ships, OpenSH
  `tests/it/real_propellers.rs`): the node's origin is the screw's hub and its local Z the
  shaft line; the node's mesh includes the shaft, so its bounds centre lies up to ~3 m
  forward of the hub. Twin-screw boats' shafts are toed out about 3° (node Z ≈ ±0.052 in
  X). Some ships' propeller nodes face aft (local Z pointing astern) and hang under a
  bracket node `…sup_propellerL/R` that has no screw geometry of its own. Names vary in
  case and spacing: `…_propeller_L`, `…_PROPELLER R`, `…_PROPELLER  R   ` (inner and
  trailing spaces).

### Node transform (Confirmed)
Each node maps its local coordinates to its parent's: `p_parent = R · p_local + t`, with
`t` = node offset 26 and `R` from the angles `(rx, ry, rz)` at offset 38:

```
R = Rz(−rz) · Ry(−ry) · Rx(−rx)          (column vectors; X applied first)
Rx(a) = [[1,0,0],[0,cos a,−sin a],[0,sin a,cos a]]
Ry(a) = [[cos a,0,sin a],[0,1,0],[−sin a,0,cos a]]
Rz(a) = [[cos a,−sin a,0],[sin a,cos a,0],[0,0,1]]
```
Equivalently, with row vectors: `p' = p · Rx(rx) · Ry(ry) · Rz(rz)` using the matrices above.
World = product along the parent chain (root first). Meshes are stored in the node's local
frame. Sign check: `ry = +π/2` turns the bow (+Z) to −X (port); the twin propeller nodes of
the Type VII (`ry = ∓0.052` on the port/starboard propeller) then have their shafts converging
towards the centreline going forward.

Evidence: all 48 combinations of axis order (6) and per-axis sign (8) were tried. Test:
planar meshes that lie on top of each other (gauge glasses and their click quads, decals) must
end up coplanar. Over the three sets the chosen convention makes the most such pairs coplanar
(stock 148, OAE 182, GWX 147 pairs beyond those that agree under every convention; next best
99 / 135 / 97); 146 pairs are coplanar only under it versus 0 only under the runner-up
(order Y-X-Z). Type-11 heading storage (above) independently puts Y in the middle. Rendered
turrets, guns, masts, cranes, carrier aircraft, conning towers and shipyard worker figures
stand upright and point the right way.

### Assembling a unit (Likely)
- Skip the **mesh** of nodes with byte 25 = 0 (shadow volumes `SHD_…`, reflection proxies
  `reflect_…`, and hidden runtime alternatives) but **not their subtree** (see "Hidden hull
  halves" below). `cfg#…`, `DMY…`, `@…`, `aud_…` nodes have no mesh (mount
  points, effect and sound anchors), with one exception: some GWX hulls give the deck-gun
  slot `cfg#M01_…` a mesh that is not drawn (the type VIIC's, among others). A `cfg#` node
  is a mount point whether or not it carries a mesh (OpenSH reader, 2026-12-12: without
  this, 11 of the 45 deck guns the GWX `.eqp` files put on the playable boats from 1939 to
  1945 attached, and the type VIIC of June 1941 had no deck gun). Interior `Pick_…` quads are click areas, not visible
  geometry. Nodes driven by `SearchLightEffect`/`ParticleGenerator` controllers are effects,
  not solid geometry.
- Equipment from `.eqp` ([eqp.md](eqp.md)) is mounted on the node named `cfg#<NodeName>_…`:
  a `data/objects/<name>` link mounts all roots of that `.dat`; any other link names a root
  node in a `Library/*.dat`, whose subtree is mounted. The mounted root's own transform is
  **replaced** by the mount node's world transform (library roots carry layout positions:
  e.g. the gun library places each gun side by side; a conning-tower root's offset equals its
  mount point's). Mounted objects may contain further `cfg#` mount points (tower AA guns).

#### Hidden hull halves carry the superstructure (Likely, 2026-12-12)
Ship models have a root mesh named like the unit (the whole hull) with two children
`<unit>_F` and `<unit>_B` (fore and aft hull halves) whose byte 25 is 0, and **every**
funnel, mast, derrick, boat, pipe and most `cfg#` mount points hang below those halves with
byte 25 = 1. Counted over all `.dat` (mesh nodes with byte 25 = 0 that have visible,
non-`SHD_`/`reflect_` mesh descendants): stock 67 (32 `_B`, 32 `_F`, harbour pens, net),
OAE 244 (112 + 112, plus 14 periscope `…_High` nodes of conning towers), GWX 171 (82 + 82,
plus aircraft engine parts and a gun's `rot` node). The halves are most likely the pieces
shown when a ship breaks in two; the intact ship shows the root hull and everything under
the halves. So byte 25 hides only the node's own mesh. Hiding the subtree (our earlier
reading) drew stock merchants and warships as bare hulls (e.g. a stock cargo ship 14 parts
→ 48 parts with funnel, derricks, boats and masts).

Section spans (Likely, 2026-12-12): the two halves' meshes meet near midships (the stock
C2 cargo ship: fore half z −70..3 m, aft half 1..70 m, so the break lies at about z 2 m).
OpenSH takes each half's z span from its mesh bounds and the break at their meeting
(`damage::keel::KeelData::sections`). The `.zon` keel boxes (`Zones.cfg` `Category=Keel`)
hang on the root hull node and, in many models, on the halves as well (the C2: three keel
boxes, z −41..48 m); a box's position comes from the node tree like a mesh's. Per merchant
class (`real_breakup_merchant_sections`): stock 12 of 23 have both halves and 13 keel
boxes; OAE 71 of 124 and 103; GWX 37 of 86 and 65. The models' `.zon` also name a
`SinkingEffects` controller (no properties here). What breaks a ship and how its sections
move is not in the data; `simulation.md` ("Damage", keel) and `rendering.md` ("Sinking
ships") give OpenSH's rule, fitted to the break-up observed by an agent playing the original
stock game (2026-12-12, `notes/observed/sinking.md`).

#### The waterline (Likely, 2026-12-13)
A unit's model origin is its reference point, at the waterline when the unit floats; the
hull carries a wake node (a child of the file's root named `…ShipWake…`, the wake emitter)
on that waterline. Measured on the assembled models of every `data/Sea` and
`data/Submarine` unit with a `.cfg` (stock, OAE, GWX; 495 models): the wake node sits within
0.1 m above the origin or below it (to −2 m) on all but six hulls, whose whole model stands
raised with it: the type II A/B (wake 8.15 m, root node 7.32 m up) and D (8.12 m, root
8.12 m) in all sets, the XXI (1.74 m stock, 2.40 m OAE/GWX; root the same or 0.5 m lower)
and an OAE/GWX ocean-liner hull (7.16 m) used by three units. As stored the II's keel is
4.3 m *above* the water; lowered by its wake node's height it reaches 3.8 m (the A, B and
D alike), the XXI 5.7 m (stock) / 6.2 m (OAE, GWX) against its `.cfg` `Draft=6.3`, the
liner 7.5 m against its `Draft` 7.5 (GWX) / 8.5 m (OAE). So OpenSH lowers a model by its
hull's wake-node height when that is above the origin (`opensh-assets::unit::waterline_lift`;
small ones: 0.08 m on the XIV, 0.1–0.26 m on three ships). Models whose wake sits below the
origin are left as stored (the IX's at −0.5 m: lifting it would raise a hull that already
sits right). Ships with a `Draft` whose model reaches more than 3 m or a factor 2 off it, as
stored and not lowered: the Illustrious (11.7–12.7 m vs 8.3 m), the GWX NHSL (12.6 vs 7.5),
the GWX boom-barrier parts (23–27 m vs 12) and the OAE/GWX HBW (no geometry). Test:
`opensh-assets/tests/it/real_waterline.rs`.

#### Paint-scheme textures (Likely, 2026-12-12)
Materials named `cfg#TXR_<name>` without a texture of their own are slots filled from the
unit folder: `<dat file stem>_T01.tga`, `_T02`, … (stock: 28 such materials in 14 files,
24 resolve; 22 materials have 3 files, 2 have 2). The stem is that of the `.dat`, not the
`<name>` in the material (the slice merchant `NKLS_.dat` has `cfg#TXR_NKLs_` and files
`NKLs__T01..T03.tga`; a fishing boat `NF_boat.dat` has `cfg#TXR_NF` and `NF_boat_T01..04`).
The numbered files are most likely alternative paint schemes; which one a ship gets is
Unknown (OpenSH: `UnitOptions::texture_variant`, default 1). The unresolved ones are mostly
mod files whose material names another unit's slot or already carries a texture (OAE 102 of
186, GWX 30 of 73 resolve by this rule). Without this the slice merchant rendered white.
Some mod slots carry a texture record whose file name is **empty** (texture flags set, name
blank: the OAE Flower, River and Black Swan escorts' hull slots `cfg#TXR_<stock folder
name>`): they name no file and are filled by the same rule from the `.dat`'s own stem
(`NCO_FlowerV2_T01.tga` and so on; Likely, 2026-12-13). Read as "names a texture" they
resolved nothing and the hulls drew mid-grey.

#### Face material indices out of range (2026-12-13)
A face's material byte indexes its node's material list, but in mod models it is often past
the end: OAE 745 nodes with one material (483 413 of their 838 295 faces), 52 with two,
3 with three, 1 with 14, 10 with none; GWX 287 / 66 / 10 with one / two / three, 10 with
none; stock 1 node with one material (320 of 2374 faces) — every `.dat` of each set
scanned. Whole hulls are among them (OAE: a trawler, a merchant, a cargo ship and others,
material byte 1 on a node with one material). **One material** (Likely): the out-of-range
faces take it, whatever the wrap rule would be (wrapping and clamping agree). **Several**
(Unknown): indices run up to 14 on a node with two materials (an OAE coaster), up to 158 on
a land model; whether they wrap or clamp is not observed, so OpenSH draws them in the neutral
grey. Crew figures (255 on all faces of a two-material node) are assembled separately
(`opensh_assets::crew`, `documentation/animation.md`). OpenSH: `opensh_assets::model`, `ModelBuilder::mesh_for`.

#### Material slots of mounted equipment (Likely, 2026-12-12)
Library equipment (`platforme.dat` platforms, `guns.dat` guns) uses materials named
`normal`, `complete`, `2 sided`, `shadow` with **no texture**; the unit's own `.dat` has
materials of the same names (or, in paint-scheme units, `cfg#TXR_…`) with its textures.
Their stored diffuse grey follows one convention in both: 255 = normal, 245 = complete,
235 = two-sided, 225 = shadow (seen in the stock merchants and destroyer checked and in the
platform library). Reading: equipment takes the host unit's material of the same slot, so
it wears the ship's texture atlas. Rendered that way, the platforms and 4.7-inch guns of the
stock ships check show plausible painted detail instead of blank white (OpenSH: match by
name, else by diffuse grey). Stock units after this: 9 of 356 used materials untextured.
A slot material that finds no host (stock: one, a `Shadow` slot on the battleship's radar)
and a named texture that is absent from the data (OAE 1, GWX 7 unit materials; stock none)
have no colour of their own: OpenSH draws them mid-grey, not in the grey code
(`real_units_materials_resolve`, 2026-12-12).

#### Gun mounts (2026-12-12)
A mounted library gun carries a `wpn_Cannon` controller on its root node, in the library
file's same-stem `.sim` or, for a library `.dat` without one, in the `.dat` itself (a GWX
deck-gun library). Its embedded `obj_Turret` ([sim.md](sim.md)) names two nodes of the gun's
subtree: `Train`, the node that trains (`<DMY_88mm_UDeck_Gun_High_Rotation>` on the stock
8.8 cm, `DMY_20mmSingle_UFlak_High_Rotation` on the 2 cm; empty on the ships' library guns,
read as the whole mount training: Likely), and `Barrel`, the node that elevates
(`<88mm_UDeck_Gun_High_Body>`, `<20mmTwin_UFlak_High_Body>Single `; on ships' guns a
`…_barrel` or `…_cradle` node). Names match exactly in the data, trailing spaces included.
The station camera dummies (`DMY_…_Camera`, `…_ZoomCamera`; GWX's deck gun plain
`DMY_Camera`/`DMY_ZoomCamera`) hang under the `Barrel` node, so they train and elevate
with the gun. Axes (Likely, checked on the models): the barrel points along the elevating
node's −z, the training turns about the training node's up axis and the elevation about
the elevating node's x axis. Every turret of the eight playable boats at 13 dates 1939–1945
(stock 222, OAE 243, GWX 237 turret placements) has its barrel's geometry centred on −z of
that node (`real_units_playable_guns_by_date`). The 2 cm guns on the type VIIC's tower
platform rest facing aft (their slot is turned half round), matching the flak view
observed by an agent playing the original stock game (2026-12-12, `notes/observed/stations.md`).

#### Periscope masts (Confirmed travel and time, Likely geometry, 2026-12-12)
Each boat tower (`Objects/Turm…` models, the XXI's own hull model) has two periscope tube
nodes, `…_periscop F_High` / `…_periscop B_High` (XXI `…_PERISCOP_F` / `_B`), children of
the tower's inner node, with the mount point `cfg#O03_…` under `F` and `cfg#O02_…` under `B`
(the `.sns` periscope sensors), a camera dummy `Dummy_…periscop_F/B…` at the head, a
`…_ShipWake` (stock) or `…_Spray` (OAE/GWX) anchor and shadow/reflection helpers. Read as
`B` (aft) = attack, `F` (forward) = observation (the equipment order: slot 0 attack, `O02`
first; Likely). The node axes are upright (up = model +y on every boat). The tower's
own `.sim` (same stem as the tower `.dat`; the conning tower file) puts an `obj_Extensible`
controller on each tube: `type` 0 on `B` (attack), 1 on `F` (observation), `max_height` the
travel (m) and `ext_time` the time for it (s) (per set and boat: [sim.md](sim.md),
`obj_Extensible`); radar and aerial masts carry `type` 3 with height 0. No animation track
targets the tubes. At rest the tube is housed: its top lies at the top of the tower's
standard (stock VIIC 5.26 m with the inner tower mesh's top 5.26 m; IXC 4.77 / 4.81; II
12.93 / 12.84, the whole II model spanning y 4.3..13.0 m; XXI 7.30 / 7.63), the tube reaching 7.5–8.8 m down into the tower and hull.
OAE and GWX towers hide the tube node's own mesh (byte 25 = 0) and draw the tube as
`rotation dial` → `model` below it, and hang a pennant line (`…_tros` / `<pen_tros>` with
`cfg#F03…F14` flag points) under the attack tube. Counted over the playable German boats at
two dates (`real_masts`, 120 masts): every boat has both, except the OAE/GWX VIIF (`B`
only, modelled raised: its head 4.6 m above the rest of the tower) and the GWX VIIC/41 tower
(`F` only); the XIV and XXIII models have none.

#### Control surfaces (Likely, 2026-12-13)
The unit's `.sim` names the nodes of its rudders and diving planes ([sim.md](sim.md),
`unit_Ship.Rudders.Objects`, `Front_diveplane.Objects`, `Rear_diveplane.Objects`; the
`<marker>` entry is a placeholder). Inspected every `data/Submarine` and `data/Sea` unit
model of the three sets (`opensh-assets` real-data group `real_surfaces`; stock 8 boats /
56 ships, OAE 22 / 200, GWX 23 / 186):
- **Names.** Rudders `…_rudder_L` / `_R` (twin: VII, IX, mod XIV, VIIC/41, VIIF), `…_RUDER`
  (II, XXI, XXIII), `…_ruder` (mod midget boats), `…_Rudderr`; bow planes `…_plane_F`,
  `…_PLANE F`, `…_PLANE_F`, `…_FW_L PLANE` / `…_FW_R PLANE` (XXI: one node per side),
  `…_FPlane_axis` holding `…_Fplane_L`, `…_bowplanes`; stern planes `…_plane_B`,
  `…_PLANE B`, `…_BK PLANES`. Shadow volumes `SHD_…` with the same words are separate
  hidden nodes. Every stock boat's `.sim` lists all three kinds; the mods' AI-only boats
  (XIV, IXB/4, VIIC/41, IIB, VIIF in part, Gato, S, T, Shchuka, 600 class) list only their
  rudders although their models have plane nodes, and one mod boat lists none.
- **One node for both sides.** The stock and mod VII, IX and II bow and stern planes are a
  single node spanning both sides; only the XXI's bow planes are split (L/R).
- **Hinges.** The node's axes are the model's (the II's rudder node is turned 180° about Z,
  the XXI's bow-plane nodes about 80° about Y) and its origin lies on the surface: 15–40 %
  of the chord aft of the leading edge on the stock boats (VIIC rudders 29 %, bow planes
  30 %, stern planes 37 %), 50 % on the II's rudder (a balanced rudder), 0–4 % on some mod
  boats. Read as the hinge (Likely: a pivot at the leading part, as the propellers' hubs).
  Some mod ships put the origin far aft of the geometry or nowhere near the hull; the XXI's
  whole model lies 1.7 m to port of x = 0 and its rudder node origin on x = 0.
- **Counts.** Rudders found on every submarine but two mod midget boats (their rudder
  nodes have no geometry); planes on every stock boat type in every set; none on five mod
  boats (two midgets, two small coastal boats, one with a rudder node only). Ships: 49/56
  stock, 185/200 OAE, 170/186 GWX with a rudder.

OpenSH (`opensh_assets::surfaces`): the `.sim` lists first, the node names for a kind the
`.sim` lists none of; the hinge is vertical (rudder) or transverse (planes) through the node
origin when it lies within the surface's forward half, else a quarter chord aft of the
leading edge (*our choice*).

#### Torpedo-tube doors (Confirmed nodes and tracks, 2026-12-13)
Each boat's unit `.sim` lists its tubes in `wpn_SubTorpedoSys.Tubes[]` ([sim.md](sim.md)):
`ext_door` the node of the outer **shutter** (the flush plate in the hull's skin) and `door`
the node of the tube's round **cap** behind it. Names: `…_Door01_<tube>_anim` (shutter) /
`…_Door02_<tube>_anim` (cap) on the VII and IX, `…_EDoor…` / `…_IDoor…` and `…_DoorD…` /
`…_DoorD_B…` on others; `<tube>` reads `F`/`B` (bow/stern), `L`/`R`, `U`/`D`. `SHD_…`
nodes with the same words are their hidden shadow copies. The VIIC's bow shutters lie just
aft of the stem's forward edge, below the waterline, two a side (the `…F…` nodes near the
stem, "Frame and units" above).
- **Motion.** No AnimationObject drives them: free-standing keyframe tracks do ([anm.md](anm.md),
  "Tracks on nodes"), a transform track (kind 4) whose target is the door node with its
  rotation and position key tracks. Every tube's clip lasts 5.0 s. The shutter turns over
  0–3.0 s: about the node's vertical axis by 16–20° on the bow tubes (the plate swinging
  in at its after edge about a hinge at its forward edge, opening a dark recess in the hull
  side), about its transverse axis on the stern tubes (VIIC 109°, IX 100°); the IX's
  shutters also slide 0.55 m. The cap holds still until 2.667 s and turns by 5.0 s: bow
  caps 90–96° about the vertical axis (IX lower caps 75°), stern caps 89–105° about the
  transverse axis. Some tracks start from a rotated rest pose (the II's by 180°, the IXD2's
  caps), so the motion is the track's pose relative to its first key. The stock VIIC bow
  shutter's middle moves 0.41 m inward and 0.02 m forward; its cap's middle 0.30 m inward
  and 0.32 m forward.
- **Counts** (`opensh-assets` real-data test `real_doors`): every boat with a
  `wpn_SubTorpedoSys` has both nodes and both tracks for every listed tube, stock 8 boats,
  OAE 11, GWX 11 (XXI 6 bow tubes; II A/B/D 3; VIIB, VIIC, VIIF 4 + 1; IXB, IXB/4, IXC,
  IXD2 4 + 2). The GWX VIIF's `.sim` names its doors with another type's prefix: its
  model's nodes match from the word `door` on.

OpenSH (`opensh_assets::doors`): `tube_doors` pairs the `.sim`'s names with the model's
nodes (exact, else from `door` on; with no `.sim` list each cap is paired with the nearest
shutter within 6 m by name), the tube's mouth is the cap's geometry centre and stern
tubes lie aft of the model's middle.

#### Funnels
`obj_Funnel` controllers in the unit's `.sim` target the funnel node of the `.dat`; their
`smoke` link names a particle effect root (`#funnel_smoke` in stock) in a `Library/` file;
see [sim.md](sim.md), `obj_Funnel`.

Engine assembly (`opensh-assets`, 2026-12-11): the stock Type VIIC with its 1941 `.eqp`
(tower, 88 mm deck gun, 20 mm flak from `Library/`) assembles to 45 parts, 67.4 m long; all
64 stock ship/submarine units assemble with every texture resolved. Some `SHD_` shadow meshes
carry the visible flag (about 20 in stock), so the name prefix (`SHD_`, `reflect_`, `Pick_`)
must also exclude them. Equipment on the `SNK` mount point is a sinking/damage mask, not
part of the intact boat.

### Mesh, normals, winding (Confirmed / Likely)
- Positions are indexed per face; UVs are indexed separately (`t0..t2`), so build
  render vertices from the (position index, UV index) pair (plus the `TMAP` index for a
  second UV set).
- Outward normal of a face = normalize((v2 − v0) × (v1 − v0)). In the left-handed frame
  above, seen with X right, Y up and Z away from the viewer, front faces therefore run
  **counter-clockwise on screen (y up)**. Converting to a right-handed frame by negating one
  axis flips this (front faces then clockwise) — or reverse the index order on load.
- Vertex normals: angle-weighted average over faces sharing the vertex index (stock); use
  `NORM` when present (mods).

### Materials and textures (Likely)
- Face byte `m` indexes the node's material list. Base colour = texture (if any), else the
  diffuse RGB at material offset 9. Texture lookup: see the material section.
- Decode TGA honouring the origin bit; UV (0,0) = top-left of the displayed image, repeat
  addressing (except texture-flag bit 5, likely clamp).
- Treat the texture alpha as a cut-out mask only when texture-flag bit 1 is set and bit 15 is
  clear; otherwise draw opaque (alpha with bit 15 is a gloss mask). Blending for flag
  nibble 5/9 materials is not yet worked out.

Verification renders (throw-away tools, not in the repository): a Type VIIC (1941 tower and
deck gun mounted), the KGV battleship, the Flower corvette and a dive bomber, textured and
smooth-shaded; the VIIC matches the museum view (bow left, deck gun forward of the tower).

## Stock vs OAE vs GWX

- Same container, same record types; mods add type 31 trailers and the `0x00010002` variant.
- Meshes: mods add `NORM` normals sections; stock never has them.
- Mods have larger values (meshes up to 58 760 vertices, embedded textures up to 12.6 MB,
  1000-header text up to 472 bytes) and more controller classes.
- Mod-edited files: stale material texture-size fields, stale index entries, 9 OAE files
  with locally broken framing, 0-byte files (4 per mod pack).

## Open questions

- Mesh byte 8; node byte 24 values; material byte 12 and byte 18; texture-flag bits 2–4, 6
  and the exact blend modes of the bits 8–11 field.
- How `selfillu` (light map) and `specular` maps combine with the base texture; whether
  stock alpha in bit-15 materials drives specular strength.
- Which texture set (`TNormal` / `TLowRes`) the engine prefers under which detail setting.
- Meaning of type 5 and of the first 8 bytes of the 1000 header.
- `LipsSyncMng`, `AnimationObject`, `StateMachineClass` bodies; per-class property schemas.
