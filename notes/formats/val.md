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
start half width 0.9 m), a destroyer's 60 s (30 quads, 2.1 m), a battleship's 120 s (40 quads,
3.5 m); all three name `foam01..12.tga` as `LayerAnimation` and `GlobalTransparency` 0.01 → 0.5
or 0.6. Reading (Likely, our note): the strip's life grows with the ship, so its length is
speed × time; the transparency pair is a speed ramp, Likely in shares of the class's flank
speed (stock: merchants 0.01 or 0.1 → 0.27, warships 0.01 → 0.6, the boats and corvettes
0.01 → 0.5; for the Type VIIC, 17 kn, full at 4.4 m/s, where the wakes observed at 5, 11 and
15 kn put it; our reading, 2026-12-14, from 70 stock `.val`). The start half width grows with
the beam, about `0.182 beam^0.877` (0.9 m at 6.2 m, 2.1 m at 11.3 m, 2.5 m at 19.5 m, 4.2 m at
37 m). The wake texture `siaj_nave.tga` (128×512, alpha only): pointed at one end, full width
(about 0.75–0.85 of the image) from about 0.2 of its length, its alpha about 0.5 on average
to about 0.55 of the length, then fading to nothing by about 0.9 (decoded, 2026-12-14).
OpenSH use: the game reads the strip of each ship and boat class (`opensh_app::wake_strip`,
shared with the viewer) for its time, start width and opacity speeds; the renderer's band
and trail widths, times and opacities follow them, and its strip time is fitted through
these times where a hull has no strip (`documentation/rendering/effects/wakes.md`, "Wakes"); the
viewer reads the controller (`opensh-viewer` `wake_data.rs`) and passes all the foam frames it names.

The Type VIIC's strip in full (stock): `MaxWakeQuads` 20, `FollowShipDistance` −3,
`FollowShipVTextureCoordinate` 0.3, start vertices at ±0.9 m across and 4.6 along,
`WakeTextureName` `siaj_submarin.tga` (128×512: a white plume on black, pointed at one end
and widening and fading along its length, the same image in colour and alpha), four layers of
the foam frames with `Layer1..4TextureSize` 2.0, 2.5, 1.5, 3.0, `Layer1..4Speed` 12, 9, 10, 11
and per-layer texture scroll speeds rising with `ShipSpeed` (0, 0.05, 1.5) to about
(±0.07…0.1, −0.13…−0.18), `Height` −0.45 … 0.15 (fade in 0.7, out 0.1). The foam frames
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

## Stock vs OAE vs GWX

Mods add classes (OAE 18, e.g. `WaterInteraction`, camera classes `CameraParams`, `CamUserData`, `FreeMove`) and some mod `.val` files contain extra nodes (type 4; OAE 55 / GWX 101 files), materials with small embedded textures (types 2/3, e.g. 32x32) and names. Targets not in the same-name `.dat`: OAE 72, GWX 113 files. One OAE body has a non-matching class header.

## Open questions

- Exact use of the speed/height windows (`FastGenSpeedControl`, `FastGenHeightControl`).
  Bow generators' speed windows: warships 0.25 → 1, merchants 0.15 → 0.4 (shares of flank
  speed, Likely); height windows about −0.3…−1.1 → 0.55…1.
- How `BitmapParticles[].Name` relates to the `Material` link and texture files.
