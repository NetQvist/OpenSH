# .dat — shared chunk container; 3D scenes (meshes, materials, node tree, controllers)

| | |
|-|-|
| **Status** | Container: Confirmed. `.dat` geometry, materials, nodes, names, index: Confirmed (field meanings partly Likely). Controller payloads: partly. |
| **Provenance** | Byte inspection only (2026-12-11): every file with the extensions `.dat .sim .zon .dsd .val .cam .anm` under `assets/{stock,oae,gwx}/data` was walked and checked with throw-away inline Python; two models rendered as wireframes (scratchpad) for a visual sanity check. No community documentation, no recalled knowledge. |
| **Files** | `.dat` stock 293 / OAE 622 / GWX 630 (OAE and GWX each have one 0-byte `.dat`). The same container is used by `.sim`, `.zon`, `.dsd`, `.val`, `.cam`, `.anm` (see their notes). |
| **OpenSH parser** | not yet |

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
| `0x00010002` | `02 00 01 00` | mod packs only: OAE 74, GWX 37 `.dat` | Structure identical to `0x00000002` meshes files (meshes, index). Likely a marker written by a mod tool; meaning Unknown. |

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
| 5 | 0 | flag record (meaning Unknown) | .dat | 35 | 0 | Unknown |
| 1 | 101 | mesh | .dat (1 GWX .sim) | 6535 | 21 B – 2.4 MB | Confirmed |
| 2 | 0 | material | .dat, mod .sim/.val | 1511 | 28–81 | Confirmed (fields partly Likely) |
| 3 | 0 | embedded texture (a complete .tga file) | .dat, mod .sim/.val | 711 | 0 – 12.6 MB | Confirmed |
| 13 | 0 | extra texture map of a material | .dat | 258 | 51–80 | Confirmed (channel Likely) |
| 4 | 100 / 2 / 3 | node (plain / light / room box) | .dat, mod .sim/.val/.cam | 10641 | 66–5274 | Confirmed |
| 8 | 0 | name of an object id | all | 62313 | 10–82 | Confirmed |
| 10 | see below | controller header (class name, target) | all | 17732 | 17–43 | Confirmed |
| 6 | 0 / 0xFFFFFFFF | controller data | all | 46836 | 28 B – 8.5 MB | Confirmed (framing); payloads per class |
| 11 | 1 | instance of a node defined in another file | .dat | 50435 | 48 | Confirmed (fields Likely) |
| 102 | 0 | 6 floats | .dat | 189 | 24 | Unknown |
| 1001 | 1 | id → file-offset index | .dat | 187 | 12·k | Confirmed |
| 1002 | 0 | end of index | .dat | 187 | 0 | Confirmed |
| 31 | 0xFFFF | mod-tool trailer | all (mods only) | 0 | 0 | Likely |

### Object ids and references (Confirmed)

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
| 8 | 1 | u8 | Unknown; values 0, 2, 4, 6, 8, 14 (stock), also 1, 3, 5, 7 in mods | Unknown | no correlation found with the optional sections |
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
repeated vertex. UV values range −498…600 in stock (values outside 0…1 imply wrapping/tiling). Winding order: Unknown.

Tagged sections (4-byte ASCII tag, no length field):

| Tag | Layout | Meaning | Confidence | Evidence |
|-----|--------|---------|------------|----------|
| `TMAP` | `u8 count`, then `count ×` (`u8 channel`, `nf × u16[3]` UV indices) | Additional UV channels: per-face UV indices into the same UV array | Confirmed (layout), channel = map channel Likely | channels seen: 2, 3, 4; stock: (2) 2768, (3) 270, (2,3,4) 1375, (2,4) 78, (4) 36, (2,3) 2 meshes |
| `NORM` | `nv × f32[3]` | per-vertex normals | Confirmed | mods only (OAE 2035, GWX 1978 meshes, 0 stock); 4 658 125/4 681 835 OAE normals within 1e-3 of unit length (rest mostly zero vectors) |

Order when both are present: `TMAP` then `NORM`. Stock meshes carry no normals: the engine
must compute them (smoothing information: Unknown — possibly flags in the face byte `m` or
mesh byte 8).

Coordinate system (Likely, from two rendered stock ships): +Y up (superstructure at +Y,
keel at −Y, waterline near y = 0), ship length along Z, beam along X. Ship hulls are about
15–25 units long. Handedness, units (one unit ≈ 10 m would fit ship sizes) and the bow
direction are Unknown.

### 2 — material (Confirmed layout; colour semantics Likely)

| Offset | Size | Type | Meaning | Confidence | Evidence |
|--------|------|------|---------|------------|----------|
| 0 | 8 | id | material id | Confirmed | referenced by node material lists |
| 8 | 1 | u8 | opacity? (255 in 1497/1511 stock) | Likely | |
| 9 | 3 | u8×3 | colour 1 (mostly grey) | Likely | |
| 12 | 1 | u8 | flag 0/1 | Unknown | |
| 13 | 3 | u8×3 | colour 2 | Likely | |
| 16 | 2 | u8×2 | Unknown (shininess-like values) | Unknown | |
| 18 | 2 | | mostly 0 | Unknown | |
| 20 | 4 | u32 | texture flags (bit field; 0 when no texture) | Likely | 0 in 151/167 stock untextured materials |
| 24 | 4 | u32 | **size in bytes of the texture file** | Confirmed for embedded | equals the following type-3 payload size in 636/636 stock embedded cases |
| 28 | 4 | u32 | checksum/hash of the texture? (same value for same file name) | Likely | |
| 32 | 4 | u32 | 0 | Confirmed | 1344/1344 stock |
| 36 | var | zstring | texture file name (`.tga`) | Confirmed | 1344/1344 stock names end in `.tga` |

Payload of 28 bytes = no texture (stock 167). If the next record is type 3, the texture is
embedded; otherwise the name refers to an external file. External lookup: only ~30 % of
stock external names exist as a `.tga` anywhere in stock `data/` (case-insensitive); the
rest are probably unused or resolved elsewhere (Open question). For external files the
size field usually does not match the file on disk.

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

May be followed by a type-3 embedded texture (stock 73/258).

### 4 — node (Confirmed)

Common part (all subtypes):

| Offset | Size | Type | Meaning | Confidence | Evidence |
|--------|------|------|---------|------------|----------|
| 0 | 8 | id | node id | Confirmed | |
| 8 | 8 | id | parent node id, 0 = root | Confirmed | non-zero parents resolve to a type-4 node in the same file in all stock nodes |
| 16 | 8 | id | mesh id, 0 = none | Confirmed | stock all resolve to a type-1 record |
| 24 | 1 | u8 | flags (0; rarely 2, 64, 128) | Unknown | |
| 25 | 1 | u8 | flag (1 in 8 497, 0 in 2 106 stock nodes) | Unknown | |
| 26 | 12 | f32×3 | translation relative to parent | Confirmed | translation-only assembly of a stock ship gives a coherent model |
| 38 | 12 | f32×3 | rotation, Euler angles in radians | Likely | stock components: 23 690 zero, 6502 multiples of π/2, 1640 other values in [−π, π], 91 outside; axis order Unknown |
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

### 10 — controller header (Confirmed)

| Offset | Size | Type | Meaning | Confidence |
|--------|------|------|---------|------------|
| 0 | 8 | id | controller id | Confirmed |
| 8 | 8 | id | target: node (mostly), material, mesh, another controller, or 0 | Confirmed |
| 16 | 1 | u8 | 0 in 17732/17732 stock | Confirmed |
| 17 | var | zstring | class name (may be empty) | Confirmed |

Subtype: `0xFFFFFFFF` = named behaviour controller (class name set); `1, 2, 4, 5` = animation
tracks (empty class name, see [anm.md](anm.md)); `1000` (`StaticObject`), `1001`
(`ParticleGenerator`), `0` (empty name) occur rarely in `.dat`.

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
`f32[3]` translation, `f32[3]` rotation (radians). Used heavily in `Terrain/` (vegetation
and object placement on land tiles, large translations) and `Library/` files. Named by
type 8.

### 102 — six floats (Unknown)

24 bytes, `f32[6]`, after the end-of-objects marker in `.dat` (stock 189). The last three are
−0.0 in 96/189 files. Shape matches a translation + rotation pair; meaning Unknown.

### 1001 — index (Confirmed)

Array of 12-byte entries `id(8), u32 file offset`. Every entry points to the start of a record
whose id equals the entry id: stock 25 620/25 620 (targets: 10 167 nodes, 6534 meshes, 6126
controllers, 1676 type-11, 1117 materials). OAE/GWX: a few hundred entries point to nowhere
(mod-edited files whose index was not rebuilt) — a reader should not rely on the index.

## Stock vs OAE vs GWX

- Same container, same record types; mods add type 31 trailers and the `0x00010002` variant.
- Meshes: mods add `NORM` normals sections; stock never has them.
- Mods have larger values (meshes up to 58 760 vertices, embedded textures up to 12.6 MB,
  1000-header text up to 472 bytes) and more controller classes.
- Mod-edited files: stale material texture-size fields, stale index entries, 9 OAE files
  with locally broken framing, 0-byte files (4 per mod pack).

## Open questions

- Mesh byte 8; node bytes 24/25; material colour fields and texture flag bits.
- Euler-angle axis order and handedness; units (scale of a world unit).
- Smoothing groups / normal generation for stock meshes (no `NORM`).
- How external texture names are resolved (many do not exist under `data/`).
- Meaning of type 5, type 102, the first 8 bytes of the 1000 header, and the
  `0x00010002` variant.
- `LipsSyncMng`, `AnimationObject`, `StateMachineClass` bodies; per-class property schemas.
