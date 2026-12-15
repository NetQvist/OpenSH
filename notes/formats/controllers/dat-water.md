# `.dat` controller schemas: water surface, underwater and floating

Split by topic from the controller-classes note; status, provenance, file counts and open questions: [overview.md](overview.md).

#### `Caustics`

`ScaleX`, `ScaleY`, `OffsetY`, `ScaleZ`, `FPS` (5..16): underwater light pattern.

`FPS` is 16 on almost all bodies (stock 209 of 211); `data/Misc/caustics.tga` is a 1 × 4 sheet of
alike frames, so `FPS` reads as the flip-book's frame rate (Likely; survey in
[dat-rendering.md](dat-rendering.md), "Texture animation in the data").

1425 bodies.

| Property | Type | Values |
|---|---|---|
| `ScaleX` | f32 | 0,0.5,1 |
| `ScaleY` | f32 | -7..1 |
| `OffsetY` | f32 | -0.4..1.5 |
| `ScaleZ` | f32 | 0..3 |
| `FPS` | f32 | 0..16 |

#### `FloatingObject`

No properties.

57 bodies.

| Property | Type | Values |
|---|---|---|


#### `UnderWaterFloatingObject`

No properties.

3 bodies.

| Property | Type | Values |
|---|---|---|


#### `VisibleUnderWater`

`Under` bool (897 of 3964 true).

3964 bodies.

| Property | Type | Values |
|---|---|---|
| `Under` | bool | true 897 / 3964 |

#### `WaterInteraction`

`StopAllParticles`, `CreateObject` (effect node link; 3572 of 4161 resolve), `WorldLink`, `Depth`, `DeleteMe`.

4161 bodies.

| Property | Type | Values |
|---|---|---|
| `StopAllParticles` | bool | true 3587 / 4161 |
| `CreateObject` | id (8) | link (effect node; 3572 of 4161 resolve) |
| `WorldLink` | bool | true 557 / 4161 |
| `Depth` | f32 | -10.09..0.15 |
| `DeleteMe` | bool | true 576 / 4161 |

#### `WaterReflection`

`ClipHeight`, `Reflection`, `Refraction` (u8 0/1/2: 7891/124/1), `FrustumTest`, `MinVisDim`, `MaxVisDim`, optional `MaxVisDistance`. Most frequent class (8016 bodies).

8016 bodies.

| Property | Type | Values |
|---|---|---|
| `ClipHeight` | f32 | -1046478848..16777216 |
| `Reflection` | bool | true 3839 / 8016 |
| `Refraction` | u8 | values 0,1,2 |
| `FrustumTest` | bool | true 7011 / 8016 |
| `MinVisDim` | f32 | 0..3 *(7950/8016)* |
| `MaxVisDim` | f32 | 0..14 *(7950/8016)* |
| `MaxVisDistance` | f32 | 0..1500 *(3170/8016)* |

#### `WaterSurfaceTransition`

`Diving`, `UsePreciseWaterHeight`, `Depth` (mods).

62 bodies.

| Property | Type | Values |
|---|---|---|
| `Diving` | bool | true 14 / 62 |
| `UsePreciseWaterHeight` | bool | true 51 / 62 |
| `Depth` | i32 (always 0) | 0 |
