# Rain, lightning and lens droplets in the data

| | |
|-|-|
| **Status** | Confirmed (values and textures as stored, in all three sets); Likely (the light's colour byte order, the units); Our reading (how the engine combines them, marked below) |
| **Provenance** | Bytes of `data/scene.dat` (`Rain`, `Flash`, `Clouds` controllers), `data/Library/particles.dat`, `data/Library/Materials.dat`, `data/Cfg/Effects.cfg`, `data/Misc/WaterDroplets*.tga`, `data/Misc/CloudsTransition.tga` and the packs' effect libraries in stock, OAE and GWX (2026-12-15): controller trees decoded with `opensh-inspect scene --values`, textures decoded and viewed; read by `opensh_world::storm` and checked by the real-data test `real_storm_data` (`opensh-world`, its images in `tools/local/rain/data/<set>/`). The sound table's thunder records: the real-data test `real_sound_thunder_of_each_lightning_effect` (`opensh-gamesound`). Compared with the observer's rain and storm screenshots of the original (`../observed/presentation/storm.md`). |
| **Files** | the five above per set; `EffectsProximityCtrl` in the packs' effect libraries (OAE one library, GWX one). |
| **OpenSH parser** | `opensh_world::storm` (`RainData`, `LightningData`, `DropletData`, `Strike`); game side `opensh_app::storm`; renderer: `documentation/rendering/storm.md`. |

Container and controller classes: `dat/README.md`, `controllers/dat-rendering.md`,
`controllers/dat-particle-generator.md`. The sky scene's other keys: `sky-scene.md`.

## `Rain` controller (`data/scene.dat`)

| Key | Stock | OAE | GWX |
|---|---|---|---|
| `DropsNumber` | 2000 | 2000 | 2000 |
| `FallSpeed` | 0.7 | 0.6 | 0.7 |
| `RainIntensityChangeSpeed` | 0.01 | 0.017 | 0.017 |
| `MinSize`, `MaxSize` | 0.02, 0.08 | 0.03, 0.04 | 0.02, 0.08 |
| `HeadColor`, `HeadAlpha` | (0.66, 0.79, 0.89), 0.25 | grey, 0.15 | 0.1 alpha |
| `TailAlpha` | 0 | 0.12 | 0 |

Also a `RandomWind` structure. Units: model units (10 m, Likely) and seconds. The renderer's
rain (`documentation/rendering/weather.md`) keeps its own observed fit; these values are
read but not yet used for the streaks (our choice: the observed fit matches the shots).

## `Flash` controller: lightning

All three sets: `EffectNames` `@Lightning01` … `@Lightning04`, `Height` 20, `MinDistance`
120, `MaxDistance` 180, `MinTime` 10, `MaxTime` 20. Our reading: a flash every 10–20 s,
1.2–1.8 km from the eye (model unit 10 m), standing 200 m high.

Each effect is an object-particle node in `data/Library/particles.dat` whose object is a
point light in `data/Library/Materials.dat` (`lightning_omni01` …, light kind 2):

| | Value (all sets) |
|---|---|
| Colour bytes | stored (unused, B, G, R): RGB (192, 203, 254), a blue-white (Likely: the stock `SunLight` reads warm white and the packs' distress flare red in that order) |
| Intensity, range | 1.2, 100 (model units) |
| Scalar track | the intensity over time: 31 keys over 1 s, 1.0 … 1.4, the first equal to the stored intensity (our reading: the intensity animated, not a factor) |
| Object life | 0.5 s |

and three child particle generators:

| Child | Texture | Size × `SizeScale` | Opacity | Life | Blending, alignment |
|---|---|---|---|---|---|
| `@lightning_systemNN` (the bolt) | `lightningNN_add.tga` 256×512 | 15, aspect 2 | 0.7 ± 0.1; curve (0, 1), (0.4, 1), (0.7, 0.1), (0.85, 0), (1, 0) | 0.2 s; `Rate` 10 for `LifeTime` 0.5 s, at most 6 | 1 (added), 0 (facing the camera); `RefPoint` (0.51, 0.84) |
| `@lightning_reflection_on_skyNN` | `twirl_soft_big_blur.tga` | 12 × 10 = 120 | 0.3; curve (0, 1), (0.8, 1), (1, 0) | 0.5 s; size up to full by 1.1 % of the life | 0 (blended), 2 (flat); `DepthBias` 20 |
| `@lightning_reflection_on_waterNN` | `twirl_soft_big.tga` | 5 × 10 = 50 | 0.2; same curve | 0.3 s | 0, 2 |

The glow textures (128², all sets): colour plain white (stock 255, packs 249), the shape
in the alpha only: a cloudy blob, alpha at most 182 (sky) and 241 (water), mean over the
radius rising from about 70 at the centre to 120 at 0.35 of the radius, then falling to
about 25 at 0.85 and 5 at the rim. The bolt textures are opaque (alpha 255), the bolt in the
colour on black.

Our reading: the bolt's `RefPoint` is the texture point standing at the flash's height
(near its foot); the sky glow lies under the cloud base over the flash, the water glow on
the sea under it. The sound table plays `Particles.P21_@Lightning01` …
`P24_@Lightning04` (`Thunder_1` … `Thunder_4`; OAE also `_hyd` variants) for the effects.

No observation shows lightning: the observer's storm shots (external camera, day) have
none (`../observed/presentation/storm.md`).

## Cloud transition (`Clouds` controller)

`CloudsTransitionTextureName` `CloudsTransition.tga`: 64², white, alpha a horizontal ramp
0 … 245 from left to right, every row the same (all sets). No duration or speed is stored:
our reading is a mask the deck's change sweeps along, at the pace the weather changes.

## Lens droplets

- `data/Cfg/Effects.cfg` `[WaterDroplets]`: `DifractionCoef` 0.03, `WaterSpeed` 3,
  `MaxBlurMipMap` 4 (all sets).
- `data/Misc/WaterDroplets.tga`: stock and OAE 32², 24-bit: R, G an offset around 128
  (neutral), B ≈ 130, about 16 round blobs each a constant offset — a normal map of drops.
  GWX 512×256 RGBA: a sheet of drops with running streaks, alpha where there is water. OAE
  also has `WaterDroplets2.tga` 512×256.
- `EffectsProximityCtrl` (packs only): per effect, `DropletsMinimumDistance`,
  `DropletsSizeScale`, `DropletsMaxDuration`, `DropletsPerSec` — e.g. `ShipNoseSplash`,
  `BulletSplash`, `DC_WaterExplosion`, `Torpedo_explosion`, the wake streams (OAE about a
  dozen effects, GWX one). Our reading: an effect bursting within the distance splashes the lens.
  Values (read by `opensh-world`'s `real_storm_data`): OAE `BAZA_FX_ShipNoseSplash` 1,
  `DC_WaterExplosion` 15, `DC_WaterImpact` 4, `BulletSplash` 1, `Torpedo_explosion` 20,
  `BAZA_Splash_obuz` 10, `water_interaction` 5, the five `BAZA_Siaj` streams 1; GWX only
  `BAZA_FX_ShipNoseSplash` 1. Every entry has `DropletsSizeScale` 1 and
  `DropletsMaxDuration` 1; `DropletsPerSec` 3 (the 1-unit ones and `water_interaction`), 5,
  8, 10 and 15 (growing with the distance). OpenSH uses the distances as the reach of
  spray at the lens (`documentation/rendering/storm.md`, "Lens droplets").

No observation shows drops on a lens: the observer's rain shots are from the external
camera, which shows none.
