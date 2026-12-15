# `.dat` controller schemas: water surface, underwater and floating

Split by topic from the controller-classes note; status, provenance, file counts and open questions: [overview.md](overview.md).

#### `Caustics`

`ScaleX`, `ScaleY`, `OffsetY`, `ScaleZ`, `FPS` (5..16): underwater light pattern.

`FPS` is 16 on almost all bodies (stock 209 of 211); `data/Misc/caustics.tga` is a 1 × 4 sheet of
alike frames, so `FPS` reads as the flip-book's frame rate (Likely; survey in
[dat-rendering.md](dat-rendering.md), "Texture animation in the data").

Placements (the data, 2026-12-15, OpenSH survey `real_texanim_survey`; `ScaleX ScaleY
ScaleZ` / `OffsetY`): every body sits on a node with a mesh (stock 211 of 211; OAE and GWX
all but 3). Hull and superstructure meshes `0 −0.3…−1 1` / `0.4…0.6` (stock: `0 −1 1` /
0.4 on 94, `0 −0.8 1` / 0.43 on 52, `0 −0.5 1` / 0.5 on 33), the separate conning-tower models
`0 1 1` / 0.4, torpedoes and bombs `0 −7 3` / 0.8, the anti-submarine net `0.5 −0.2 1` /
−0.4 at `FPS` 5, the naval mine (and the packs' barrage balloon) `1 −0.9 1` / 1.5 at 12.
Each frame of the picture is a light network at its top fading to an even grey (about 100
of 255) at its bottom, mean 128. *Our reading* (not checked against the original): the
picture is laid along the node's axes, `ScaleY` and `OffsetY` placing the band down the
height (negative: the network at the top, the waterline side) and `ScaleX` / `ScaleZ`
running it across (`documentation/rendering/under-water.md`, "Caustics").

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
