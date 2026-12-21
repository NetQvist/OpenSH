# Texture animation

Materials whose texture changes with time: the data's `AnimatedTexture`, which shifts a
material's UVs from tile to tile of a grid. Code: `opensh_assets::texanim` (decoding, tile at
a time, the shift, whether a mesh's UVs take it; the sheet check as an inspection aid),
`opensh_render` `texanim.rs` (the animated materials and their clock).

Status: **v1** — the animation works for units, rooms and stations alike (every model goes
through `ModelBuilder`). The data's only `AnimatedTexture` uses, the packs' flag library, sit
on meshes whose UVs cover a single picture of the flag: the flags are not shifted and stay
as drawn however long the game runs (below). The caustics
picture plays as a 1 × 4 flip-book at each `Caustics` controller's `FPS` (below, and
`under-water/surfaces-and-caustics.md`, "Caustics").

## Data to material

- `ModelBuilder` (`mesh_for`): a node carrying an `AnimatedTexture` draws its materials as
  variants with `MaterialAsset::animation` set (`TextureAnimation::from_controller`;
  bodies with fewer than two tiles or no speed are ignored). A variant is made once per
  material and animation; other nodes keep the still material.
- **One tile or a picture** (`TextureAnimation::steps_on_mesh`): the shift is meant for UVs
  that span one tile. When the node's mesh's UVs on the animated unit (the first UV set for
  `TexUnit` 0, the light-map channel for 1) span more than one tile on either axis (beyond
  `TILE_SPAN_SLACK` = 0.01 tile, *ours*, for rounding and texel insets), the mesh shows a
  picture, not a tile of a sheet: shifting it would wrap the picture round by part of its
  width or height. Such a node keeps its still materials. The packs' war flag is this case
  (UVs over the whole picture), so it never jumps.
- `TexUnit` 0 animates the base texture (first UV set), 1 the second texture stage (the
  light map, second UV set). No texture on that unit → no variant (the packs' civilian
  flag names the second stage, which its material lacks: it stays still).
- Playback does not look at the picture. **Sheet check** (`TextureAnimation::is_sheet`,
  *ours*, an inspection aid only): each tile looks like the next one (mean absolute
  difference of 8 × 8 box-filtered copies at most `SHEET_TILE_DIFFERENCE` = 0.08 per
  channel). Frames of one picture pass (the caustics sheet: 0.003–0.004); the quarters of
  one picture do not (the packs' flags: 0.13–0.26).
- `opensh_render::import` copies the animation into `MaterialDesc::animation`.

## Timing (`TextureAnimation::frame_at`)

A pure function of the world clock (s): deterministic, repeatable, paused with the game.
`Speed` is in tiles per second, `StartDelay` and `ReverseDelay` in seconds (*reference*).
The sweep lasts `Tiles_number / Speed`; within it the tile is `floor(time × Speed)`, held at
the last.

- `PlayMode` 0, loop: the first tile for `StartDelay`, then the sweep over and over.
- `PlayMode` 1, ping-pong (*reference*): a cycle of the first tile for `StartDelay`, the
  sweep up, the last tile for `ReverseDelay`, the sweep mirrored back down; repeat.
- Tile `k` is column `k mod XTiles`, row `k div XTiles` from the top left (UV (0, 0) is the
  image's top left). `uv_transform` shifts the UVs by `(column / XTiles, row / YTiles)`
  with scale 1 (*reference*: translation only, the mesh's own UVs span one tile).
  `sheet_transform` also scales by `(1 / XTiles, 1 / YTiles)`: the caustics flip-book,
  whose bands are picked from UVs spanning the whole picture.
- The tile is a pure function of the clock, so the tiles advance evenly however long the
  game runs (f64 seconds; two months in, a tile a second still steps once a second).
- The packs' flag controllers (2 × 2 tiles, 4 played, ping-pong, `Speed` about 0.0009)
  would step about every 1,111 s; their meshes show the whole picture, so nothing is
  shifted (above).

## Renderer

- `MaterialUniforms` carries `uv0` and `uv1` (scale xy, offset zw; identity for still
  materials). The vertex shaders apply them: `forward.wgsl` `vs_main` (main and reflection
  passes) to both UV sets, `shadow.wgsl` `vs_mask` to the alpha-tested casters' UVs (opaque
  casters keep `vs_main` without a material). The material bind group's uniform is visible
  to the vertex stage.
- `Renderer::add_material` registers a material with an animation in
  `texanim::AnimatedMaterials` (its uniform buffer gets `COPY_DST`; still materials do
  not); `remove_material` forgets it. Each entry names the transform it steps
  (`texanim::Slot`: `uv0` or `uv1` with `uv_transform`, or `caustic_tile` with
  `sheet_transform`, the caustics picture's frame band of a material with
  `MaterialDesc::caustics`, `Caustics::flip_book`: 1 × 4 tiles, looping at the
  controller's `FPS`; caustics with `FPS` 0 are written once and not registered).
  `animated_material_count()` counts both kinds.
- `Renderer::set_material_clock(seconds)` sets the clock. Each frame (`encode_frame`)
  `write_texture_animations` rewrites the 16 bytes of the materials whose tile changed
  since the last frame, no allocation; with no animated material the loop is empty.
  `animated_material_count()` tells how many there are.
- Clock sources: the game sets the simulation time in `MissionSky::apply` (main game,
  headless runs, the museum), indoors too; the viewer the sea clock (`--time` for
  screenshots).

## Tests

- `opensh-assets` unit tests (`texanim`): tiles at given times in both modes with both
  holds, the start delay, the shift without scaling and the caustics' sheet transform, a
  slow ping-pong's step about every 1,111 s, UVs on one tile against a whole picture (per
  axis, per unit, on a mesh), long clocks stepping evenly, the sheet check.
- `opensh-render` unit tests (`texanim`): only changed tiles are written, with scale 1;
  two months in a sheet still writes one tile a second in order; nothing runs without
  animated materials.
- `gpu_texanim`: a 2 × 2 colour sheet on a quad whose UVs span one tile shows red, green,
  blue, white, red at 0.5 … 4.5 s and goes back with the clock; a still material is not
  tracked.
- `real_texanim` (opensh-assets): the survey per set (counts and decoding, the `Caustics`
  frame rates and placements); the packs' war flag controller steps between 1,000 and
  1,250 s, but its meshes' UVs span the whole picture, no material of the flag library is
  animated, and its picture is not a sheet; the caustics picture is a 1 × 4 sheet and the sensors
  library builds materials with caustics.
- `opensh-render` unit test `caustics_step_their_frames`; `gpu_render_caustics_follow_the_data`.

## Not done

- State-driven texture changes are not clock animations: `TextureChanger`, `SelfColor` and
  `CityLights` are in `state-materials.md`.
