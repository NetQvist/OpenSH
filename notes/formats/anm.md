# .anm — keyframe and vertex-morph animations (also inside some .dat)

| | |
|-|-|
| **Status** | Container Confirmed; track layouts Confirmed (sizes) / Likely (meaning) |
| **Provenance** | Byte inspection of every `.anm` in `assets/{stock,oae,gwx}/data` and of the animation records inside `.dat` files (2026-12-11); quaternion, pivot and node-name rules from comparing the decoded tracks with the nodes they drive (OpenSH reader, 2026-12-11). |
| **Files** | `.anm` stock 18 / OAE 28 / GWX 30. The same track records occur in `.dat` files (stock: 1407 position, 1498 rotation, 1508 transform, 486 morph tracks over `.anm` + `.dat`). |
| **OpenSH parser** | `opensh-formats::container` (framing), `opensh-formats::scene` (records), `opensh-formats::controllers` (typed `AnimationObject` and track bodies); consumer `opensh-assets::anim` (clips in the engine frame, sampling, binding to model nodes, poses; `documentation/rendering/animation.md`); real-data test `opensh-assets/tests/it/real_anim.rs` (see "OpenSH reader check") |

Container and the type-10/type-6 controller pair: see [dat/README.md](dat/README.md). `.anm` files use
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
| 16 | 2 | u16 | low byte = track kind (= type-10 subtype); high byte flags (`0x8000` in 905 of the 999 stock `.anm` tracks of each of kinds 1, 2, 4; none in stock `.dat` tracks except `0x0200` in 11). Flag byte: low bits the curve (0 linear, 1 step, 2 Bezier), bit 7 (`0x80`) "start from the current pose" (key 0 replaced by the node's pose when the clip starts); OpenSH plays them so (`opensh-assets::anim::TrackFlags`) | Confirmed (low byte); Likely (flag meanings) |
| 18 | 2 | u16 | key count `c` | Confirmed |
| 20 | … | keys | per kind, below | |

| Kind | Key | Size rule | Evidence |
|------|-----|-----------|----------|
| 1 position | `f32 time, f32[3] position` | n = 20 + 16c | 1407/1407 stock; times strictly increasing in all |
| 2 rotation | `f32 time, f32[4] quaternion` | n = 20 + 20c | 1498/1498 stock; all quaternions unit length (1e-3) |
| 4 transform | `c = 0`; 18 × f32: node pivot `p` f32[3] + pivot angles `pr` f32[3], parent term `q` f32[3] + `qr` f32[3] (see "Pivots"), then rest translation f32[3] + rotation f32[3] (radians, like a node) | n = 92 | 1508/1508 stock |
| 0 scalar | kind word `0x0200` (Bezier); `c × (f32 time, f32 value)` | n = 20 + 8c | 17/17 (stock 5, OAE 7, GWX 5); empty-name sub-0 controllers in `.dat`, targeting light nodes, all in `data/Library` files: 5 in the materials library in every set (the lightning lights and one more), 1 in OAE's buoy-light library (21 keys); animated quantity Unknown (controller reader, 2026-12-11; files, 2026-12-20) |
| 5 vertex morph | `c × (f32 time, u16 frame index)`, then `u32 F` (frames), `u32 V` (vertices), then `F ×` (8-byte frame header + `V × u16` packed per-vertex data) | n = 20 + 6c + 8 + F(8 + 2V) | 475/486 stock (11 `.anm` tracks differ) |

Time values look like seconds (sampled tracks use steps such as 0.08; the gun clips below span
2 s and map a 0–360° bearing or an elevation range onto that span). Every position, rotation and
morph track of all three sets starts at time 0 (OpenSH reader check).

### Quaternions (Likely, 2026-12-11)
Kind-2 keys are `(x, y, z, w)` with the identity `(0, 0, 0, 1)` (the rest key of untouched nodes),
and they are the **conjugate** of the node rotation matrix: with `M(q)` the usual right-handed
rotation of a unit quaternion, `original_rotation(r) = M(conj q)` for a node's Euler angles `r`
(`dat/README.md`). Evidence: a single-axis rest angle of −10° about x (rotation `(−0.1745, 0, 0)`) comes
with the key `(−0.0872, 0, 0, 0.9962)`; over all stock tracks the first rotation key equals the
transform track's rest angles under this rule in 855 of 1036 tracks (the others are crew
animations that start away from the rest pose). Engine conversion: `(x, y, −z, w)`
(`opensh-assets::frame::rotation_key`).

### Pivots: the first twelve floats of a transform track (Likely, 2026-12-11)
With `T(v)` a translation, `R(a)` the node rotation of Euler angles `a`, `t`/`r` the track's rest
translation/rotation and `p, pr, q, qr` the four leading float triples, the node's stored local
transform (as in `dat/README.md`) equals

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

### Vertex morph data: crew body (Likely, 2026-12-12)

Read on the crew body (`data/Crew/Body/Body01`, 932 positions) and the station clips that
drive it (one morph track per clip on the node `Body01`; the other tracks of a clip move the
head, headgear and binocular sockets):

- `V` = 3 × the mesh's position count (2796): three u16 per vertex, in the order of the mesh's
  positions.
- Frame header: f32 `scale`, f32 `offset`.
- Vertex i of a frame = (x, y, z) read as **i16** × `scale` + `offset`: absolute positions in
  the morphed node's own frame (the same frame as the mesh), not deltas. The offset (about
  0.0007–0.0015 on the body, sub-millimetre) is Likely from the face clips, where frame 0
  equals the stored face to 2.3e-7 only with it (2026-12-12).
- Evidence: decoded frames of five clips (two interior stations, the lookout, the UZO officer,
  a gun crew clip) span 0.9–2.2 m like a standing or bent man; the mean relative change of
  edge lengths against the rest mesh is 0.05–0.10, against about 16 when the vertex order is
  shuffled. Key frame indices step through the frames at the key times.
- Head morph tracks (faces): the masked layout below.
- The crew clips' transform tracks (head, headgear and binocular sockets) store the clip's
  **first pose** as their rest values, not the body's stored socket transforms (the body
  file's sockets are its T-pose): e.g. a planesman's head socket rests 0.4 m lower in the
  clip than in the body file, where the morphed neck is. So the pivot rule of "Pivots" does
  not hold between a crew clip and the body; OpenSH applies the clips without a rest
  correction (Confirmed by the head meeting the morphed neck in every interior station).

### Vertex morph data: masked frames (Confirmed 11/11 in every set, 2026-12-12)

The 11 morph tracks per set that do not fit the size rule (8 face clips and 3 gun-crew clips)
store only the coordinates that move:

- Body: u32 `F` (frames), u32 `V` (stored values per frame), then `F` × (f32 `scale`,
  f32 `offset`, `V` × i16), then a bit mask of ⌈3N / 8⌉ bytes (N = the mesh's position count;
  bits LSB first, one per coordinate x, y, z of each position in mesh order) with exactly `V`
  bits set. Face clips: N = 438, mask 165 bytes, 1314 coordinates; gun-crew clips: N = 932,
  mask 350 bytes.
- A set bit takes the frame's next value (i16 × `scale` + `offset`); a clear bit keeps the
  stored mesh's coordinate.
- Evidence: the mask's set-bit count equals `V` in all 11 tracks of all three sets and the body
  length is exact; the decoded faces stay within millimetres to centimetres of the stored head,
  moving only at the eyes (expressions) and the mouth (speech sets).

### Face clips (`OFF_Face01.anm`, 2026-12-12)

Eight clips on the head node (`<prefix>_Head01<OFF_Face01>`; the eyes are separate nodes):

| Clips | Frames | Reading |
|-------|--------|---------|
| `ExpressionNormal`, `…Angry`, `…Scared`, `…Happy` | 2 | frame 0 = the expression with open eyes, frame 1 = the same with closed eyes (moves only vertices at eye height; a blink pose, Likely) |
| `SpeechNormal`, `…Happy`, `…Angry`, `…Scared` | 8 | 9 keys 0.04 s apart; key s shows frame s − 1 (key 0 = frame 0); frames 0 and 7 are the rest mouth: mouth shape s of the lip-sync tables is key s (shape 8 = closed; Likely) |

The head file's `FacialExpression` controller names the expression clips and the blink timing
(`LowTime`, `HighTime` between blinks, `SpeedDown`, `StayDown`, `SpeedUp`; stock 0.5, 6, 0.08,
0.04, 0.08 s) and `LipsSync` the speech sets (`MorphSetNames`). Same in OAE and GWX.

### Tracks on nodes (Confirmed for the tube doors, 2026-12-13)
Some transform tracks (kind 4) target a scene node directly and no `AnimationObject` binds
them: their position and rotation key tracks (kinds 1 and 2) target the transform track as
usual. The boats' torpedo-tube doors move this way ([dat/README.md](dat/README.md), "Torpedo-tube
doors"); the clip is the tracks' own time span (5.0 s on every boat). These are among the
"not referenced by any binding" tracks of the reader check below.

## Controller classes in `.anm`

The only named class in `.anm` is `AnimationObject` (stock 403 bodies, OAE 537, GWX 455; type-10 target 0); the track controllers have an empty class name and subtypes 1, 2, 4, 5 (stock 999/999/999/403). None of these bodies is a property tree (0 of 3803 stock `.anm` bodies), so the grammar and schemas in [controllers/README.md](controllers/README.md) do not apply; `AnimationObject` also occurs in `.dat` (stock 24). The other non-tree bodies, `LipsSyncMng` (lip-sync keys, layout in controllers/README.md) and `StateMachineClass`, occur only in `.dat`/`.sim`.

## What drives which clip (2026-12-11)

| Source | Clips (stock / OAE / GWX) | Driven nodes | Played by |
|--------|---------------------------|--------------|-----------|
| `data/Animations/*.anm` | 403 / 537 / 455 | crew characters' bones/nodes (names resolve in character models elsewhere) | state machines and crew logic (Unknown); also `ExtAnimCtl` names such as `POS_…` on crew-position dummies (`DMY_Soclu…`) of guns |
| Submarine gun library `.dat` (stock: 9 clips) | 9 / 9 / 7 (+ mod gun libraries) | gun parts: traverse (`…_oriz`), elevation (`…_vert`, `…_H`), hand wheels | an `ExtAnimCtl` on the gun root or an intermediate dummy names the clip; its `MinValue..MaxValue` (elevation degrees, or 0..360 bearing) maps linearly onto the clip time (Likely: the elevation clips' rest key sits at `MinValue` degrees and the last key at `MaxValue`) |
| Gun-crew library `.dat` (15 clips) | 15 / 15 (+15) / 15 (+15) | crew figures at ship guns (one transform + one morph track each) | `ExtAnimCtl` on `Dummy01_P_…` nodes of the ship gun library; `MngExtAnim` lists the clips per gun (`AnimGroup`, `AnimList`). The gun library file places the crew figures on its crew dummies (`DMY_Soclu…` / `Dummy01_P_…`): a figure follows its dummy in the gun's subtree, so it trains and elevates with the mount (OpenSH builds them in with `opensh_assets::morph::gun_crews`; `documentation/rendering/animation.md`) |
| GWX: a second submarine gun library, hidden-gun doors, a deck-gun library, a turret counter-rotation | 7 + 2 + 2 + 1 | gun parts, doors | `ExtAnimCtl` |

Assembled units (OpenSH reader, all units of `data/Sea` and `data/Submarine`, no date filter): stock
7 of 64 units carry bound clips (18 bindings: the 20 mm twin and quad flak mounts' elevation and
traverse); OAE 9 of 222 (21, adds the 37 mm and 88 mm deck-gun clips); GWX 7 of 209 (17, adds a deck-gun library with
20 and 8 driven nodes). With the 1941 date the stock Type VIIC binds the 88 mm deck gun's
`…_vert` (0–20°) and `…_oriz` (0–360°) clips and its 20 mm mount. No rudder, propeller or radar
clips exist; those move by code-driven controller classes (`AxisRotation`, `obj_Turret`, …).
Flags, sails and harbour figures wave by vertex morphs (below, "Mesh morphs in `.dat` files").

## Stock vs OAE vs GWX
Same layouts. OAE also has **named** track controllers (`PositionKeyFrames`,
`RotationKeyFrames`, `KeyFrameAnimStartParams`, subtypes 1/2/4) with ordinary track bodies,
so a reader picks the track layout by subtype when the body is not a property tree. OAE
track totals including them: position 1704, rotation 1769, transform 1876, morph 814
(controller reader, 2026-12-11). OAE has 3 `.anm` with signature variant 2 and a few tracks with
non-increasing times (OAE 4 position, 2 rotation).

## OpenSH reader check (2026-12-11)

`opensh-assets/tests/it/real_anim.rs` (`real_anim_*`) loads every clip of every `.anm`/`.dat` and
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
`AnimationObject`; of the rest, the morph tracks target a mesh record (next section). All
samples are finite; at time 0 every bound unit clip reproduces the rest pose except 2 GWX bindings
(one submarine's deck-gun clips). One interior `.dat` file in OAE and in GWX is empty and does not parse.

`opensh_assets::anim::node_tracks_from_scene` reads such tracks (named after their node);
the tube doors' check is `real_doors` (every tube of every boat in the three sets).

## Mesh morphs in `.dat` files (Confirmed in all three sets, 2026-12-14)

Source: the bytes, through `opensh-inspect morphs` (every morph track of every `.anm`/`.dat`
with its target, keys and frame size) and `real_morph` (`opensh-assets/tests/it/real_morph.rs`).

| | stock | OAE | GWX |
|-|------:|----:|----:|
| morph tracks bound by an `AnimationObject` (clips) | 418 | 505 | 434 |
| morph tracks whose controller target is a **mesh record** | 68 | 309 | 78 |
| `MeshAnimation` controller nodes | 84 | 379 | 279 |

- A morph track outside a clip names a mesh record (by id) as its controller target, not a
  node; the nodes showing that mesh carry a `MeshAnimation` controller (no properties) on
  their node. Every such track (68/68, 309/309, 78/78) uses the dense layout above with V =
  3 × the mesh's stored positions: absolute positions in the mesh's own frame per frame, not
  deltas, in the order of the mesh record's positions. The first frame equals the stored
  mesh within 1 cm in stock 58/58 parts, OAE 207/284, GWX 106/215; the rest start in a
  different shape (the stored mesh is then a separate rest shape).
- Users: the nation flags of the ship flag library (stock: 40 flag nodes sharing 10 meshes
  of 70 positions, 25 frames over 2.125 s; GWX: one 3362-position mesh shared by about 90
  flags, 331 frames at 125 frames/s), the boats' pennants on OAE conning towers (494
  positions, 100 frames at 0.08 s), sails (GWX, 1350 positions, 25 frames over 8 s), harbour
  figures (workers, a band, people waving, a motorcycle, a seagull of 64 positions and 36
  frames over 1.17 s), oarsmen and gun crews of the ship libraries. Rates: stock mostly 11
  frames/s, GWX mostly 25 frames/s. No key time is negative and every track starts at 0.
- `SynchroMesh` (no properties; read 2026-12-14): the other controller on nodes whose own
  track targets their mesh, in the library figures' files (harbour workers, the girls, the
  guard, the fisherman, the motorcycle, the oarsmen, GWX's sails, the packs' lifeboat crews
  `SitWave1`, `SitWave2`, `CryBaby1`). In `fetele.dat` five girls carry `SynchroMesh` and one
  `MeshAnimation`, each with its own track. Counting both classes, the model folders hold
  112 / 408 / 327 morphing parts (stock / OAE / GWX), 95 / 323 / 272 with their file's own
  track (`MeshAnimation` alone: 73 / 58, 367 / 284, 268 / 215). Same dense layout.
- `MeshAnimation` nodes without a track in their file: the packs' tower gun-crew nodes
  (`_P_20mmGB_CT…`, `<P_20mmGB_CT…>`: OAE 10, GWX 17 figures in the towers `Turm2B_1`,
  `Turm7c_5..7`, `Turm9_1`, `Turm9c_4`, which only the packs' AI boats IIB, VIIC/41 and IXB
  link, by `.eqp` loadouts "Crew on Deck" and "Uflak" or in their base set) and the figures of the deck-crew library
  below; their morphs come from clips. The tower figures' 440-position mesh is the crew
  library's 20 mm crewman (`<P_20mmGB_AXA>` under the root `DMY_20mmGB` of
  `Weapon_CREW.dat`, all three sets), whose clip `P_20mmGB` (29 keys over 4 s, a dense
  morph of that node) the guns library's `ExtAnimCtl` names with −5..75 (the gun's
  elevation); the clip's frames fit the tower figures (within 0.5 m of their stored shape at
  0°; OpenSH reader `real_fittings_tower_crews`). That the tower figures play it is our
  reading of the names (Likely).
- The boats' raised flag (`FLG_Play` in the flag clip file; OAE and GWX) is a clip whose
  morph track names the flag node (`subs_flag` of the boat flag library): OAE 100 keys at
  0.0625 s (6.19 s) on 882 positions, GWX 419 keys at 0.02 s (8.36 s) on 3362 positions.
  Its fitting plays it while the flag is up (`documentation/simulation/fittings.md`).
- OAE deck crew (the crew library `Ani _Crew`): figures `COD_OF_01…03` and `COD_CR_01…06`,
  each a `Body02` (1302 positions, a `MeshAnimation` node), a head and headgear, and a
  state graph `CoD_OF_n` / `CoD_CR_n` (`StateMachineCtl`). Their clips (`cod_idle_01…04`,
  `cod_wi_01…05` in the crew clip file) are crew clips: a dense `Body02` morph (3906 values)
  plus tracks of the head and headgear dummies. The graphs (strings of the graph file):
  Start → `Stalker_Idle`; there `random 0.25` (the `CR` graphs 0.5) plays a pause and a
  wave, else `true` loops `cod_idle_01`; the orders ahead slow / one third go to waving,
  collisions, hits, depth orders, manning guns, silent running, faster telegraphs and the
  officer's manoeuvre end to finishing. GWX's deck crew (`CREW_TYPE…`) have only up/down
  position jumps on static figures: no morph, nothing idle.

## Open questions
- Whether `qr` (the parent pivot angles) precede or follow `T(q)`; how the step curve acts on
  vector tracks (OpenSH holds the earlier key; no data track uses it).
- What picks the face's speech set (mood) and expression in the game beyond the state
  graphs' `FacialChangeSet` / `LipsChangeSet` actions.
- What the kind-0 scalar tracks on light nodes animate (intensity, range?).
- How `.anm` files are bound to models beyond node names (OpenSH binds the crew clips named
  by the station graphs to the assembled figure by node name).
- Whether the clip time of an `ExtAnimCtl` clip is exactly linear in its value (Likely).
