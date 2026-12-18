# Rendering: tests

## Tests

- GPU `tests/it/gpu_secondary.rs` (`gpu_secondary_*`): the view draws a non-empty, opaque
  picture of its own camera, leaves the main frame byte for byte as without it and keeps
  its stats separate, keeps targets and handle for the same size, is deterministic, shows
  through the interface (within 2 levels per channel, following the picture each frame),
  draws a given world while the main frame is empty, rejects bad sizes;
  `tests/it/stress_secondary.rs` (`stress_secondary_cost`).
- GPU `tests/it/gpu_reflection.rs` (`gpu_reflection_*`): a hull above the sea is mirrored
  below the horizon (its mirror image centred on the mirrored middle), nothing changes
  above the waterline or beside the hull, Low and the event camera's inset reflect too,
  none from under the sea, Off pixel-identical; stress `tests/it/stress_reflection.rs`
  (`stress_reflection_cost`); `reflections.md`.
- GPU `gpu_upload`: a harbour-sized scene uploads in several steps, each under 4 ms; a zero budget still progresses; cancel frees partial uploads; result equals the one-shot upload.
- Unit tests (CPU): camera (reverse-Z, orientation, framing at 4:3 / 16:9 / 21:9), bounds,
  mesh/texture/scene validation, mipmaps, primitives' winding, batching, handles, GPU struct
  sizes.
- Unit tests for the sky (sun colour by height, blue sky brighter towards the sun, table
  vs raymarched transmittance, table parameterisation round trip, multiple scattering,
  daylight consistency, half floats) and the shadow fit (splits, sphere contains the slice,
  coverage of receivers and casters, stable size under camera rotation, off/empty).
- `tests/it/gpu_terrain.rs` (`gpu_terrain_*`): a hill tile 6,000 km from the world origin is
  drawn and lit, renders the same with another frame origin (f64 offsets), and disappears
  when removed.
- `tests/it/gpu_render.rs` (`gpu_render_*`): masked-quad pixels (cut-out shows background, lit
  half red, back face culled), demo determinism, stale handles and bad sizes, the no-adapter
  error, a box's shadow darkens the ground under it and nothing else, shadow determinism,
  the sky background (blue, a vertical gradient), bloom brightens the sky around the sun
  (and off means no passes; deterministic), auto-exposure (a scene with every light 4 EV
  lower meters 4 EV darker and gets `adaptation_strength` × 4 EV more exposure, matching the
  CPU formula; manual is exactly auto pinned at 0 EV; adaptation steps follow `adapt`, and
  darkening is faster; reset snaps). The masked-quad and shadow tests run in manual
  exposure (and the masked quad with bloom off), as they compare exact pixels across
  renders. All skip cleanly without an adapter.
- 2D interface: unit tests for the command packing (batching by texture, fills joining,
  skipped dead/degenerate quads, clipping, side-extension parameters, struct sizes);
  `opensh-ui` tests `gpu_ui_matches_cpu_raster` (synthetic sheet: magnified, minified,
  mirrored, clipped, translucent and soft-edged quads, an anti-aliased fill and side
  extension against the CPU raster; layer reuse) and `real_ui_gpu_matches_cpu` (real pages,
  see `documentation/ui/gpu-backend.md`).
- Unit tests for the exposure math (bins, trimmed mean, centre weights, target EV,
  adaptation, sanitising settings).
- `tests/it/stress_render.rs` (`#[ignore]`): `stress_render_exposure_cost`, manual vs auto
  frame time at 1920×1080; `stress_render_ocean_cost`, frame time without and with the sea
  per grid quality and the `set_ocean` cost.
- Effects: unit tests (input sanitising, heading convention, hashes, sprites fade at the
  rim and the foam tiles, wake widening/decay/depth fade, strip times through the data's, speed from the trail history (lag after a speed change), hull wash rising with speed, straight and history trails,
  camera-relative packing and budgets, particle determinism and back-to-front order, a
  water column rising and ending, smoke trailing downwind, self-shadow, emission slots);
  GPU tests `tests/it/gpu_effects.rs` (`gpu_effects_*`): effects off / empty / cleared give the
  old frame byte for byte, no hidden state between frames (also on a fresh renderer), wake
  foam brightens the sea behind a hull and a young fireball saturates, the foam texture is
  replaceable and bad input rejected; `stress_render_effects_cost`.
- Ocean: unit tests (input validation, mip downsampling, unresolved variance table, patch
  offsets exact one world wrap away, grid winding and extent, foam threshold quantile,
  Cox–Munk); GPU tests `gpu_render_ocean_*`: the sea renders (noon sky brighter than the sea,
  sea not black and blue-ish, horizon at mid-height for a level camera), determinism (two
  renders and a re-upload byte-identical), ocean off gives the previous frame byte for byte,
  bad input is rejected and a camera under the surface renders.
- Weather and night: unit tests in `weather/tests.rs` (mission mapping incl. snow and wind
  direction, visibility levels, presets, celestial rotation (pole at the latitude, LST
  turns it), moon phase law, no weather leaves the lighting unchanged, overcast darker and
  greyer, moonlight, cloud map equalisation, particle counts); GPU tests
  `tests/it/gpu_weather.rs` (`gpu_weather_*`): 500 m fog hides a block 2 km away, overcast
  greys the zenith and the storm draws its particles, a moonlit night is dark with a bright
  moon disc, stars are sparse points in clear weather; `tests/it/stress_weather.rs`
  (`stress_weather_cost`, see "Weather and night"); viewer: `--clock` parsing.
- Volumetric clouds (`clouds.md`, "Tests"): unit tests in `pass/clouds/tests.rs` and
  `pass/clouds/blue_noise.rs` (the scattering octaves' energy bound, the march rules, what
  counts as a jump, the blue noise's spectrum); GPU tests `tests/it/gpu_clouds.rs`
  (`gpu_clouds_*`): no holes in overcast and storm, the weather's change without a step,
  the Beer shadow map against the view's march, no ghost after a cut and little while
  turning, the clouds in the sea's reflection and the secondary view, the fogged volume as
  opaque as the flat layer; `stress_weather_volumetric_clouds_cost` (`clouds.md`, "Cost").
