# .sim — simulation/behaviour parameters attached to a model's nodes

| | |
|-|-|
| **Status** | Container Confirmed; every property tree parses with the schemas in this folder ([README.md](README.md)) (stock 100%); property meanings Likely or Unknown as stated |
| **Provenance** | Byte inspection of every `.sim` in `assets/{stock,oae,gwx}/data` (2026-12-11), cross-checked against the paired `.dat` files. |
| **Files** | stock 117 / OAE 348 (1 empty) / GWX 353 (1 empty) |
| **OpenSH parser** | `opensh-formats::container` (framing) and `opensh-formats::scene` (records; controller bodies kept raw); `obj_Funnel` read by `opensh-assets::unit` |

Container, ids, controller records (types 10/6) and the property-tree encoding: see
[../dat/README.md](../dat/README.md).

## Layout

Signature, header (1000), begin marker, pairs of controller header (10, subtype 0xFFFFFFFF) + controller data (6, property tree), end marker, type-31 trailer in mods. Every stock `.sim` has a same-name `.dat` and all controller targets are node ids of that `.dat` (117/117). All 1733 stock type-6 bodies (and 5047 GWX, 5306 OAE) parse with the schemas in this folder. Classes nest by embedding another class's property set as a named struct (`wpn_Cannon` contains `obj_Turret`, `unit_Airplane` and `unit_Submarine` contain `unit_Ship`, which contains `obj_Hydro`; `cmdr_AIAirplane` contains `cmdr_AIShip`): inheritance-like (Likely).

Per-class bodies in stock: `obj_Turret` 590, `Dial` 455, `wpn_Cannon` 88, `SelfColor` 86, `obj_Funnel` 63, `TextureChanger` 50, `amun_Shell` 49, `cmdr_AIShip` 49, `unit_Ship` 49, `obj_Extensible` 42, `StateMachineWrapper` 31, `obj_Pendulum` 26, `_SimLabel` 18, and a long tail (40 classes).

Property-tree grammar, leaf encodings and the cross-extension class catalogue: [../controllers/overview.md](../controllers/overview.md).

## Controller classes and schemas

Counts are type-6 bodies. Type column: `f32`, `i32`, `bool` (1 byte), `id (8)` (object id link), `string` (NUL-terminated), `char[N]` (fixed buffer), `rgba` (u32 `0xRRGGBBAA`), `list<..>` (array of fixed-size elements), `array`/`struct` (nested). `(a/b)` after a value = present in a of b parent instances. Ranges are over all three sets.

## Stock vs OAE vs GWX

More classes in mods (OAE 43, GWX 47: e.g. `GlobalWind`, `WaterReflection`, `FastParticleGenerator`, `VisibleUnderWater` also appear in GWX `.sim`). Some mod `.sim` contain nodes (type 4), materials/textures (2/3) and in one GWX file a mesh; 1 OAE `.sim` uses signature variant `0x01000002`; 27 OAE `.sim` bodies are `StateMachineClass` (not property trees), 1 GWX body is not a tree. In mods targets are not always in the same-name `.dat` (OAE 50, GWX 74 files). `unit_Ship` bodies in mods often hold 0 for `draught`/`displacement`.

## Open questions

- Units/meaning of `obj_Hydro` quantities (`mass`, `gc_height`, `fr_ratio`, drag components).
- `Dial.Type` values outside the interiors (the interior ones: [../interior.md](../interior.md)).
- `StateMachineClass` body layout (see ../controllers/README.md).
- Whether `max_force` is used by the simulation; the meaning of `prop_fact` on ships (0.02, 0.9, -10 in some mod bodies).
