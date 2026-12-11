# .val — visual effects attached to a model's nodes (wake, spray, damage)

| | |
|-|-|
| **Status** | Container Confirmed; payload = property trees (names Confirmed, semantics Likely) |
| **Provenance** | Byte inspection of every `.val` in `assets/{stock,oae,gwx}/data` (2026-12-11), cross-checked against the paired `.dat` files. |
| **Files** | stock 70 / OAE 238 / GWX 221 |
| **OpenSH parser** | not yet |

Container, controller records and property-tree encoding: see [dat.md](dat.md).

## Layout
Signature, header, begin marker, controller pairs (10 + 6), end marker (+ type 31 in mods).
Same-name `.dat` pairing and node targets: stock 70/70. All 1149 stock bodies parse as
property trees.

Classes (stock count): `VisibleUnderWater` 197 (`Under`), `FastGenHeightControl` 196 (`Min`,
`Max`), `FastGenSpeedControl` 196 (`Min`, `Max`, `MinParameters`), `Float` 196
(`FloatingHeight`, `ShipFrontAngle`), `FastParticleGenerator` 196 (`SphereRadius,
EmissionArea, LifeTime, NoDeleteChildren, RunMode, Transparent, DepthBias, MaxParticleSize,
UseShipWakeColor, Wind, GlobalScale, BitmapParticles`), `ShipWake` 97 (wake textures,
layer sizes/speeds, `TotalWakeTime`, `MaxWakeQuads`, …), `VisualDamage` 70 (`MinDamage,
MaxDamage, MinDamageRange, MaxDamageRange, MinDamageAlpha, MaskTextureName,
DirtTextureName, DirtTileFactor, DirtRotationAngle`), `MeshAnimation` 1.

## Stock vs OAE vs GWX
Mods add classes (OAE 18, e.g. `WaterInteraction`, camera classes) and some mod `.val` files
contain extra nodes (type 4, OAE 55 / GWX 101 files), materials with small embedded
textures (types 2/3, e.g. 32×32) and names. Targets not in the same-name `.dat`: OAE 72, GWX 113 files.

## Open questions
- Value types/units; how particle generators reference particle definitions.
