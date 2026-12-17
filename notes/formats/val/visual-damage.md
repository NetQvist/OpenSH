# .val: `VisualDamage`

Part of [val.md](../val.md); the damage look of a model: survey and textures.

## `VisualDamage`

`MinDamage`/`MaxDamage`, `MinDamageRange`/`MaxDamageRange`, `MinDamageAlpha`, `MaskTextureName`, `DirtTextureName`, `DirtTileFactor`, `DirtRotationAngle`: damage decal overlay (Likely).

519 bodies.

| Property | Type | Values |
|---|---|---|
| `MinDamage` | f32 | 0..10 |
| `MaxDamage` | f32 | 0..100 |
| `MinDamageRange` | f32 | 0..0.3 |
| `MaxDamageRange` | f32 | 0..1 |
| `MinDamageAlpha` | f32 | 0..1 |
| `MaskTextureName` | string | e.g. `Expl_mask01_a.tga`, `Expl_mask02_a.tga`, `EXPwood.tga` |
| `DirtTextureName` | string | e.g. `Damage_metal_a.tga`, `Damage_metal_small.tga` |
| `DirtTileFactor` | f32 | 0..1 |
| `DirtRotationAngle` | f32 | 0..65 |

### Survey and textures (inspected every `.val` in `data/Sea`, `data/Submarine`, `data/Air`, `data/Land` of the three sets, and the named textures' bytes, 2026-12-14)

- **Where.** One controller per unit, on the hull mesh (the stock small merchant's targets its
  root mesh, 3085 vertices; the Type XXI's model has two); none in `data/Air`. Stock 49
  surface classes and 8 boats (9 controllers), OAE 183 / 20 (+2 land), GWX 170 / 21 (+2
  land) (Confirmed). Two OAE surface controllers carry no properties.
- **Values.** Stock: every one `MinDamage` 10, `MaxDamage` 90, `MinDamageRange` 0.3,
  `MaxDamageRange` 1.0, `MinDamageAlpha` 0.5, `Expl_mask01_a.tga`, `Damage_metal_a.tga`,
  `DirtTileFactor` 1, `DirtRotationAngle` 45. OAE: 122 surface classes as stock, 59 with
  `MinDamage` 0.1, `MaxDamage` 50, ranges 0.1 → 0.65–0.85, alpha 1, `Expl_mask02_a.tga`,
  tile 0.5; 13 of its boats `EXPwood.tga` with ranges 0.01 → 0.2. GWX: as stock but a few
  classes with ranges 0.03–0.1 → 0.65–0.85 and alpha 1; one boat names
  `Expl_mask01_small.tga` and `Damage_metal_small.tga`, which no set has (Confirmed).
- **Textures** (`data/Misc`, `opensh-inspect tga`): stock `Expl_mask01_a` 64², 32-bit, RGB black,
  alpha a dark star-shaped blot (about 240 in the middle, 15 at the corners);
  `Damage_metal_a` 64², RGB black, alpha a diagonal plate-and-pitting pattern (mean 191,
  14–255); OAE's `Expl_mask02_a` 512², a charred hole (RGB dark brown-black inside, grey at
  the rim, alpha opaque inside, falling to 0 at the edge); `EXPwood` 128², a black
  splintered hole in grey. The mod packs replace the stock pair: their `Expl_mask01_a` is
  512², RLE, a torn blackened hole (RGB near white outside, dark inside, alpha the hole and
  its spatter, mean 22–25); `Damage_metal_a` 24-bit without alpha: OAE 35×36 a grey
  bullet-hole picture, GWX 48² plain white (Confirmed bytes; the readings Likely). OAE's
  `data/Misc` also holds further mask pictures (`Expl_mask01`–`08` with and without `_a`,
  `Expl_SUB*`, `Expl_spare*`, `Damage_SUB`) that no controller or other file names (Confirmed,
  2026-12-17).
- **Reading** (Likely): a damage decal. The mask is the blot (shape in the alpha, colour in
  the RGB), the dirt a detail pattern over it (its colour multiplying the mask's, its alpha
  the coverage: stock black with an alpha pattern, GWX white, i.e. no change), tiled `DirtTileFactor` times across and
  turned by `DirtRotationAngle` degrees; the blot grows from `MinDamageRange` at
  `MinDamage` (%) to `MaxDamageRange` at `MaxDamage`, its opacity from `MinDamageAlpha` to
  1. The range unit is Unknown; read as 10 m like the wake strips' (a merchant's blots 3–10
  m across in radius; OAE's boats 0.1–2 m) (our reading).

OpenSH use: `opensh_fxdata::visual_damage`, `documentation/rendering/hull-marks.md`.
