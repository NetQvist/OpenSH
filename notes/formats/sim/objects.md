# `.sim` schemas: hull objects (`obj_*`: tower, masts, funnels, hydrodynamics, turrets)

Split by topic from the .sim note; status, provenance, file counts and open questions: [overview.md](overview.md).

#### `obj_ConningTower`

No properties; conning-tower marker.

59 bodies.

| Property | Type | Values |
|---|---|---|


#### `obj_Extensible`

Extensible mast part: `type` (0,1,3,5), `max_height` (0..5.5), `ext_time` (8.3, 10, 16.7 s).

208 bodies.

Meaning (Confirmed by the targets, 2026-12-12): the controller sits in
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
(Likely: the snorkel there does not rise along its axis; the node lies along the casing, and
the engine reads it as hinged, swinging up about its foot over `ext_time`).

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
