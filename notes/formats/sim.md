# .sim — simulation/behaviour parameters attached to a model's nodes

| | |
|-|-|
| **Status** | Container Confirmed; payload = property trees (names Confirmed, value semantics Unknown) |
| **Provenance** | Byte inspection of every `.sim` in `assets/{stock,oae,gwx}/data` (2026-12-11), cross-checked against the paired `.dat` files. |
| **Files** | stock 117 / OAE 348 (1 empty) / GWX 353 (1 empty) |
| **OpenSH parser** | not yet |

Container, ids, controller records (types 10/6) and the property-tree encoding: see
[dat.md](dat.md).

## Layout
Signature, header (1000), begin marker, controller pairs (10 with subtype 0xFFFFFFFF + 6 with
a property tree), end marker, type-31 trailer in mods. Every stock `.sim` has a same-name
`.dat` in the same folder and all its controller targets are node ids of that `.dat`
(117/117). All 1733 stock type-6 bodies parse as property trees.

Classes in stock (40; count): `obj_Turret` 590, `Dial` 455, `wpn_Cannon` 88, `SelfColor` 86,
`obj_Funnel` 63, `TextureChanger` 50, `amun_Shell` 49, `cmdr_AIShip` 49, `unit_Ship` 49,
`obj_Extensible` 42, `StateMachineWrapper` 31, `obj_Pendulum` 26, `_SimLabel` 18,
`cmdr_AIAirplane`/`unit_Airplane` 13, `obj_ConningTower` 12, `unit_Submarine` 8,
`wpn_SubTorpedoSys` 8, `obj_Hydro` 7, `SensorStation` 6, torpedo/bomb/searchlight/… classes.

Classes nest by embedding another class's property set as a named struct (e.g. `wpn_Cannon`
contains an `obj_Turret` struct; `unit_Airplane` contains `unit_Ship`; `cmdr_AIAirplane`
contains `cmdr_AIShip`) — inheritance-like (Likely). Examples of top-level properties:
`obj_Turret`: `Debug, Train, Barrel, Traverse, Elevation, Fire`; `unit_Ship`: `obj_Hydro,
Propulsion, Rudders`; `obj_Hydro`: `Debug, mass, gc_height, fr_ratio, put_on_water,
Surfaced, Submerged`; `unit_Submarine`: `unit_Ship, Front_diveplane, Rear_diveplane,
E_propulsion, Ranges, Ballast`; `Dial`: `Type, Display, DispVal, RealVal, LogFactor, Command,
CmdOnDrag, RelativeDrag`.

## Stock vs OAE vs GWX
More classes in mods (OAE 43, GWX 47 incl. `GlobalWind`, `WaterReflection`). Some mod `.sim`
also contain nodes (type 4), materials/textures (2/3) and in one GWX file a mesh; 1 OAE
`.sim` uses signature variant `0x01000002`; 29 OAE / 1 GWX type-6 bodies are not property
trees (mostly `StateMachineClass`). In mods targets are not always in the same-name `.dat`
(OAE 50, GWX 74 files).

## Open questions
- Value types and units per property (needs a per-class schema; compare with configs).
