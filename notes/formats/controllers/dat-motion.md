# `.dat` controller schemas: motion, animation and physics helpers

Split by topic from the controller-classes note; status, provenance, file counts and open questions: [overview.md](overview.md).

#### `AxisRotation`

Rotation about an axis: `RotationSpeed` (120), `RotationInertia` (0.1), `Radius`, `Angles.Min/Max` (degrees), `Axe` (0/1). `GenericAxisRotation` and `RandomGenericAxisRotation` are variants.

36 bodies.

| Property | Type | Values |
|---|---|---|
| `RotationSpeed` | f32 | 0,120 |
| `RotationInertia` | f32 | 0,0.1 |
| `Radius` | f32 | 0..0.5 |
| `Angles` | struct |  |
| `Angles.Min` | f32 | -120..0 |
| `Angles.Max` | f32 | 0..90 |
| `Axe` | i32 | 0,1 |

#### `BezierWP`

Bezier path waypoint: `Link` (next waypoint node; 96 of 174 non-zero, all resolve to nodes), `Tangent`, `Speed` (0..300), `WaitTime`, `Flags` (1), `Events` (empty). 58 per data set.

174 bodies.

| Property | Type | Values |
|---|---|---|
| `Link` | id (8) | link; zero in 78 of 174 |
| `Tangent` | f32[3] | -26.9897..19.9656; -10.5562..11.8553; -151.226..68.7679 |
| `Speed` | f32 | 0..300 |
| `WaitTime` | i32 (always 0) | 0 |
| `Flags` | i32 | 0,1 |
| `Events` | (empty value) |  |

#### `BirdCtrl`

No properties.

3 bodies.

| Property | Type | Values |
|---|---|---|


#### `ExtAnimCtl`

`MinValue`, `MaxValue`, `AnimName` (animation name). Plays the clip (`AnimationObject` of the same file, else of an
`.anm`) named by `AnimName` on the subtree of its target node; `MinValue..MaxValue` is the controlling quantity's range
(elevation degrees for `…_vert` clips, 0..360 bearing for `…_oriz`) mapped onto the clip's time, Likely linearly (details
and counts in [../anm.md](../anm.md), "What drives which clip"; OpenSH reader 2026-12-11).

693 bodies.

| Property | Type | Values |
|---|---|---|
| `MinValue` | f32 | -10,-5,0 |
| `MaxValue` | f32 | 0..360 |
| `AnimName` | string | e.g. `P_3iS_01`, `P_3iS_00`, `P_40mm_02` |

#### `FollowParent`

`Translation`/`Rotation` three 0/1 flags, `Default` (6 values).

101 bodies.

| Property | Type | Values |
|---|---|---|
| `Translation` | u8[3] | 000000, 010001, 010101 |
| `Rotation` | u8[3] | 000000, 000100, 010101 |
| `Default` | 0 f32 0 0 f32 f32 | 0; 0,0.1,4; 0; 0; -90,0; -90,0 |

#### `FreeMove`

Free-camera movement constants (speeds, inertias, angles, `MaxHeight`). `SphericalMove` embeds the same struct.

31 bodies.

| Property | Type | Values |
|---|---|---|
| `MoveSpeed` | f32 | 0..4.5 |
| `MoveInertia` | f32 | 0..0.2 |
| `MoveRun` | f32 | 0..9 |
| `RotationSpeed` | f32 | 0..120 |
| `RotationInertia` | f32 | 0..0.21 |
| `RotationRun` | f32 | 0,2 |
| `InclAngle` | f32 | 0,0.1,7 |
| `InclInertia` | f32 | 0,0.1,0.5 |
| `MaxAngle` | f32 | 0..105 |
| `MaxHeight` | f32 | 0..10000 |

#### `GenHeightControl`

`Min`, `Max`; `GenSpeedControl` likewise (non-Fast variants of the `.val` classes).

9 bodies.

| Property | Type | Values |
|---|---|---|
| `Min` | f32 | -0.3,-0.17,0 |
| `Max` | f32 | 0,0.2,0.4 |

#### `GenSpeedControl`

`Min`, `Max`.

11 bodies.

| Property | Type | Values |
|---|---|---|
| `Min` | f32 | 0,0.1 |
| `Max` | f32 | 0..0.5 |

#### `GenericAxisRotation`

As `AxisRotation`.

4 bodies.

| Property | Type | Values |
|---|---|---|
| `RotationSpeed` | f32 | 0,5 |
| `RotationInertia` | f32 | 0,0.1 |
| `Angles` | struct |  |
| `Angles.Min` | f32 | -40,0,270 |
| `Angles.Max` | f32 | 0,40,90 |
| `Axe` | i32 | 0,1 |

#### `LookAt`

No properties.

529 bodies.

| Property | Type | Values |
|---|---|---|


#### `MechShocksPendulum`

`CMechPendulum.CElasticPendulum` (`Elasticity`, `Dumper`, `MaxAngle`), `Coef`. `ShocksCollision` and `RotSpring` are sibling spring/pendulum parameter sets.

17 bodies.

| Property | Type | Values |
|---|---|---|
| `CMechPendulum` | struct |  |
| `CMechPendulum.CElasticPendulum` | struct |  |
| `CMechPendulum.CElasticPendulum.Elasticity` | f32 | 0,1 |
| `CMechPendulum.CElasticPendulum.Dumper` | f32 | 0,0.7,0.8 |
| `CMechPendulum.CElasticPendulum.MaxAngle` | f32 | 0..90 |
| `Coef` | f32 | 0,0.5 |

#### `MeshAnimation`

No properties; marks meshes with vertex-morph tracks (see ../anm.md).

742 bodies.

| Property | Type | Values |
|---|---|---|


#### `MngExtAnim`

`MinValue`, `MaxValue`, `AnimGroup`, `AnimList` (list of animation names), optional `AnimName`. On ship-gun roots;
`AnimList` names the gun-crew clips that the gun's `ExtAnimCtl` controllers play (one per crew dummy); the manager's own
role is Unknown (not used by OpenSH yet).

202 bodies.

| Property | Type | Values |
|---|---|---|
| `MinValue` | f32 | -5,0 |
| `MaxValue` | f32 | 0..75 |
| `AnimName` | string | e.g. `4iD16`, `4iS16`, `4iD` *(31/202)* |
| `AnimGroup` | string | e.g. `3iS`, `4iS`, `47iST` *(200/202)* |
| `AnimList` | list of strings | e.g. `P_3iS_01`, `P_3iS_00`, `P_40mm_02` *(200/202)* |

#### `RandomGenericAxisRotation`

Min/Max rotation speed and delay, `RotationInertia`, `Angles`, `Axe` (OAE, 1 body).

1 bodies.

| Property | Type | Values |
|---|---|---|
| `MinimumRotationSpeed` | f32 | 0,130 |
| `MaximumRotationSpeed` | f32 | 0,160 |
| `MinimumRotationDelay` | f32 | 0,5 |
| `MaximumRotationDelay` | f32 | 0,15 |
| `RotationInertia` | f32 | 0,0.1 |
| `Angles` | struct |  |
| `Angles.Min` | i32 (always 0) | 0 |
| `Angles.Max` | f32 | 0,359 |
| `Axe` | i32 | 0,1 |

#### `RestrictedRotation`

`Azimunth` and `Elevation` Min/Max, `Tight`, `Targetable`.

30 bodies.

| Property | Type | Values |
|---|---|---|
| `Azimunth` | struct |  |
| `Azimunth.Min` | f32 | -180,-30,0 |
| `Azimunth.Max` | f32 | 0,30,180 |
| `Elevation` | struct |  |
| `Elevation.Min` | f32 | -90..0 |
| `Elevation.Max` | f32 | 0..90 |
| `Tight` | bool | true 20 / 30 |
| `Targetable` | bool | true 9 / 30 |

#### `RotSpring`

`Spring.Elasticity`, `Spring.Friction`, `Target_point`.

11 bodies.

| Property | Type | Values |
|---|---|---|
| `Spring` | struct |  |
| `Spring.Elasticity` | f32 | 0,20 |
| `Spring.Friction` | f32 | 0,10 |
| `Target_point` | f32[3] | -0.025,0; -0.05,0; 0..0.17 |

#### `ShocksCollision`

`CElasticPendulum`, `Coef`.

15 bodies.

| Property | Type | Values |
|---|---|---|
| `CElasticPendulum` | struct |  |
| `CElasticPendulum.Elasticity` | f32 | 0..50 |
| `CElasticPendulum.Dumper` | f32 | 0..1 |
| `CElasticPendulum.MaxAngle` | f32 | 0,15,45 |
| `Coef` | f32 | 0,0.03,0.2 |

#### `SphericalMove`

Embedded `FreeMove` struct.

7 bodies.

| Property | Type | Values |
|---|---|---|
| `FreeMove` | struct |  |
| `FreeMove.MoveSpeed` | f32 | 0,3 |
| `FreeMove.MoveInertia` | f32 | 0,0.05 |
| `FreeMove.MoveRun` | f32 | 0,7 |
| `FreeMove.RotationSpeed` | f32 | 0,120 |
| `FreeMove.RotationInertia` | f32 | 0,0.2 |
| `FreeMove.RotationRun` | f32 | 0,2 |
| `FreeMove.InclAngle` | i32 (always 0) | 0 |
| `FreeMove.InclInertia` | i32 (always 0) | 0 |
| `FreeMove.MaxAngle` | f32 | 0,90 |
| `FreeMove.MaxHeight` | f32 | 0,10000 |

#### `StateMachineCtl`

`GraphName` (state-machine graph name), `ShowDebug`, `DebugDefault`.

849 bodies.

| Property | Type | Values |
|---|---|---|
| `GraphName` | string | e.g. `POSWatchR`, `POSWatch`, `UzoOfficerR` |
| `ShowDebug` | i32 (always 0) | 0 |
| `DebugDefault` | bool | true 0 / 849 |

#### `StaticObject`

`SquareLength` (optional); revision 1000 in 149 of 165.

165 bodies.

| Property | Type | Values |
|---|---|---|
| `SquareLength` | f32 | 0,20,200 *(159/165)* |

#### `SubFolow`

`Y` (0.7).

3 bodies.

| Property | Type | Values |
|---|---|---|
| `Y` | f32 | 0,0.7 |

#### `SynchroMesh`

No properties. On nodes whose mesh plays its file's own morph track, like `MeshAnimation`
(`notes/formats/anm.md`, "Mesh morphs in `.dat` files").

139 bodies.

| Property | Type | Values |
|---|---|---|


#### `TerrainCollider`

`Radius`.

7 bodies.

| Property | Type | Values |
|---|---|---|
| `Radius` | f32 | -0.09,0,0.1 |
