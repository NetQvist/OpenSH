# `.dat` controller schemas: debris, effect choices and launchers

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

`ParticleGenerator`: [dat-particle-generator.md](dat-particle-generator.md). `TrailParticleGenerator` and the torpedo bubbles: [dat-trail-particles.md](dat-trail-particles.md).
