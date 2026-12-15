# `.dat` controller schemas: materials, shadows and lights

Split by topic from the controller-classes note; status, provenance, file counts and open questions: [overview.md](overview.md).

#### `AnimatedTexture`

Texture-sheet animation (3 mod bodies): `XTiles`, `YTiles`, `Tiles_number`, `Speed`, `PlayMode`, `StartDelay`, `ReverseDelay`, `TexUnit`.

3 bodies.

| Property | Type | Values |
|---|---|---|
| `XTiles` | i32 | 0,2 |
| `YTiles` | i32 | 0,2 |
| `Tiles_number` | i32 | 0,4 |
| `Speed` | f32 | 0,0.0003,0.0009 |
| `PlayMode` | i32 | 0,1 |
| `StartDelay` | i32 (always 0) | 0 |
| `ReverseDelay` | f32 | 0,5e+06 |
| `TexUnit` | i32 | 0,1 |

#### `BumpMap`

Bump-map parameters: `LightDirection` (2 angles), `AmbientColor`, `AmbientScale`, `ParallelColor`, `ParallelScale`, `SpecularColor` (a float 0..3 despite the name), `SpecularExponent`, `BackLightFactor`, `Inverse`, `UTangent`. Colours are u32 `0xRRGGBBAA`.

163 bodies.

| Property | Type | Values |
|---|---|---|
| `LightDirection` | f32[2] | -60..280; 0..90 |
| `AmbientColor` | rgba | 20202000,20202080,30282500 |
| `AmbientScale` | f32 | 0..1.4 |
| `ParallelColor` | rgba | ffffff00,ffffffff,64646400 |
| `ParallelScale` | f32 | 0..1 |
| `SpecularColor` | f32 | 0..3 |
| `SpecularExponent` | f32 | 0..50 |
| `BackLightFactor` | f32 | 0..0.6 |
| `Inverse` | bool | true 157 / 163 |
| `UTangent` | bool | true 138 / 163 |

#### `ConfigureBumpMap`

Four BumpMap structs `Body`, `Head`, `Eyes`, `Helm` (crew characters).

686 bodies.

| Property | Type | Values |
|---|---|---|
| `Body` | struct |  |
| `Body.LightDirection` | f32[2] | -90..185; 0..90 |
| `Body.AmbientColor` | rgba | 20202000,2a2a2a00,30282500 |
| `Body.AmbientScale` | f32 | 0..1 |
| `Body.ParallelColor` | rgba | c0c0c000,ffffff00,6a6a6a00 |
| `Body.ParallelScale` | f32 | 0..1 |
| `Body.SpecularColor` | f32 | 0..3 |
| `Body.SpecularExponent` | f32 | 0..20 |
| `Body.BackLightFactor` | f32 | 0..1 |
| `Body.Inverse` | bool | true 650 / 686 |
| `Body.UTangent` | bool | true 36 / 686 |
| `Head` | struct |  |
| `Head.LightDirection` | f32[2] | -60..190; 0..90 |
| `Head.AmbientColor` | rgba | 20202000,2a2a2a00,30282500 |
| `Head.AmbientScale` | f32 | 0..1 |
| `Head.ParallelColor` | rgba | c0c0c000,ffffff00,5f5f5f00 |
| `Head.ParallelScale` | f32 | 0..1 |
| `Head.SpecularColor` | f32 | 0..6 |
| `Head.SpecularExponent` | f32 | 0..12 |
| `Head.BackLightFactor` | f32 | 0..1 |
| `Head.Inverse` | bool | true 584 / 686 |
| `Head.UTangent` | bool | true 607 / 686 |
| `Eyes` | struct |  |
| `Eyes.LightDirection` | f32[2] | -60..180; 0..90 |
| `Eyes.AmbientColor` | rgba | 20202000,2a2a2a00,30282500 |
| `Eyes.AmbientScale` | f32 | 0..1 |
| `Eyes.ParallelColor` | rgba | c0c0c000,ffffff00,7f7f7f00 |
| `Eyes.ParallelScale` | f32 | 0..1 |
| `Eyes.SpecularColor` | f32 | 0..6 |
| `Eyes.SpecularExponent` | f32 | 0..20 |
| `Eyes.BackLightFactor` | f32 | 0..1 |
| `Eyes.Inverse` | bool | true 650 / 686 |
| `Eyes.UTangent` | bool | true 686 / 686 |
| `Helm` | struct |  |
| `Helm.LightDirection` | f32[2] | -90..185; 0..90 |
| `Helm.AmbientColor` | rgba | 20202000,2a2a2a00,30282500 |
| `Helm.AmbientScale` | f32 | 0..1 |
| `Helm.ParallelColor` | rgba | c0c0c000,ffffff00,7f7f7f00 |
| `Helm.ParallelScale` | f32 | 0..1 |
| `Helm.SpecularColor` | f32 | 0..16 |
| `Helm.SpecularExponent` | f32 | 0..50 |
| `Helm.BackLightFactor` | f32 | 0..1 |
| `Helm.Inverse` | bool | true 546 / 686 |
| `Helm.UTangent` | bool | true 679 / 686 |

#### `DynamicShadow`

`Light` link to the light node (476 of 480 non-zero, all nodes).

480 bodies.

| Property | Type | Values |
|---|---|---|
| `Light` | id (8) | link; zero in 4 of 480 |

#### `DynamicShadowCast`

`UseObjectVisibility` (true in 2 of 1883).

1883 bodies.

| Property | Type | Values |
|---|---|---|
| `UseObjectVisibility` | bool | true 2 / 1883 |

#### `Flash`

`Debug`, `EffectNames` (list), `Height`, `MinDistance`, `MaxDistance`, `MinTime`, `MaxTime` (lightning; the effects, their light and sprites: `../storm.md`).

3 bodies.

| Property | Type | Values |
|---|---|---|
| `Debug` | bool | true 0 / 3 |
| `EffectNames` | list of strings | `@Lightning01` … `@Lightning04` |
| `Height` | f32 | 0,20 |
| `MinDistance` | f32 | 0,120 |
| `MaxDistance` | f32 | 0,180 |
| `MinTime` | f32 | 0,10 |
| `MaxTime` | f32 | 0,20 |

#### `InteriorLight`

`DayLightColor`, `NightLightColor`; targets are light nodes (34/34).

34 bodies.

| Property | Type | Values |
|---|---|---|
| `DayLightColor` | rgba | 82828200,847e6300,8c8c8c00 |
| `NightLightColor` | rgba | be291e00,ffffff00,0b0b0900 |

#### `LightEffect`

`Categories` = array of arrays of keys (`Value` f32, `Time` f32), `SetToPlay`; light flicker patterns. Targets lights.

34 bodies.

| Property | Type | Values |
|---|---|---|
| `Categories` | array |  |
| `Categories[]` | array |  |
| `Categories[][].Value` | f32 | 0..6 |
| `Categories[][].Time` | f32 | 0..3 |
| `SetToPlay` | i32 (always 0) | 0 |

#### `MinRenderDim`

`MinRenderDim` (1..500).

725 bodies.

| Property | Type | Values |
|---|---|---|
| `MinRenderDim` | f32 | 0..500 |

#### `MipMapBias`

`Bias` (-1/-0.5); targets materials.

150 bodies.

| Property | Type | Values |
|---|---|---|
| `Bias` | f32 | -1,-0.5,0 |

#### `RayTracedHalo`

`Halo` bool.

984 bodies.

| Property | Type | Values |
|---|---|---|
| `Halo` | bool | true 238 / 984 |

#### `SearchLightEffect`

`Angle`, `Color`, `Range`, `Atenuation.A/B`, `HaloSize`.

73 bodies.

| Property | Type | Values |
|---|---|---|
| `Angle` | f32 | 0,4,10 |
| `Color` | rgba | ffffff00 |
| `Range` | f32 | 0..500 |
| `Atenuation` | struct |  |
| `Atenuation.A` | f32 | 0,4,5 |
| `Atenuation.B` | f32 | 0,1,1.2 |
| `HaloSize` | f32 | 0..0.085 |

#### `SpecularMask`

No properties; targets materials.

346 bodies.

| Property | Type | Values |
|---|---|---|


#### `UnifiedRenderControler`

`MediumLODDistance`, `LowLODDistance`, feature switches, `Caustics` block (mods, 23).

23 bodies.

| Property | Type | Values |
|---|---|---|
| `MediumLODDistance` | f32 | 0,15 |
| `LowLODDistance` | f32 | 0,80 |
| `BumpEnable` | bool | true 16 / 23 |
| `SpecularMaskEnable` | bool | true 23 / 23 |
| `SelfOccEnable` | bool | true 19 / 23 |
| `UseSpecularFromDiffuse` | bool | true 8 / 23 |
| `Caustics` | struct |  |
| `Caustics.Enabled` | bool | true 12 / 23 |
| `Caustics.MaxAltitude` | f32 | 0..0.4 |
| `Caustics.MinAltitude` | f32 | -2.5,-1.6,0 |
| `Caustics.Strength` | f32 | 0..0.8 |
| `Caustics.Scale` | f32 | 0..0.2 |
| `Caustics.Speed` | f32 | 0..0.03 |
