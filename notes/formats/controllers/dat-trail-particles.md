# `.dat` controller schemas: `TrailParticleGenerator` and torpedo bubbles

Split by topic from the controller-classes note; status, provenance, file counts and open questions: [overview.md](overview.md). The other effect classes: [dat-effects.md](dat-effects.md); [dat-particle-generator.md](dat-particle-generator.md).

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

OpenSH reads the eject and trail links (`opensh_fxdata::torpedo_bubbles`) and the hull nodes
(`opensh_fxdata::hull_bubbles`), drawn as `documentation/rendering/moving-parts.md`, "Torpedo
launches", and `propeller-wash.md`, "Hull bubbles", describe.
