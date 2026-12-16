# .val: fast generators and `Float`

Part of [val.md](../val.md) (the `.val` format); classes of the fast particle generators.

## `FastGenHeightControl`

`Min`, `Max` (height range -3..24). One per spray/wake node, always next to `FastGenSpeedControl`, `Float`, `VisibleUnderWater`, `FastParticleGenerator` (196 stock `.val` each); purpose Likely: height window in which the generator is active.

1558 bodies.

| Property | Type | Values |
|---|---|---|
| `Min` | f32 | -3..0.001 |
| `Max` | f32 | -0.29..24 |

## `FastGenSpeedControl`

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

## `FastParticleGenerator`

Compact particle emitter; same global fields as `ParticleGenerator` (see controllers/dat-particle-generator.md). `BitmapParticles[].Material` resolves to a material record in 2135/2135; `Color` is a curve of 12-byte keys (time, rgba, opacity).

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

## `Float`

`FloatingHeight` (-0.11..0.2), `ShipFrontAngle` (45..110).

1570 bodies.

| Property | Type | Values |
|---|---|---|
| `FloatingHeight` | f32 | -0.11..0.2 |
| `ShipFrontAngle` | f32 | 0..110 |
