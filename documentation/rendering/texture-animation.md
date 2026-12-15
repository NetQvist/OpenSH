# Texture animation

Materials whose texture changes with time: the data's `AnimatedTexture` flip-book over a
sheet of tiles. Data side: `notes/formats/controllers/dat-rendering.md`, "`AnimatedTexture`"
and "Texture animation in the data" (which controllers move textures, where, how often).
Code: `opensh_assets::texanim` (decoding, tile at a time, the sheet check),
`opensh_render` `texanim.rs` (the animated materials and their clock).

Status: **v1** — the flip-book works for units, rooms and stations alike (every model goes
through `ModelBuilder`). The data's only `AnimatedTexture` uses, the packs' flag library,
stay still: their textures are single pictures, not sheets (below). The caustics picture
plays as a 1 × 4 flip-book at each `Caustics` controller's `FPS` (below, and
`under-water.md`, "Caustics").

## Data to material

- `ModelBuilder` (`mesh_for`): a node carrying an `AnimatedTexture` draws its materials as
  variants with `MaterialAsset::animation` set (`TextureAnimation::from_controller`;
  bodies with fewer than two tiles or no speed are ignored). A variant is made once per
  material and animation; other nodes keep the still material.
- `TexUnit` 0 animates the base texture (first UV set), 1 the second texture stage (the
  light map, second UV set). No texture on that unit → no variant.
- **Sheet check** (`TextureAnimation::is_sheet`, our rule): the texture is played only if
  each tile looks like the next one (mean absolute difference of 8 × 8 box-filtered copies
  at most `SHEET_TILE_DIFFERENCE` = 0.08 per channel). Frames of one picture pass (the
  caustics sheet: 0.003–0.004); the quarters of one picture do not (the packs' flags:
  0.13–0.26). Both packs carry the controller over a full flag picture, which a 2 × 2 tile
  step would show as its quarters flashing by, a look the packs cannot have meant; the flag
  is drawn whole. Headless comparison (local, not tracked):
  `tools/local/animtex/shots/strip.png` (top: the OAE flag with the tiles forced, 0 s and
  1.5 s; bottom: OAE and GWX as drawn).
- `opensh_render::import` copies the animation into `MaterialDesc::animation`.

## Timing (`TextureAnimation::frame_at`)

A pure function of the world clock (s): deterministic, repeatable, paused with the game.

- `t_ms = seconds × 1000 − StartDelay`; before 0 the first tile shows.
- `PlayMode` 0, loop: tile `floor(t_ms × Speed) mod Tiles_number`.
- `PlayMode` 1, ping-pong: a sweep up (each tile `1 / Speed` ms), `ReverseDelay` ms on the
  last tile, a sweep down, `ReverseDelay` ms on the first, repeat.
- Tile `k` is column `k mod XTiles`, row `k div XTiles` from the top left (UV (0, 0) is the
  image's top left): UV scale `(1 / XTiles, 1 / YTiles)`, offset `(column / XTiles,
  row / YTiles)` (`uv_transform`).

The units (`Speed` per millisecond, `ReverseDelay` in milliseconds) and the two play modes
are readings of the names and values (`documentation/open-values.md`); no set has a played
case to check them against.

## Renderer

- `MaterialUniforms` carries `uv0` and `uv1` (scale xy, offset zw; identity for still
  materials). The vertex shaders apply them: `forward.wgsl` `vs_main` (main and reflection
  passes) to both UV sets, `shadow.wgsl` `vs_mask` to the alpha-tested casters' UVs (opaque
  casters keep `vs_main` without a material). The material bind group's uniform is visible
  to the vertex stage.
- `Renderer::add_material` registers a material with an animation in
  `texanim::AnimatedMaterials` (its uniform buffer gets `COPY_DST`; still materials do
  not); `remove_material` forgets it. Each entry names the transform it steps
  (`texanim::Slot`: `uv0`, `uv1` or `caustic_tile`, the caustics picture's frame band of a
  material with `MaterialDesc::caustics`, `Caustics::flip_book`: 1 × 4 tiles, looping at
  the controller's `FPS`; caustics with `FPS` 0 are written once and not registered).
  `animated_material_count()` counts both kinds.
- `Renderer::set_material_clock(seconds)` sets the clock. Each frame (`encode_frame`)
  `write_texture_animations` rewrites the 16 bytes of the materials whose tile changed
  since the last frame, no allocation; with no animated material the loop is empty.
  `animated_material_count()` tells how many there are.
- Clock sources: the game sets the simulation time in `MissionSky::apply` (main game,
  headless runs, the museum), indoors too; the viewer the sea clock (`--time` for
  screenshots).

## Tests

- `opensh-assets` unit tests (`texanim`): tiles at given times in both modes, the start
  delay, the UV transform, long clocks, the sheet check.
- `opensh-render` unit tests (`texanim`): only changed tiles are written; nothing runs
  without animated materials.
- `gpu_texanim`: a 2 × 2 colour sheet shows red, green, blue, white, red at 0.5 … 4.5 s and
  goes back with the clock; a still material is not tracked.
- `real_texanim` (opensh-assets): the survey per set (counts and decoding, the `Caustics`
  frame rates and placements) and the packs' flags built still; the caustics picture is a
  1 × 4 sheet and the sensors library builds materials with caustics.
- `opensh-render` unit test `caustics_step_their_frames`; `gpu_render_caustics_follow_the_data`.

## Not done

- State-driven texture changes are not clock animations and stay with their systems:
  `TextureChanger` (cracked glass in the rooms, `interiors.md`), `SelfColor` (indicator
  lamps), `CityLights` (lit windows at night).
