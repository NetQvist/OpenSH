# Terrain/Forests/*.dat — vegetation scatter patches

| | |
|-|-|
| **Status** | Confirmed (structure, references); Likely (use as a repeating patch per terrain type) |
| **Provenance** | All 6 files walked with the `dat/README.md` container in stock, OAE and GWX; instance targets resolved against all stock `.dat` nodes; names referenced from `Terrain.cfg` (`bfd.md`). |
| **Files** | `Terrain/Forests/{Alpine, Alpine_winter, Forest, Forest_autumn, Forest_winter, Jungle}.dat`: 6 files in each set, **byte-identical in all three sets** (md5). |
| **OpenSH parser** | `opensh_world::forests` (`ForestPatch` from the scene parser's type 11 instances, `ForestSet`, stamping `place_block`); drawn by `opensh_render::forest` (`documentation/rendering/forests.md`). Real-data check `real_forests` in `opensh-world/tests/it`. |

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

## Tree models (Confirmed)
Re-read with the OpenSH scene parser (forest agent, 2026-12-17; `real_forests`): every
patch parses as a plain scene with only instances (counts as in the table above, the same
in all three sets), and the 28 distinct targets of the six patches are root nodes of
`Library/Vegetation_kit.dat`, each with one mesh: `Tree_Forest_Low01..12` (21–34 m wide,
34–46 m tall at 10 m per unit), `Tree_Conifer_Low01..06` (19–24 m wide, 48–83 m tall),
`Palm01..05`, `palm06..07` (15–40 m wide, 26–89 m tall) and `Bush01..03` (14–24 m wide,
15–22 m tall). Each mesh's lowest point is 0.6–1.6 m below its origin, so the origin is
the tree's base (Likely). Sizes are the mesh's own extent, without node transforms.

### Leaf textures (Confirmed bytes; cut-out rule Likely)
The kit has 29 materials, all with embedded textures. The 26 leaf, palm, bush and branch
materials carry the cut-out flags (`dat/records.md`, texture-flag bit 1); the two trunk
materials (`wood`, `tronc`) do not. 25 of the 26 cut-out textures are 16-bit with one alpha
bit declared, but the bit is **clear in every pixel** (and in the trunk textures too); one
(a winter leaf texture) is 24-bit with no alpha. Each cut-out texture is a picture on a
flat background colour: one exact colour fills 19–76 % of its pixels and at least two of
its four corners (in 25 of 26, all four), an olive or grey-green near the leaves' own
colour (blue-white for the winter ones). Neither trunk texture has such a background (top
left colour 0–1 % of the pixels). Read by the stored alpha bit, every leaf pixel is
transparent and the trees show bare trunks; read as opaque, they are coloured cards.
**OpenSH's rule (Likely):** for a cut-out material whose texture's alpha is the same in
every pixel, the background colour (the colour of most corners, at least two, covering at
least 10 % of the pixels) is transparent and every other pixel opaque
(`opensh/src/land/forests.rs` `colour_key`). The original's own rule is not observed;
the summer trees drawn this way look like full trees (headless still near the Brest
narrows, forest agent, 2026-12-17). The same textures are used by the harbour
placements' trees, which still read the stored bit.

Scale (Likely): at the shared container's 10 m per unit (the scale every other `.dat`,
including the harbour placements of the same kit's trees, uses) the temperate patches
hold about 50 trees per km² with crowns 20–34 m wide 52 m apart (mean nearest
neighbour), the jungle about 90 per km²: an open but continuous canopy seen from the sea.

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
  beyond the model extent wrap. OpenSH's rule (a grid of the extent plus one mean
  spacing, trees above the beach and below the rock slope) is *our choice*
  (`documentation/rendering/forests.md`). The two-team specification says only that
  coasts carry forests from these patches, hundreds to about two thousand trees per patch
  (twoteam/behaviour_spec_two_team.md 5.16 (A)).
- Units (10 m per model unit assumed, Likely: see "Tree models").
