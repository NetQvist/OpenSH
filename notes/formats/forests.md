# Terrain/Forests/*.dat — vegetation scatter patches

| | |
|-|-|
| **Status** | Confirmed (structure, references); Likely (use as a repeating patch per terrain type) |
| **Provenance** | All 6 files walked with the `dat/README.md` container in stock, OAE and GWX; instance targets resolved against all stock `.dat` nodes; names referenced from `Terrain.cfg` (`bfd.md`). |
| **Files** | `Terrain/Forests/{Alpine, Alpine_winter, Forest, Forest_autumn, Forest_winter, Jungle}.dat`: 6 files in each set, **byte-identical in all three sets** (md5). |
| **OpenSH parser** | not yet |

## Structure
Container variant `0x01000002` (`dat/README.md`): signature, header, begin marker, **one root node** (type 4,
sub 100, no parent, no mesh) whose name equals the file name, then N pairs of **type 11
instance + type 8 name**, end marker. No materials, meshes or textures. Each instance (48 bytes,
`dat/README.md`): own id, parent = the root, node id of a model in `Library/Vegetation_kit.dat`
(resolves 100 % of 5,849 instances: `Tree_Forest_Low03..10`, `Tree_Conifer_Low01..06`, `Palm02..`),
translation f32[3], rotation f32[3] (random yaw in the Euler form described in `locations.md`).

| File | Instances | Distinct kit models | x range | z range | Mean nearest-neighbour distance |
|------|----------:|--------------------:|---------|---------|---------------------------------|
| Forest | 668 | 5 | -205..178 | -171..151 | 5.2 |
| Forest_autumn | 667 | 5 | -201..192 | -162..197 | |
| Forest_winter | 673 | 5 | -242..187 | -147..173 | |
| Alpine | 746 | 7 | -203..202 | -162..163 | 5.5 |
| Alpine_winter | 873 | 7 | -208..172 | -134..187 | |
| Jungle | 2,192 | 14 | -347..264 | -167..230 | 2.3 |

Y (height) is 0 +- 0.2: trees sit on a flat patch of roughly 400 x 350 model units (~4 x 3.5 km at
10 m/unit, Likely), so a patch is a *distribution of tree positions* to be stamped relative to a
terrain tile and snapped to the terrain surface (our note).

## Use
`Terrain.cfg` `[TerrainTypeDefNN]` `ForestName=` selects the file by name (season windows pick
`Forest` / `Forest_autumn` / `Forest_winter`; `Alpine` / `Alpine_winter`; `Jungle` for
tropical and savanna). Types 2, 4, 5, 8 (polar, grassland, desert, ice cap) have none. Per-season
file names follow the season windows of `bfd.md`; tree models for winter are conifers (snow
textures come from the model's own materials in the kit).

## Stock vs OAE vs GWX
Identical. (The mods did not touch vegetation patches; they only add `HSand/HRock` ground
textures and a terrain type 9, `bfd.md`.)

## Open questions
- Patch placement algorithm (how patches tile; density by terrain type/slope/height); whether instances
  beyond the model extent wrap.
- Units (10 m per model unit assumed).
