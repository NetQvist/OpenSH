# .val — visual effects attached to a model's nodes (wake, spray, damage)

| | |
|-|-|
| **Status** | Container Confirmed; every property tree parses with the schemas below (stock 100%); property meanings Likely or Unknown as stated |
| **Provenance** | Byte inspection of every `.val` in `assets/{stock,oae,gwx}/data` (2026-12-11), cross-checked against the paired `.dat` files. |
| **Files** | stock 70 / OAE 238 / GWX 221 |
| **OpenSH parser** | `opensh-formats::container` (framing) and `opensh-formats::scene` (records; controller bodies kept raw) |

Container, controller records and property-tree encoding: see [dat/README.md](dat/README.md).

## Layout

Signature, header, begin marker, controller pairs (10 + 6), end marker (+ type 31 in mods). Same-name `.dat` pairing and node targets: stock 70/70. All 1149 stock bodies (3802 GWX, 4159 OAE) parse with the schemas below. In stock each wake/spray node carries the same five-class bundle: `VisibleUnderWater`, `FastGenHeightControl`, `FastGenSpeedControl`, `Float`, `FastParticleGenerator` (196-197 each), plus `ShipWake` (97) and `VisualDamage` (70) on hulls; `MeshAnimation` once. `VisibleUnderWater` and `WaterInteraction` are `.dat`-home classes, described in controllers/README.md.

Property-tree grammar, leaf encodings and the cross-extension class catalogue: [controllers/overview.md](controllers/overview.md).

## Controller classes and schemas

Counts are type-6 bodies. Type column: `f32`, `i32`, `bool` (1 byte), `id (8)` (object id link), `string` (NUL-terminated), `char[N]` (fixed buffer), `rgba` (u32 `0xRRGGBBAA`), `list<..>` (array of fixed-size elements), `array`/`struct` (nested). `(a/b)` after a value = present in a of b parent instances. Ranges are over all three sets.

| Class group | File |
|-------|------|
| `FastGenHeightControl`, `FastGenSpeedControl`, `FastParticleGenerator`, `Float` | [val/fast-generators.md](val/fast-generators.md) |
| `ShipWake` (strips, layers, units and height bands) | [val/ship-wake.md](val/ship-wake.md) |
| `VisualDamage` (survey and textures) | [val/visual-damage.md](val/visual-damage.md) |
| Spray generators (stern and bow values of the Type VIIC, bow spray sizes) and exhaust generators | [val/spray-and-exhaust.md](val/spray-and-exhaust.md) |

## Stock vs OAE vs GWX

Mods add classes (OAE 18, e.g. `WaterInteraction`, camera classes `CameraParams`, `CamUserData`, `FreeMove`) and some mod `.val` files contain extra nodes (type 4; OAE 55 / GWX 101 files), materials with small embedded textures (types 2/3, e.g. 32x32) and names. Targets not in the same-name `.dat`: OAE 72, GWX 113 files. One OAE body has a non-matching class header.

## Open questions

- Exact use of the speed/height windows (`FastGenSpeedControl`, `FastGenHeightControl`).
  Bow generators' speed windows: warships 0.25 → 1, merchants 0.15 → 0.4 (10 m/s, Likely,
  `ShipWake` "Units and height bands"); height windows about −0.3…−1.1 → 0.55…1.
- How `BitmapParticles[].Name` relates to the `Material` link and texture files.
