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

Per set: stock 9, OAE 14, GWX 13, all in the particle library. OpenSH:
`opensh-assets::particle_gen` (read with the effect's nodes), used by
`opensh-render::effects::data_effect` (`EffectChoice`, `RootChoices`).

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

What it links (checked in the three sets): the controller sits on a gun's library root (stock
`GUNS_SUB`: the 2 cm twin, 3.7 cm, 8.8 cm and the other boat guns), and its `Object` is the
name of a root node of the same library file that is a damaged copy of the gun (stock
`20mmTwin_UFlak_High01`, `88mm_UDeck_Gun_High01_DM`, `37mmM_UFlak_High01_DM`, …: the same
hierarchy under a `…01` / `_DM` name, the 2 cm twin's without barrels; Likely the model left
where the gun is destroyed, *confidence*: the link resolves, what the copy is for is our
reading of the controller's name). GWX's ship guns (`WW_USN`) name roots such as
`5in51_mk13_destroyed` and `…_inactive` the same way. The `Object` values on the child nodes
(`<…_Fork> 01`, `<…_Body>…`) name child nodes of such a copy; the one `Damage_37mmSA_UFlak_High_Body`
resolves to no node in any set. The separate `Damage_*` library files (stock: 2 cm twin,
3.7 cm M, 8.8 cm; the mods carry no file of their own) are named by no `Object`: OpenSH no
longer uses them. The wreck is the model the gun's `ObjectRemains` entry names, looked up
among all library files;
the dangling `Damage_37mmSA_UFlak_High_Body` is on a child node, which OpenSH does not read
(`documentation/rendering/moving-parts.md`, "Wrecked guns").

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

Per set: stock 6, OAE 7, GWX 13 (the fires and their smoke, the funnel smokes,
`@helix_bubbles`, OAE's `#White_smoke`). OpenSH: read onto each generator at or below its node
(`opensh-render::effects::data_effect::StrengthScaling`); no source value is handed over yet.
| `Scale` | f32 | 0,1 |

`ParticleGenerator`: [dat-particle-generator.md](dat-particle-generator.md). `TrailParticleGenerator` and the torpedo bubbles: [dat-trail-particles.md](dat-trail-particles.md).
