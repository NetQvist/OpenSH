# .dat — shared chunk container; 3D scenes (meshes, materials, node tree, controllers)

| | |
|-|-|
| **Status** | Container: Confirmed. `.dat` geometry, materials, nodes, names, index: Confirmed (field meanings partly Likely). Coordinate frame, units, Euler convention, winding, texture lookup: Confirmed (see "Rendering a model", [rendering.md](rendering.md)). Normal generation: Likely. Controller payloads: partly. |
| **Provenance** | Byte inspection only (2026-12-11): every file with the extensions `.dat .sim .zon .dsd .val .cam .anm` under `assets/{stock,oae,gwx}/data` was walked and checked with throw-away inline Python. Geometry round 2 (2026-12-11): whole models assembled (nodes + `.eqp` mounts) and rendered textured with a throw-away software rasteriser under 48 candidate rotation conventions; checked numerically across all three sets and against the user's museum screenshots (`notes/observed/ui/museum.md`) and unit `.cfg` dimensions. No community documentation, no recalled knowledge. |
| **Files** | `.dat` stock 293 / OAE 622 / GWX 630 (OAE and GWX each have one 0-byte `.dat`). The same container is used by `.sim`, `.zon`, `.dsd`, `.val`, `.cam`, `.anm` (see their notes). |
| **OpenSH parser** | `opensh-formats::container`, `opensh-formats::scene` (unit assembly: `opensh-assets::{model,unit}`) — parses every non-empty file of all three sets (stock 736, OAE 1906, GWX 1921); real-data test `real_scene_all_files` reproduces the stock counts below |

The container is shared by seven extensions; it is documented here once. Payload notes:
[../sim/README.md](../sim/README.md), [../zon.md](../zon.md), [../dsd.md](../dsd.md), [../val.md](../val.md), [../cam.md](../cam.md),
[../anm.md](../anm.md).

All integers little-endian, floats IEEE-754 32-bit LE. "id" = 8 opaque bytes (64-bit object id).

## Layout

### Record framing (Confirmed)

A file is nothing but a flat sequence of records, back to back, from offset 0 to EOF. There
is no separate file header: the "magic" is itself the first record.

| Offset | Size | Type | Meaning | Confidence | Evidence |
|--------|------|------|---------|------------|----------|
| 0 | 4 | u32 | record type | Confirmed | see catalogue |
| 4 | 4 | u32 | record subtype / variant | Confirmed | per-type value sets in [records.md](records.md) |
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
| 10 | see [records.md](records.md) | controller header (class name, target) | all | 17732 | 17–43 | Confirmed |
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
