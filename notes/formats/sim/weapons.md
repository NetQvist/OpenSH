# `.sim` schemas: weapon systems (`wpn_*`: guns, racks, launchers, torpedo system)

Split by topic from the .sim note; status, provenance, file counts and open questions: [overview.md](overview.md).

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

How OpenSH reads it (`opensh-sim` `guns::data`; `documentation/simulation/guns.md`, "Guns"):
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
`max`, `speed` = the training arc and rate (degrees, degrees per second, Likely);
`obj_Turret.Elevation.speed` = the elevating rate (degrees per second, Likely: stock 6–90,
heavy turrets slower than light flak) and `Fire.trav_tolerance` / `Fire.elev_tolerance` =
how far off the solution the gun still fires (degrees, Likely by the names; read
2026-12-17 over the library mounts that fire: stock deck guns 5, boat flak 15 (the quad
5 / 3), ships' guns 1; OAE as stock with some light flak 0.2–0.75; GWX deck guns 0.75 and
the boats' flak 0.5), read by `guns::data`. `recoil_dist` (metres the barrel runs back at a
round), `recoil_time` (seconds it takes to return) and `anm_reload` (the node whose clip
plays when a reload ends: the stock 8.8 cm deck gun names its loader's crew socket, the
other stock guns none) are read for the drawn gun (`GunParams::recoil_dist`, `recoil_time`,
`reload_anim`).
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
with them: [../dat/unit-assembly.md](../dat/unit-assembly.md), "Gun mounts").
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
free-standing keyframe tracks in the model ([../dat/unit-assembly.md](../dat/unit-assembly.md), "Torpedo-tube doors").
`auto_open` is true in every set. `eject_time` 1.2 in stock (1.2 or 1.271 in the mods; read
by OpenSH as how long the door is held open after a shot). `eject_effect` links the
library's torpedo-eject particle generator (root `torpedo_eject`, a ParticleGenerator with
the VisibleUnderWater flag; the same in every set, values in
[../controllers/dat-trail-particles.md](../controllers/dat-trail-particles.md), "Torpedo bubbles"); OpenSH
draws it at the tube mouth at each shot.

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
