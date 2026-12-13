# .sim — simulation/behaviour parameters attached to a model's nodes

| | |
|-|-|
| **Status** | Container Confirmed; every property tree parses with the schemas below (stock 100%); property meanings Likely or Unknown as stated |
| **Provenance** | Byte inspection of every `.sim` in `assets/{stock,oae,gwx}/data` (2026-12-11), cross-checked against the paired `.dat` files. |
| **Files** | stock 117 / OAE 348 (1 empty) / GWX 353 (1 empty) |
| **OpenSH parser** | `opensh-formats::container` (framing) and `opensh-formats::scene` (records; controller bodies kept raw); `obj_Funnel` read by `opensh-assets::unit` |

Container, ids, controller records (types 10/6) and the property-tree encoding: see
[dat.md](dat.md).

## Layout

Signature, header (1000), begin marker, pairs of controller header (10, subtype 0xFFFFFFFF) + controller data (6, property tree), end marker, type-31 trailer in mods. Every stock `.sim` has a same-name `.dat` and all controller targets are node ids of that `.dat` (117/117). All 1733 stock type-6 bodies (and 5047 GWX, 5306 OAE) parse with the schemas below. Classes nest by embedding another class's property set as a named struct (`wpn_Cannon` contains `obj_Turret`, `unit_Airplane` and `unit_Submarine` contain `unit_Ship`, which contains `obj_Hydro`; `cmdr_AIAirplane` contains `cmdr_AIShip`): inheritance-like (Likely).

Per-class bodies in stock: `obj_Turret` 590, `Dial` 455, `wpn_Cannon` 88, `SelfColor` 86, `obj_Funnel` 63, `TextureChanger` 50, `amun_Shell` 49, `cmdr_AIShip` 49, `unit_Ship` 49, `obj_Extensible` 42, `StateMachineWrapper` 31, `obj_Pendulum` 26, `_SimLabel` 18, and a long tail (40 classes).

Property-tree grammar, leaf encodings and the cross-extension class catalogue: [controllers.md](controllers.md).

## Controller classes and schemas

Counts are type-6 bodies. Type column: `f32`, `i32`, `bool` (1 byte), `id (8)` (object id link), `string` (NUL-terminated), `char[N]` (fixed buffer), `rgba` (u32 `0xRRGGBBAA`), `list<..>` (array of fixed-size elements), `array`/`struct` (nested). `(a/b)` after a value = present in a of b parent instances. Ranges are over all three sets.

#### `AldisLamp`

No properties; marker (mod files only, 2 bodies; name suggests a signalling lamp).

2 bodies.

| Property | Type | Values |
|---|---|---|


#### `Dial`

Interactive gauge or knob in an interior; the target node is the needle/handle. `Type` is an enum (0..62, kinds not decoded). `DispVal` = (min, max) of the displayed range, `RealVal` = (min, max) of the real quantity (Likely). `Command` is a command name: 577 of 616 non-empty values (sim and cam, all sets) are `Name=` entries of `Cfg/Commands_en.cfg`. `CmdOnDrag`/`RelativeDrag` control mouse-drag behaviour (Likely). Also used in `.cam` (35 stock) and 16 OAE `.dat` bodies.
Interior dials: the types used in the rooms, the rotation axis and sense and the `Display` slide mode are in [interior.md](interior.md#dials-sim-controller-dial).

2530 bodies.

| Property | Type | Values |
|---|---|---|
| `Type` | i32 | 0..62 |
| `Display` | i32 | 0,1 |
| `DispVal` | f32[2] | -6480..360; -1000..5.81782e+06 |
| `RealVal` | f32[2] | -600..600; -600..12500 |
| `LogFactor` | f32 | 0,30 |
| `Command` | char[64] | NUL-padded text; e.g. `Set_telegraph`, `Set_TDC_bearing`, `Set_course` |
| `CmdOnDrag` | bool | true 411 / 2530 |
| `RelativeDrag` | bool | true 29 / 2530 |

#### `InteriorEffectsManager`

On compartment (room box) nodes. `Categories[].Objects` lists 8-byte ids of effect nodes; 183 of 195 ids resolve to nodes that carry particle, fog or sound controllers. Probably selects interior effects per category (our note).

12 bodies.

| Property | Type | Values |
|---|---|---|
| `Categories` | array |  |
| `Categories[].Objects` | list<id (8)> | elements resolve to nodes |
| `TotalToPlay` | i32 (always 0) | 0 |

#### `SelfColor`

`Variable` (0..11) and `ColorsList[]` of (`Red`, `Green`, `Blue`, `Alpha` as four i32, values 0 or 255, `Strength` 1.0). Likely recolours a node's self-illumination by a simulation variable (our note).

258 bodies.

| Property | Type | Values |
|---|---|---|
| `Variable` | i32 | 0..11 |
| `ColorsList` | array |  |
| `ColorsList[].Red` | i32 | 0,255 |
| `ColorsList[].Green` | i32 | 0,255 |
| `ColorsList[].Blue` | i32 | 0,255 |
| `ColorsList[].Alpha` | i32 | 0,255 |
| `ColorsList[].Strength` | f32 | 0,1 |

#### `SensorStation`

One property `SensorType` (1 or 2); interior sensor-station nodes (Likely).

18 bodies.

| Property | Type | Values |
|---|---|---|
| `SensorType` | i32 | 0,1,2 |

#### `StateMachineWrapper`

`GraphName` names a state-machine graph (the graphs are `StateMachineClass` bodies in `.dat`, layout Unknown); `ShowDebug`/`DebugDefault` debug values. Targets room boxes (93/93).

93 bodies.

| Property | Type | Values |
|---|---|---|
| `GraphName` | string | e.g. `Graph_$Gen_Flansha_03`, `Graph_$Gen_Flansha_02`, `Graph_$Gen_Flansha_01` |
| `ShowDebug` | i32 | 0,161 |
| `DebugDefault` | bool | true 0 / 93 |

#### `TextureChanger`

`Channel` (always 0), `OffsetX`, `OffsetY` (always 0.5). Selects a texture-atlas offset (name only, Likely).

147 bodies.

| Property | Type | Values |
|---|---|---|
| `Channel` | i32 (always 0) | 0 |
| `OffsetX` | f32 | 0,0.5 |
| `OffsetY` | f32 | 0,0.5 |

#### `_SimLabel`

`label` (always 0). Tag on unit-part nodes.

138 bodies.

| Property | Type | Values |
|---|---|---|
| `label` | i32 (always 0) | 0 |

#### `_SimMan`

No properties; marker (3 bodies).

3 bodies.

| Property | Type | Values |
|---|---|---|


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

#### `cmdr_AIAirplane`

Embedded `cmdr_AIShip` plus `min_height`, `level_bomber`. OpenSH reads `min_height` as the
lowest height of an attack in metres (Likely, from the name and the values: the patrol
aircraft have 100; a plausibility check only: roughly consistent with historical low-level
attack heights of 15–100 m) and `level_bomber` true as
"attacks from its patrol height" (Likely from the name; the stock level bombers set it).

110 bodies.

| Property | Type | Values |
|---|---|---|
| `cmdr_AIShip` | struct |  |
| `cmdr_AIShip.cmdr_AIFight` | list of strings | e.g. `cmdr_AIUnit` |
| `min_height` | f32 | 0..250 |
| `level_bomber` | bool | true 21 / 110 |

#### `cmdr_AICostalDefense`

`cmdr_AIFight` list only.

26 bodies.

| Property | Type | Values |
|---|---|---|
| `cmdr_AIFight` | list of strings | e.g. `cmdr_AIUnit` |

#### `cmdr_AIHumanSub`

Embedded `cmdr_AIShip` or empty `cmdr_AIMerchant`.

24 bodies.

| Property | Type | Values |
|---|---|---|
| `cmdr_AIShip` | struct |  *(9/24)* |
| `cmdr_AIShip.cmdr_AIFight` | list of strings | e.g. `cmdr_AIUnit` |
| `cmdr_AIMerchant` | (empty value) |  *(15/24)* |

#### `cmdr_AIShip`

AI commander for ships: `cmdr_AIFight` = list of strings naming a behaviour class (always `cmdr_AIUnit` in samples). `cmdr_AIAirplane` embeds it and adds `min_height` (1..250) and `level_bomber`; `cmdr_AIHumanSub` holds either an embedded `cmdr_AIShip` (9) or an empty `cmdr_AIMerchant` property (15); `cmdr_AICostalDefense` has `cmdr_AIFight` only; `cmdr_AIUnit` has no properties.

459 bodies.

| Property | Type | Values |
|---|---|---|
| `cmdr_AIFight` | list of strings | e.g. `cmdr_AIUnit` |

#### `cmdr_AIUnit`

No properties (stock only, 7).

7 bodies.

| Property | Type | Values |
|---|---|---|


#### `obj_ConningTower`

No properties; conning-tower marker.

59 bodies.

| Property | Type | Values |
|---|---|---|


#### `obj_Extensible`

Extensible mast part: `type` (0,1,3,5), `max_height` (0..5.5), `ext_time` (8.3, 10, 16.7 s).

208 bodies.

Meaning (Confirmed by the targets and the owner's figures, 2026-12-12): the controller sits in
a conning tower's `.sim` (`Objects/Turm…`; the XXI in its own `.sim`) on the tower's mast
nodes. `type` 0 = the attack periscope (the aft `…periscop B…` tube, mount point `cfg#O02`),
1 = the observation periscope (the forward `F` tube, `cfg#O03`), 3 = radar and aerial masts
(`max_height` 0: they do not rise), 5 = a snorkel-like mast (the OAE/GWX VIIC's
`…Halyard_1`, 4.97 m; the snorkel's own controller is `obj_Snorkel`). `max_height` = the
travel from housed to fully raised (m), `ext_time` = the time for the full travel (s). The
model's rest pose is housed. Bodies per set (files with any `obj_Extensible`/`obj_Snorkel`:
stock 14, OAE 27, GWX 26):

| Set | `type` 0 (h m / t s: count) | `type` 1 | `type` 3 | `type` 5 |
|---|---|---|---|---|
| stock | 5/10: 13 | 5/10: 13 | 0/10: 16 | - |
| OAE | 5/10: 25 | 5/10: 18; 5.5/10: 7 | 0/10: 34 | 4.97/10: 1 |
| GWX | 5/10: 13; 5/16.7: 11 | 5/10: 13; 5/16.7: 3; 2.5/8.3: 5; 3/8.3: 3 | 0/10: 32 | 4.97/10: 1 |

Per boat (the class's last tower; `opensh/tests/it/real_masts.rs`): stock every boat 5 m / 10 s
both; OAE VIIC and IIA 5/10 both, IXB/IXC/IXD2 attack 5/10 and observation 5.5/10 (OAE IID
observation 5.5); GWX VIIC attack 5/16.7 and observation 2.5/8.3, IIA attack 5/16.7 and
observation 3/8.3, IXB/IXC/IXD2 5/16.7 both (the GWX IIB, VIIC/41, VIIF, IXB/40-variant and
XXI towers 5/10).

| Property | Type | Values |
|---|---|---|
| `type` | i32 | 0..5 |
| `max_height` | f32 | 0..5.5 |
| `ext_time` | f32 | 0..16.7 |

#### `obj_Funnel`

`smoke` link to a smoke-effect node (511 of 521 resolve; targets carry particle generators) and `shaft` (0/1).

The controller targets the funnel node of the same-stem `.dat` (names such as `…_Cosh`,
`…_cos01`, `…_cos_top`, `…_top_funnel`; in mods also mesh-less `…_smoke` dummies). Two
controllers in one unit = two funnels (e.g. a battleship's `cos01` with `shaft` 0 and `cos2`
with `shaft` 1; a destroyer likewise). `smoke` resolves to a **root** node of a
`Library/` particle file: stock 63/63 to `#funnel_smoke` in the particle library; OAE
238/244 and GWX 208/214 to roots such as `#funnel_smoke_warship_old`,
`#funnel_smoke_merchant_diesel` / `_coal`, `#funnel_smoke_coastal_vessel` in their own
funnel-smoke libraries (Confirmed by id lookup, 2026-12-12). `shaft` meaning Unknown (only
on second funnels seen so far). OpenSH: `opensh_assets::Model::funnels()` (node, outlet at
the top of the funnel geometry, smoke effect name).

521 bodies.

| Property | Type | Values |
|---|---|---|
| `smoke` | id (8) | link; zero in 0 of 521 |
| `shaft` | i32 | 0,1 |

#### `obj_Hydro`

Buoyancy/drag parameters (7 stock bodies with default-like values): `mass`, `gc_height`, `fr_ratio`, `put_on_water`, `Surfaced` and `Submerged` blocks (`displacement`, `draught`, `drag` with `LR`, `UD`, optional `FR`). Embedded in `unit_Ship`.

7 bodies.

| Property | Type | Values |
|---|---|---|
| `Debug` | struct |  |
| `Debug.params` | bool | true 0 / 7 |
| `Debug.GC` | bool | true 0 / 7 |
| `Debug.SD` | bool | true 0 / 7 |
| `mass` | f32 | 0,1e+06,1e+07 |
| `gc_height` | i32 (always 0) | 0 |
| `fr_ratio` | f32 | 0,0.5 |
| `put_on_water` | bool | true 0 / 7 |
| `Surfaced` | struct |  |
| `Surfaced.displacement` | i32 (always 0) | 0 |
| `Surfaced.draught` | i32 (always 0) | 0 |
| `Surfaced.drag` | struct |  |
| `Surfaced.drag.LR` | i32 (always 0) | 0 |
| `Surfaced.drag.UD` | f32 | 0,0.3 |
| `Surfaced.drag.FR` | i32 (always 0) | 0 |
| `Submerged` | struct |  |
| `Submerged.displacement` | i32 (always 0) | 0 |
| `Submerged.draught` | i32 (always 0) | 0 |
| `Submerged.drag` | struct |  |
| `Submerged.drag.LR` | i32 (always 0) | 0 |
| `Submerged.drag.UD` | f32 | 0,0.3 |
| `Submerged.drag.FR` | i32 (always 0) | 0 |

#### `obj_Pendulum`

No properties; swinging node marker.

349 bodies.

| Property | Type | Values |
|---|---|---|


#### `obj_Snorkel`

Embedded `obj_Extensible` (type 5).

26 bodies. Per set: stock 4 (`max_height` 5, `ext_time` 10: 1, the XXI's
`…_SCHNORCHEL`; 0/10: 3), OAE 13 (5/10: 1, the XXI; 0/10: 12), GWX 9 (5/10: 1, the XXI;
0/10: 8). The 0-height ones are in sensor and snorkel equipment files (`Library/Sensors.sim`
and the packs' snorkel equipment), mounted on the VII/IX through the `SNK` point
(Likely: the snorkel there does not rise).

| Property | Type | Values |
|---|---|---|
| `obj_Extensible` | struct |  |
| `obj_Extensible.type` | i32 | 0,5 |
| `obj_Extensible.max_height` | f32 | 0,5 |
| `obj_Extensible.ext_time` | f32 | 0,10 |

#### `obj_Turret`

Mount limits: `Train`, `Barrel` node names (usually empty), `Traverse` and `Elevation` blocks (`min`, `max` degrees, `speed`, animation-node names `anm_train`, `anm_human`, `anm_barel`; optional `gun_anim` in 13 bodies), `Fire[]` firing windows (`trav_min/max`, `elev_min/max`), `Debug` block. Embedded by `wpn_Cannon` and `wpn_Searchlight`.

4921 bodies.

| Property | Type | Values |
|---|---|---|
| `Debug` | struct |  |
| `Debug.show_restr` | bool | true 0 / 4921 |
| `Debug.restr_dist` | f32 | 0..200 |
| `Train` | string | empty (single NUL) in every sample |
| `Barrel` | string | empty (single NUL) in every sample |
| `Traverse` | struct |  |
| `Traverse.min` | f32 | -369..359 |
| `Traverse.max` | f32 | 0..360 |
| `Traverse.speed` | f32 | 0..180 |
| `Traverse.anm_train` | string | empty (single NUL) in every sample *(4908/4921)* |
| `Traverse.anm_human` | string | empty (single NUL) in every sample *(4908/4921)* |
| `Traverse.gun_anim` | struct |  *(13/4921)* |
| `Traverse.gun_anim.anim_name` | (empty value) |  |
| `Traverse.gun_anim.mask_name` | (empty value) |  |
| `Traverse.gun_anim.start_index` | i32 (always 0) | 0 |
| `Traverse.gun_anim.end_index` | i32 (always 0) | 0 |
| `Elevation` | struct |  |
| `Elevation.min` | f32 | -90..330 |
| `Elevation.max` | f32 | 0..180 |
| `Elevation.speed` | f32 | 0..100 |
| `Elevation.anm_barel` | string | empty (single NUL) in every sample *(4908/4921)* |
| `Elevation.anm_human` | string | empty (single NUL) in every sample *(4908/4921)* |
| `Elevation.gun_anim` | struct |  *(13/4921)* |
| `Elevation.gun_anim.anim_name` | (empty value) |  |
| `Elevation.gun_anim.mask_name` | (empty value) |  |
| `Elevation.gun_anim.start_index` | i32 (always 0) | 0 |
| `Elevation.gun_anim.end_index` | i32 (always 0) | 0 |
| `Fire` | array |  |
| `Fire[].trav_min` | f32 | 0..360 |
| `Fire[].trav_max` | f32 | 0..360 |
| `Fire[].elev_min` | f32 | -90..90 |
| `Fire[].elev_max` | f32 | -90..180 |

#### `unit_Airplane`

Embedded `unit_Ship` plus `Wings` (`drag`, `Left`, `Right`, `Back` node-name lists). `max_speed` equals cfg `MaxSpeed` in 61 of 112.

112 bodies.

| Property | Type | Values |
|---|---|---|
| `unit_Ship` | struct |  |
| `unit_Ship.obj_Hydro` | struct |  |
| `unit_Ship.obj_Hydro.Debug` | struct |  |
| `unit_Ship.obj_Hydro.Debug.params` | bool | true 0 / 112 |
| `unit_Ship.obj_Hydro.Debug.GC` | bool | true 0 / 112 |
| `unit_Ship.obj_Hydro.Debug.SD` | bool | true 0 / 112 |
| `unit_Ship.obj_Hydro.mass` | f32 | 0..17 |
| `unit_Ship.obj_Hydro.gc_height` | i32 (always 0) | 0 |
| `unit_Ship.obj_Hydro.fr_ratio` | f32 | 0..0.75 |
| `unit_Ship.obj_Hydro.put_on_water` | bool | true 0 / 112 |
| `unit_Ship.obj_Hydro.Surfaced` | struct |  |
| `unit_Ship.obj_Hydro.Surfaced.displacement` | f32 | 0..4 |
| `unit_Ship.obj_Hydro.Surfaced.draught` | f32 | 0,25 |
| `unit_Ship.obj_Hydro.Surfaced.drag` | struct |  |
| `unit_Ship.obj_Hydro.Surfaced.drag.LR` | f32 | 0,0.1 |
| `unit_Ship.obj_Hydro.Surfaced.drag.UD` | f32 | 0,0.1 |
| `unit_Ship.obj_Hydro.Submerged` | struct |  |
| `unit_Ship.obj_Hydro.Submerged.displacement` | f32 | 0..8 |
| `unit_Ship.obj_Hydro.Submerged.draught` | i32 (always 0) | 0 |
| `unit_Ship.obj_Hydro.Submerged.drag` | struct |  |
| `unit_Ship.obj_Hydro.Submerged.drag.LR` | f32 | 0,0.1 |
| `unit_Ship.obj_Hydro.Submerged.drag.UD` | f32 | 0,0.1 |
| `unit_Ship.Propulsion` | struct |  |
| `unit_Ship.Propulsion.Propellers` | list of strings | e.g. `ATB_Avenger_helix`, `Catalina_engine_partL`, `Catalina_engine_partR` |
| `unit_Ship.Propulsion.max_speed` | f32 | 0..380 |
| `unit_Ship.Propulsion.max_force` | f32 | 0..6 |
| `unit_Ship.Propulsion.eng_power` | f32 | 0..10000 |
| `unit_Ship.Propulsion.eng_rpm` | f32 | 0..2500 |
| `unit_Ship.Rudders` | struct |  |
| `unit_Ship.Rudders.Objects` | list of strings | e.g. `<marker>`, `Catalina_rudder`, `ATBS_Swordfish_rudder` |
| `unit_Ship.Rudders.drag` | f32 | 0..0.1 |
| `unit_Ship.Rudders.prop_fact` | i32 (always 0) | 0 |
| `Wings` | struct |  |
| `Wings.drag` | f32 | 0..3 |
| `Wings.Left` | list of strings | e.g. `<marker>`, `ATB_Avenger_LeftWing`, `Catalina_left_wing` |
| `Wings.Right` | list of strings | e.g. `<marker>`, `ATB_Avenger_RightWing`, `Catalina_right_wing` |
| `Wings.Back` | list of strings | e.g. `<marker>`, `Catalina_small_wing`, `ATBS_Swordfish_rudder` |

#### `unit_CostalDefense`

No properties; shore-defence marker.

26 bodies.

| Property | Type | Values |
|---|---|---|


#### `unit_Ship`

Ship physics: `obj_Hydro` (see there), `Propulsion` (`Propellers` = node-name list, `max_speed`, `max_force`, `eng_power`, `eng_rpm`), `Rudders` (`Objects` node-name list, `drag`, `prop_fact`). Cross-check with the paired unit `.cfg` (all sets, 457 bodies): `Propulsion.max_speed` equals `[Unit] MaxSpeed` (knots) in 355; `Surfaced.draught` equals `Draft` in 168 (many mod bodies hold 0); `Surfaced.displacement` equals `Displacement` in 46.

Units (Likely, stock, 2026-12-11): `obj_Hydro.mass` is in tonnes on ships (it equals the displacement, e.g. 42343 for the largest battleship; submarines hold 0 and put the tonnage in `Surfaced`/`Submerged.displacement`, 761/865 for the VIIC, the manual's figures); `eng_power` is horsepower (Likely from the name `eng_power`: VIIC 3200 diesel / 750 electric, destroyers 19000-72100; plausibility check only: consistent with historical shaft-horsepower magnitudes); `max_speed` is knots. The mods retune `Propulsion.max_speed` without touching the cfg (VIIC: cfg 17.0 in all sets, `.sim` 17.0 / 17.7 / 18.2 in stock / OAE / GWX). `obj_Hydro.gc_height` reads as metres of the centre of gravity above the keel (Likely, stock 2026-12-12): all eight stock submarines hold half their surfaced draught (VIIC 2.4 at 4.8 m), merchants about their draught (2.5 at 2.4 m, 8.2 at 8.2 m, 6.5 at 7.8 m), large warships 0.9-1.6 times it (a carrier 13 at 8.3 m); some small civilian craft hold 0. Read by `opensh-sim::data` (`documentation/simulation.md`, "Unit data"; used for roll in "Sea").

457 bodies.

| Property | Type | Values |
|---|---|---|
| `obj_Hydro` | struct |  |
| `obj_Hydro.Debug` | struct |  |
| `obj_Hydro.Debug.params` | bool | true 0 / 457 |
| `obj_Hydro.Debug.GC` | bool | true 0 / 457 |
| `obj_Hydro.Debug.SD` | bool | true 0 / 457 |
| `obj_Hydro.mass` | f32 | 0..3.6e+06 |
| `obj_Hydro.gc_height` | f32 | -2.5..13 |
| `obj_Hydro.fr_ratio` | f32 | 0..0.5 |
| `obj_Hydro.put_on_water` | bool | true 436 / 457 |
| `obj_Hydro.Surfaced` | struct |  |
| `obj_Hydro.Surfaced.displacement` | f32 | 0..81961 |
| `obj_Hydro.Surfaced.draught` | f32 | 0..13.59 |
| `obj_Hydro.Surfaced.drag` | struct |  |
| `obj_Hydro.Surfaced.drag.LR` | f32 | 0..20 |
| `obj_Hydro.Surfaced.drag.UD` | f32 | 0..1 |
| `obj_Hydro.Surfaced.drag.FR` | i32 (always 0) | 0 *(1/457)* |
| `obj_Hydro.Submerged` | struct |  |
| `obj_Hydro.Submerged.displacement` | f32 | 0..15650 |
| `obj_Hydro.Submerged.draught` | f32 | -12..33 |
| `obj_Hydro.Submerged.drag` | struct |  |
| `obj_Hydro.Submerged.drag.LR` | f32 | 0..0.8 |
| `obj_Hydro.Submerged.drag.UD` | f32 | 0..1 |
| `obj_Hydro.Submerged.drag.FR` | i32 (always 0) | 0 *(1/457)* |
| `Propulsion` | struct |  |
| `Propulsion.Propellers` | list of strings | e.g. `NATF_propeller01`, `NF_Boat_2_propeller`, `NKSQ_propeller` |
| `Propulsion.max_speed` | f32 | 0..43.8 |
| `Propulsion.max_force` | i32 (always 0) | 0 |
| `Propulsion.eng_power` | f32 | 0..320000 |
| `Propulsion.eng_rpm` | f32 | 0..1600 |
| `Rudders` | struct |  *(451/457)* |
| `Rudders.Objects` | list of strings | e.g. `<marker>`, `BUOYGD_Ruder01`, `BUOYGD_Ruder02` |
| `Rudders.drag` | f32 | 0..0.9 |
| `Rudders.prop_fact` | f32 | -10..0.05 |

#### `unit_Submarine`

Embedded `unit_Ship` plus `Front_diveplane`, `Rear_diveplane`, `E_propulsion` (electric: `max_speed`, `eng_power`, `eng_rpm`), `Ranges` (`Surfaced`/`Submerged` `miles` and `knots`: endurance) and `Ballast.ManBT_flood_speed`.

26 bodies.

| Property | Type | Values |
|---|---|---|
| `unit_Ship` | struct |  |
| `unit_Ship.obj_Hydro` | struct |  |
| `unit_Ship.obj_Hydro.Debug` | struct |  |
| `unit_Ship.obj_Hydro.Debug.params` | bool | true 0 / 26 |
| `unit_Ship.obj_Hydro.Debug.GC` | bool | true 0 / 26 |
| `unit_Ship.obj_Hydro.Debug.SD` | bool | true 0 / 26 |
| `unit_Ship.obj_Hydro.mass` | f32 | 0..1616 |
| `unit_Ship.obj_Hydro.gc_height` | f32 | 0..2.8 |
| `unit_Ship.obj_Hydro.fr_ratio` | f32 | 0,0.5 |
| `unit_Ship.obj_Hydro.put_on_water` | bool | true 26 / 26 |
| `unit_Ship.obj_Hydro.Surfaced` | struct |  |
| `unit_Ship.obj_Hydro.Surfaced.displacement` | f32 | 0..1621 |
| `unit_Ship.obj_Hydro.Surfaced.draught` | f32 | 0..12 |
| `unit_Ship.obj_Hydro.Surfaced.drag` | struct |  |
| `unit_Ship.obj_Hydro.Surfaced.drag.LR` | f32 | 0..0.97 |
| `unit_Ship.obj_Hydro.Surfaced.drag.UD` | f32 | 0..0.6 |
| `unit_Ship.obj_Hydro.Submerged` | struct |  |
| `unit_Ship.obj_Hydro.Submerged.displacement` | f32 | 0..1819 |
| `unit_Ship.obj_Hydro.Submerged.draught` | f32 | 0..13 |
| `unit_Ship.obj_Hydro.Submerged.drag` | struct |  |
| `unit_Ship.obj_Hydro.Submerged.drag.LR` | f32 | 0..0.5 |
| `unit_Ship.obj_Hydro.Submerged.drag.UD` | f32 | 0..0.15 |
| `unit_Ship.Propulsion` | struct |  |
| `unit_Ship.Propulsion.Propellers` | list of strings | e.g. `NSS_Uboat21_PROPELLER L`, `NSS_Uboat21_PROPELLER R`, `NSS_Uboat2A_PROPELLER L` |
| `unit_Ship.Propulsion.max_speed` | f32 | 0..21 |
| `unit_Ship.Propulsion.max_force` | i32 (always 0) | 0 |
| `unit_Ship.Propulsion.eng_power` | f32 | 0..4475 |
| `unit_Ship.Propulsion.eng_rpm` | f32 | 0..550 |
| `unit_Ship.Rudders` | struct |  |
| `unit_Ship.Rudders.Objects` | list of strings | e.g. `<marker>`, `NSS_Uboat21_RUDER`, `NSS_Uboat2A_RUDER` |
| `unit_Ship.Rudders.drag` | f32 | 0..0.05 |
| `unit_Ship.Rudders.prop_fact` | f32 | 0,0.05 |
| `Front_diveplane` | struct |  |
| `Front_diveplane.Objects` | list of strings | e.g. `<marker>`, `NSS_Uboat21_FW_L PLANE`, `NSS_Uboat21_FW_R PLANE` |
| `Front_diveplane.drag` | f32 | 0..0.025 |
| `Front_diveplane.prop_fact` | i32 (always 0) | 0 |
| `Rear_diveplane` | struct |  |
| `Rear_diveplane.Objects` | list of strings | e.g. `<marker>`, `NSS_Uboat21_BK PLANES`, `NSS_Uboat2A_PLANE B` |
| `Rear_diveplane.drag` | f32 | 0..0.025 |
| `Rear_diveplane.prop_fact` | f32 | 0,0.05 |
| `E_propulsion` | struct |  |
| `E_propulsion.max_speed` | f32 | 0..17.5 |
| `E_propulsion.eng_power` | f32 | 0..5000 |
| `E_propulsion.eng_rpm` | f32 | 0..560 |
| `Ranges` | struct |  |
| `Ranges.Surfaced` | struct |  |
| `Ranges.Surfaced.miles` | f32 | 0..46621 |
| `Ranges.Surfaced.knots` | f32 | 0,12 |
| `Ranges.Submerged` | struct |  |
| `Ranges.Submerged.miles` | f32 | 0..340 |
| `Ranges.Submerged.knots` | f32 | 0..6 |
| `Ballast` | struct |  |
| `Ballast.ManBT_flood_speed` | f32 | 0..20000 |

Control surfaces and tanks (Likely, all three sets, 2026-12-12; read by `opensh-sim::data`,
used in `documentation/simulation.md`, "Per-boat handling"; per-boat values in
`notes/content/boat-handling.md`):
- `Rudders.prop_fact` and `Rear_diveplane.prop_fact` hold 0.05 on every submarine that has
  rudder and plane data; `Front_diveplane.prop_fact` is 0 on every boat. Read as the share
  of a surface's authority left without the propellers' wash (the owner, 2026-12-12: without
  wash the rudder is about 20 times weaker, the stern planes likewise; 1/20 = 0.05). The
  rudder and the stern planes sit behind the screws, the bow planes do not, which matches
  0 on the bow planes; 0 is read as "no wash term" (full authority from the hull's speed).
  Ships: stock 49 of 56 hold 0.05 (with `Rudders.drag` 0.03), 7 hold 0; OAE mostly 0.05,
  7 bodies 0.02 or 0.9; one GWX body holds -10 (drag 0.135). OpenSH does not use the ship
  values yet.
- `Rudders.drag` (stock: 0.05 on most boats, 0.04 Type IID, 0.02 Type XXI) and
  `Front_diveplane.drag` / `Rear_diveplane.drag` (0.025 Type II and VIIC, 0.023 VIIB, 0.02
  Type IX, 0.01 Type XXI) read as a relative size of the surface (Likely from the name and
  the ordering; the unit is unknown).
- `Ballast.ManBT_flood_speed` (VIIC 10 000, VIIB/IID 9 000, IX 7 000, IIA 6 000, XXI
  20 000; OAE VIIC 8 000): a flow per second into the main tanks, Likely kg/s or l/s (the
  VIIC's reserve buoyancy of about 104 t gives 10.4 s against the observed 10 s); for the
  other boats it does not match the dives observed by an agent playing the original stock
  game (2026-12-12), see `boat-handling.md`.
- `Rudders.Objects`, `Front_diveplane.Objects` and `Rear_diveplane.Objects` name the
  nodes of the unit's `.dat` that turn (all three sets; OpenSH `opensh_assets::surfaces`;
  names and hinges: [dat.md](dat.md), "Control surfaces").
- Many mod AI-only boats carry a bare `unit_Ship` tree without planes, `E_propulsion` or
  `Ballast`.

#### `wpn_BoldsLauncher`

`bolds_count` (10), `eject_speed` (5), `eject_effect` link.

15 bodies.

| Property | Type | Values |
|---|---|---|
| `bolds_count` | i32 | 0,10 |
| `eject_speed` | f32 | 0,5 |
| `eject_effect` | id (8) | link; zero in 0 of 15 |

#### `wpn_Cannon`

Gun mount: embedded `obj_Turret`, `type` (0/1), `shell_speed` (50..1835), `recoil_time`, `recoil_dist`, `clip_size`, `reload_time`, `anm_reload`, `Range` (`range`, `angle`), `ammo_storage` slots `AP`, `HE`, `AA`, `SS` each (`shell` link, `amount`), `Fire` (`effect` link, tolerances, `barrel`, `Muzzles[].position`). 2146 of 2280 non-zero shell links resolve into one shell-library `.dat` whose nodes carry `amun_Shell`.

How OpenSH reads it (`opensh-sim` `guns::data`; `documentation/simulation.md`, "Guns"):
`type` 0 = surface gun, 1 = anti-aircraft (Likely: every flak mount of the boat library is 1,
every deck gun 0); `shell_speed` = muzzle velocity m/s (Likely from the name and the
range 50..1835; 750 for the 8.8 cm, 835 for the 2 cm, consistent with historical values as a
plausibility check); `recoil_time` = seconds between rounds within a clip and
`reload_time` = seconds to reload a clip (Likely from the names and from `clip_size`: the
8.8 cm has `clip_size` 1 and `reload_time` 4, the 2 cm single 20 rounds, 0.215 s; plausibility
check only: about 15 rounds a minute and a 280 rounds/min cyclic rate are consistent with
the historical rates); `Range.range` at `Range.angle` degrees = the
maximum range (Likely from the names: 14 175 m at 43° for the 8.8 cm); `ammo_storage` `amount` = rounds
carried per kind (stock 8.8 cm: AP 120, HE 0, AA 40, SS 5); `obj_Turret.Traverse` `min`,
`max`, `speed` = the training arc and rate (degrees, degrees per second, Likely).
`Fire.effect` links a node of the particle library (`data/Library/particles.dat`) named after
the muzzle flash: in all three sets the light flak links `$MGun_muzzle_flash` (stock 20 mm
quadruple `$AA_Gun_muzzle_flash`), 3- to 8-inch guns `$Gun_muzzle_flash`, 14- and 15-inch
turrets `$Big_muzzle_flash`; the sound table has `Particles.P02_$MGun_muzzle_flash`,
`P09_$Gun_muzzle_flash`, `P03_$Big_muzzle_flash` (GWX also `P27_$MGunBr_muzzle_flash`), so
the effect name after a `P<nn>_` prefix names the report (Likely). Props: the mods fit
directors, range finders, radar aerials and torpedo-tube props as `wpn_Cannon` mounts
whose `ammo_storage` slots carry rounds but no shell link (OAE 51 and GWX 30 library mounts
with no shell at all; stock none), mostly with `recoil_time` 0, a 60 s or 480 s
`reload_time`, `shell_speed` 50 or 980 and no `Fire.effect` (the torpedo props link
`$Big_muzzle_flash`); OpenSH lets them train and never fire. An air-raid siren mount
(`type` 1, one shell, 30 s, `Fire.effect` `$Air_Raid_Siren`) does fire, at aircraft.
Bytes-only scan of every library mount with `examples`-style dumps, 2026-12-13.
`obj_Turret.Train` / `Barrel` name the gun model's training and elevating nodes, and
`Elevation` `min`/`max`/`speed` the elevation limits and rate (OpenSH poses the gun models
with them: [dat.md](dat.md), "Gun mounts").
Library gun mounts live in `data/Library` (`GUNS_SUB.sim` for the boat guns, `guns.sim` for
ships'); aircraft carry their own `wpn_Cannon` bodies in their unit `.sim`.

1225 bodies.

| Property | Type | Values |
|---|---|---|
| `obj_Turret` | struct |  |
| `obj_Turret.Debug` | struct |  |
| `obj_Turret.Debug.show_restr` | bool | true 0 / 1225 |
| `obj_Turret.Debug.restr_dist` | f32 | 0..1200 |
| `obj_Turret.Train` | string | e.g. `<gun_train>`, `<DMY_88mm_UDeck_Gun_High_Rotation>105`, `DMY_20mm21_UFlak_High_Rotation` |
| `obj_Turret.Barrel` | string | e.g. `cradle`, `ATB_Avenger_gun02`, `ATBS_Swordfish_MG_barrel` |
| `obj_Turret.Traverse` | struct |  |
| `obj_Turret.Traverse.min` | f32 | -20..365 |
| `obj_Turret.Traverse.max` | f32 | -180..360 |
| `obj_Turret.Traverse.speed` | f32 | 0..250 |
| `obj_Turret.Traverse.anm_train` | string | e.g. `Dmy_INT_105`, `Dmy_INT_88`, `DMY_20mmVierling_INTERMED` |
| `obj_Turret.Traverse.anm_human` | string | e.g. `DMY_Soclu02_37mmM_UFlak_High`, `DMY_Soclu02_88mm_UDeck_Gun_High` |
| `obj_Turret.Elevation` | struct |  |
| `obj_Turret.Elevation.min` | f32 | -90..40 |
| `obj_Turret.Elevation.max` | f32 | -40..110 |
| `obj_Turret.Elevation.speed` | f32 | 0..250 |
| `obj_Turret.Elevation.anm_barel` | string | e.g. `105mm_UDeck_Gun_High`, `88mm_UDeck_Gun_High`, `20mmShield_Single_UFlak_High` |
| `obj_Turret.Elevation.anm_human` | string | e.g. `DMY_Soclu_20mmTwin_UFlak_High`, `DMY_Soclu01_37mmM_UFlak_High`, `DMY_Soclu01_88mm_UDeck_Gun_High` |
| `obj_Turret.Fire` | array |  |
| `obj_Turret.Fire[].trav_min` | f32 | 0..345 |
| `obj_Turret.Fire[].trav_max` | f32 | 0..358.5 |
| `obj_Turret.Fire[].elev_min` | f32 | -90..50 |
| `obj_Turret.Fire[].elev_max` | f32 | -5..90 |
| `type` | i32 | 0,1 |
| `shell_speed` | f32 | 0..1835 |
| `recoil_time` | f32 | 0..900 |
| `recoil_dist` | f32 | 0..2.6 |
| `clip_size` | i32 | 0..5000 |
| `reload_time` | f32 | 0..600 |
| `anm_reload` | string | e.g. `DMY_Soclu03_88mm_UDeck_Gun_High`, `10.0` |
| `Range` | struct |  |
| `Range.range` | f32 | 0..42800 |
| `Range.angle` | f32 | 0..90 |
| `ammo_storage` | struct |  |
| `ammo_storage.AP` | struct |  |
| `ammo_storage.AP.shell` | id (8) | link; zero in 117 of 1225 |
| `ammo_storage.AP.amount` | i32 | 0..10000 |
| `ammo_storage.HE` | struct |  |
| `ammo_storage.HE.shell` | id (8) | link; zero in 801 of 1225 |
| `ammo_storage.HE.amount` | i32 | 0..10000 |
| `ammo_storage.AA` | struct |  |
| `ammo_storage.AA.shell` | id (8) | link; zero in 646 of 1225 |
| `ammo_storage.AA.amount` | i32 | 0..10000 |
| `ammo_storage.SS` | struct |  |
| `ammo_storage.SS.shell` | id (8) | link; zero in 833 of 1225 |
| `ammo_storage.SS.amount` | i32 | 0..100 |
| `Fire` | struct |  |
| `Fire.effect` | id (8) | link; zero in 82 of 1225 |
| `Fire.trav_tolerance` | f32 | 0..15 |
| `Fire.elev_tolerance` | f32 | 0..15 |
| `Fire.barrel` | string | e.g. `barrels`, `105mm_UDeck_Gun_High_Barrel`, `20mmTwin_UFlak_High_Barrel ` |
| `Fire.Muzzles` | array |  |
| `Fire.Muzzles[].position` | f32[3] | -3.72..4.2; -23..1; -0.6..0.8 |

#### `wpn_DCRack`

`Barrel`, `ammo_storage[]` (`type` link to a depth-charge node, `amount` 1..80); linked nodes carry `amun_DepthCharge` (38/38).

38 bodies.

| Property | Type | Values |
|---|---|---|
| `Barrel` | string | e.g. `NDE_Buckley_b01`, `NDE_Buckley_b04`, `DCRack_BarrelFall` |
| `ammo_storage` | array |  |
| `ammo_storage[].type` | id (8) | link; zero in 0 of 38 |
| `ammo_storage[].amount` | i32 | 0..80 |

#### `wpn_Hedgehog`

`ammo_storage.bomb`, `launches` (10), `fire_effect`, `max_range` (172), `diameter`, `reload_time` (180).

3 bodies.

| Property | Type | Values |
|---|---|---|
| `ammo_storage` | struct |  |
| `ammo_storage.bomb` | id (8) | link; zero in 0 of 3 |
| `ammo_storage.launches` | i32 | 0,10 |
| `fire_effect` | id (8) | link; zero in 0 of 3 |
| `max_range` | f32 | 0,172 |
| `diameter` | f32 | 0,61,71 |
| `reload_time` | f32 | 0,180 |

#### `wpn_KGun`

`Barrel`, `ammo_storage[]`, `ranges` (list of f32 36..137), `reload_time`, `fire_effect` link.

34 bodies.

| Property | Type | Values |
|---|---|---|
| `Barrel` | string | e.g. `KGun_barrel`, `YGun_barrel01`, `YGun_barrel02` |
| `ammo_storage` | array |  |
| `ammo_storage[].type` | id (8) | link; zero in 0 of 34 |
| `ammo_storage[].amount` | i32 | 0..40 |
| `ranges` | list<4B: f32> | 0..137 |
| `reload_time` | f32 | 0..180 |
| `fire_effect` | id (8) | link; zero in 0 of 34 |

#### `wpn_Searchlight`

Embedded `obj_Turret` plus `beam` (node name).

113 bodies.

| Property | Type | Values |
|---|---|---|
| `obj_Turret` | struct |  |
| `obj_Turret.Debug` | struct |  |
| `obj_Turret.Debug.show_restr` | bool | true 0 / 113 |
| `obj_Turret.Debug.restr_dist` | f32 | 0,200 |
| `obj_Turret.Train` | string | e.g. `GE75cmFork`, `FR120cmFork`, `BR44inchFork` |
| `obj_Turret.Barrel` | string | e.g. `BR44inchHead`, `GE75cmHead`, `FR120cmHead` |
| `obj_Turret.Traverse` | struct |  |
| `obj_Turret.Traverse.min` | f32 | 0..340 |
| `obj_Turret.Traverse.max` | f32 | 0..360 |
| `obj_Turret.Traverse.speed` | f32 | 0..40 |
| `obj_Turret.Traverse.anm_train` | string | empty (single NUL) in every sample |
| `obj_Turret.Traverse.anm_human` | string | empty (single NUL) in every sample |
| `obj_Turret.Elevation` | struct |  |
| `obj_Turret.Elevation.min` | f32 | -85..0 |
| `obj_Turret.Elevation.max` | f32 | 0..89 |
| `obj_Turret.Elevation.speed` | f32 | 0..40 |
| `obj_Turret.Elevation.anm_barel` | string | empty (single NUL) in every sample |
| `obj_Turret.Elevation.anm_human` | string | empty (single NUL) in every sample |
| `obj_Turret.Fire` | array |  |
| `obj_Turret.Fire[].trav_min` | f32 | 0,10,190 |
| `obj_Turret.Fire[].trav_max` | f32 | 0..360 |
| `obj_Turret.Fire[].elev_min` | f32 | -5,0 |
| `obj_Turret.Fire[].elev_max` | f32 | 0,75,80 |
| `beam` | string | e.g. `Beam120L72FR`, `Beam44L61BR`, `Beam75L41` |

#### `wpn_SubTorpedoSys`

`auto_open`, `eject_time`, `eject_effect`, `Tubes[]` (`door`, `ext_door` animation node names, `torpedo`), `Rooms` and `External` blocks (`Fore`/`Aft` with `Storage` lists and `load_time`/`xfer_time`).

(2026-12-13) `door` names the tube's cap node and `ext_door` the outer shutter's node in the
unit's model, one entry per tube in tube order (bow tubes first); both are moved by
free-standing keyframe tracks in the model ([dat.md](dat.md), "Torpedo-tube doors").
`auto_open` is true in every set. `eject_time` 1.2 in stock (1.2 or 1.271 in the mods; read
by OpenSH as how long the door is held open after a shot). `eject_effect` links the
library's torpedo-eject particle generator (root `torpedo_eject`, a ParticleGenerator with
the VisibleUnderWater flag); OpenSH does not read it yet and draws its own launch bubbles.

32 bodies.

| Property | Type | Values |
|---|---|---|
| `auto_open` | bool | true 32 / 32 |
| `eject_time` | f32 | 0,1.2,1.271 |
| `eject_effect` | id (8) | link; zero in 0 of 32 |
| `Tubes` | array |  |
| `Tubes[].door` | string | e.g. `NSS_Uboat9b_Door02_FRU_anim`, `NSS_Uboat9b_Door02_FLU_anim`, `NSS_Uboat9b_Door02_FRD_anim` |
| `Tubes[].ext_door` | string | e.g. `NSS_Uboat9b_Door01_FRU_anim`, `NSS_Uboat9b_Door01_FLU_anim`, `NSS_Uboat9b_Door01_FRD_anim` |
| `Tubes[].torpedo` | i32 (always 0) | 0 |
| `Rooms` | struct |  |
| `Rooms.Fore` | struct |  |
| `Rooms.Fore.Storage` | list<4B: 0> | 0 |
| `Rooms.Fore.load_time` | f32 | 0..1.32 |
| `Rooms.Aft` | struct |  |
| `Rooms.Aft.Storage` | list<4B: 0> | 0 |
| `Rooms.Aft.load_time` | f32 | 0..1.32 |
| `External` | struct |  |
| `External.Fore` | struct |  |
| `External.Fore.Storage` | list<4B: 0> | 0 |
| `External.Fore.xfer_time` | f32 | 0,6.6,7.2 |
| `External.Aft` | struct |  |
| `External.Aft.Storage` | list<4B: 0> | 0 |
| `External.Aft.xfer_time` | f32 | 0,6.6,7.2 |

## Stock vs OAE vs GWX

More classes in mods (OAE 43, GWX 47: e.g. `GlobalWind`, `WaterReflection`, `FastParticleGenerator`, `VisibleUnderWater` also appear in GWX `.sim`). Some mod `.sim` contain nodes (type 4), materials/textures (2/3) and in one GWX file a mesh; 1 OAE `.sim` uses signature variant `0x01000002`; 27 OAE `.sim` bodies are `StateMachineClass` (not property trees), 1 GWX body is not a tree. In mods targets are not always in the same-name `.dat` (OAE 50, GWX 74 files). `unit_Ship` bodies in mods often hold 0 for `draught`/`displacement`.

## Open questions

- Units/meaning of `obj_Hydro` quantities (`mass`, `gc_height`, `fr_ratio`, drag components).
- `Dial.Type` values outside the interiors (the interior ones: [interior.md](interior.md)).
- `StateMachineClass` body layout (see controllers.md).
- Whether `max_force` is used by the simulation; the meaning of `prop_fact` on ships (0.02, 0.9, -10 in some mod bodies).
