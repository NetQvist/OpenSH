# .cam — camera/interaction data attached to a model's nodes (interiors, stations)

| | |
|-|-|
| **Status** | Container Confirmed; payload = property trees (names Confirmed, semantics Likely) |
| **Provenance** | Byte inspection of every `.cam` in `assets/{stock,oae,gwx}/data` (2026-12-11), cross-checked against the paired `.dat` files. |
| **Files** | stock 32 / OAE 47 (2 empty) / GWX 32 (2 empty) |
| **OpenSH parser** | not yet |

Container, controller records and property-tree encoding: see [dat.md](dat.md).

## Layout
Signature, header, begin marker, controller pairs (10 + 6), end marker (+ type 31 in mods).
Same-name `.dat` pairing and node targets: stock 32/32. All 1048 stock bodies parse as
property trees.

Classes (stock count): `Focusable3DObj` 659 (`Tooltip, Command, Param, Hide, AllowSelection,
Link, CamerasList` — clickable objects in 3D interiors), `CamUserData` 143 (`Camera`),
`EditObjPos` 83 (`UseInitialLocalPos`, `InitialLocalPos`), `Dial` 35 (same properties as
in `.sim`), `HideObj` 31 (`CamerasList`), `ShellUserDataCfg` 29, `CamUserDataCfg` 23,
`HideObjCfg` 18 (the `…Cfg` classes hold the matching struct plus `InstaceOccurence`),
`ShellUserData` 11 (`GunPos`), `UnitMark` 8 (`Tga_file, XDim, YDim, Depth`),
`AxisRotationCfg` 4, `RadarView` 3 (`Tga_file, Tex_dim, Border, RangeDim, LogFactor`),
`CameraParamsCfg` 1.

## Stock vs OAE vs GWX
Same 13 classes. OAE has 9 `.cam` files with extra nodes (type 4) and names; targets outside
the same-name `.dat` in OAE 8, GWX 8 files.

## Open questions
- `Command`/`Param` values vs the command configs; camera ids in `CamerasList`.
