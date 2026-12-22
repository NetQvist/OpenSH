# Rendering: forests

Trees on the land, from the data's vegetation patches (`Terrain/Forests/*.dat`) and the
tree models of the library kit they point into.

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
The data says only which patch a type carries.
- The map is cut into 5 km squares (`TILE`) with edges on multiples of 5000 m from the world
  origin (map 0/0). Each square on a coast gets ONE copy of its terrain type's patch:
  coastal means the highest of the square's heights, sampled every 200 m with both edges
  included (26 x 26 points, `Site::coastal` in the game), is at least 6 m and the lowest is
  below sea level (not a share of the square), and no building stands in it (no location
  model listed for the square: any harbour or settlement with a placement file whose
  position lies in it, whatever its distance from the forest's reach). The type is read at
  the square's centre, the patch is the type's for the mission's day (`ForestSet::by_type`:
  the `Terrain.cfg` section whose `StartDate`-`EndDate` holds the date).
- The copy's middle lies within 1 km of the square's centre (`CENTRE_SCATTER`) and it is
  turned by a random angle; both come from a hash of the square, so the forest is the same
  at every visit (`tile_copy`).
- A patch's trees keep their horizontal offsets (file units x 10 m, the shared container's
  scale; one model unit is 10 m) from the patch's north-west corner and turn with
  the copy about the patch's middle; the stored height (+-2 m) is dropped, the tree stands on
  the terrain (`tiles::height_at`). A tree on ground below 6 m (`ForestRules::min_height`,
  no data key holds it) is dropped. There is no slope test.
- Each stamped tree has a fixed random rank in `[0, 1)` (a hash of patch, tree and square),
  used for thinning.

## The game (`opensh/src/land/forests.rs`)
- A "forests" worker thread loads the patches, resolves each tree target in the library
  index and builds one model per distinct tree (its parts relative to the target node),
  prepares the kit's upload and sends it; the render thread uploads it a slice per frame
  (as a harbour area, `Renderer::step_scene_upload`). The GPU holds the kit once (28 tree
  and bush models in stock).
- Leaves: the kit's leaf textures keep no alpha (16-bit pictures, which decode opaque:
  their one alpha bit is ignored, `ui/pipeline.md`, "Textures"; one winter tree is a 24-bit
  picture) but stand on a flat background colour. Their materials are flagged as colour
  keyed (texture-flag bit 6, *data*): such a material gets a copy of its texture with the
  background cut away, every other pixel keeping its alpha
  (`opensh_assets::textures::colour_key`). The background is the colour of the picture's
  first stored pixel (*reference*), or of at least two corners where something is painted
  over that pixel (one palm; *ours*); a colour that covers under 10 % of the picture is no
  background, and the picture is drawn as stored (the harbour cranes). The rule is in the
  shared material loading (`ModelBuilder`, `keyed_cut_out`: once per texture of the process,
  no name list), so every flagged material has it: the harbour placements' trees too.
- Any other surface has holes only when its material is two-sided and blended (by flag or
  opacity) and its alpha is no gloss mask: panes, nets, propeller discs, cut out by their
  alpha (`Material::alpha_cutout`). The rest is solid whatever the alpha holds, so small
  craft and merchants keep their rigging, stays and railings. Two-sided materials are drawn
  from both sides (`Material::two_sided`).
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
- A setting in the graphics menu (the settings are code defaults).
- A cross-fade between the thinning steps (dithered alpha) and an impostor far level.
- The season follows the mission's start day for the whole patrol, as the ground textures.
