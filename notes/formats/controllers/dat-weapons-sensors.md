# `.dat` controller schemas: weapons, launch events and sensors

Split by topic from the controller-classes note; status, provenance, file counts and open questions: [overview.md](overview.md).

#### `AimCannon`

No properties.

12 bodies.

| Property | Type | Values |
|---|---|---|


#### `EventLaunchDepthCharge`

No properties.

13 bodies.

| Property | Type | Values |
|---|---|---|


#### `EventLaunchTorpedo`

No properties.

34 bodies.

| Property | Type | Values |
|---|---|---|


#### `EventProps`

`Event` (2..17), `Priority`, `IntrSamePrio`, `LifeTime`, `WpCameraStart`, `WpTargetStart` (waypoint node names).

48 bodies.

| Property | Type | Values |
|---|---|---|
| `Event` | i32 | 0..17 |
| `Priority` | i32 | 0..255 |
| `IntrSamePrio` | i32 | 0,1 |
| `LifeTime` | f32 | 0..3600 |
| `WpCameraStart` | string | e.g. `Wp_DCL_C01`, `Wp_EMS_C01`, `Wp_EMU_C01` |
| `WpTargetStart` | string | e.g. `Wp_DCL_T01`, `Wp_EMS_T01`, `Wp_EMU_T01` |

#### `MoveCannon`

`LookAtHorizon`, `MinRange`, `MaxRange`, `RangeStep`, `TravInert`.

3 bodies.

| Property | Type | Values |
|---|---|---|
| `LookAtHorizon` | bool | true 3 / 3 |
| `MinRange` | f32 | 0,500 |
| `MaxRange` | f32 | 0,20000 |
| `RangeStep` | f32 | 0,10 |
| `TravInert` | f32 | 0,0.1 |

#### `SensorData`

`SensorType` (0..4), ranges, heights, `SweepPeriod`, `SweepArc`, `ProbInsideArc`, `Revolving`, `SkipSweep`, `Bearing[]`, `Elevation[]`; ranges up to 35000.

78 bodies.

| Property | Type | Values |
|---|---|---|
| `SensorType` | i32 | 0..4 |
| `PreciseRange` | f32 | 0..35000 |
| `MaxRange` | f32 | 0..35000 |
| `MinHeight` | f32 | -300,0 |
| `MaxHeight` | f32 | 0,15000 |
| `MinSensorHeight` | f32 | -500,0,1 |
| `MaxSensorHeight` | f32 | -9..25000 |
| `Surface` | f32 | 0..150 |
| `RPMDetLevel` | f32 | 0,0.25 |
| `SweepPeriod` | f32 | 0..40 |
| `SweepArc` | f32 | 0..16 |
| `ProbInsideArc` | f32 | 0,0.95,10 |
| `Revolving` | bool | true 10 / 78 |
| `SkipSweep` | bool | true 76 / 78 |
| `Bearing` | array |  |
| `Bearing[].BearingMin` | f32 | 0..340 |
| `Bearing[].BearingMax` | f32 | 0..360 |
| `Elevation` | array |  |
| `Elevation[].ElevationMin` | i32 (always 0) | 0 |
| `Elevation[].ElevationMax` | f32 | 0,180,360 |

#### `ShellCounter`

No properties.

252 bodies.

| Property | Type | Values |
|---|---|---|


#### `SonarSound`

No properties (30 bodies incl. `.dat`).

30 bodies.

| Property | Type | Values |
|---|---|---|


#### `obj_Sensor`

Older flat form of `SensorData`.

138 bodies.

| Property | Type | Values |
|---|---|---|
| `Type` | i32 | 0..3 |
| `MinRange` | f32 | 0..200 |
| `MaxRange` | f32 | 0..35000 |
| `MinHeight` | f32 | -300..1 |
| `MaxHeight` | f32 | -10..25000 |
| `MinBearing` | f32 | 0,0.06,15 |
| `MaxBearing` | f32 | 0..180 |
| `MinElevation` | f32 | 0..90 |
| `MaxElevation` | f32 | 0..180 |
| `MinSurface` | f32 | 0..1.5 |
| `Sensitivity` | f32 | 0..0.1 |
