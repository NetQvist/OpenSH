# .anm — keyframe and vertex-morph animations (also inside some .dat)

| | |
|-|-|
| **Status** | Container Confirmed; track layouts Confirmed (sizes) / Likely (meaning) |
| **Provenance** | Byte inspection of every `.anm` in `assets/{stock,oae,gwx}/data` and of the animation records inside `.dat` files (2026-12-11). |
| **Files** | `.anm` stock 18 / OAE 28 / GWX 30. The same track records occur in `.dat` files (stock: 1407 position, 1498 rotation, 1508 transform, 486 morph tracks over `.anm` + `.dat`). |
| **OpenSH parser** | `opensh-formats::container` (framing) and `opensh-formats::scene` (records; controller bodies kept raw) |

Container and the type-10/type-6 controller pair: see [dat.md](dat.md). `.anm` files use
signature variant `0x01000002` (stock 18/18), usually without type-0 markers.

## Layout

Records: header (1000, text with a person's name and a date/time string), then per animation
an `AnimationObject` controller (type 10, subtype 0xFFFFFFFF, target id 0) with its type-6
body, followed by track controllers (type 10 with subtype 1, 2, 4 or 5, empty class name),
each followed by its type-6 data and often a type-8 name.

Hierarchy (Confirmed in stock): transform (4) and morph (5) tracks target the
`AnimationObject`; position (1) and rotation (2) tracks target a transform (4) track
(1407/1407 and 1498/1498).

### AnimationObject body (Confirmed, 403/403 stock)
After the common 16 bytes (id, 8 zero bytes): `u32 0`, animation name (zstring), then
entries until the end: `id(8)` of a transform/morph track controller + zstring = name of the
model node it drives.

### Track bodies (after the 16 common bytes)

| Offset | Size | Type | Meaning | Confidence |
|--------|------|------|---------|------------|
| 16 | 2 | u16 | low byte = track kind (= type-10 subtype); high bits flags (`0x8000` in 905 of the 999 stock `.anm` tracks of each of kinds 1, 2, 4; none in stock `.dat` tracks except `0x0200` in 11) | Confirmed (low byte) |
| 18 | 2 | u16 | key count `c` | Confirmed |
| 20 | … | keys | per kind, below | |

| Kind | Key | Size rule | Evidence |
|------|-----|-----------|----------|
| 1 position | `f32 time, f32[3] position` | n = 20 + 16c | 1407/1407 stock; times strictly increasing in all |
| 2 rotation | `f32 time, f32[4] quaternion` | n = 20 + 20c | 1498/1498 stock; all quaternions unit length (1e-3) |
| 4 transform | `c = 0`; 18 × f32: 12 floats (zero in samples, Unknown), then translation f32[3] + rotation f32[3] (radians, like a node) | n = 92 | 1508/1508 stock |
| 0 scalar | kind word `0x0200`; `c × (f32 time, f32 value)` | n = 20 + 8c | 17/17 (stock 5, OAE 7, GWX 5); empty-name sub-0 controllers in `.dat`, targeting light nodes; animated quantity Unknown (controller reader, 2026-12-11) |
| 5 vertex morph | `c × (f32 time, u16 frame index)`, then `u32 F` (frames), `u32 V` (vertices), then `F ×` (8-byte frame header + `V × u16` packed per-vertex data) | n = 20 + 6c + 8 + F(8 + 2V) | 475/486 stock (11 `.anm` tracks differ) |

Time values look like seconds (sampled tracks use steps such as 0.08). Quaternion component order is Unknown.

## Controller classes in `.anm`

The only named class in `.anm` is `AnimationObject` (stock 403 bodies, OAE 537, GWX 455; type-10 target 0); the track controllers have an empty class name and subtypes 1, 2, 4, 5 (stock 999/999/999/403). None of these bodies is a property tree (0 of 3803 stock `.anm` bodies), so the grammar and schemas in [controllers.md](controllers.md) do not apply; `AnimationObject` also occurs in `.dat` (stock 24). The other non-tree bodies, `LipsSyncMng` (lip-sync keys, layout in controllers.md) and `StateMachineClass`, occur only in `.dat`/`.sim`.

## Stock vs OAE vs GWX
Same layouts. OAE also has **named** track controllers (`PositionKeyFrames`,
`RotationKeyFrames`, `KeyFrameAnimStartParams`, subtypes 1/2/4) with ordinary track bodies,
so a reader picks the track layout by subtype when the body is not a property tree. OAE
track totals including them: position 1704, rotation 1769, transform 1876, morph 814
(controller reader, 2026-12-11). OAE has 3 `.anm` with signature variant 2 and a few tracks with
non-increasing times (OAE 4 position, 2 rotation).

## Open questions
- The first 12 floats of transform tracks; flag bits in the kind word.
- Packed u16 morph data and the 8-byte frame header (quantised deltas with scale?).
- The 11 morph tracks that do not fit the size rule.
- What the kind-0 scalar tracks on light nodes animate (intensity, range?).
- How `.anm` files are bound to models (node names match; the selecting config is elsewhere).
