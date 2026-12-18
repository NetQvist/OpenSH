# .zon — damage/collision zones attached to a model's nodes

| | |
|-|-|
| **Status** | Container Confirmed; every property tree parses with the schemas below (stock 100%); property meanings Likely or Unknown as stated |
| **Provenance** | Byte inspection of every `.zon` in `assets/{stock,oae,gwx}/data` (2026-12-11), cross-checked against the paired `.dat` files and the root-level zones config (`data/Zones.cfg`). |
| **Files** | stock 108 / OAE 338 / GWX 355 |
| **OpenSH parser** | `opensh-formats::container` (framing) and `opensh-formats::scene` (records; controller bodies kept raw); `opensh-sim::fire::data::zones_of` places the `ZonesCtrl` boxes in model space through the paired `.dat` node chain and keeps the burnable ones (stock 49 of 56 ship classes, OAE 185 of 200, GWX 167 of 186; zone span / hull length median 0.89-0.93); `opensh-sim::collision::hull` takes every box as the collision hull (`documentation/simulation/collisions.md`); `opensh-sim::air::parts` takes an aircraft's boxes with a listed zone as its damage parts (read 2026-12-17: 114 aircraft models over the three sets; wings, engines and fuel tanks on most, propellers and tails on some; stock `PlanePropeller`, id 92, has no section) (`documentation/simulation/aircraft.md`, Damage) |

Container, record framing, ids and the type-10/type-6 controller records: see [dat/README.md](dat/README.md).

## Layout

Signature, header (1000), begin marker, pairs of controller header (10) + controller data (6), end marker, type-31 trailer in mods. No geometry. Every stock `.zon` has a same-name `.dat`; all controller targets are node ids of it (108/108); in mods some targets are elsewhere (OAE 51, GWX 90 files). All 1661 stock bodies (4716 GWX, 4726 OAE) parse with the schemas below.

Classes (type-6 bodies, stock): the zones class `<abbrev>ZonesCtrl` (the class name is the game abbreviation + `ZonesCtrl`; 1467), `ColisionableObject` 77, `AmmoDamageInfo` 67, `SinkingEffects` 49 (no properties), `Explossive` 1. Mods use the same five.

Zone types: `Boxes[].Type` is a key of the `[Zones List]` section of `data/Zones.cfg` in 4104/4104 stock boxes (see cfg.md); the zone sections of that file carry `HitPoints`, `Armor Level`, `Crash Depth`, which parallel the `ColisionableObject` fields.

Property-tree grammar, leaf encodings and the cross-extension class catalogue: [controllers/overview.md](controllers/overview.md).

## Controller classes and schemas

Counts are type-6 bodies. Type column: `f32`, `i32`, `bool` (1 byte), `id (8)` (object id link), `string` (NUL-terminated), `char[N]` (fixed buffer), `rgba` (u32 `0xRRGGBBAA`), `list<..>` (array of fixed-size elements), `array`/`struct` (nested). `(a/b)` after a value = present in a of b parent instances. Ranges are over all three sets.

#### `AmmoDamageInfo`

`MinEF`/`MaxEF` (0..1200), `AP` (0..100), `MinRadius`/`MaxRadius` (0..200). Attached to shell/ordnance nodes (stock .zon 67). `Explossive` embeds it.

OpenSH reading (`guns::data::AmmoDamage`): `MinEF`..`MaxEF` = the effect of one hit, on one
scale for every weapon (Likely: shells 0.5–28, bombs 40–200, depth charges 170–230, every
torpedo 120–180); a shell's effect is converted to a charge with the torpedo mean (150) =
the damage model's reference charge. `MinRadius` = radius of full effect, `MaxRadius` =
radius of any effect (Likely: the 2 cm AP has 0.3 / –, the 8.8 cm AA 12 m maximum, a
proximity burst); `AP` = penetration (not used yet). Stock bodies by name:
`Bombs.zon` (`AirDepthCharge` 100–200, `Bomb500Kg` 100–200, `Bomb250Kg` 80–150,
`Bomb100Kg` 40–100), `Shells.zon`, `Torpedo.zon`, `DepthCharges.zon`.

290 bodies.

| Property | Type | Values |
|---|---|---|
| `MinEF` | f32 | 0..450 |
| `MaxEF` | f32 | 0..1200 |
| `AP` | f32 | 0..100 |
| `MinRadius` | f32 | 0..50 |
| `MaxRadius` | f32 | 0..200 |

#### `ColisionableObject`

`ArmorLevel` (0..500), `Hit_Points` (1..10000), `CrashDepth` (0..410), `CrashSpeed` (0..100), `Rebound` (0..0.45). Names parallel `Zones.cfg` keys `HitPoints`, `Armor Level`, `Crash Depth`. `CrashDepth` is not the unit cfg `[Properties] CrashDepth` (24 of 24 comparable cases differ).

Ships' hull `ArmorLevel` (the `ColisionableObject` read by OpenSH's `HullArmour::load`, every ship class of the unit catalogue, 2026-12-18): stock 3–96 (most merchants 10–20; escorts: Flower 15, the escort carriers and destroyer escorts 20, the Hunts, Clemson and V&W 25, the Fletcher, Tribal and C class 30; a few heavy hulls 60, 90 and 96), OAE 0–96 (most 8–15; escorts 15–50), GWX 0–500 (most 9–25; escorts 15–30; three classes 500, one without the object). Used as the bar a cargo blast meets (twoteam/behaviour_spec_two_team.md 6.8 (A); `documentation/simulation/fires.md`).

On the root node of the ship and boat classes' `.zon` (read 2026-12-15, the classes of the unit
catalogue, 184 hull objects over the three sets): `Rebound` is 0.45 on all but three
(OAE 0 and 0.05, GWX 0.05); `CrashSpeed` is 0.5 or 1 on ships and 2 on stock boats, but
0.01–0.1 on several pack boats and 100 on one GWX ship (meaning Unknown; not used).
OpenSH reads `Rebound` as the hull's coefficient of restitution in collisions (Likely, by
its name; `opensh-sim::collision::hull::HullData`).

656 bodies.

| Property | Type | Values |
|---|---|---|
| `ArmorLevel` | f32 | 0..500 |
| `Hit_Points` | f32 | 0..10000 |
| `CrashDepth` | f32 | 0..410.2 |
| `CrashSpeed` | f32 | 0..100 |
| `Rebound` | f32 | 0..0.45 |

#### `Explossive`

Embedded `AmmoDamageInfo` plus `Explosion_Effect`, `Water_Effect` links (7/7 resolve to nodes).

7 bodies.

| Property | Type | Values |
|---|---|---|
| `AmmoDamageInfo` | struct |  |
| `AmmoDamageInfo.MinEF` | f32 | 0,150,200 |
| `AmmoDamageInfo.MaxEF` | f32 | 0,200,320 |
| `AmmoDamageInfo.AP` | i32 (always 0) | 0 |
| `AmmoDamageInfo.MinRadius` | f32 | 0,2,10 |
| `AmmoDamageInfo.MaxRadius` | f32 | 0,40 |
| `Explosion_Effect` | id (8) | link; zero in 0 of 7 |
| `Water_Effect` | id (8) | link; zero in 0 of 7 |

#### `<abbrev>ZonesCtrl`

Damage zones of one part: `Spheres[]` and `Boxes[]` in the target node's space. `Boxes[].Type` is a key of `[Zones List]` in `data/Zones.cfg` (4104/4104 stock boxes). `ArmorLevel` is comparable to `Armor Level` in the zone sections of `Zones.cfg` (-1 = default). `LinkTo` is zero in all 29479 spheres and 28908 of 29160 boxes; 149 boxes link to nodes.

9702 bodies.

| Property | Type | Values |
|---|---|---|
| `Spheres` | array |  |
| `Spheres[].Center` | f32[3] | -13.75..12.78; -19.5..9.57002; -12.18..11.5614 |
| `Spheres[].Radius` | f32 | 0..10.24 |
| `Spheres[].Type` | i32 | -1..20 |
| `Spheres[].Collision` | bool | true 29435 / 29479 |
| `Spheres[].ArmorLevel` | f32 | -10..1 |
| `Spheres[].LinkTo` | zero[2] | 0; 0 |
| `Boxes` | array |  *(9690/9702)* |
| `Boxes[].Min` | f32[3] | -2.44898..1.17; -1.44608..2.97328; -10.3487..9.14186 |
| `Boxes[].Max` | f32[3] | -2.38898..1.965; -0.746085..3.23327; -11.0617..11.5411 |
| `Boxes[].Type` | i32 | -1..328 |
| `Boxes[].ArmorLevel` | f32 / u8 | -15..255 / values 255 |
| `Boxes[].LinkTo` | id (8) | link; zero in 28908 of 29160 |

#### `SinkingEffects`

No properties in any of 514 bodies; marker on effect nodes (name only).

514 bodies.

| Property | Type | Values |
|---|---|---|


## Gun collision spheres

`opensh-assets::unit::gun_zones::collision_spheres` reads the `Spheres` of every
`ZonesCtrl` of a model's same-stem `.zon` whose `Collision` flag is set (centre and radius
x 10 m, as the boxes; in the target node's space). Read 2026-12-18: the library gun files'
`.zon` (stock `GUNS_SUB` and `guns`, OAE and GWX likewise, GWX also `GUNS_SUB_DG` and the
other gun libraries) carry **no spheres at all** (their `Spheres` arrays are empty), so no
library gun has collision spheres of its own in any set (twoteam/behaviour_spec_two_team.md 7.4,
A?); the ship, aircraft and building files do (stock 89 unit files with 3,546 collision
spheres, OAE 275 with 12,635, GWX 297 with 12,787; `real_gun_zones`). A few radii are
negative (stock `NCUS`: -4.6); kept as stored.

## The boxes as hulls (collisions)

Placed as above, every ship and boat class's `ZonesCtrl` boxes were compared with its cfg
hull (2026-12-15; `opensh-sim` test `real_collision_hull_boxes`): their bound spans a
median 0.9 of the cfg length and reaches from under the keel to the superstructure, so
OpenSH uses them as the collision hull. Exceptions: the Type II boats' boxes (stock, OAE,
GWX) all lie 4–5 m above the waterline, and three pack liners' start at it (the placement
of these models is not understood); a few models carry a box far off the hull (a stock
destroyer one 28 m to starboard of a 10 m beam, a GWX barrier piece one 630 m long). The
stock VIIC has 36 boxes from 3.9 m under to 3.3 m over the surfaced waterline, with the
compartment zones 24–42 among their types.

## Stock vs OAE vs GWX

Same five classes. Mods have more and larger zone sets (up to about 21 KB per controller), sphere types other than -1, box types outside the zones list or -1 and boxes with Min > Max on an axis (OAE 1329, GWX 1353). `ArmorLevel` of a box is 1 byte (value 255) in 85 boxes and 4-byte f32 in the rest.

## Open questions

- Space and units of centres/boxes (node-local assumed).
- Meaning of `ArmorLevel` ranges (-15..255) and of the 1-byte variant.
- What `Spheres[].Type` values 0, 1, 20 mean (stock: -1 only).
