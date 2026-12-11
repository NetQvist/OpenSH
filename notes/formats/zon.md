# .zon — damage/collision zones attached to a model's nodes

| | |
|-|-|
| **Status** | Container Confirmed; zone payload Likely |
| **Provenance** | Byte inspection of every `.zon` in `assets/{stock,oae,gwx}/data` (2026-12-11), cross-checked against the paired `.dat` files and the root-level zones config (`data/Zones.cfg`). |
| **Files** | stock 108 / OAE 338 / GWX 355 |
| **OpenSH parser** | not yet |

Container, record framing, ids and the type-10/type-6 controller records: see [dat.md](dat.md).

## Layout

Grammar: signature, header (1000), begin marker (0/0), pairs of controller header (10,
subtype 0xFFFFFFFF) + controller data (6, property tree), end marker (0/1), and in mod files a
type-31 trailer. No geometry.

Pairing (Confirmed): every stock `.zon` has a `.dat` with the same base name in the same
folder, and all its controller targets are node ids of that `.dat` (108/108 files). In mods
some targets are elsewhere (OAE 51, GWX 90 files).

Controller classes (stock count): the zones controller (class name = game abbreviation +
`ZonesCtrl`; 1467), `ColisionableObject` (77), `AmmoDamageInfo` (67), `SinkingEffects` (49),
`Explossive` (1). Mods use the same five.

### Zones controller properties

| Property | Shape | Meaning | Confidence | Evidence |
|----------|-------|---------|------------|----------|
| `Spheres` | array of elements | sphere zones | Likely | |
| `Spheres[]/Center` | 12 B (f32×3) | centre in the target node's space | Likely | |
| `Spheres[]/Radius` | 4 B f32 | radius | Likely | > 0 in 3564/3564 stock |
| `Spheres[]/Type` | 4 B i32 | −1 in 3564/3564 stock (mods: a few zone ids) | Likely | |
| `Spheres[]/Collision` | 1 B bool | collision flag | Likely | |
| `Spheres[]/ArmorLevel` | 4 B f32 | armour value (−1 = default?) | Likely | |
| `Spheres[]/LinkTo` | 8 B id | link to a node, 0 = none | Likely | all 0 in stock spheres |
| `Boxes` | array of elements | box zones | Likely | |
| `Boxes[]/Min`, `Boxes[]/Max` | 12 B each | axis-aligned box corners | Likely | Min ≤ Max on all axes in 4104/4104 stock boxes |
| `Boxes[]/Type` | 4 B i32 | **zone type = key of the `[Zones List]` section of `data/Zones.cfg`** | Confirmed | 4104/4104 stock box types are keys there; matches part kinds (e.g. an aircraft file uses only the wing/engine/fuel zone keys) |
| `Boxes[]/ArmorLevel` | 4 B (1 B in 22 stock boxes) | armour value | Likely | |
| `Boxes[]/LinkTo` | 8 B id | 0 in 4003; a node of the paired `.dat` in 64; other ids in 37 | Likely | |

Other classes: `ColisionableObject` (`ArmorLevel`, `Hit_Points`, `CrashDepth`, `CrashSpeed`,
`Rebound`, 4-byte values each), `AmmoDamageInfo` (`MinEF`, `MaxEF`, `AP`, `MinRadius`,
`MaxRadius`), `Explossive` (`AmmoDamageInfo`, `Explosion_Effect`, `Water_Effect`),
`SinkingEffects` (not decoded).

## Stock vs OAE vs GWX
Same classes. Mods have more and larger zone sets (up to ~21 KB per controller), sphere
types other than −1 (OAE 75, GWX 85), box types outside the zones list (OAE 166, GWX 30) or
−1, and some boxes with Min > Max on an axis (OAE 1329, GWX 1353).

## Open questions
- Units/space of centres and boxes (node-local is assumed).
- Meaning of `ArmorLevel` values, the 1-byte `ArmorLevel` variant, and of `LinkTo`.
- `SinkingEffects` layout.
