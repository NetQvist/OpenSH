# Rendering: forests

Trees on the land, from the data's vegetation patches (`Terrain/Forests/*.dat`, format
`notes/formats/forests.md`) and the tree models of the library kit they point into.

## Data and choice of patch
- `Terrain.cfg` names a patch per terrain type and date window (`ForestName`,
  `opensh_world::landcover::TerrainTypeDef::forest`). The patch of each type for the
  mission's start day is the type's definition for that day (`ForestSet::by_type`, the same
  rule as the ground textures), so the season (summer, autumn and winter forests; alpine and
  alpine winter) and the climate (the type from `TerrainTypes.raw` by latitude and
  longitude) come from the data. Types without a `ForestName` carry no trees.
- All patches named in `Terrain.cfg` load once per mission (`ForestSet::open`): stock, OAE
  and GWX each have 6 (667–2,192 trees, 5–14 tree models each).

## Stamping (`opensh_world::forests`)
*Our rule*; the data says only which patch a type carries.
- A patch's trees keep their horizontal offsets (file units × 10 m, the shared container's
  scale) from the patch's north-west corner; the stored height (±2 m) is dropped.
- Each patch repeats over the map on a grid of its tree extent plus one mean spacing
  (`sqrt(area / trees)`): about 4.0 × 3.4 km for the temperate and alpine patches,
  6.2 × 4.1 km for the jungle. The grid is anchored at map 0/0, so the forest is the same at
  every visit and continuous across blocks.
- A stamped tree stands where the terrain type under it carries that patch on the day,
  where the ground (the tiles' own height rule, `tiles::height_at`) is at least
  `MaxHeightForTex01` (5 m: not on the beach) and its slope (over ±10 m) no steeper than
  `MaxGradientValue` (0.3: not where the rock texture is complete), both from
  `Terrain.cfg`. Its base is the terrain height there.
- Each stamped tree has a fixed random rank in `[0, 1)` (a hash of patch, tree and grid
  cell), used for thinning.

## The game (`opensh/src/land/forests.rs`)
- A "forests" worker thread loads the patches, resolves each tree target in the library
  index and builds one model per distinct tree (its parts relative to the target node),
  prepares the kit's upload and sends it; the render thread uploads it a slice per frame
  (as a harbour area, `Renderer::step_scene_upload`). The GPU holds the kit once (28 tree
  and bush models in stock).
- Leaves: the kit's leaf textures keep no alpha (their one alpha bit is clear everywhere)
  but stand on a flat background colour. A cut-out material whose texture's alpha is the
  same in every pixel gets a copy cut out by that colour (the colour of most corners, at
  least two, covering at least 10 % of the picture; `colour_key`), so the trees have their
  foliage (`notes/formats/forests.md`, "Leaf textures"). Harbour trees, built by the
  harbour kit, do not yet.
- The map is cut into 2 km blocks (`FOREST_BLOCK`). Blocks within the draw range plus one
  block of the eye are stamped on the worker; blocks beyond the range plus two blocks are
  dropped. A stamped tree is CPU data only (position, rotation, kind, rank).
- The loading screen and headless stills wait for the kit and the blocks near the start
  (`Land::ready`).

## Drawing (`opensh_render::forest`)
- No pass of its own: `ForestBatch::draw` turns the trees into draw instances for the
  forward pass, which instances equal meshes in one draw and culls them like every other
  instance (frustum, shadow cascades; `culling.md`). The trees are opaque or masked as
  their materials say.
- Distance: every tree within `fade_start` (4 km) is drawn; between it and `range`
  (10 km) the trees thin out by rank (at distance d a tree is kept if its rank is below
  `(range − d) / (range − fade_start)`), none beyond. The fade is by density, not
  blending (no shader change, no sorting). Blocks are visited nearest first, and a frame
  draws at most `max_trees` (12,000) trees.
- Each tree is lowered by the curvature drop `d² / 2R` of its horizontal distance when the
  terrain's curvature is on, so far trees stay on the lowered ground.
- Settings (`ForestSettings`): `enabled` (the cheap path: off), `fade_start`, `range`,
  `max_trees`, `curvature` (follows `TerrainSettings::curvature`). *Our choices*, the data
  has no draw distance for trees.
- Cost: a temperate coast seen from the sea draws a few thousand trees (about 50 trees per
  km² before thinning, 90 in the jungle); each tree is one draw instance per model part.
  Not measured yet.

## Not yet
- The leaf colour key lives in the forest kit only; the harbour placements' trees (the same
  textures) still lose their leaves (the rule belongs with the material loading).
- A setting in the graphics menu (the settings are code defaults).
- A cross-fade between the thinning steps (dithered alpha) and an impostor far level.
- The season follows the mission's start day for the whole patrol, as the ground textures.
- Whether the original stamps patches this way (grid, rotation, density by slope or
  height) is not known (`notes/formats/forests.md`, "Open questions").
