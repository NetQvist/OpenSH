# .val — visual effects attached to a model's nodes (wake, spray, damage)

| | |
|-|-|
| **Status** | Container Confirmed; every property tree parses with the schemas below (stock 100%); property meanings Likely or Unknown as stated |
| **Provenance** | Byte inspection of every `.val` in `assets/{stock,oae,gwx}/data` (2026-12-11), cross-checked against the paired `.dat` files. |
| **Files** | stock 70 / OAE 238 / GWX 221 |
| **OpenSH parser** | `opensh-formats::container` (framing) and `opensh-formats::scene` (records; controller bodies kept raw) |

Container, controller records and property-tree encoding: see [dat/README.md](dat/README.md).

## Layout

Signature, header, begin marker, controller pairs (10 + 6), end marker (+ type 31 in mods). Same-name `.dat` pairing and node targets: stock 70/70. All 1149 stock bodies (3802 GWX, 4159 OAE) parse with the schemas below. In stock each wake/spray node carries the same five-class bundle: `VisibleUnderWater`, `FastGenHeightControl`, `FastGenSpeedControl`, `Float`, `FastParticleGenerator` (196-197 each), plus `ShipWake` (97) and `VisualDamage` (70) on hulls; `MeshAnimation` once. `VisibleUnderWater` and `WaterInteraction` are `.dat`-home classes, described in controllers/README.md.

Property-tree grammar, leaf encodings and the cross-extension class catalogue: [controllers/overview.md](controllers/overview.md).

## Controller classes and schemas

Counts are type-6 bodies. Type column: `f32`, `i32`, `bool` (1 byte), `id (8)` (object id link), `string` (NUL-terminated), `char[N]` (fixed buffer), `rgba` (u32 `0xRRGGBBAA`), `list<..>` (array of fixed-size elements), `array`/`struct` (nested). `(a/b)` after a value = present in a of b parent instances. Ranges are over all three sets.

#### `FastGenHeightControl`

`Min`, `Max` (height range -3..24). One per spray/wake node, always next to `FastGenSpeedControl`, `Float`, `VisibleUnderWater`, `FastParticleGenerator` (196 stock `.val` each); purpose Likely: height window in which the generator is active.

1558 bodies.

| Property | Type | Values |
|---|---|---|
| `Min` | f32 | -3..0.001 |
| `Max` | f32 | -0.29..24 |

#### `FastGenSpeedControl`

`Min`, `Max` (speed window) and `MinParameters` (scale factors `VelocityScale`, `WeightScale`, `SizeScale`, `OpacityScale`, `LifeScale`, `DensityScale`, wind vectors `LocalWind`, `LocalWind2`); Likely the generator parameters at minimum speed.

1557 bodies.

| Property | Type | Values |
|---|---|---|
| `Min` | f32 | -0.15..0.3 |
| `Max` | f32 | 0..4 |
| `MinParameters` | struct |  |
| `MinParameters.VelocityScale` | f32 | 0..1.5 |
| `MinParameters.WeightScale` | f32 | 0..10 |
| `MinParameters.SizeScale` | f32 | 0..1 |
| `MinParameters.OpacityScale` | f32 | 0..4 |
| `MinParameters.LifeScale` | f32 | 0..3 |
| `MinParameters.DensityScale` | f32 | 0..1 |
| `MinParameters.LocalWind` | f32[3] | -0.1..0.1; -0.3,0,0.3; -0.5..0 |
| `MinParameters.LocalWind2` | f32[3] | -0.1..0.1; 0,0.3,3; -0.5..0 |

#### `FastParticleGenerator`

Compact particle emitter; same global fields as `ParticleGenerator` (see controllers/dat-effects.md). `BitmapParticles[].Material` resolves to a material record in 2135/2135; `Color` is a curve of 12-byte keys (time, rgba, opacity).

1860 bodies.

| Property | Type | Values |
|---|---|---|
| `IsDensityModifierActive` | bool | true 348 / 378 *(378/1860)* |
| `SphereRadius` | f32 | 0..3000 |
| `EmissionArea` | f32[2] | 0..360; 0..360 |
| `LifeTime` | f32 | 0..110 |
| `NoDeleteChildren` | bool | true 37 / 1860 |
| `RunMode` | i32 | 0,1,2 |
| `Transparent` | bool | true 1859 / 1860 |
| `DepthBias` | f32 | -20..1024 |
| `MaxParticleSize` | f32 | 0..1e+08 |
| `UseShipWakeColor` | bool | true 1755 / 1860 |
| `Wind` | struct |  |
| `Wind.LocalWind` | f32[3] | -0.6..0.6; -0.05..0.6; -2.5..0.3 |
| `Wind.GlobalWind` | f32[3] | -0.15..1.5; 0..0.25; -0.45..2 |
| `GlobalScale` | struct |  |
| `GlobalScale.LifeScale` | f32 | 0..2 |
| `GlobalScale.DensityScale` | f32 | 0..5 |
| `GlobalScale.VelocityScale` | f32 | 0..1.3 |
| `GlobalScale.WeightScale` | f32 | 0..2.5 |
| `GlobalScale.SizeScale` | f32 | 0..75 |
| `GlobalScale.OpacityScale` | f32 | 0..2 |
| `GlobalScale.Distance` | f32 | 0..10 *(270/1860)* |
| `GlobalScale.SpinScale` | f32 | 0,1 *(56/1860)* |
| `BitmapParticles` | array |  |
| `BitmapParticles[].Name` | char[16] | NUL-padded text; e.g. `black_smoke`, `cloud_puff`, `water_spurt` |
| `BitmapParticles[].Report` | bool | true 0 / 2135 |
| `BitmapParticles[].Blending` | i32 | 0,1 |
| `BitmapParticles[].DepthTest` | bool | true 2129 / 2135 |
| `BitmapParticles[].LocalMovement` | bool | true 1742 / 2135 |
| `BitmapParticles[].Material` | id (8) | link; zero in 0 of 2135 |
| `BitmapParticles[].MaxParticles` | i32 | 0..12000 |
| `BitmapParticles[].Life` | f32[2] | 0..2000; 0..25 |
| `BitmapParticles[].Creation` | struct |  |
| `BitmapParticles[].Creation.Rate` | f32 | 0..6000 |
| `BitmapParticles[].Creation.Variation` | f32 | 0..500 |
| `BitmapParticles[].Creation.OverLife` | list<8B: f32 f32> | 0..1; 0..2 |
| `BitmapParticles[].Size` | struct |  |
| `BitmapParticles[].Size.Size` | f32 | 0..3 |
| `BitmapParticles[].Size.Variation` | f32 | 0..1 |
| `BitmapParticles[].Size.OverLife` | list<8B: f32 f32> | 0..2; 0..32 |
| `BitmapParticles[].Velocity` | struct |  |
| `BitmapParticles[].Velocity.SpeedDirection` | f32[3] | -5..5; -0.05..1; -1..3 |
| `BitmapParticles[].Velocity.Velocity` | f32 | 0..5.5 |
| `BitmapParticles[].Velocity.Variation` | f32 | 0..0.7 |
| `BitmapParticles[].Velocity.OverLife` | list<8B: f32 f32> | 0..2; 0..6 |
| `BitmapParticles[].Weight` | struct |  |
| `BitmapParticles[].Weight.Weight` | f32 | -0.5..3 |
| `BitmapParticles[].Weight.Variation` | f32 | 0..1 |
| `BitmapParticles[].Weight.OverLife` | list<8B: f32 f32> | 0..1; -7..12 |
| `BitmapParticles[].Opacity` | struct |  |
| `BitmapParticles[].Opacity.Opacity` | f32 | 0..1.1 |
| `BitmapParticles[].Opacity.Variation` | f32 | 0..5 |
| `BitmapParticles[].Color` | list<12B: f32 rgba f32> | 0..1; 80808000,83838300,85858500; 0..12 |
| `BitmapParticles[].WindCoef` | f32 | 0..3 |
| `BitmapParticles[].InertiaCoef` | f32 | 0..1 |
| `BitmapParticles[].GlobalColorScale` | rgba | 00000000,3f000000,3f333333 |
| `NoActionMatureOutOfFrustum` | bool | true 12 / 270 *(270/1860)* |
| `GlobalScaleFar` | struct |  *(270/1860)* |
| `GlobalScaleFar.Distance` | f32 | 0..700 |
| `GlobalScaleFar.DensityScale` | f32 | 0..1 |
| `GlobalScaleFar.OpacityScale` | f32 | 0..2 |

#### `Float`

`FloatingHeight` (-0.11..0.2), `ShipFrontAngle` (45..110).

1570 bodies.

| Property | Type | Values |
|---|---|---|
| `FloatingHeight` | f32 | -0.11..0.2 |
| `ShipFrontAngle` | f32 | 0..110 |

#### `ShipWake`

Wake strip: `WakeTextureName`, `LayerAnimation` (list of foam `.tga`), `StartParameters.LeftVertex/RightVertex.StartPosition`, `Speed[]` (`ShipSpeed` 0..1.5 with per-layer texture speeds), layer sizes/speeds, `Height` fade, `GlobalTransparency`, `DisplayLayer1..4`, `TotalWakeTime`, `MaxWakeQuads`. 681 of 682 bodies share this set; one has a different property set.

682 bodies.

Examples (stock, 2026-12-12): the Type VIIC's strip lasts `TotalWakeTime` 30 s (20 quads,
start half width 0.9, 9 m in 10 m units), a destroyer's 60 s (30 quads, 2.1), a battleship's 120 s (40 quads,
3.5); all three name `foam01..12.tga` as `LayerAnimation` and `GlobalTransparency` 0.01 → 0.5
or 0.6. Reading (Likely, our note): the strip's life grows with the ship, so its length is
speed × time; the transparency pair is a speed ramp (stock: merchants 0.01 or 0.1 → 0.27,
warships 0.01 → 0.6, the boats and corvettes 0.01 → 0.5), read in 10 m/s ("Units and
height bands" below; an earlier reading as shares of the class's flank speed gave the
Type VIIC nearly the same 4.4 m/s, but a torpedo's 5 would be five times its top speed). The start half width grows with
the beam, about `0.182 beam^0.877` in data units (0.9 at 6.2 m, 2.1 at 11.3 m, 2.5 at
19.5 m, 4.2 at 37 m; ×10 m, "Units and height bands"). The wake texture `siaj_nave.tga` (128×512, alpha only): pointed at one end, full width
(about 0.75–0.85 of the image) from about 0.2 of its length, its alpha about 0.5 on average
to about 0.55 of the length, then fading to nothing by about 0.9 (decoded, 2026-12-14).
OpenSH use: the game reads the strip of each ship and boat class (`opensh_app::wake_strip`,
shared with the viewer) for its time, start width, opacity speeds and height band; the renderer's band
and trail widths, times and opacities follow them, and its strip time is fitted through
these times where a hull has no strip (`documentation/rendering/effects/wakes.md`, "Wakes"); the
viewer reads the controller (`opensh-viewer` `wake_data.rs`) and passes all the foam frames it names.
Each strip's `DisplayLayerN` and its `Speed[]` table (as the scroll's share against the
ship's speed) go with its wake to the renderer (`opensh_app::wake_strip::WakeData::strip_foam`;
`documentation/rendering/effects/wakes.md`, "Cut foam").

The Type VIIC's strip in full (stock): `MaxWakeQuads` 20, `FollowShipDistance` −3,
`FollowShipVTextureCoordinate` 0.3, start vertices at ±0.9 across and 4.6 along (data units, ×10 m),
`WakeTextureName` `siaj_submarin.tga` (128×512: a white plume on black, pointed at one end
and widening and fading along its length, the same image in colour and alpha), four layers of
the foam frames with `Layer1..4TextureSize` 2.0, 2.5, 1.5, 3.0, `Layer1..4Speed` 12, 9, 10, 11
and per-layer texture scroll speeds rising with `ShipSpeed` (0, 0.05, 1.5) to about
(±0.07…0.1, −0.13…−0.18) (the four layers' speed magnitudes summed: 0, 0.67 and 1 of the
top row's; read from the bytes, 2026-12-15, `real_wake_rules`), `Height` −0.45 … 0.15 (fade in 0.7, out 0.1). The foam frames
(`foam01..12`, 128² stock, 512² in the mods) are white foam with dark holes, alpha the same
as the grey. Reading (Likely, our note): the strip is a textured ribbon whose shape is the
wake texture (its pointed end at the hull, the hull covering the first 0.3 of it), filled
with up to four scrolling layers of the animated foam (`LayerNSpeed` frames per second); the
layer sizes are tilings in an unknown unit. The frames are an animation: in stock, the
grey of `foam01` and `foam02` correlates at 0.95 pixel by pixel, `foam01` and `foam03` at
0.72, `foam01` and `foam07` at 0.03 (computed from the decoded images, 2026-12-13): each
frame moves the pattern on a little, so crossfading neighbours plays smoothly. Mean grey
of `foam01` 0.62, standard deviation 0.23.

| Property | Type | Values |
|---|---|---|
| `UseDummyForwardDirection` | bool | true 681 / 681 *(681/682)* |
| `TotalWakeTime` | f32 | 0..400 *(681/682)* |
| `MaxWakeQuads` | i32 | 0..800 *(681/682)* |
| `FollowShipDistance` | f32 | -13..0.125 *(681/682)* |
| `FollowShipVTextureCoordinate` | f32 | 0..0.33 *(681/682)* |
| `StartParameters` | struct |  *(681/682)* |
| `StartParameters.LeftVertex` | struct |  |
| `StartParameters.LeftVertex.StartPosition` | f32[2] | -4.2..0; -2..20.3 |
| `StartParameters.RightVertex` | struct |  |
| `StartParameters.RightVertex.StartPosition` | f32[2] | 0..4.2; -2..20.3 |
| `Speed` | array |  *(681/682)* |
| `Speed[].ShipSpeed` | f32 | 0..1.5 |
| `Speed[].Layer1TextureSpeed` | f32[2] | -0.07..0; -0.15..0 |
| `Speed[].Layer2TextureSpeed` | f32[2] | 0..0.1; -0.18..0 |
| `Speed[].Layer3TextureSpeed` | f32[2] | 0..0.07; -0.16..0 |
| `Speed[].Layer4TextureSpeed` | f32[2] | -0.1..0; -0.13..0 |
| `WakeTextureName` | string | e.g. `siaj_nave.tga`, `siaj.tga`, `siaj_submarin.tga` |
| `Layer1TextureSize` | f32 | 0..2.5 *(681/682)* |
| `Layer2TextureSize` | f32 | 0..3 *(681/682)* |
| `Layer3TextureSize` | f32 | 0..10 *(681/682)* |
| `Layer4TextureSize` | f32 | 0..10 *(681/682)* |
| `Height` | struct |  *(681/682)* |
| `Height.MinHeight` | f32 | -1..0.3 |
| `Height.MaxHeight` | f32 | 0..10 |
| `Height.FadeInSpeed` | f32 | 0..0.9 |
| `Height.FadeOutSpeed` | f32 | 0..0.8 |
| `GlobalTransparency` | struct |  *(681/682)* |
| `GlobalTransparency.MinOpacitySpeed` | f32 | 0..0.4 |
| `GlobalTransparency.FullOpacitySpeed` | f32 | 0..7 |
| `LayerAnimation` | list of strings | e.g. `foam01.tga`, `foam02.tga`, `foam03.tga` *(681/682)* |
| `Layer1Speed` | f32 | 0..12 *(681/682)* |
| `Layer2Speed` | f32 | 0..9 *(681/682)* |
| `Layer3Speed` | f32 | 0..25 *(681/682)* |
| `Layer4Speed` | f32 | 0..11 *(681/682)* |
| `DisplayLayer1` | bool | true 681 / 681 *(681/682)* |
| `DisplayLayer2` | bool | true 681 / 681 *(681/682)* |
| `DisplayLayer3` | bool | true 540 / 681 *(681/682)* |
| `DisplayLayer4` | bool | true 540 / 681 *(681/682)* |
| `StartOffset` | f32 | -0.9,0 *(1/682)* |
| `Length` | f32 | 0,10 *(1/682)* |
| `FixedLength` | f32 | 0,0.1 *(1/682)* |
| `FrontWidth` | f32 | 0,0.1 *(1/682)* |
| `ApertureAngle` | f32 | 0,1 *(1/682)* |
| `MaxAltitude` | f32 | 0,0.2 *(1/682)* |
| `MinAltitude` | f32 | -1.5,0 *(1/682)* |
| `UseRootAltitude` | bool | true 1 / 1 *(1/682)* |
| `MaxOpacitySpeed` | f32 | 0,15 *(1/682)* |
| `TextureName` | bool | true 0 / 11 *(11/682)* |

Strips per unit and their nodes (read from the bytes with the same-name `.dat` and, for a
boat, the conning tower its `.eqp` mounts from `data/Objects`, all three sets, 2026-12-14;
`opensh_app::wake_strip::read_unit`, real-data group `real_wake_rules`): every strip's node
lies at the waterline of the assembled model (within 0.1 m). A ship has one strip on its
hull. A boat has its hull's (stock Type VIIC `NSS_Uboat7c_ShipWake`: 30 s, ±0.9, `Height`
−0.45 … 0.15, fade 0.7 / 0.1, `siaj_submarin.tga`, layers 12, 9, 10, 11 frames a second)
and three more in its tower's `.val` (`Turm7c_1_hd` … `_4_hd`; the XXI in its own file): the
tower's (`Turm7c_n_ShipWake`: 10 s, 20 quads, ±0.6 at 0.5, `Height` 0.19 … 0.56 or 0.6,
fade 0.9 / 0.1, `siaj.tga`, layers 10, 7, 8, 9 frames a second, sizes 2.0, 2.5, 1.5, 3.0) and
one on each periscope (`Turm7c_n_periscop F_ShipWake`, `… B_ShipWake`, children of the
periscope nodes: 5 s, ±0.1 at 0.38, `Height` 0.1 … 0.5, fade 0.9 / 0.8, layers 1 and 2 only,
10 and 7 frames a second, sizes 0.3, 0.5); the XXI also one on its snorkel (0 … 0.5). The
tower varies a little between variants (`Turm7c_2_hd`: periscopes 0.2 … 0.7 at ±0.1 / 0.4).
The stock medium merchant `NKC3`: one strip, 120 s, ±2.8 at 10, `siaj_nave.tga`, opacity
0.01 → 0.27, `Height` −0.45 … 0.2. The torpedo library's three steam models: ±0.15 at −2,
5 s (stock), opacity 0.2 → 5, `Height` 0 … 10 (`notes/content/units/weapon-models.md`).
Counts (`real_wake_rules_boats_have_their_roles`): stock 8 boat models with strips, 8 with a
tower strip, 17 mast strips; OAE 21 / 13 / 24; GWX 22 / 12 / 18.

##### Units and height bands (our reading, Likely, 2026-12-14)

- **Lengths and speeds in 10 m and 10 m/s.** A merchant's start ±2.8 read as metres would
  be a strip narrower than its own beam; as ±28 m it is about the band of foam observed
  beside a medium merchant (0.7–0.8 beam each side of a 19.5 m beam); the Type VIIC's
  opacity 0.01 → 0.5 is then 0.1 → 5 m/s, full white from about 10 kn as observed at 5, 11
  and 15 kn (`notes/observed/presentation/wake.md`); a torpedo's 0.2 → 5 then makes a line
  a third to half as bright at its running speeds. `FastGenSpeedControl` windows are read
  in the same unit (the Type VIIC's bow pair 0.2 → 0.5: 2 → 5 m/s). The observer gave the
  same reading as an estimate (below). OpenSH: `opensh_core::units::WAKE_DATA_UNIT`.
- **`ShipWake.Height` is the depth of the strip's node below the sea** (positive down):
  the hull's band −0.45 … 0.15 holds its waterline node at the surface; a torpedo's 0 … 10
  holds any running depth; a periscope's 0.1 … 0.5 holds the raised scope at periscope
  depth and not the housed scope of a surfaced boat. Read so, the tower's 0.19 … 0.56 is the
  boat awash (the reference 1.9–5.6 m down: the casing under, the tower cutting the water),
  not the surfaced boat (its tower node then at the surface, outside the band); the hull's
  strip is the surfaced trail. A height read as the node's height above the sea fails the
  torpedo (never laid) and the periscopes (laid only above the water).
- **`FastGenHeightControl` is the generator node's height above the sea** (the opposite
  sign): the tower's generator (`Turm7c_1_siajC`, at the tower's front on the waterline,
  −0.58 … −0.18) is on with its node 1.8–5.8 m down, the same awash state as the tower's
  strip (0.19 … 0.56 deep); the bow generators' windows (VIIC −0.25 … 1.0) hold the stem
  at the surface. Read as depth, the tower's generator would need its node above the sea,
  never true for a node on the waterline.

OpenSH use: the hull's strip for the surfaced trail, the tower's for the wake of the tower
alone, a mast's for each feather, none with hull and tower under
(`documentation/rendering/effects/wakes.md`, "The wake strips from the data").

#### `VisualDamage`

`MinDamage`/`MaxDamage`, `MinDamageRange`/`MaxDamageRange`, `MinDamageAlpha`, `MaskTextureName`, `DirtTextureName`, `DirtTileFactor`, `DirtRotationAngle`: damage decal overlay (Likely).

519 bodies.

| Property | Type | Values |
|---|---|---|
| `MinDamage` | f32 | 0..10 |
| `MaxDamage` | f32 | 0..100 |
| `MinDamageRange` | f32 | 0..0.3 |
| `MaxDamageRange` | f32 | 0..1 |
| `MinDamageAlpha` | f32 | 0..1 |
| `MaskTextureName` | string | e.g. `Expl_mask01_a.tga`, `Expl_mask02_a.tga`, `EXPwood.tga` |
| `DirtTextureName` | string | e.g. `Damage_metal_a.tga`, `Damage_metal_small.tga` |
| `DirtTileFactor` | f32 | 0..1 |
| `DirtRotationAngle` | f32 | 0..65 |

##### Survey and textures (inspected every `.val` in `data/Sea`, `data/Submarine`, `data/Air`, `data/Land` of the three sets, and the named textures' bytes, 2026-12-14)

- **Where.** One controller per unit, on the hull mesh (the stock small merchant's targets its
  root mesh, 3085 vertices; the Type XXI's model has two); none in `data/Air`. Stock 49
  surface classes and 8 boats (9 controllers), OAE 183 / 20 (+2 land), GWX 170 / 21 (+2
  land) (Confirmed). Two OAE surface controllers carry no properties.
- **Values.** Stock: every one `MinDamage` 10, `MaxDamage` 90, `MinDamageRange` 0.3,
  `MaxDamageRange` 1.0, `MinDamageAlpha` 0.5, `Expl_mask01_a.tga`, `Damage_metal_a.tga`,
  `DirtTileFactor` 1, `DirtRotationAngle` 45. OAE: 122 surface classes as stock, 59 with
  `MinDamage` 0.1, `MaxDamage` 50, ranges 0.1 → 0.65–0.85, alpha 1, `Expl_mask02_a.tga`,
  tile 0.5; 13 of its boats `EXPwood.tga` with ranges 0.01 → 0.2. GWX: as stock but a few
  classes with ranges 0.03–0.1 → 0.65–0.85 and alpha 1; one boat names
  `Expl_mask01_small.tga` and `Damage_metal_small.tga`, which no set has (Confirmed).
- **Textures** (`data/Misc`, `opensh-inspect tga`): stock `Expl_mask01_a` 64², 32-bit, RGB black,
  alpha a dark star-shaped blot (about 240 in the middle, 15 at the corners);
  `Damage_metal_a` 64², RGB black, alpha a diagonal plate-and-pitting pattern (mean 191,
  14–255); OAE's `Expl_mask02_a` 512², a charred hole (RGB dark brown-black inside, grey at
  the rim, alpha opaque inside, falling to 0 at the edge); `EXPwood` 128², a black
  splintered hole in grey. The mod packs replace the stock pair: their `Expl_mask01_a` is
  512², RLE, a torn blackened hole (RGB near white outside, dark inside, alpha the hole and
  its spatter, mean 22–25); `Damage_metal_a` 24-bit without alpha: OAE 35×36 a grey
  bullet-hole picture, GWX 48² plain white (Confirmed bytes; the readings Likely).
- **Reading** (Likely): a damage decal. The mask is the blot (shape in the alpha, colour in
  the RGB), the dirt a detail pattern over it (its colour multiplying the mask's, its alpha
  the coverage: stock black with an alpha pattern, GWX white, i.e. no change), tiled `DirtTileFactor` times across and
  turned by `DirtRotationAngle` degrees; the blot grows from `MinDamageRange` at
  `MinDamage` (%) to `MaxDamageRange` at `MaxDamage`, its opacity from `MinDamageAlpha` to
  1. The range unit is Unknown; read as 10 m like the wake strips' (a merchant's blots 3–10
  m across in radius; OAE's boats 0.1–2 m) (our reading).

OpenSH use: `opensh_app::visual_damage`, `documentation/rendering/hull-marks.md`.

## Spray generators

Read from the bytes of every ship and boat `.val` (`data/Sea`, `data/Submarine`) with its
same-name `.dat` in all three sets (2026-12-14): each `FastParticleGenerator` targets a node of
the `.dat` (named `…_siajB`, `…_siajF`, `…_siajF2`, and for boats `…_siajF01`, `…_siajF01_02`,
`…_siajF02`); its place is the node's rest transform through its parents, lifted to the
waterline as the model is. Stock 49 surface classes (47 with three generators, 2 with four),
OAE 181, GWX 170 (two to four each); every class has the same layout (Confirmed over the three
sets):

- *Stern* (`siajB`): one generator on the centre line a few metres inside the stern, on the
  waterline; `twirl_soft` particles (`Materials.dat`, tinted blue-green), `Life` 1–2 s, rates
  500–600, `SpeedDirection` straight up or none: low churned water behind the screws.
- *Bow* (`siajF` and `siajF2`, the boats' `siajF01…`): two or three generators on one point at
  the stem, on the centre line (within 0.4 m; one OAE/GWX liner 3.7 m off it, a carrier
  1–1.4 m), at the waterline (within 0.6 m on most; a few hulls 1–3 m below), 0–4 m aft of the
  hull geometry's foremost point (median 1.3–1.9 m), 6–11 m on the battleships' and carriers'
  raked stems: the stem at the waterline. Two OAE models put theirs about 30 m ahead of their
  geometry (OpenSH clamps the bow to half the hull's length). The pair throws to port and to
  starboard (`SpeedDirection` mirrored in x); the boats add one with no direction (foam at
  the stem), the motor torpedo boats one thrown up the middle.
- Particle types by `Material`: warships' bow `splash_vert01` (thrown up and out,
  `SpeedDirection` (±0.8, 0.55–0.6), rate 1000 each, size 0.2–0.4 m); merchants' and small
  craft's bow `splash_vert` (thrown flat, (±0.98…1, 0–0.2), rate 250–500, 0.3–0.4 m); the
  boats' bow `bubble01_alpha` (thrown flat, rate 500, and the foam one at 2000).
- Bow `Life` (the longest of the thrown ones; stock / OAE / GWX classes): 1 s destroyers,
  escorts, corvettes, light cruisers (20 / 30 / 47); 1.5 s motor torpedo boats; 2 s the
  boats, battleships, carriers, heavy cruisers and small merchants (13 / 67 / 67); 3 s and
  4 s the larger merchants (14 / 80 / 46); 0.75 s one GWX class. `LifeScale` is 1 in every
  one read.

Rule (OpenSH, `opensh_app::ship_spray::bow_spray`): the bow's generators are the foremost
one (least distance to the bow) when it lies ahead of the model's origin, with every
generator within 0.5 m of it; their spray is that of those that throw (a non-zero
`SpeedDirection`). It picks the `siajF` group in every class of the three sets; the only
others it meets are two OAE/GWX dock models whose generators sit on a small boat inside.
No boat's generator sits on a mast (periscope, snorkel): the stern-and-bow layout above
holds for the boats too, so a mast's feather has no spray data of its own (OpenSH draws
each the same, `documentation/rendering/effects/wakes.md`, "Mast feathers").

### Stern and bow values of the Type VIIC (read 2026-12-15; stock and GWX the same)

- Stern (`siajB`): `$twirl_soft`, `Life` 1.5, `Rate` 600 (± 500), `Size` 0.2 (curve
  0.5, 1, 1.5, 1, 1), `SpeedDirection` (0, 0, 0), `Velocity` 0.9, `Weight` 0.2, the colour
  keys' opacity 0.5, 0.4, 0.1, 0; `EmissionArea` (0.05, 30), `LifeTime` 10, `RunMode` 1,
  `UseShipWakeColor` and `LocalMovement` true; height window −0.3…0.4, speed window
  0.15…0.4 (`MinParameters`: velocity 1, weight 1, size 0.8, opacity 0.4, life 0.5,
  density 1).
- Bow pair: `$bubble01_alpha`, `Life` 2, `Rate` 500, `Size` 0.3, `SpeedDirection` (±0.3, 0,
  0) (length 0.3, not a unit vector), `Velocity` 0.9 (curve 1.2, 0.5, 0.3, 0, 0), `Weight`
  0.2 (curve 10, −2, 2, 9, 4), colour-key opacity 0.1, 1, 1, 0.2, 0; `EmissionArea` (0.02,
  30); `Wind.LocalWind` (0, 0.4, 0) on one; height window −0.25…1.0, speed window 0.2…0.5
  (`MinParameters`: velocity 0.5, weight 0.6, size 1, opacity 0.2, life 1.3, density 0.7,
  `LocalWind` (0, 0.3, −0.4)). The centre foam generator: rate 2000, no direction, height
  window −0.28…−0.1 (only while the stem dips).

### Bow spray sizes side by side (GWX, read 2026-12-16)

| Class | Bow `Size` | Growth over life | `SpeedDirection` | `Velocity` | `Life` | `Weight` |
|---|---|---|---|---|---|---|
| Type VIIC | 0.3 | 0.5 → 0.7 | ±0.3, 0, 0 | 0.9 | 2 | 0.2 |
| KLS merchant | 0.35 | 1 → 2.5 | ±0.6, 0, 0 | 0.9 | 4 | 0.2 |
| Flower corvette | 0.2 | 1 → 2 + | ±0.6, 0.4, 0 | 0.9 | 1 | 1.0 |

Whatever the unit, whether `Size` is a width or a radius and whether the growth curve is a
multiplier, the merchant's bow sprites come out about four times the boat's (0.35 × 2.5
against 0.3 × 0.7), while the observed merchants and warships show a low mound (1–1.5 m)
and the boat a low wide band of spray at the waterline, about 1–1.5 m high at the stem and
reaching 3–4 m out (`notes/observed/presentation/exterior-rendering.md`, refs 27 and 28; an
earlier reading of a 2–3 m plume was wrong). The boat's bow bitmaps carry no upward throw
(direction flat, the weight curve 10, −2, 2, 9, 4 pulling them down but briefly), which
fits that band; their single throw speed (0.9 ± 0.1) and the 30° cone alone draw it as a
thin line at its reach. Every bitmap of these generators has `WindCoef` 1 (VIIC, KLS,
Flower). OpenSH's readings and fits: `documentation/open-values.md`, "Hull spray".

## Exhaust generators

The packs' boats carry two more `FastParticleGenerator`s on nodes of their own inside the
`.val` (`SELRB`, `SERBR`, port and starboard aft on the casing), with materials embedded in the
`.val` named `$…_Exhaust_L1…L3` / `R1…R3` (`black_smoke` textures). OAE: the Type XXI, IIA,
IID, VIIB, VIIC, IXB, IXC, IXD2; GWX the same and the IIB and IXB4 variant. Stock has none
(read from the bytes of every boat `.val` of the three sets, 2026-12-15). Each has three
bitmaps: `Life` 12 (± 1), `Rate` 150 with a pulsing rate curve (1, 0.1, 1, 0.1, 1 and 1, 0.5,
0.5, 0.1, 1), `Size` 0.12 (curve 7, 10, 10, 14, 17), `SpeedDirection` (±0.1…0.35, 1,
−0.8…−1.0), `Velocity` 0.55–0.65, `Weight` 0.15–0.25 (curve 1, 1, −0.04, −0.4, −0.4),
`Opacity` 0.1, colours grey `999999` to `D8D8D8` to white, colour-key opacity 0, 0.7, 1, 0.3,
0, `LocalMovement` false; the generator `EmissionArea` (0.075, 7), `LifeTime` 20,
`GlobalScale` life, density, velocity, weight, opacity 0.5, size 0.3, `GlobalWind` ±0.01;
height window −0.135…2.0, speed window 0…1.0 (`MinParameters` 0.1, opacity 0.25). Reading
(*Likely*): the diesels' exhaust, a pale grey haze trailing from the casing aft. OpenSH shows
it while the diesels run (`documentation/rendering/effects/particles.md`, "Hull spray").

## Stock vs OAE vs GWX

Mods add classes (OAE 18, e.g. `WaterInteraction`, camera classes `CameraParams`, `CamUserData`, `FreeMove`) and some mod `.val` files contain extra nodes (type 4; OAE 55 / GWX 101 files), materials with small embedded textures (types 2/3, e.g. 32x32) and names. Targets not in the same-name `.dat`: OAE 72, GWX 113 files. One OAE body has a non-matching class header.

## Open questions

- Exact use of the speed/height windows (`FastGenSpeedControl`, `FastGenHeightControl`).
  Bow generators' speed windows: warships 0.25 → 1, merchants 0.15 → 0.4 (10 m/s, Likely,
  `ShipWake` "Units and height bands"); height windows about −0.3…−1.1 → 0.55…1.
- How `BitmapParticles[].Name` relates to the `Material` link and texture files.
