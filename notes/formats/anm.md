# .anm — keyframe and vertex-morph animations (also inside some .dat)

| | |
|-|-|
| **Status** | Container Confirmed; track layouts Confirmed (sizes) / Likely (meaning) |
| **Provenance** | Byte inspection of every `.anm` in `assets/{stock,oae,gwx}/data` and of the animation records inside `.dat` files (2026-12-11); quaternion, pivot and node-name rules from comparing the decoded tracks with the nodes they drive (OpenSH reader, 2026-12-11). |
| **Files** | `.anm` stock 18 / OAE 28 / GWX 30. The same track records occur in `.dat` files (stock: 1407 position, 1498 rotation, 1508 transform, 486 morph tracks over `.anm` + `.dat`). |
| **OpenSH parser** | `opensh-formats::container` (framing), `opensh-formats::scene` (records), `opensh-formats::controllers` (typed `AnimationObject` and track bodies); consumer `opensh-assets::anim` (clips in the engine frame, sampling, binding to model nodes, poses; `documentation/animation.md`); real-data test `opensh-assets/tests/real_anim.rs` (see "OpenSH reader check") |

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
| 4 transform | `c = 0`; 18 × f32: node pivot `p` f32[3] + pivot angles `pr` f32[3], parent term `q` f32[3] + `qr` f32[3] (see "Pivots"), then rest translation f32[3] + rotation f32[3] (radians, like a node) | n = 92 | 1508/1508 stock |
| 0 scalar | kind word `0x0200`; `c × (f32 time, f32 value)` | n = 20 + 8c | 17/17 (stock 5, OAE 7, GWX 5); empty-name sub-0 controllers in `.dat`, targeting light nodes; animated quantity Unknown (controller reader, 2026-12-11) |
| 5 vertex morph | `c × (f32 time, u16 frame index)`, then `u32 F` (frames), `u32 V` (vertices), then `F ×` (8-byte frame header + `V × u16` packed per-vertex data) | n = 20 + 6c + 8 + F(8 + 2V) | 475/486 stock (11 `.anm` tracks differ) |

Time values look like seconds (sampled tracks use steps such as 0.08; the gun clips below span
2 s and map a 0–360° bearing or an elevation range onto that span). Every position, rotation and
morph track of all three sets starts at time 0 (OpenSH reader check).

### Quaternions (Likely, 2026-12-11)
Kind-2 keys are `(x, y, z, w)` with the identity `(0, 0, 0, 1)` (the rest key of untouched nodes),
and they are the **conjugate** of the node rotation matrix: with `M(q)` the usual right-handed
rotation of a unit quaternion, `original_rotation(r) = M(conj q)` for a node's Euler angles `r`
(`dat.md`). Evidence: a single-axis rest angle of −10° about x (rotation `(−0.1745, 0, 0)`) comes
with the key `(−0.0872, 0, 0, 0.9962)`; over all stock tracks the first rotation key equals the
transform track's rest angles under this rule in 855 of 1036 tracks (the others are crew
animations that start away from the rest pose). Engine conversion: `(x, y, −z, w)`
(`opensh-assets::frame::rotation_key`).

### Pivots: the first twelve floats of a transform track (Likely, 2026-12-11)
With `T(v)` a translation, `R(a)` the node rotation of Euler angles `a`, `t`/`r` the track's rest
translation/rotation and `p, pr, q, qr` the four leading float triples, the node's stored local
transform (as in `dat.md`) equals

```
T(q) · R(qr) · T(t) · R(r) · T(p) · R(pr)
```

for every stock track whose node is in the same file (39/39; OAE 37/39, GWX 67/69, the misses are
mod nodes edited after export). `p, pr` is the node's own pivot (it moves the mesh relative to the
animated frame), and `q` is the negated pivot of the parent node's track (seen in the 20 mm twin
mount: a child's `q` equals minus its parent's `p`), so the animated transform runs in pivot
space. `qr` is zero in every bound track of all three sets (`pr` is non-zero in 3 / 11 / 11), so
whether `R(qr)` comes before or after `T(q)` is not determined. Animation replaces `T(t) · R(r)` with the sampled position/rotation;
missing key tracks keep the rest values.

### Node names of animated nodes (Confirmed in stock, 2026-12-11)
Nodes that a clip drives are named with the binding name in angle brackets, sometimes with a
trailing blank or a variant suffix after the bracket (`<Body>`, `<Body> `, `<Body>105`,
`<Body>105_DM` for a gun variant and its damage model); the `AnimationObject` lists the bare name.
Matching the text inside the brackets (case-insensitive) finds every stock `.dat` binding in its
own file.

## Controller classes in `.anm`

The only named class in `.anm` is `AnimationObject` (stock 403 bodies, OAE 537, GWX 455; type-10 target 0); the track controllers have an empty class name and subtypes 1, 2, 4, 5 (stock 999/999/999/403). None of these bodies is a property tree (0 of 3803 stock `.anm` bodies), so the grammar and schemas in [controllers.md](controllers.md) do not apply; `AnimationObject` also occurs in `.dat` (stock 24). The other non-tree bodies, `LipsSyncMng` (lip-sync keys, layout in controllers.md) and `StateMachineClass`, occur only in `.dat`/`.sim`.

## What drives which clip (2026-12-11)

| Source | Clips (stock / OAE / GWX) | Driven nodes | Played by |
|--------|---------------------------|--------------|-----------|
| `data/Animations/*.anm` | 403 / 537 / 455 | crew characters' bones/nodes (names resolve in character models elsewhere) | state machines and crew logic (Unknown); also `ExtAnimCtl` names such as `POS_…` on crew-position dummies (`DMY_Soclu…`) of guns |
| Submarine gun library `.dat` (stock: 9 clips) | 9 / 9 / 7 (+ mod gun libraries) | gun parts: traverse (`…_oriz`), elevation (`…_vert`, `…_H`), hand wheels | an `ExtAnimCtl` on the gun root or an intermediate dummy names the clip; its `MinValue..MaxValue` (elevation degrees, or 0..360 bearing) maps linearly onto the clip time (Likely: the elevation clips' rest key sits at `MinValue` degrees and the last key at `MaxValue`) |
| Gun-crew library `.dat` (15 clips) | 15 / 15 (+15) / 15 (+15) | crew figures at ship guns (one transform + one morph track each) | `ExtAnimCtl` on `Dummy01_P_…` nodes of the ship gun library; `MngExtAnim` lists the clips per gun (`AnimGroup`, `AnimList`). How the crew figures are attached is Unknown |
| GWX: a second submarine gun library, hidden-gun doors, a deck-gun library, a turret counter-rotation | 7 + 2 + 2 + 1 | gun parts, doors | `ExtAnimCtl` |

Assembled units (OpenSH reader, all units of `data/Sea` and `data/Submarine`, no date filter): stock
7 of 64 units carry bound clips (18 bindings: the 20 mm twin and quad flak mounts' elevation and
traverse); OAE 9 of 222 (21, adds the 37 mm and 88 mm deck-gun clips); GWX 7 of 209 (17, adds a deck-gun library with
20 and 8 driven nodes). With the 1941 date the stock Type VIIC binds the 88 mm deck gun's
`…_vert` (0–20°) and `…_oriz` (0–360°) clips and its 20 mm mount. No rudder, propeller, radar or
flag clips exist; those move by code-driven controller classes (`AxisRotation`, `obj_Turret`, …).

## Stock vs OAE vs GWX
Same layouts. OAE also has **named** track controllers (`PositionKeyFrames`,
`RotationKeyFrames`, `KeyFrameAnimStartParams`, subtypes 1/2/4) with ordinary track bodies,
so a reader picks the track layout by subtype when the body is not a property tree. OAE
track totals including them: position 1704, rotation 1769, transform 1876, morph 814
(controller reader, 2026-12-11). OAE has 3 `.anm` with signature variant 2 and a few tracks with
non-increasing times (OAE 4 position, 2 rotation).

## OpenSH reader check (2026-12-11)

`opensh-assets/tests/real_anim.rs` (`real_anim_*`) loads every clip of every `.anm`/`.dat` and
samples it; it binds the clips of every unit:

| | stock | OAE | GWX |
|-|------:|----:|----:|
| files with clips | 20 | 31 | 37 |
| clips (`AnimationObject`) | 427 | 576 | 504 |
| node tracks (bound transform tracks) | 1038 | 1262 | 1144 |
| morph tracks (bound) / not following the size rule | 418 / 11 | 490 / 11 | 419 / 11 |
| bindings without a usable track | 0 | 30 | 54 |
| position / rotation keys | 21446 / 21539 | 23710 / 23570 | 21626 / 22494 |
| first position key = rest translation | 821 / 1019 | 975 / 1219 | 856 / 1059 |
| first rotation key = rest angles | 855 / 1036 | 960 / 1165 | 922 / 1108 |
| pivot rule reproduces the same-file node | 39 / 39 | 37 / 39 | 67 / 69 |
| longest clip | 12 s | 603 s | 300 s |

Fewer node/morph tracks than track controllers (stock 1508 transform, 486 morph) are bound by an
`AnimationObject`; the rest are not referenced by any binding (not investigated further). All
samples are finite; at time 0 every bound unit clip reproduces the rest pose except 2 GWX bindings
(one submarine's deck-gun clips). One interior `.dat` file in OAE and in GWX is empty and does not parse.

## Open questions
- Flag bits in the kind word; whether `qr` (the parent pivot angles) precede or follow `T(q)`.
- Packed u16 morph data and the 8-byte frame header (quantised deltas with scale?).
- The 11 morph tracks that do not fit the size rule.
- What the kind-0 scalar tracks on light nodes animate (intensity, range?).
- How `.anm` files are bound to models (node names match; the selecting config is elsewhere):
  crew clips need the character models, which no unit mounts.
- Whether the clip time of an `ExtAnimCtl` clip is exactly linear in its value (Likely).
