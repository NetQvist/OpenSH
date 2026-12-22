# `.dat` record types (header, mesh, material, texture, node, name, controller, placement, camera, index)

Split by topic from the .dat note; status, provenance, file counts and open questions: [overview.md](overview.md).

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

Coordinate system: see "Rendering a model" in [rendering.md](rendering.md) (Confirmed).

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

**Texture-flag bits** (counts: stock, 1344 textured materials; readings marked *reference*
are the game's behaviour, the others inferred from correlations):

| Bits | Correlation | Reading |
|------|-------------|---------|
| 0 | 197; texture has 8 alpha bits in 189/196 (vs 430/1135 without) | drawn **blended** by the texture's alpha; so is a material whose opacity is under 255 (*reference*) |
| 1 | 141; trees, bushes, chains, nets, propeller blur discs, but also the small boats' and some merchants' whole atlases | **two-sided**: back faces are drawn (*reference*). By itself it cuts nothing out |
| 2, 3, 4 | set in 1235 / 1342 / 1336 | 2 mipmaps, 3 linear filter (*reference*); 4 Unknown |
| 5 | 39; never on materials whose faces use UVs outside 0…1 (0/39) | UV clamp (*reference*) |
| 6 | 63; every leaf picture of the vegetation kit, the harbour's trees, cranes and factory walls, mine and net chains | **colour key and alpha test**: the pixels in the colour of the picture's first stored pixel are transparent, the others keep their alpha (*reference*) |
| 7, 12–14 | never set | — |
| 8–11 | a 4-bit field: 2 (1138), 5 (153), 9 (43), 8 (8), 7 (2); 5/9/8/7 occur almost only with 8-bit-alpha textures | the texture's pixel format (*reference*), so it tells only that the picture has an alpha |
| 15 | 759; the alpha channel of such textures is a continuous grey map (e.g. a battleship's hull atlas), not a mask | the alpha is a gloss/specular mask (Likely) |

A surface with neither bit 0, bit 6 nor a lowered opacity is **solid whatever its texture's
alpha holds**: 30 stock materials (14 pictures) of small craft and merchants are two-sided and
solid with 46–70 % of the picture's alpha under half. Cut out by that alpha they lose their
rigging, stays and railings. What a hull atlas with bit 0 and bit 15 together looks like is
not worked out.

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
   OpenSH takes a copy embedded elsewhere in the *same* file before step 3 (the interiors
   embed 512×512 textures once and name them again; `TLowRes` has 256×256 copies:
   [../interior.md](../interior.md), "Materials").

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
interiors some do not (counts in [../interior.md](../interior.md), "Materials"); the atlas cannot be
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
| 38 | 12 | f32×3 | rotation, Euler angles in radians (rx, ry, rz) — convention in "Rendering a model" ([rendering.md](rendering.md)) | Confirmed | stock components: 23 690 zero, 6502 multiples of π/2, 1640 other values in [−π, π], 91 outside |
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
tracks (empty class name, see [../anm.md](../anm.md)); `1000` (`StaticObject`), `1001`
(`ParticleGenerator`), `0` (empty name) occur rarely in `.dat`. The 17 empty-name sub-0
controllers (stock 5) are kind-0 scalar animation tracks ([../anm.md](../anm.md)).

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
2. **Animation tracks** (type-10 sub 1/2/4/5): see [../anm.md](../anm.md).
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
textures and environment controllers); see [../env.md](../env.md).
