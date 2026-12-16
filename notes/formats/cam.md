# .cam — camera/interaction data attached to a model's nodes (interiors, stations)

| | |
|-|-|
| **Status** | Container Confirmed; every property tree parses with the schemas below (stock 100%); property meanings Likely or Unknown as stated |
| **Provenance** | Byte inspection of every `.cam` in `assets/{stock,oae,gwx}/data` (2026-12-11), cross-checked against the paired `.dat` files. |
| **Files** | stock 32 / OAE 47 (2 empty) / GWX 32 (2 empty) |
| **OpenSH parser** | `opensh-formats::container` (framing) and `opensh-formats::scene` (records; controller bodies kept raw) |

Container, controller records and property-tree encoding: see [dat/README.md](dat/README.md).

## Layout

Signature, header, begin marker, controller pairs (10 + 6), end marker (+ type 31 in mods). Same-name `.dat` pairing and node targets: stock 32/32. All 1048 stock bodies (1035 GWX, 1082 OAE) parse with the schemas below. Camera indices: the `CamerasList` entries of `Focusable3DObj`/`HideObj` are a subset of the `CamUserData.Camera` indices of the same file in 62 of 71 files that have both. `CameraParams`, `Dial` and `AxisRotation` bodies also occur here (schemas in controllers/README.md / sim/generic.md).

Classes (stock bodies): `Focusable3DObj` 659, `CamUserData` 143, `EditObjPos` 83, `Dial` 35, `HideObj` 31, `ShellUserDataCfg` 29, `CamUserDataCfg` 23, `HideObjCfg` 18, `ShellUserData` 11, `UnitMark` 8, `AxisRotationCfg` 4, `RadarView` 3, `CameraParamsCfg` 1. The `...Cfg` classes wrap the matching struct plus `InstaceOccurence` (0/1).

Property-tree grammar, leaf encodings and the cross-extension class catalogue: [controllers/overview.md](controllers/overview.md).

## Controller classes and schemas

Counts are type-6 bodies. Type column: `f32`, `i32`, `bool` (1 byte), `id (8)` (object id link), `string` (NUL-terminated), `char[N]` (fixed buffer), `rgba` (u32 `0xRRGGBBAA`), `list<..>` (array of fixed-size elements), `array`/`struct` (nested). `(a/b)` after a value = present in a of b parent instances. Ranges are over all three sets.

#### `AxisRotationCfg`

Wrapper: embedded `AxisRotation` (see controllers/dat-motion.md) plus `InstaceOccurence`.

12 bodies.

| Property | Type | Values |
|---|---|---|
| `AxisRotation` | struct |  |
| `AxisRotation.RotationSpeed` | f32 | 0,120 |
| `AxisRotation.RotationInertia` | f32 | 0,0.1 |
| `AxisRotation.Radius` | f32 | 0,0.1,0.2 |
| `AxisRotation.Angles` | struct |  |
| `AxisRotation.Angles.Min` | i32 (always 0) | 0 |
| `AxisRotation.Angles.Max` | i32 (always 0) | 0 |
| `AxisRotation.Axe` | i32 | 0,1 |
| `InstaceOccurence` | i32 | 0,1 |

#### `CamUserData`

The `Camera` index selects a camera dummy chain of `data/Library/Cameras.dat` (field of view, look limits, neighbours): [interior.md](interior.md#cameras).

`Camera` (i32 0..27) camera-slot index; the `CamerasList` entries of `Focusable3DObj`/`HideObj` in the same file are a subset of these in 62 of 71 files that have both (indices 0 and 4 used without definition, Likely global views).

531 bodies.

| Property | Type | Values |
|---|---|---|
| `Camera` | i32 | 0..27 |

#### `CamUserDataCfg`

Wrapper: embedded `CamUserData` (`Camera` 9..11) plus `InstaceOccurence`.

71 bodies.

| Property | Type | Values |
|---|---|---|
| `CamUserData` | struct |  |
| `CamUserData.Camera` | i32 | 0..11 |
| `InstaceOccurence` | i32 (always 0) | 0 *(63/71)* |

#### `CameraParamsCfg`

Wrapper: embedded `CameraParams` (see controllers/dat-cameras.md) plus `InstaceOccurence`.

3 bodies.

| Property | Type | Values |
|---|---|---|
| `CameraParams` | struct |  |
| `CameraParams.AngularAngle` | f32 | 0,75,90 |
| `CameraParams.ClipDistance` | f32 | 0,0.1 |
| `CameraParams.FarDistance` | f32 | 0,20 |
| `CameraParams.FreeMode` | bool | true 0 / 3 |
| `CameraParams.Environment` | i32 | 0,1 |
| `CameraParams.Viewport` | struct |  |
| `CameraParams.Viewport.Left` | i32 (always 0) | 0 |
| `CameraParams.Viewport.Right` | f32 | 0,1 |
| `CameraParams.Viewport.Top` | f32 | 0,1 |
| `CameraParams.Viewport.Bottom` | i32 (always 0) | 0 |
| `InstaceOccurence` | i32 (always 0) | 0 |

#### `EditObjPos`

`UseInitialLocalPos`, `InitialLocalPos` (small offsets within about 0.7).

In the gun library's `.cam` (`data/Library/GUNS_SUB.cam`) each targets a gun's camera dummy
(`DMY_…_Camera`, `…_ZoomCamera`; the same node also carries the `CamUserData`).
`InitialLocalPos` is a position in the dummy's parent frame in the node translations' units
(original units, 10 m): where it is not used it equals the dummy's stored translation or is
zero. Stock: used for the 2 cm single, twin, shielded single and twin (stored (0.058, −0.009,
−0.100), placed (0.045, 0.016, −0.026..−0.036): 0.25 m higher and about 0.7 m further
forward, at the ring sight), the quad and the 3.7 cm guns (within 0.01 of the stored
place) and the 10.5 cm sight; not for the 8.8 cm deck gun's two cameras or the 10.5 cm gun
camera. *Likely*: the original puts the dummy at `InitialLocalPos` when `UseInitialLocalPos`
is set (the stock flak view, `../observed/ui/stations-keys-and-bridge.md` "Surfaced bridge, deck gun and
flak", shows the ring sight at the screen centre with the barrel low on the left, as the
placed dummy gives and the stored one does not). Byte inspection of the three sets'
library `.cam`/`.dat` pairs, 2026-12-15; OAE stores the placed x and y in the `.dat` already.

245 bodies.

| Property | Type | Values |
|---|---|---|
| `UseInitialLocalPos` | bool | true 122 / 245 |
| `InitialLocalPos` | f32[3] | -0.0994..0.1056; -0.0387..0.669; -0.3782..0.3097 |

#### `Focusable3DObj`

Clickable interior object. `Tooltip` is a string id in `Menu/<lang>_menu.txt` (1939 of 1977 non-zero resolve in the matching en table), `Command` a command name (629 of 871 non-empty values are `Name=` entries of the commands cfg), `Param` (0..5), `Hide`, `AllowSelection`, `Link` (node link, 532 of 1990 non-zero), `CamerasList` (camera indices where the object is active), `Highlightable` (8 bodies).

1990 bodies.

| Property | Type | Values |
|---|---|---|
| `Tooltip` | i32 | 0..6050 |
| `Command` | char[32] | NUL-padded text; e.g. `Toggle_open_close_torped`, `Report_nearest_visual_co`, `UZO camera` |
| `Param` | i32 | 0..5 |
| `Hide` | bool | true 1083 / 1990 |
| `AllowSelection` | bool | true 112 / 1990 |
| `Link` | id (8) | link; zero in 1458 of 1990 |
| `CamerasList` | list<4B: i32> | 0..24 |
| `Highlightable` | bool | true 6 / 8 *(8/1990)* |

#### `HideObj`

`CamerasList` (camera indices 7..23).

95 bodies.

| Property | Type | Values |
|---|---|---|
| `CamerasList` | list<4B: i32> | 0..23 |

#### `HideObjCfg`

Wrapper: embedded `HideObj` plus `InstaceOccurence`.

54 bodies.

| Property | Type | Values |
|---|---|---|
| `HideObj` | struct |  |
| `HideObj.CamerasList` | list<4B: i32> | 0..11 |
| `InstaceOccurence` | i32 (always 0) | 0 *(51/54)* |

#### `RadarView`

`Tga_file` char[260], `Tex_dim` 256, `Border` 28, `RangeDim` (`RangeSteps` 15, `Ranges` list of (i32,i32) = (300, 1000)), `LogFactor` 10.

9 bodies.

| Property | Type | Values |
|---|---|---|
| `Tga_file` | char[260] | NUL-padded text; e.g. `Data/Misc/Radar.tga`, `Data/Misc/Radar.tga` |
| `Tex_dim` | i32 | 0,256 |
| `Border` | i32 | 0,28 |
| `RangeDim` | struct |  |
| `RangeDim.RangeSteps` | i32 | 0,15 |
| `RangeDim.Ranges` | list<8B: i32 i32> | 0,300,1000; 0,300,1000 |
| `LogFactor` | f32 | 0,10 |

#### `ShellUserData`

`GunPos`: i32 -1 in 24 of 33 bodies, other bit patterns in 9 (Unknown).

33 bodies.

| Property | Type | Values |
|---|---|---|
| `GunPos` | u32 | -1082130432..16843009 |

#### `ShellUserDataCfg`

Wrapper: embedded `ShellUserData` (`GunPos` 0..5) plus `InstaceOccurence`.

92 bodies.

| Property | Type | Values |
|---|---|---|
| `ShellUserData` | struct |  |
| `ShellUserData.GunPos` | i32 | 0..5 |
| `InstaceOccurence` | i32 (always 0) | 0 *(73/92)* |

#### `UnitMark`

`Tga_file` char[260], `XDim` 4, `YDim` 4, `Depth` -10.

29 bodies.

| Property | Type | Values |
|---|---|---|
| `Tga_file` | char[260] | NUL-padded text; e.g. `Data\Misc\UMark.tga`, `Data\Misc\UMark.tga`, `Data\Misc\UMark.tga` |
| `XDim` | f32 | 0,4 |
| `YDim` | f32 | 0,4 |
| `Depth` | f32 | -10,0 |

## Towers

| | |
|-|-|
| **Status** | Confirmed (bytes) for the targets; meaning of `Watch officer` Unknown |
| **Provenance** | Byte inspection of the tower `.cam`/`.dat` pairs in `data/Objects` and of the type XXI boat's own `.cam` (`data/Submarine/NSS_Uboat21`), all three sets, 2026-12-14; the loaded boats per set and date: `opensh` test `real_bridge_pick`. |

Each conning tower file of `data/Objects` (`Turm2A_1`, `Turm2D_1/2`, `Turm7b_1/2`, `Turm7c_1..4`,
`Turm9c_1..3`, `_hd`) has a `.cam` with six `Focusable3DObj`: one with `Command` `UZO camera`
(tooltip 2166, `Hide` false, `CamerasList` empty), two `Watch officer` (tooltip 2163, `Param`
1, `CamerasList` [5]) on the mesh-less `DMY_Soclu_UZO` / `DMY_Soclu_UZOR` sockets, and three
hidden ones without a command on the `pick_0n_<tower>` meshes (tooltips 1823, 1846). The
type XXI's tower is part of the boat model; its own `.cam` holds the same `UZO camera` object.
No binoculars or other bridge object has a command. The `UZO camera` target per set:

| Set | Target node |
|---|---|
| stock | the drawn UZO mesh `<tower>_uzo_High` (`Turm_2A_1_UZO_High`, `Turm2D_n_Uzo_High`; XXI `NSS_Uboat21_UZO`) |
| GWX | `UZO_Aufsatz` (a mesh holding `DMY_UZO` with the UZO mesh below it) in every tower but `Turm7c_4` (`Turm7c_4_uzo_High`) and the XXI (`UZO_Aufsatz`) |
| OAE | the UZO mesh `<Turm7c_1_uzo_High>` (the name with its angle brackets) under an `UZO_Aufsatz` in every tower; XXI `UZO_Aufsatz`. `Turm7c_3`'s target id is not in its `.dat`. The mod's own towers (`Turm2B_n`, `Turm7c_6/8/9`, `Turm7f_1`, `Turm9c_4/5`) have no `.cam` |

## Rooms

| | |
|-|-|
| **Status** | Confirmed (bytes) for commands, cameras and targets; what each command leads to Likely (the tooltip text of the same object names it) |
| **Provenance** | Byte inspection of the `.cam`/`.dat` pairs of `data/Interior` in all three sets, 2026-12-14 (`opensh-inspect scene --full --values`; the loaded rooms: `opensh` test `real_room_pick`); tooltip texts from the data's `Menu/en_menu.txt`. No observation of the original's room clicks exists. |

Every room `.cam` holds `Focusable3DObj` objects (stock: command room 64 to 74, conning tower
53 to 63, radio room 23; OAE and GWX command rooms up to 98). Many have no command (tooltip
only: gauges, `FUEL` 1834, `WATER LEVEL` 1836). The objects with a command, stock (the same
in types 2, 7, 9 and 21 unless said; type 7 also serves the VIIB):

| Room | Command (tooltip) | `CamerasList` | Node |
|------|-------------------|---------------|------|
| command | `Navigation_map` (2153 NAVIGATION MAP), `Attack_map` (2154 ATTACK MAP) | 3 and 12 / 13 | `MAP_strategic_it1`, `MAP_tactical_it1` (the chart tables) |
| command | `Crew_control` (2168 CREW/DAMAGE MANAGEMENT) | 4 (type 7), 3, 4 (9, 21), 3, 21 (2) | `MAP_blueprint_it1` |
| command | `Captain log` (2167 CAPTAIN'S LOG) | 4 (7), 3, 4 (9), 3 (2, 21) | `Cpt_Log` |
| command | `Obs_periscope_camera` (2158 OBSERVATION PERISCOPE) | 3, 4 (types 2, 7; type 9 and 21 have it in the conning tower) | the periscope column |
| command | `Conning tower camera` (2157), `Interior aft camera` (2156 INTERIOR AFT), `Interior radio camera` (2155 HYDROPHONE/RADAR ROOM) | 3, 4 (some 3 only; radio also 21 in type 7) | the hatches `TRAPA_CTOWER`, `TRAPA_ENGINE`, `TRAPA_SONAR` |
| command | `Maneuver officer` (2150 HELMSMAN), `Navigation officer` (2151 NAVIGATOR), `Weapons officer` (2152 WEAPON OFFICER); `AllowSelection` true | 3 | the mesh-less crew sockets `DMY_Soclu_CH`, `_N`, `_WP` (on the floor, about 1.56 m below camera 3's eye) |
| command (type 2: radio room merged) | `Radio operator` (2164 RADIO MAN), `Sonar operator` (2165 SONAR MAN) | 8 | `DMY_Soclu_RA`, `_SN` |
| command | `Fire_torpedo` (1801), `Toggle_TDC_autoupdate` (1844 AUTO UPDATE), `Toggle_open_close_torpedo_tube` (1845, `Param` the tube 0 to 5) | 13 | the weapons officer's panel |
| command | `Get_depth_under_sub_keel` (1838) | 12 | the echo sounder's button |
| command (type 2) | `Radar_rotate_left/right` (1841), `Sonar_rotate_left/right` (1839) | 23, 22 | |
| conning tower | `Attack_map`, `Interior fore camera` (2161 COMMAND ROOM), `Conning deck camera` (2160 BRIDGE), `Conning tower periscope` (2171 ATTACK PERISCOPE), `Recognition_manual` (2169, type 2), `Obs_periscope_camera` (types 9, 21) | 15 | the hatch, the periscope head |
| conning tower | `Periscope_camera` (2162 PERISCOPE VIEW), `Rise_whole_periscope` / `Lower_whole_periscope` (hidden) | 16 (the rise also 15 in types 9 and 21) | at the periscope |
| conning tower | `Fire_torpedo`, `Toggle_TDC_autoupdate`, the tube switches | 15, 16 | |
| radio | `Captains_log` (2167), `Radio operator`, `Sonar operator`, `Captains bed view` (2170 CAPTAIN'S BED), `Interior fore camera` (2161) | 8 (the log also 24) | |
| radio | `Radar_toggle_on_off`, `_range`, `_sweep_focus` (1852 to 1854), `Sonar_ping` (1842) | 23, 22 | |

So the cameras a click leads to: `Interior aft camera` camera 4, `Conning tower camera` 15
(the conning tower's main eye), `Conning tower periscope` 16 (its periscope eye, from which
`Periscope_camera` looks through), `Captains bed view` 24 (Likely: the names match the
library's camera names and the tooltips the places).

The packs (OAE, GWX): the command rooms of types 7 and 9 hold the radio room (its stock file
empty); most objects add cameras 0 (the free camera) and 4 to their lists (OAE's camera 4
moves freely); the officers' commands are spelt with `_` (`Maneuver_officer`); new commands
with tooltips lead to the station views: `Navigator_view`, `Weapons_officer_view`,
`Helmsman_view`, `Hydrophone_view`, `Radar_view` (cameras 12, 13, 21, 22, 23 by name; their
objects sit on invisible pick meshes such as `Dummy_Pick_NO`, `Dummy_Pick_CE`);
`Get_depth_under_sub_keel` and `Toggle_TDC_autoupdate` also answer at camera 3.

## Stock vs OAE vs GWX

Same 13 classes. OAE has 9 `.cam` files with extra nodes (type 4) and names (2 empty files in OAE/GWX); targets outside the same-name `.dat` in OAE 8, GWX 8 files.

## Open questions
- How the original shows a room's clickable object under the mouse (cursor, highlight, the
  tooltip) and whether a click on an officer opens his orders: not observed.

- `Focusable3DObj.Param` values and `Command` strings that are not command-table names (242 of 871).
- Camera index meaning (0 and 4 are used without definition).
- `ShellUserData.GunPos` odd bit patterns.
