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
every pixel and under half (alpha 0–127: read by it, the whole surface is cut away), the background colour (the colour of most corners, at least two, covering at
least 10 % of the pixels) is transparent and every other pixel opaque
(`opensh-assets::textures::colour_key`, applied by the model material loading to every
cut-out material). The original's own rule is not observed; the summer trees drawn this
way look like full trees (headless still near the Brest narrows, forest agent,
2026-12-17). The same textures are used by the harbour placements' trees, which get the
same cut-out (headless still off Brest, bare trunks before and foliage after, 2026-12-18).
Restricted to an even alpha under half (fulltest2, 2026-12-18): a survey of every cut-out
material of the three sets found, besides the kit's 25, cut-out materials in the packs with
evenly opaque textures (alpha 128–255) on flat corners that the key had cut: crew helmets,
national emblems and eagles, aircraft gun and canopy atlases, a buoy, cable, glass, light
and interior dial textures (between 11 % and the whole picture keyed). Read by their stored
alpha they are drawn whole, so they are no longer keyed. The cost: the kit's one 24-bit
winter leaf texture (evenly opaque, no alpha) is a coloured card again; the material flags
of the 25 leaf materials are all `0x25a`, which no other keyed material has, but the flag
bits' meaning is not known, so they are not used. The remaining keyed non-kit textures
(GWX's emblem pictures and three glass textures, alpha 0–105) are keyed whole, as their
stored alpha had already cut them away.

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
- Patch placement: the two-team specification (twoteam/behaviour_spec_two_team.md 5.16 (A),
  corrected by the analysis team's answers) puts ONE copy of the type's patch on each
  coastal 5 km terrain tile without buildings, its middle within 1 km of the tile's centre,
  turned at random, trees on ground below 6 m dropped; hundreds to about two thousand trees
  per patch. OpenSH does that (`documentation/rendering/forests.md`). The analysis team's
  round-2 answers (twoteam/behaviour_spec_two_team.md 5.16 (A)) fix the rest: tiles of 5000 m
  on multiples of 5000 m from the world origin (map 0/0), coastal when the highest of 26 x 26
  samples 200 m apart (edges included) is at least 6 m and the lowest below 0 m (no share),
  the type read at the tile's centre through the `Terrain.cfg` section whose dates hold the
  mission date, any location model listed for the tile removes the forest, no slope limit.
  The earlier repeating grid, slope rule, 20 x 20 samples and nearest-land-point type are gone.
- Units (10 m per model unit assumed, Likely: see "Tree models").
