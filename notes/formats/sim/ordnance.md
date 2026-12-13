# `.sim` schemas: torpedoes, shells, bombs and depth charges (`amun_*`)

Split by topic from the .sim note; status, provenance, file counts and open questions: [overview.md](overview.md).

#### `amun_AcousticTorpedo`

Wraps `amun_Torpedo` (see there) plus `straight_run`.

13 bodies.

| Property | Type | Values |
|---|---|---|
| `amun_Torpedo` | struct |  |
| `amun_Torpedo.type` | i32 | 0..9 |
| `amun_Torpedo.depth` | f32 | 0..44 |
| `amun_Torpedo.max_dive_angle` | f32 | 0..60 |
| `amun_Torpedo.Speeds` | array |  |
| `amun_Torpedo.Speeds[].speed` | f32 | 0..24.5 |
| `amun_Torpedo.Speeds[].range` | f32 | 0..7500 |
| `amun_Torpedo.max_turn_angle` | f32 | 0..180 |
| `amun_Torpedo.Detonating` | struct |  |
| `amun_Torpedo.Detonating.impulse` | f32 | 0,2000,3000 |
| `amun_Torpedo.Detonating.splash` | id (8) | link; zero in 0 of 13 |
| `amun_Torpedo.Detonating.dud_effect` | id (8) | link; zero in 0 of 13 |
| `amun_Torpedo.Detonating.water_explosion` | id (8) | link; zero in 0 of 13 |
| `amun_Torpedo.Detonating.under_explosion` | id (8) | link; zero in 0 of 13 |
| `amun_Torpedo.Detonating.above_explosion` | id (8) | link; zero in 0 of 13 |
| `straight_run` | f32 | 0,30,300 |

#### `amun_Bold`

Decoy ammunition: `bubbles` effect link, `life_time` (5..15), `surface` (250..350, Unknown), `noise` (0).

15 bodies.

| Property | Type | Values |
|---|---|---|
| `bubbles` | id (8) | link; zero in 0 of 15 |
| `life_time` | f32 | 0..15 |
| `surface` | f32 | 0..350 |
| `noise` | i32 (always 0) | 0 |

#### `amun_Bomb`

Wraps `amun_DepthCharge` (air-dropped depth charge).

34 bodies.

| Property | Type | Values |
|---|---|---|
| `amun_DepthCharge` | struct |  |
| `amun_DepthCharge.fall_speed` | f32 | 0..5 |
| `amun_DepthCharge.detonate_depth` | f32 | 0..100 |
| `amun_DepthCharge.depth_precision` | f32 | 0..15 |
| `amun_DepthCharge.explosion_range` | f32 | 0..70 |
| `amun_DepthCharge.explosion_impulse` | f32 | 0..2100 |
| `amun_DepthCharge.splash` | id (8) | link; zero in 4 of 34 |
| `amun_DepthCharge.bubbles` | id (8) | link; zero in 4 of 34 |
| `amun_DepthCharge.water_explosion` | id (8) | link; zero in 4 of 34 |
| `amun_DepthCharge.under_explosion` | id (8) | link; zero in 4 of 34 |
| `amun_DepthCharge.above_explosion` | id (8) | link; zero in 4 of 34 |

#### `amun_DepthCharge`

`fall_speed` (2.4..7.3), `detonate_depth` (metres, with large negative values to -8000), `depth_precision`, `explosion_range`, `explosion_impulse`, five effect links (`splash`, `bubbles`, `water_explosion`, `under_explosion`, `above_explosion`; 13 of 15 resolve to nodes, 2 are zero).

15 bodies.

| Property | Type | Values |
|---|---|---|
| `fall_speed` | f32 | 0..7.3 |
| `detonate_depth` | f32 | -8000..2500 |
| `depth_precision` | f32 | 0,5,15 |
| `explosion_range` | f32 | 0..60 |
| `explosion_impulse` | f32 | 0..1000 |
| `splash` | id (8) | link; zero in 2 of 15 |
| `bubbles` | id (8) | link; zero in 2 of 15 |
| `water_explosion` | id (8) | link; zero in 2 of 15 |
| `under_explosion` | id (8) | link; zero in 2 of 15 |
| `above_explosion` | id (8) | link; zero in 2 of 15 |

#### `amun_FaTorpedo`

Wraps `amun_Torpedo` plus `Ladder[]` (`leg_length`).

6 bodies.

| Property | Type | Values |
|---|---|---|
| `amun_Torpedo` | struct |  |
| `amun_Torpedo.type` | i32 | 0,1,4 |
| `amun_Torpedo.depth` | f32 | 0,4 |
| `amun_Torpedo.max_dive_angle` | f32 | 0,3,20 |
| `amun_Torpedo.Speeds` | array |  |
| `amun_Torpedo.Speeds[].speed` | f32 | 0..44 |
| `amun_Torpedo.Speeds[].range` | f32 | 0..12500 |
| `amun_Torpedo.max_turn_angle` | f32 | 0,90,135 |
| `amun_Torpedo.Detonating` | struct |  |
| `amun_Torpedo.Detonating.impulse` | f32 | 0,2000,3000 |
| `amun_Torpedo.Detonating.splash` | id (8) | link; zero in 0 of 6 |
| `amun_Torpedo.Detonating.dud_effect` | id (8) | link; zero in 0 of 6 |
| `amun_Torpedo.Detonating.water_explosion` | id (8) | link; zero in 0 of 6 |
| `amun_Torpedo.Detonating.under_explosion` | id (8) | link; zero in 0 of 6 |
| `amun_Torpedo.Detonating.above_explosion` | id (8) | link; zero in 0 of 6 |
| `Ladder` | array |  |
| `Ladder[].leg_length` | f32 | 0..1600 |

#### `amun_LuTorpedo`

Wraps `amun_Torpedo` plus `straight_run`.

6 bodies.

| Property | Type | Values |
|---|---|---|
| `amun_Torpedo` | struct |  |
| `amun_Torpedo.type` | i32 | 0,7,8 |
| `amun_Torpedo.depth` | f32 | 0,4 |
| `amun_Torpedo.max_dive_angle` | f32 | 0,3,20 |
| `amun_Torpedo.Speeds` | array |  |
| `amun_Torpedo.Speeds[].speed` | f32 | 0..44 |
| `amun_Torpedo.Speeds[].range` | f32 | 0..12500 |
| `amun_Torpedo.max_turn_angle` | f32 | 0,90,135 |
| `amun_Torpedo.Detonating` | struct |  |
| `amun_Torpedo.Detonating.impulse` | f32 | 0,2000,3000 |
| `amun_Torpedo.Detonating.splash` | id (8) | link; zero in 0 of 6 |
| `amun_Torpedo.Detonating.dud_effect` | id (8) | link; zero in 0 of 6 |
| `amun_Torpedo.Detonating.water_explosion` | id (8) | link; zero in 0 of 6 |
| `amun_Torpedo.Detonating.under_explosion` | id (8) | link; zero in 0 of 6 |
| `amun_Torpedo.Detonating.above_explosion` | id (8) | link; zero in 0 of 6 |
| `straight_run` | f32 | 0,2500 |

#### `amun_Shell`

`trace`, `splash`, `explosion` effect links (192-197 of 206 resolve to nodes of the particle library, zero = none), `Detonation.range` (1..50000) and `Detonation.effect`. The shell nodes that `wpn_Cannon` links to carry this controller plus `AmmoDamageInfo` and `ShellCounter`.

206 bodies.

| Property | Type | Values |
|---|---|---|
| `trace` | id (8) | link; zero in 11 of 206 |
| `splash` | id (8) | link; zero in 11 of 206 |
| `explosion` | id (8) | link; zero in 9 of 206 |
| `Detonation` | struct |  |
| `Detonation.range` | f32 | 0..50000 |
| `Detonation.effect` | id (8) | link; zero in 147 of 206 |

#### `amun_Torpedo`

Torpedo ammunition. `type` enum (stock base class 0, 2, 3, 10), `depth` (4), `max_dive_angle` (3 or 20), `Speeds[]` = (`speed` 28..45, `range` 3000..12500) per speed setting, `max_turn_angle` (90/135), `Detonating.impulse` (2000/3000) and five effect-node links (`splash`, `dud_effect`, `water_explosion`, `under_explosion`, `above_explosion`; 12/12 resolve to nodes). Subclasses wrap this struct: `amun_FaTorpedo` (type 1/4, adds `Ladder[].leg_length` 800..1600), `amun_LuTorpedo` (type 7/8, adds `straight_run`), `amun_AcousticTorpedo` (type 5/6/9, adds `straight_run`). Speed/range pairs agree with the manual's torpedo table (about 24.5 kt and 30 kt rows; `notes/manual/torpedoes.md`), so speed is in knots and range in metres (Likely).

12 bodies.

| Property | Type | Values |
|---|---|---|
| `type` | i32 | 0..10 |
| `depth` | f32 | 0,4 |
| `max_dive_angle` | f32 | 0,3,20 |
| `Speeds` | array |  |
| `Speeds[].speed` | f32 | 0..45 |
| `Speeds[].range` | f32 | 0..12500 |
| `max_turn_angle` | f32 | 0,90,135 |
| `Detonating` | struct |  |
| `Detonating.impulse` | f32 | 0,2000,3000 |
| `Detonating.splash` | id (8) | link; zero in 0 of 12 |
| `Detonating.dud_effect` | id (8) | link; zero in 0 of 12 |
| `Detonating.water_explosion` | id (8) | link; zero in 0 of 12 |
| `Detonating.under_explosion` | id (8) | link; zero in 0 of 12 |
| `Detonating.above_explosion` | id (8) | link; zero in 0 of 12 |
