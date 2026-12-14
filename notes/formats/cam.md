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

## Stock vs OAE vs GWX

Same 13 classes. OAE has 9 `.cam` files with extra nodes (type 4) and names (2 empty files in OAE/GWX); targets outside the same-name `.dat` in OAE 8, GWX 8 files.

## Open questions

- `Focusable3DObj.Param` values and `Command` strings that are not command-table names (242 of 871).
- Camera index meaning (0 and 4 are used without definition).
- `ShellUserData.GunPos` odd bit patterns.
