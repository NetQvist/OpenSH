# `.dat` controller schemas: particles, debris and effect launchers

Split by topic from the controller-classes note; status, provenance, file counts and open questions: [overview.md](overview.md).

#### `Debris`

No properties.

78 bodies.

| Property | Type | Values |
|---|---|---|


#### `EffectChoices`

`Water.Under`, `Water.Height`, `Water.Alternative` (effect-node link).

36 bodies.

| Property | Type | Values |
|---|---|---|
| `Water` | struct |  |
| `Water.Under` | bool | true 23 / 36 |
| `Water.Height` | f32 | 0,5 |
| `Water.Alternative` | id (8) | link; zero in 13 of 36 |

#### `EffectLauncher`

`Delay`, `Direction.Position` (zero), `Object` (21/21 resolve to nodes).

21 bodies.

| Property | Type | Values |
|---|---|---|
| `Delay` | f32 | 0..600 |
| `Direction` | struct |  |
| `Direction.Position` | zero[3] | 0; 0; 0 |
| `Object` | id (8) | link; zero in 0 of 21 |

#### `EffectsProximityCtrl`

`DropletsMinimumDistance`, `DropletsSizeScale`, `DropletsMaxDuration`, `DropletsPerSec`; header revision 1000.

13 bodies.

| Property | Type | Values |
|---|---|---|
| `DropletsMinimumDistance` | f32 | 0..20 |
| `DropletsSizeScale` | f32 | 0,1 |
| `DropletsMaxDuration` | f32 | 0,1 |
| `DropletsPerSec` | i32 | 0..15 |

#### `ObjectRemains`

`Object` node name.

128 bodies.

| Property | Type | Values |
|---|---|---|
| `Object` | string | e.g. `<20mmTwin_UFlak_High_Fork> 01`, `<20mmTwin_UFlak_High_Body> 01`, `Damage_37mmSA_UFlak_High_Body` |

#### `ParticleGenerator`

Full particle emitter (schema below). Revision 1001 headers (112 bodies) are exactly the bodies with `DepthTestBias`, `UseInteriorStencilTest`, `TimeToStart`. `OverLife` = curve of (time, value) f32 keys.

`BitmapParticles[].Blending` (here and in `FastParticleGenerator`): 1 goes with the additive-looking sprites, 0 with the alpha-blended ones. In the particle library's fire, smoke, oil, foam and bubble generators of all three sets (16 generators surveyed by the viewer's `real_sink` test), every bitmap with `Blending` 1 is a fire, flash or spray bitmap whose material's texture is named `*_add` or is a fire texture, and every one with 0 is smoke, oil, foam or bubbles (textures with a real alpha channel). Reading: 1 = additive (colour added, no alpha), 0 = blended by the texture's alpha. *Likely* (pairing with texture names and contents; the original's draw not observed for each). OpenSH draws its data sprites that way (`opensh_app::sinking::sprite_alpha_of_blending`).

**Funnel smoke** (`#funnel_smoke` in the particle library; read with `controllers::decode`,
the app's `funnel_smoke_look_from_data` test, 2026-12-14): stock and OAE have it, GWX's
particle library does not (its ships link to roots in their own funnel-smoke libraries,
`notes/formats/sim/objects.md`). Stock: a `ScalableParticleEffect` (`GlobalScale` LifeScale
0.7, DensityScale 1.8, VelocityScale 0.5, SizeScale 0.5) and a `FastParticleGenerator`
(`LifeTime` 10, `RunMode` 1, `GlobalScale` LifeScale 0.7, OpacityScale 0.5) with three
`black_smoke` bitmaps on the `Smoke_volum02` texture: `Life` 12 s (variation 1), `Creation.Rate`
20 / 40 / 30, `Size.Size` 0.14 / 0.2 / 0.3 with `Size.OverLife` 7 → 10 → 14 → 17 (×2.4 over the
life), `Velocity` 2.25–3 straight up, `Weight` 0.5 turning negative after 12 % of the life
(rising), `Opacity` 0.2 / 0.4 / 0.05, `Color` keys orange (`ff8040`) → pale (`ffceb7`) → white
with opacities 0 → 0.7 (5 %) → 1 (40 %) → 0.3 (80 %) → 0, `WindCoef` 1, `InertiaCoef` 0. OAE: the
same shape, `ship_funnel_smoke` texture, life 10–10.5 s, opacity 0.4 / 0.4 / 0.05. Readings: the
puffs live `Life` × `LifeScale` (8.4 s stock), the opacity is scaled by `OpacityScale`, the
colour keys tint the (dark) texture, inertia 0 leaves the puffs where they were blown out
(*Likely*; the size's unit is Unknown). `GlobalColorScale` (here `3f333333`) reads as an `f32`
rather than a colour: every value surveyed is a round float (0.7, 0.2, 0.3, 0.05, −0.3, 0), as
are `GlobalColorFactor`'s (−1, −3); meaning a colour multiplier (*Likely*).

**Propeller wash** (`#Propeller_wake` in the particle library; read with `controllers::decode`
and `opensh_app::prop_wash`, the app's `real_prop_wash` test, 2026-12-14). No unit file names
it (byte search over all three sets: only the particle library holds the name); the screws
carry it (Likely: the boats' and ships' models have no generator at the propellers, and the
observed wash, `notes/observed/presentation/underwater.md`, matches it). A
`ParticleGenerator`, `LifeTime` 0, `RunMode` 2, `IsDensityModifierActive` true,
`EmissionArea` (0, 0) (a point), `GlobalScale` LifeScale 1.4, DensityScale 0.5, SizeScale 4.5,
Velocity/Weight/Spin scales 1; the packs add `GlobalScale.Distance` 10 and `GlobalScaleFar`
(Distance 35, DensityScale 0, OpacityScale 1). Three bitmaps, the same in all three sets:

| Bitmap | Texture (material) | `Creation.Rate` | `MaxParticles` | `Size.Variation` | `Spin.Variation` | `Color` key | `Dispersion` |
|---|---|---|---|---|---|---|---|
| 0 | `cloud_w_small_spots` (swirls with fine specks) | 20 | 22 | 0.01 | 90° | `a6d0d7` | 0.005, 0.01 |
| 1 | `bubble01_alpha` (`bubbles_01`, a dense ring of tiny bubbles) | 35 | 37 | 0.02 | 60° | `a6d0d7` | 0.01, 0.03 |
| 2 | `bubble02_alpha` (`bubbles_02`, scattered bubbles; the sinking bubbles' texture) | 10 | 11 | 0.03 | 60° | `e4f1f3` | 0.005, 0.01 |

Every bitmap: `Blending` 0, `Life` (1.5, 0.01), `Size.Size` 0.06 with `OverLife` (0, 1),
(0.3, 1.5), (0.7, 2.5), (1, 1.5) (bitmap 2: flat to 0.2, then to 1.5 at the end), `Velocity`
0.2 along `SpeedDirection` (0, 1, 0), `Weight` −0.1, `Opacity` 0.4 (± 0.1) with `OverLife`
(0, 1), (0.3, 0.4), (0.5, 0.2), (1, 0), `InertiaCoef` 0, `WindCoef` 1; `GlobalColorScale`
0 (stock, OAE) or `3f800000` = 1.0 (GWX); the other five `Color` keys `ffffff00` at 1.0.
Readings (OpenSH, `opensh_app::prop_wash`):

- `MaxParticles` = `Rate × DensityScale × Life × LifeScale` rounded up (21 → 22, 36.75 → 37,
  10.5 → 11): the global scales multiply the rate and the life as read (Confirmed by the
  arithmetic).
- `OverLife` lists are (share of the life, factor) keys; the six slots end at the first key
  at 1, the rest (1, 1) padding (Likely). A `Color` entry here is (f32, rgba) of 8 bytes; the
  first key carries the colour, the rest white padding (Likely). `GlobalColorScale` 0 read as
  unset (1).
- `Weight` a share of gravity, negative rising (Likely: −0.1 × 9.81 m/s² with the 0.2 m/s
  start lifts a bubble about 2.6 m in its 2.1 s, about the observed rise from the screws
  over the after casing).
- `Size` half the sprite's width (*our reading*, fitted to the observed screenshot: at that
  size the textures' bubbles come out at the observed one or two pixels; at the full width
  they read twice too coarse and the cloud too sparse).
- `IsDensityModifierActive`: the rate follows the throttle (the share of the plant's rated
  revolutions), none at all stop (*our reading*; `MaxParticles` caps it at the data's rate).
- The packs' far scale: the density falls from `DensityScale` at 10 m from the camera to 0
  at 35 m (Likely; linear between them is ours).
- The three textures are white (RGB 255, 248 in the packs) with the coverage in the alpha
  channel: stock alpha means 21, 22 and 13 of 255, 57 to 82 % of the texels below 16 (the
  packs' first texture 256², mean 53); the materials are white, opacity 255 (Confirmed, read
  by the app's `real_prop_wash` test, 2026-12-15).
- Unknown: `RunMode` 2, `Dispersion` and `RandomInterval` (not used), the emitter's frame
  (`SpeedDirection` read as world up).

`LifeTime` and `RunMode` of the fire and oil generators in the particle library (read with
`controllers::decode`, the viewer's `real_sink_particle_survey`, all three sets): the ship
fires (`#Fire_big`, `#Fire_small`, their smoke) and the funnel smoke have `LifeTime` 10 s with
`RunMode` 1; the burning oil on the sea (`#Burnning_oil`) 110 s with `RunMode` 0 in all three
sets, its smoke 90 s (stock) or 110 s (OAE, GWX), its flames 90 s (stock only); the oil spots
60–90 s, `RunMode` 0. Reading: `RunMode` 1 repeats the generator's life while its effect
plays (a damage effect burns as long as the zone is damaged), 0 runs it once, so burning oil
on the water lasts about 110 s. *Likely* (the pairing with what the effects are; the
original's burning oil not timed).

The ship fires' values (read with `controllers::decode` through the app's
`data_effects::DataEffectSet`, real test `real_sprites::ship_fire_effects_from_data`,
2026-12-16; sizes in the data's 10 m unit). Stock `#Fire_big`: three additive flame bitmaps
(rate 130 at the generator's density 0.5, life 0.5 / 0.35 / 0.5 s, size 0.07 with a size
curve 7 to 3, or 1 with 0.1 to 0.3; colours yellow, orange by 5 %, then grey and black) and
the child `#Smoke_big` offset 2.73 up: three alpha bitmaps, life 12 ± 1 s, rates 30 / 40 /
30 with a pulsing rate curve, sizes 0.14 / 0.2 / 0.3 with a curve 7 to 30, speed 2.25-3,
weight 0.5 falling to -0.4, opacity 0.2 / 0.4 / 0.05, colours orange to pale. GWX
`#Fire_big`: one flame bitmap (`cloud_blob_add`, an orange fireball; rate 36, life 0.6 s,
size 0.12, curve 0 to 3 to 1, colours yellow, orange, black) and `#Smoke_big` (density 1.4,
size scale 2) with two alpha bitmaps: life 44 ± 5 s, rate 3, size 0.5, curve 3 to 30, speed
3.5, weight 0.05, opacity 0.4, greys 0-160; and life 34 ± 5 s, rate 2, size 0.55, greys
133-212. The first of them has its first colour and opacity key at 0.2 before one at 0.03
(read as the curve's start, *our reading*). `#Fire_small` in all sets: flames rate 18 (and
60 in stock), smoke life 9 s (stock) / 23 s (GWX), size 0.1-0.2 with a curve 3 to 9.
`#sink_bubbles` (stock, GWX): `LifeTime` 10, `RunMode` 1, life scale 1.5, density 2; one
alpha bitmap (`bubbles_02`) at most 600, life 10 s, rate 10 (stock) / 30 (GWX), size 0.4
± 0.04 with a curve 1 to 3, speed 0.15 decaying, weight -0.5, opacity 1, white; linked by
`Zones.cfg`'s `[ShipBubbles]` and `[AISShipBubbles]` (Confirmed, read).

The debris library (`data/Library/debris.dat`, the same in all three sets) has eight
one-piece box-shaped kinds of 1.7 × 1.3 × 1.5 m to 3.9 × 2.8 × 3.7 m (12-28 triangles), every
node at scale 1, with `Over_Water_NN` nodes beside them (Confirmed, real test
`real_sprites::debris_kinds_are_metre_sized_boxes`). GWX's explosion debris generators
(`$torp_great_explosion_debris`, `$oil_explosion_debris`, `#Shell_fire_explosion_debris`,
`$secondary_bomb_explosion_debris`) have no bitmaps but `ObjectParticles` naming small
objects of the materials library (`$Object02`-`$Object05`, meshes about 0.2 × 0.06 × 0.2 and
0.02 × 0.13 × 0.14 units), life 15 s, rate 250 in a burst, at most 1-20, speed 2-2.5, weight
1-1.5, spin up to 360°, wind 1 (Confirmed, read; their units Likely the 10 m unit, so pieces
of about 1-2 m).

2501 bodies.

| Property | Type | Values |
|---|---|---|
| `IsDensityModifierActive` | bool | true 1622 / 1915 *(1915/2501)* |
| `EmissionArea` | f32[2] | 0..50; -90..360 |
| `LifeTime` | f32 | 0..275 |
| `NoDeleteChildren` | bool | true 42 / 2501 |
| `RunMode` | i32 | 0,1,2 |
| `Transparent` | bool | true 1991 / 2501 |
| `DepthBias` | f32 | -2000..1024 |
| `Wind` | struct |  |
| `Wind.LocalWind` | f32[3] | 0,0.1; 0,0.1,0.25; -0.1,0,0.1 |
| `Wind.GlobalWind` | f32 0 f32 | -0.35,-0.3,0; 0; 0,0.25,1 |
| `GlobalScale` | struct |  |
| `GlobalScale.LifeScale` | f32 | 0..12 |
| `GlobalScale.DensityScale` | f32 | 0..4 |
| `GlobalScale.VelocityScale` | f32 | 0..4 |
| `GlobalScale.WeightScale` | f32 | -0.06..4 |
| `GlobalScale.SizeScale` | f32 | 0..14 |
| `GlobalScale.SpinScale` | f32 | 0..2 |
| `GlobalScale.Distance` | f32 | 0..100 *(469/2501)* |
| `GlobalScale.OpacityScale` | f32 | 0..3 *(469/2501)* |
| `BitmapParticles` | array |  |
| `BitmapParticles[].Name` | char[16] / string | NUL-padded text; e.g. `01`, `02`, `cloud_blob_add` / e.g. `Fog`, `Smoke`, `Flare` |
| `BitmapParticles[].Report` | bool | true 2 / 3876 |
| `BitmapParticles[].Blending` | i32 | 0,1 |
| `BitmapParticles[].DepthWrite` | bool | true 13 / 3876 |
| `BitmapParticles[].DepthTest` | bool | true 2677 / 3876 |
| `BitmapParticles[].Alignement` | i32 | 0..6 |
| `BitmapParticles[].Direction` | f32[3] | 0,0.2,1; 0,0.01,1; 0,1,3.55 |
| `BitmapParticles[].RefPoint` | f32[2] | 0..0.98; 0..0.9 |
| `BitmapParticles[].LocalMovement` | bool | true 1502 / 3876 |
| `BitmapParticles[].SequenceParameters` | struct |  |
| `BitmapParticles[].SequenceParameters.Run` | i32 | 0,1,2 |
| `BitmapParticles[].SequenceParameters.StartFrame` | i32 | 0..15 |
| `BitmapParticles[].SequenceParameters.Forward` | bool | true 3860 / 3876 |
| `BitmapParticles[].SequenceParameters.Frames` | i32 | 0..128 |
| `BitmapParticles[].SequenceParameters.XTiles` | i32 | 0..11 |
| `BitmapParticles[].SequenceParameters.YTiles` | i32 | 0..11 |
| `BitmapParticles[].SequenceParameters.FPS` | f32 | 0..100 |
| `BitmapParticles[].Material` | id (8) | link; zero in 1 of 3876 |
| `BitmapParticles[].MaxParticles` | i32 | 0..5000 |
| `BitmapParticles[].Life` | f32[2] | 0..600; 0..15 |
| `BitmapParticles[].Creation` | struct |  |
| `BitmapParticles[].Creation.Rate` | f32 | 0..20000 |
| `BitmapParticles[].Creation.Variation` | f32 | 0..100 |
| `BitmapParticles[].Creation.OverLife` | list<8B: f32 f32> | 0..1; 0..20 |
| `BitmapParticles[].Size` | struct |  |
| `BitmapParticles[].Size.AspectRatio` | f32 | 0..40 |
| `BitmapParticles[].Size.Size` | f32 | 0..360 |
| `BitmapParticles[].Size.Variation` | f32 | 0..10 |
| `BitmapParticles[].Size.OverLife` | list<8B: f32 f32> | 0..12; 0..400 |
| `BitmapParticles[].Velocity` | struct |  |
| `BitmapParticles[].Velocity.SpeedDirection` | f32[3] | -1..1; -1..1; -1..1 |
| `BitmapParticles[].Velocity.Velocity` | f32 | 0..25 |
| `BitmapParticles[].Velocity.Variation` | f32 | 0..10 |
| `BitmapParticles[].Velocity.OverLife` | list<8B: f32 f32> | 0..1; 0..60 |
| `BitmapParticles[].Velocity.Drag` | f32 | 0..2 *(262/3876)* |
| `BitmapParticles[].Weight` | struct |  |
| `BitmapParticles[].Weight.Weight` | f32 | -1000..22 |
| `BitmapParticles[].Weight.Variation` | f32 | 0..5 |
| `BitmapParticles[].Weight.OverLife` | list<8B: f32 f32> | 0..1; -1.7..13 |
| `BitmapParticles[].Opacity` | struct |  |
| `BitmapParticles[].Opacity.Opacity` | f32 | -0.2..20 *(3875/3876)* |
| `BitmapParticles[].Opacity.Variation` | f32 | 0..7 *(3875/3876)* |
| `BitmapParticles[].Opacity.OverLife` | list<8B: f32 f32> | 0..1; 0..2 *(3875/3876)* |
| `BitmapParticles[].Opacity.OverGeneratorLife` | list<8B: f32 f32> | 0..2; 0,0.5,1 *(262/3876)* |
| `BitmapParticles[].Spin` | struct |  |
| `BitmapParticles[].Spin.InitialRot` | f32[3] | -90,0,90; 0,90; -90..180 |
| `BitmapParticles[].Spin.SpinAxis` | f32[3] | 0,1; 0,1; 0,1,2 |
| `BitmapParticles[].Spin.SpinAngle` | f32 | -200..180 |
| `BitmapParticles[].Spin.Variation` | f32 | 0..1440 |
| `BitmapParticles[].Spin.OverLife` | list<8B: f32 f32> | 0..1; -2.8..20 |
| `BitmapParticles[].Color` | list<8B: f32 rgba> | 0..1; 80808000,81818100,82828200 |
| `BitmapParticles[].RandomMotion` | struct |  |
| `BitmapParticles[].RandomMotion.RandomInterval` | f32[2] | 0..0.1; 0..3 |
| `BitmapParticles[].RandomMotion.Dispersion` | f32[2] | 0..10; 0..3 |
| `BitmapParticles[].RandomMotion.Renormalize` | bool | true 0 / 3876 |
| `BitmapParticles[].WindCoef` | f32 | 0..2.5 |
| `BitmapParticles[].InertiaCoef` | f32 | -0.8..1 |
| `BitmapParticles[].GlobalColorScale` | rgba | be99999a,00000000,3d4ccccd |
| `BitmapParticles[].GlobalColorFactor` | rgba | bf800000,c0400000,00000000 *(3846/3876)* |
| `BitmapParticles[].TimeToStart` | f32[2] | 0..1; 0,1 *(262/3876)* |
| `BitmapParticles[].GlobalWindCoef` | f32 | 0..2.5 *(262/3876)* |
| `ObjectParticles` | array |  |
| `ObjectParticles[].Name` | char[16] / string | NUL-padded text; e.g. `$Oil_smoke`, `$Object03`, `$Oil_flame` / e.g. `Ambient_Light` |
| `ObjectParticles[].Report` | bool | true 0 / 396 |
| `ObjectParticles[].Object` | id (8) | link; zero in 0 of 396 |
| `ObjectParticles[].Alignement` | i32 | 0..3 |
| `ObjectParticles[].Direction` | 0 f32 0 | 0; 0,1; 0 |
| `ObjectParticles[].MaxParticles` | i32 | 0..200 |
| `ObjectParticles[].Life` | f32[2] | 0..900; 0,1 |
| `ObjectParticles[].Creation` | struct |  |
| `ObjectParticles[].Creation.Rate` | f32 | 0..250 |
| `ObjectParticles[].Creation.Variation` | f32 | 0..3 |
| `ObjectParticles[].Creation.OverLife` | list<8B: f32 f32> | -0.3..1; 0..5 |
| `ObjectParticles[].Velocity` | struct |  |
| `ObjectParticles[].Velocity.SpeedDirection` | 0 f32 f32 | 0; 0,0.25,1; 0,1 |
| `ObjectParticles[].Velocity.Velocity` | f32 | 0..50 |
| `ObjectParticles[].Velocity.Variation` | f32 | 0..10 |
| `ObjectParticles[].Velocity.OverLife` | list<8B: f32 f32> | 0..1; 0..3 |
| `ObjectParticles[].Velocity.Drag` | i32 (always 0) | 0 *(1/396)* |
| `ObjectParticles[].Weight` | struct |  |
| `ObjectParticles[].Weight.Weight` | f32 | -20..80 |
| `ObjectParticles[].Weight.Variation` | f32 | 0..0.2 |
| `ObjectParticles[].Weight.OverLife` | list<8B: f32 f32> | 0..1; 0..3 |
| `ObjectParticles[].Spin` | struct |  |
| `ObjectParticles[].Spin.InitialRot` | 0 f32 0 | 0; 0,195; 0 |
| `ObjectParticles[].Spin.SpinAxis` | f32 0 f32 | 0,1; 0; 0,1 |
| `ObjectParticles[].Spin.SpinAngle` | f32 | 0,360 |
| `ObjectParticles[].Spin.Variation` | f32 | 0..7000 |
| `ObjectParticles[].Spin.OverLife` | list<8B: f32 f32> | 0,0.5,1; 0,1,20 |
| `ObjectParticles[].WindCoef` | f32 | 0,1 |
| `ObjectParticles[].InertiaCoef` | f32 | 0..1.2 |
| `SphereRadius` | f32 | 0,2,10 *(21/2501)* |
| `NoActionMatureOutOfFrustum` | bool | true 22 / 469 *(469/2501)* |
| `GlobalScaleFar` | struct |  *(469/2501)* |
| `GlobalScaleFar.Distance` | f32 | 0..1000 |
| `GlobalScaleFar.DensityScale` | f32 | 0..1 |
| `GlobalScaleFar.OpacityScale` | f32 | 0,0.3,1 |
| `DepthTestBias` | i32 (always 0) | 0 *(112/2501)* |
| `UseInteriorStencilTest` | bool | true 32 / 112 *(112/2501)* |
| `TimeToStart` | f32[2] | 0..2.5; 0..1 *(112/2501)* |

#### `ScalableParticleEffect`

`EmissionArea`, `GlobalScale`, `MoveTo`, `Scale`.

26 bodies.

| Property | Type | Values |
|---|---|---|
| `EmissionArea` | f32[2] | 0..1; 0..45 |
| `GlobalScale` | struct |  |
| `GlobalScale.LifeScale` | f32 | 0..4 |
| `GlobalScale.DensityScale` | f32 | 0..2 |
| `GlobalScale.VelocityScale` | f32 | 0..8 |
| `GlobalScale.WeightScale` | f32 | 0..1 |
| `GlobalScale.SizeScale` | f32 | 0..4 |
| `GlobalScale.SpinScale` | f32 | 0..1.2 |
| `MoveTo` | id (8) | link; zero in 24 of 26 |
| `Scale` | f32 | 0,1 |

#### `TrailParticleGenerator`

Variant of `ParticleGenerator` with `LinkToEmitor`, `UTiles`, `VTiles`, `RenderOnlyInReflection` (4 mod bodies).

4 bodies.

| Property | Type | Values |
|---|---|---|
| `EmissionArea` | zero[2] | 0; 0 |
| `LifeTime` | i32 (always 0) | 0 |
| `NoDeleteChildren` | bool | true 0 / 4 |
| `RunMode` | i32 | 0,2 |
| `Transparent` | bool | true 4 / 4 |
| `DepthBias` | i32 (always 0) | 0 |
| `Wind` | struct |  |
| `Wind.LocalWind` | zero[3] | 0; 0; 0 |
| `Wind.GlobalWind` | zero[3] | 0; 0; 0 |
| `GlobalScale` | struct |  |
| `GlobalScale.Distance` | f32 | 0,10 |
| `GlobalScale.LifeScale` | f32 | 0,1 |
| `GlobalScale.DensityScale` | f32 | 0,1 |
| `GlobalScale.VelocityScale` | f32 | 0,1 |
| `GlobalScale.WeightScale` | f32 | 0,1 |
| `GlobalScale.SizeScale` | f32 | 0,1 |
| `GlobalScale.OpacityScale` | f32 | 0,1 |
| `GlobalScaleFar` | struct |  |
| `GlobalScaleFar.Distance` | f32 | 0,700 |
| `GlobalScaleFar.DensityScale` | f32 | 0,0.33 |
| `GlobalScaleFar.OpacityScale` | f32 | 0,1 |
| `BitmapParticles` | array |  |
| `BitmapParticles[].Name` | char[16] | NUL-padded text; e.g.  |
| `BitmapParticles[].Report` | bool | true 0 / 4 |
| `BitmapParticles[].Blending` | i32 | 0,1 |
| `BitmapParticles[].DepthWrite` | bool | true 0 / 4 |
| `BitmapParticles[].DepthTest` | bool | true 4 / 4 |
| `BitmapParticles[].Alignement` | i32 (always 0) | 0 |
| `BitmapParticles[].Direction` | 0 f32 0 | 0; 0,1; 0 |
| `BitmapParticles[].RefPoint` | f32[2] | 0,0.5; 0,0.5 |
| `BitmapParticles[].LocalMovement` | bool | true 0 / 4 |
| `BitmapParticles[].SequenceParameters` | struct |  |
| `BitmapParticles[].SequenceParameters.Run` | i32 (always 0) | 0 |
| `BitmapParticles[].SequenceParameters.StartFrame` | i32 (always 0) | 0 |
| `BitmapParticles[].SequenceParameters.Forward` | bool | true 4 / 4 |
| `BitmapParticles[].SequenceParameters.Frames` | i32 | 0,1 |
| `BitmapParticles[].SequenceParameters.XTiles` | i32 | 0,1 |
| `BitmapParticles[].SequenceParameters.YTiles` | i32 | 0,1 |
| `BitmapParticles[].SequenceParameters.FPS` | f32 | 0,10 |
| `BitmapParticles[].Material` | id (8) | link; zero in 0 of 4 |
| `BitmapParticles[].MaxParticles` | i32 | 0,20 |
| `BitmapParticles[].TimeToStart` | i32 (always 0) | 0 |
| `BitmapParticles[].Life` | f32 0 | 0,0.02,0.1; 0 |
| `BitmapParticles[].Creation` | struct |  |
| `BitmapParticles[].Creation.Rate` | f32 | 0,10 |
| `BitmapParticles[].Creation.Variation` | i32 (always 0) | 0 |
| `BitmapParticles[].Creation.OverLife` | list<8B: f32 f32> | 0,1; 0,1 |
| `BitmapParticles[].Size` | struct |  |
| `BitmapParticles[].Size.AspectRatio` | f32 | 0,1 |
| `BitmapParticles[].Size.Size` | f32 | 0..0.06 |
| `BitmapParticles[].Size.Variation` | i32 (always 0) | 0 |
| `BitmapParticles[].Size.OverLife` | list<8B: f32 f32> | 0,0.2,1; 0,1 |
| `BitmapParticles[].Velocity` | struct |  |
| `BitmapParticles[].Velocity.SpeedDirection` | 0 f32 0 | 0; 0,1; 0 |
| `BitmapParticles[].Velocity.Velocity` | i32 (always 0) | 0 |
| `BitmapParticles[].Velocity.Variation` | i32 (always 0) | 0 |
| `BitmapParticles[].Velocity.OverLife` | list<8B: f32 f32> | 0,1; 0,1 |
| `BitmapParticles[].Weight` | struct |  |
| `BitmapParticles[].Weight.Weight` | i32 (always 0) | 0 |
| `BitmapParticles[].Weight.Variation` | i32 (always 0) | 0 |
| `BitmapParticles[].Weight.OverLife` | list<8B: f32 f32> | 0,1; 0,1 |
| `BitmapParticles[].Opacity` | struct |  |
| `BitmapParticles[].Opacity.Opacity` | f32 | 0,0.1,0.2 |
| `BitmapParticles[].Opacity.Variation` | i32 (always 0) | 0 |
| `BitmapParticles[].Opacity.OverLife` | list<8B: f32 f32> | 0..1; 0,1 |
| `BitmapParticles[].Color` | list<8B: f32 rgba> | 0..1; c6e2ff00,ff804000,ffff8000 |
| `BitmapParticles[].RandomMotion` | struct |  |
| `BitmapParticles[].RandomMotion.RandomInterval` | zero[2] | 0; 0 |
| `BitmapParticles[].RandomMotion.Dispersion` | zero[2] | 0; 0 |
| `BitmapParticles[].RandomMotion.Renormalize` | bool | true 0 / 4 |
| `BitmapParticles[].WindCoef` | f32 | 0,1 |
| `BitmapParticles[].InertiaCoef` | i32 (always 0) | 0 |
| `BitmapParticles[].GlobalColorScale` | rgba | 3e4ccccd,3e99999a |
| `BitmapParticles[].GlobalColorFactor` | i32 (always 0) | 0 |
| `BitmapParticles[].LinkToEmitor` | bool | true 4 / 4 |
| `BitmapParticles[].UTiles` | f32 | 0,1 |
| `BitmapParticles[].VTiles` | f32 | 0,1 |
| `NoActionMatureOutOfFrustum` | bool | true 0 / 4 |
| `RenderOnlyInReflection` | bool | true 0 / 4 |

## Torpedo bubbles

(2026-12-15, read with `opensh_assets::particle_gen` in all three sets; values Confirmed,
roles Likely; sizes, speeds and areas in the generators' units, `GlobalScale` factors
applied by the reader.)

- **Eject.** Every boat's `wpn_SubTorpedoSys.eject_effect` names the same id, the only node
  (`torpedo_eject`) of the library's torpedo-eject `.dat` (all three sets). One node, two
  `ParticleGenerator`s: `LifeTime` 10, `RunMode` 0, `VisibleUnderWater` true, `GlobalScale`
  life 1.5, density 2, velocity 1.3, weight 1, size 0.7; `EmissionArea` 0.08 / 6° and
  0.03 / 6°. Six bitmaps on the two bubble textures (`bubbles01`, `bubbles02`), all moving
  along (0, 0, −1) (forward out of the tube), white, colour scale 0.7 (OAE 1): (a) life 0.3,
  rate 60 falling to 0 by 0.03 of the generator's life, size 0.1, speed 0.05, opacity 0.55;
  (b) life 5 ± 0.15, rate 60 (2 → 0 by 0.06), size 0.1 ± 0.04 growing to 3×, speed 0.15 ±
  0.1 slowing, weight −0.4 rising in, opacity 0.7 ± 0.2 over a 0.2 / 0.5 / 0.6 / 0.1 / 0
  curve; (c) life 0.4, rate 100, size 0.1 at 2×, aspect 0.5, speed 0.3, weight −0.5,
  opacity 1; (d) like (b) at rate 120, weight −0.5, cap 600; (e) life 1.2 ± 0.3, rate 100
  (1 → 0 by 0.07), size 0.08 ± 0.05, opacity 0.4 ± 0.4 appearing at 0.21 of its life; (f)
  life 0.2, rate 100, size 0.09, opacity 0.3. About 360 particles in all at density 1.
- **Trail.** Each torpedo model's `…_trail` node carries one `ParticleGenerator`: `LifeTime`
  0 (runs while the torpedo does), `RunMode` 2, emission area 0, `VisibleUnderWater` true;
  three bitmaps on `$bubble01` (cloud with small spots), `$bubble01_alpha` and
  `$bubble02_alpha`, moving up at 0.2. Stock: all eleven alike, `GlobalScale` life 1.5,
  density 1.4, velocity 1.2, weight 2, size 1; life 1.5, rates 50 / 40 / 16, caps 160 /
  130 / 52, sizes 0.04 / 0.06 / 0.06, weight −0.1 (variation 0.05 / 0.01 / 0.01), opacity
  0.5, colour e4f1f3, colour scale 0.7, inertia 0.2. OAE and GWX: the steam types (straight,
  FaT, LuT) as stock but life 3 (4.5 s with the scale) and caps 320 / 260 / 104; the G7ut as
  stock; the electric types (G7e and its pattern and acoustic variants) `GlobalScale` life
  1.4, density 0.5, velocity 1, weight 1, size 2; life 0.75, rates 20 / 35 / 10, caps 22 /
  37 / 11, size 0.06, opacity 0.3, colours a6d0d7 / a6d0d7 / e4f1f3, inertia 0: a faint
  short trail.
- **Hull.** The boat models carry `@Secondary_bubbles_…` nodes (the VIIC 16, the XXI 17,
  the IID 15; the packs' subs all have them, their other submersibles none), offsets in
  metres from the model root, most on the casing (VIIC: y 0.6–1.76, z −29 to +27). Each:
  `LifeTime` 10 or 5, `RunMode` 1, area 0.05 / 2°, `GlobalScale` life 1.5, density 0.8 (or
  1.2 / 1.2, 1 / 1); one bitmap on `$bubble_01` (single bubble), cap 20 or 30, life 2 (or
  1.5 ± 0.2), rate 20 or 30, size 0.01, speed 0.1 up, weight −0.2, opacity 0.9 over 0.3 →
  1 → 0, white: single small bubbles rising off the dived boat. Every node has
  `VisibleUnderWater` `Under` true; the stock VIIC's generators are byte-identical in all
  three sets. (2026-12-16) The boat models' other controllers are the caustics, shadow,
  mip-map bias and water reflection ones: nothing in the data switches the nodes by speed,
  depth or height (*Likely*: they run whenever the node is under the sea).

OpenSH reads the eject and trail links (`opensh_app::torpedo_bubbles`) and the hull nodes
(`opensh_app::hull_bubbles`), drawn as `documentation/rendering/moving-parts.md`, "Torpedo
launches", and `propeller-wash.md`, "Hull bubbles", describe.
