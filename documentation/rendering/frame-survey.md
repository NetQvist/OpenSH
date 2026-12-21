# Rendering: frame survey (benchmark, baseline, bottlenecks)

A survey of the rendered frame over representative scenes of every data set: the
benchmark that measures it, the baseline, the bottlenecks ranked by cost × how often the
scene occurs, what was fixed and the proposals left. How a frame is measured and the
earlier heavy-scene work: `frame-cost.md`.

## Benchmark

`tools/frame_bench.py` (`tools/README.md`) runs the game's window on a scene list per set
with `--perf-log` and `--bench play:<warm-up>|play:<frames>` (300 frames after loading not
measured, then 900 measured) in quiet mode (`OPENSH_QUIET=1`: an invisible window, no sound; `game/running.md`), one run at a time under the machine's benchmark lock
(`tools/local/bench.lock`), and summarises each log: CPU work (`cpu_ms − present_ms −
gpu_wait_ms`) and its stages, `encode`, `finish` (wgpu encoding the recorded passes),
`submit`, the GPU time per pass, draw calls (forward, reflection, shadow, interface),
triangles, particles, allocations and wgpu's queued writes per frame, p99 and max, and for
the five worst frames the column furthest above its median (with the resources wgpu
created in that frame). `--matrix` runs the benchmark's graphics settings at 1920×1080 and
2560×1440 on the matrix scene; `--ab` alternates two builds.

| Scene | Shows |
|---|---|
| `sea-calm`, `sea-storm` | the built-in slice scenario, open sea, calm / storm, day, bridge |
| `convoy-day`, `convoy-dusk` | the convoy single mission (41 units) in view from the bridge, 12:00 / 19:00 UTC |
| `convoy-night` | the same at 23:00 in a storm (the heavy scene of `frame-cost.md`) |
| `convoy-flares` | night, the deck gun firing star shells at the convoy |
| `periscope-zoom` | the attack periscope zoomed, the TDC locked on a convoy ship |
| `burning` | four torpedoes fired into the convoy at ×8 time compression: explosions, fires, smoke |
| `harbour` | the harbour single mission (143 units, land and harbour buildings), bridge |
| `underwater` | the attack periscope of a boat diving to 30 m |
| `command-room`, `radio-room` | the rooms |
| `nav-map`, `attack-map` | the map pages (a full-screen image: no 3D draws) |
| `rain`, `fog`, `snow` | the convoy in rain and fog; an Arctic winter campaign patrol with precipitation |

The settings (`[Video]`, `game/settings.md`; the game has no presets, these are the
benchmark's): `low` FXAA, shadows Low, no reflections, no bloom, anisotropy 4; `medium`
MSAA 2, shadows Medium, reflections Low, anisotropy 8, both with flat clouds; `high` (the
defaults) MSAA 4, shadows High, reflections High, bloom, anisotropy 16, volumetric clouds
(the tables here were measured with flat ones; the difference: `clouds.md`, "Cost"); `taa` as high with TAA; `taa-up` TAA
with Quality upscaling. VSync and the frame cap are off.

Builds: a plain release build for the times; `--features spans,memtrack` adds the
allocation columns (the counting allocator) and wgpu's work (its profiling spans,
`perf::spans`); both cost a little time, so their times are not compared with plain ones.

**Load.** The survey ran while other agents' soaks (two processes at full load for hours),
builds and benchmarks shared the machine. Spike frames whose wgpu work and allocations
equal the median's but whose time is 5–20 × longer are the machine's scheduling, not the
engine (the storm's +8–18 ms `encode` and `sea` frames are of that kind). Times below are
from the quietest runs; counts (draws, triangles, allocations, writes, GPU times) do not
depend on the load.

### Baseline (stock, 1920×1080, `high`)

Means of 900 frames, ms; counts per frame. Times from the quieter of a plain and a
`spans,memtrack` run; `*` marks a run whose p99 is over twice its mean (the machine was
busy: its times are not the engine's; convoy-night in quiet runs: CPU work 2.75–3.1 ms,
`frame-cost.md`). Counts (draws, triangles, particles, allocations, queued writes) are from
the `spans,memtrack` run. `land` and `effects` keep running in the rooms and on the maps.

| Scene | CPU work | p99 | world | land | effects | encode | finish | submit | GPU | forward | draws (fwd / refl / shadow) | triangles | particles | allocs | writes |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| sea-calm | 1.56 | 2.28 | 0.64 | 0.35 | 0.08 | 0.24 | 0.79 | 0.10 | 1.12 | 0.92 | 123 / 54 / 468 | 421898 | 70 | 3133 | 29 |
| sea-storm | 1.69 | 2.89 | 0.75 | 0.29 | 0.08 | 0.26 | 0.60 | 0.09 | 2.09 | 1.75 | 124 / 55 / 468 | 421935 | 70 | 3182 | 33 |
| convoy-day | 2.69 | 3.87 | 0.78 | 0.28 | 0.33 | 0.98 | 0.68 | 0.10 | 3.13 | 2.75 | 256 / 185 / 468 | 575231 | 2378 | 4201 | 32 |
| convoy-dusk | 2.57 | 3.70 | 0.77 | 0.28 | 0.32 | 0.90 | 0.49 | 0.09 | 2.56 | 2.26 | 256 / 186 / 0 | 575304 | 2377 | 3123 | 28 |
| convoy-night | (13.30*) | (58.33) | (1.46) | (1.31) | (3.56) | (5.86) | (5.76) | (0.80) | 2.84 | 2.50 | 256 / 186 / 0 | 575077 | 2377 | 3272 | 29 |
| convoy-flares | 2.82 | 3.64 | 0.69 | 0.39 | 0.41 | 1.07 | 0.88 | 0.13 | 2.82 | 2.50 | 257 / 186 / 0 | 575463 | 2377 | 3115 | 26 |
| periscope-zoom | 2.79 | 3.84 | 0.66 | 0.35 | 0.35 | 1.08 | 1.10 | 0.11 | 1.89 | 1.32 | 299 / 220 / 463 | 581178 | 2377 | 4951 | 30 |
| burning | 4.17 | 5.14 | 0.84 | 0.37 | 0.36 | 1.16 | 1.09 | 0.10 | 1.91 | 1.09 | 319 / 234 / 469 | 589318 | 2376 | 7923 | 44 |
| harbour | 2.08 | 2.94 | 0.63 | 0.38 | 0.25 | 0.57 | 0.75 | 0.10 | 2.98 | 2.54 | 110 / 42 / 358 | 739357 | 355 | 3217 | 30 |
| underwater | 2.80 | 4.49 | 0.04 | 0.54 | 0.45 | 1.29 | 1.07 | 0.13 | 1.36 | 0.93 | 351 / 61 / 219 | 1166803 | 2372 | 4332 | 19 |
| command-room | 2.00* | 5.99 | 0.05 | 0.39 | 0.41 | 0.14 | 0.42 | 0.09 | 1.38 | 1.21 | 105 / 0 / 0 | 177612 | 0 | 1765 | 17 |
| radio-room | 1.34 | 1.83 | 0.04 | 0.37 | 0.35 | 0.08 | 0.27 | 0.07 | 0.57 | 0.30 | 34 / 0 / 0 | 131178 | 0 | 1450 | 8 |
| nav-map | 1.49* | 5.46 | 0.04 | 0.38 | 0.36 | 0.02 | 0.05 | 0.08 | 0.27 | 0.17 | 0 / 0 / 0 | 0 | 0 | 1291 | 2 |
| attack-map | 1.52* | 4.31 | 0.04 | 0.42 | 0.43 | 0.02 | 0.07 | 0.10 | 0.18 | 0.04 | 0 / 0 / 0 | 0 | 0 | 2158 | 2 |
| rain | 2.51 | 3.38 | 0.65 | 0.30 | 0.31 | 1.00 | 0.68 | 0.09 | 1.42 | 1.20 | 258 / 186 / 468 | 575462 | 2377 | 4310 | 31 |
| fog | 2.48 | 3.29 | 0.65 | 0.29 | 0.31 | 0.98 | 0.64 | 0.09 | 2.55 | 2.22 | 256 / 186 / 468 | 575418 | 2376 | 4287 | 30 |
| snow | 1.50 | 2.20 | 0.74 | 0.28 | 0.07 | 0.11 | 0.34 | 0.07 | 1.97 | 1.68 | 72 / 5 / 0 | 420570 | 0 | 1838 | 24 |

### The other sets (headless, counts)

Draw calls and instances of the main view per set (headless stills, `--screenshot
--time-frames`; the headless frame times include a blocking readback and were not usable
on the busy machine). The windowed timings follow the table.

| Scene | stock | OAE | GWX |
|---|---|---|---|
| convoy, night storm, bridge (1080p / 1440p) | 256 / 300 draws, 843 / 925 instances | 258 / 280, 557 / 629 | 329 / 369, 595 / 685 |
| convoy, attack periscope zoomed (1080p) | 258 draws, 1 000 instances | 154, 391 | 266, 430 |
| harbour, bridge (1080p) | 146 draws, 156 instances, 37 terrain tiles | 203, 223, 36 tiles | 441 draws, 441 instances: the GWX mission starts submerged, so this is the command room (its repeated pieces each a mesh of their own; 275 draws since A (3)) |
| open sea storm, bridge (1080p) | 122 draws | 135 | 137 |

### OAE and GWX (windowed, 1920×1080, `high`, before the fixes below)

Means of 900 frames, ms; `*` as above. The machine was busy through most of the GWX runs
(their times are upper bounds; the quiet ones: convoy-day, snow). `map` is the map stage's
mean (its redraws every 100 ms).

| Scene | OAE CPU work | p99 | world | land | effects | map | finish | GPU | GWX CPU work | p99 | world | land | effects | map | finish | GPU |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| sea-calm | 1.49 | 2.11 | 0.63 | 0.22 | 0.07 | – | 0.65 | 2.05 | 2.13* | 13.93 | 0.78 | 0.25 | 0.10 | – | 1.06 | 1.65 |
| sea-storm | 1.48 | 2.10 | 0.63 | 0.21 | 0.07 | – | 0.67 | 1.20 | 7.49* | 49.93 | 2.25 | 0.82 | 0.34 | – | 5.50 | 2.01 |
| convoy-day | 2.27 | 3.02 | 0.64 | 0.21 | 0.29 | – | 0.51 | 1.63 | 2.90 | 3.56 | 0.69 | 0.25 | 0.43 | – | 1.12 | 2.64 |
| convoy-dusk | 2.36 | 3.08 | 0.63 | 0.20 | 0.29 | – | 0.76 | 1.79 | 4.05* | 20.91 | 0.91 | 0.29 | 0.63 | – | 0.94 | 2.75 |
| convoy-wakes | 2.58 | 3.34 | 0.76 | 0.20 | 0.30 | – | 0.53 | 2.36 | 3.83* | 18.41 | 0.91 | 0.25 | 0.47 | – | 1.16 | 2.01 |
| convoy-night | 2.82* | 9.05 | 0.69 | 0.23 | 0.37 | – | 0.71 | 2.37 | 3.06* | 12.44 | 0.80 | 0.25 | 0.50 | – | 0.86 | 1.65 |
| convoy-flares | 2.67* | 6.84 | 0.70 | 0.23 | 0.36 | – | 0.67 | 2.59 | 3.16* | 15.80 | 0.85 | 0.24 | 0.50 | – | 0.89 | 2.97 |
| periscope-zoom | 2.73* | 5.67 | 0.65 | 0.22 | 0.34 | – | 0.65 | 1.30 | 3.95* | 8.24 | 0.91 | 0.28 | 0.53 | – | 1.41 | 2.12 |
| burning | 3.61 | 4.45 | 0.77 | 0.21 | 0.31 | – | 0.51 | 0.98 | 5.19* | 10.77 | 0.94 | 0.26 | 0.52 | – | 1.29 | 2.43 |
| fleet-wakes | 3.81* | 9.64 | 0.04 | 0.27 | 0.29 | – | 0.83 | 1.48 | 6.36* | 38.65 | 0.08 | 0.32 | 0.35 | – | 1.60 | 4.21 |
| harbour | 2.41* | 8.44 | 0.69 | 0.27 | 0.28 | – | 0.80 | 2.10 | 2.89* | 15.93 | 0.02 | 0.34 | 0.35 | – | 0.64 | 0.77 |
| underwater | 2.13 | 2.99 | 0.03 | 0.26 | 0.33 | – | 0.52 | 1.09 | 11.30* | 73.61 | 0.14 | 0.67 | 1.34 | – | 4.98 | 1.59 |
| command-room | 1.99* | 4.17 | 0.03 | 0.22 | 0.34 | – | 0.40 | 1.04 | 5.80* | 23.05 | 0.15 | 0.61 | 0.98 | – | 1.24 | 0.33 |
| radio-room | 2.09 | 3.17 | 0.03 | 0.23 | 0.33 | – | 0.25 | 0.63 | 3.67* | 20.86 | 0.09 | 0.34 | 0.65 | – | 0.60 | 0.61 |
| nav-map | 1.12* | 3.39 | 0.03 | 0.22 | 0.32 | 0.14 | 0.05 | 0.13 | 1.93* | 6.15 | 0.06 | 0.29 | 0.55 | 0.31 | 0.11 | 0.25 |
| attack-map | 1.30* | 4.26 | 0.04 | 0.23 | 0.37 | 0.02 | 0.06 | 0.13 | 9.19* | 144.31 | 0.13 | 0.62 | 1.16 | 0.23 | 0.19 | 0.14 |
| rain | 4.90* | 22.37 | 1.00 | 0.28 | 0.72 | – | 1.60 | 2.64 | 4.06* | 14.15 | 0.88 | 0.31 | 0.57 | – | 1.52 | 2.86 |
| fog | 2.77* | 8.79 | 0.75 | 0.23 | 0.35 | – | 0.68 | 1.44 | 4.03* | 19.46 | 0.95 | 0.33 | 0.59 | – | 1.51 | 3.07 |
| base | 3.37 | 5.12 | 0.66 | 0.29 | 0.97 | – | 0.97 | 1.07 | 5.71* | 60.49 | 1.06 | 0.43 | 1.71 | – | 1.49 | 1.46 |
| snow | 1.71* | 8.57 | 0.80 | 0.25 | 0.07 | – | 0.59 | 1.40 | 1.40 | 2.05 | 0.64 | 0.23 | 0.08 | – | 0.44 | 1.60 |

The OAE and GWX frames cost what the stock ones do where the machine was quiet. GWX's
`harbour` scene shows the command room (the mission's boat starts submerged at 14 m): its
441 draws were the room's, not the harbour's (fixed by A (3)).

### Settings matrix (convoy-night, windowed, after the fixes below)

`frame_bench.py --matrix`: CPU work / GPU total, ms, means of 900 frames; `*` as above.
The CPU frame does not depend on the settings or the size (2.1–2.8 ms); the GPU frame
stays under 3 ms at 2560×1440 on every setting (RTX 4090).

| Set, size | `low` | `medium` | `high` | `taa` | `taa-up` |
|---|---|---|---|---|---|
| stock, 1920×1080 | 4.71* / 2.13 | 2.41 / 1.81 | 2.34 / 1.73 | 2.82 / 2.30 | 2.78 / 1.91 |
| stock, 2560×1440 | 2.49 / 2.30 | 2.58 / 2.55 | 2.47 / 2.72 | 2.35 / 1.84 | 2.84 / 2.23 |
| OAE, 1920×1080 | 2.47 / 2.48 | 2.34 / 2.11 | 2.34 / 2.42 | 2.29 / 1.96 | 2.26 / 1.69 |
| OAE, 2560×1440 | 2.40 / 2.57 | 2.15 / 1.81 | 2.11 / 2.18 | 2.24 / 2.46 | 2.33 / 1.73 |
| GWX, 1920×1080 | 2.49 / 2.66 | 2.18 / 2.05 | 2.13 / 1.90 | 2.27 / 2.31 | 2.24 / 1.83 |
| GWX, 2560×1440 | 2.17 / 2.05 | 2.15 / 2.10 | 2.13 / 2.32 | 2.26 / 2.43 | 2.26 / 2.10 |

### Spikes

- **No first-use work in play.** Over every scene's warm-up and measured frames (1 200)
  wgpu created no pipeline, shader module or buffer (except the under-water run: 375
  buffers, the terrain tiles kept back above the sea brought up as the boat dives) and in
  the burning scene 10 textures (0.3 ms in all, the fire and explosion sprites'
  first use). Preloading (`game/loading.md`) holds.
- **Quiet runs:** p99 1.3–1.5 × the mean, worst frame under 7 ms of CPU work in the 3D
  scenes.
- **Maps:** the map page redraws its full-screen image on the CPU every 100 ms (the HUD
  interval) and uploads it (8 MB at 1080p, a new staging buffer each time): +3.7–4.1 ms
  CPU work ten times a second in the quiet run (`map` stage), more while chart cells load
  (12 ms budget a redraw). Since the fix below a redraw frame costs about 2 ms of CPU work.
- **Rooms:** `hud_build` +2–8 ms frames in the command room (the data HUD's pages).
- **Busy-machine spikes** (5–20× frames with the median's work): see "Load" above.

## Where the CPU frame goes (convoy, night storm, bridge, stock)

Split with temporary `tracing` spans in a private copy (the `spans` layer timing every
span; inclusive times, ms per frame, allocations per frame):

| Part | ms | allocs | What |
|---|---|---|---|
| `encoder.finish` | 0.64–0.88 | ~1 200 | wgpu turns the recorded passes into Vulkan commands: per command state tracking, barriers, the resources' init tracking; 18 render passes, 3 compute passes |
| world: crews | ~0.6 | 180 | posing the bridge watch (`world::crew`) |
| particles (renderer) | 0.48–0.58 | 20–270 | smoke generation (42 sources) 0.16, lighting the groups in view 0.15, view test 0.07, pack and sort 0.09 |
| terrain streamer | 0.24–0.26 | 35–43 | tile selection 0.06, requests 0.08, the draw list 0.12 (fixed, below) |
| effects stage | 0.28–0.39 | 105 | `EffectsTracker::build` |
| `prepare_sea_effects` | 0.11–0.22 | 530 | wake packing 0.12 ms and 495 allocations (`effects/wakes.md`), screws, patches |
| `prepare_draws` | 0.12–0.15 | 2 | culling and batching |
| `record_passes` | 0.11–0.14 | 170 | recording the passes (wgpu's command lists) |
| queued writes | 0.11–0.14 | 170 | 17–44 `queue.write_buffer`/`write_texture` a frame, each a new staging buffer (create, map, copy; freed by the next maintenance) |
| HUD draw list | 0.12 | 760 | the data HUD's immediate-mode draw list, rebuilt every frame |
| `queue.submit` | 0.09–0.12 | 55 | barriers, `vkQueueSubmit`, the device's maintenance |

**The "0.55–0.85 ms `queue.submit`"** of `frame-cost.md` was `encoder.finish`: the old
`submit_micros` was timed from before `encoder.finish()`. wgpu records passes into its own
command lists and encodes them only at `finish`; `queue.submit` itself costs about 0.1 ms.
The log now has `finish_ms` and `submit_ms` apart.

## Bottlenecks, ranked

Cost × how often the scene occurs (outside views and the maps most of a patrol, then the
rooms; storms, star shells and burning ships seldom). CPU unless said; the GPU (RTX 4090)
was never the limit: 0.2–3.1 ms a frame, the forward pass most of it.

| # | What | Cost | Where | Status |
|---|---|---|---|---|
| 1 | `encoder.finish`: wgpu encoding the recorded passes | 0.35 ms + about 0.8 µs a draw (fit over the quiet runs); 0.5–1.1 ms in the 3D scenes, ~1 200 allocations | every 3D frame | **fixed** (A (1)–(3), below): 25–40 % less outdoors, 10–18 % more in the rooms |
| 2 | Map page: full-screen CPU raster + 8 MB upload every 100 ms | +4 ms ten times a second (frame-time hitches), more while chart cells load | every frame on the maps | **fixed** (B, below): a redraw about +2 ms |
| 3 | `land` and `effects` stages while the world is hidden | 0.35–0.55 ms together in rooms and on the maps | rooms, maps | **fixed** (C, below) |
| 4 | Bridge watch posing (`world::crew`) | ~0.6 ms | bridge | proposal D |
| 5 | Particles (generation, lighting, sort) | 0.35–0.5 ms | convoy scenes | proposal E |
| 6 | Terrain streamer: selection, requests, draw list | 0.25 ms before, about 0.14 ms after | every outdoor frame with land data | **fixed** (the draw list; the selection only when the eye left its margin, C) |
| 7 | Queued writes: 17–44 a frame, each a new staging buffer | 0.11–0.14 ms + 0.05–0.07 ms maintenance | every frame | **fixed** (F, below): about 0.05 ms |
| 8 | Allocations: 1 300–7 900 a frame (wgpu's finish ~1 200, HUD draw list 760, wake packing 495, crews 180, pass recording 170, queued writes 170) | a part of each stage above | every frame | proposals A, G; queued writes and wake packing fixed (F) |
| 9 | HUD draw list rebuilt every frame | 0.12 ms, 760 allocations | every HUD frame | proposal G |

## Fixed

- **The terrain streamer's draw list** (`TerrainStreamer::rebuild_draw_list`) and the coast
  stream's draw ids (`coast::draw_ids`) dropped nested tiles by testing every pair
  (`k.within(o)` over all tiles: 369 tiles at the game's 120 km range, 136 000 tests); now a
  walk up each tile's few ancestors in a set (`tiles::drop_covered`). Measured headless on
  the game's settings: 0.148 → 0.038 ms per filter; one filter runs every frame at sea,
  two near land (−0.11 / −0.22 ms). Same tiles in the same order (unit test against the
  pairwise filter); stills before and after byte for byte the same (stock harbour, Narvik
  from above with its coast, the convoy at night in a storm, GWX harbour).
- **B. The map page's redraws.** The page frame and border (everything outside the chart
  window: the paper, the shading) was rebuilt pixel by pixel on every redraw; now built
  once per layout (`chart::BorderKey`: window, screen size, page rectangle, paper) and
  copied in row spans. The HUD then uploads only the 16-row bands that changed
  (`game_hud::changed_rows` against a kept copy of the last image;
  `Renderer::write_ui_texture_rows`), not the whole 8 MB image. Redraw frames (stock and
  GWX, 1080p, interleaved A/B, median CPU work): nav map 6.3–9.0 → 2.6–3.4 ms (`map`
  stage 2.2–3.9 → 0.7–1.0 ms, `hud_upload` 2.7–3.1 → 0.7–0.8 ms), attack map 4.6–6.2 →
  1.9–3.4 ms (upload 3.2 → 0.5 ms); mean CPU work on the maps −0.3 to −1.5 ms. Stills of
  the navigation map (stock, GWX) byte for byte the same.
- **C. No world work while the world is hidden.** In the rooms and on full-screen pages
  (`Scene3d::world_seen` false) the scene skips the effects build (only the exposure
  memory of the live boats advances, `EffectsTracker::record_hidden`, so the periscope
  and gun views resume without a jump) and the terrain draw list; the terrain stream
  keeps loading. The terrain selection runs again only when the eye moved further than
  the exact margin of the last selection (`tiles::select_tiles_with_margin`) or tiles
  arrived, and the coast stream rebuilds its draw ids only when the streamer's draw list
  changed (`draw_generation`). Stock, interleaved A/B: command room 1.89 → 1.06 ms,
  radio room 1.23 → 0.76 ms, nav map 1.39 → 0.62 ms (`land` 0.22–0.26 → 0.002 ms,
  `effects` 0.35–0.44 → 0.065 ms); outdoors `land` 0.21–0.33 → 0.005–0.016 ms (sea-calm,
  harbour; their CPU work moved within the busy machine's noise). If an event camera opens
  after the frame's build, the compose step builds the skipped parts then (no pop).
- **F. Queued writes through one upload ring.** `FrameQueue` (`frame_queue.rs`) wraps the
  queue: `write_buffer` goes through a `wgpu::util::StagingBelt` (1 MiB chunks, reused)
  into an upload encoder submitted ahead of the frame's commands; `write_uniform` also
  skips a block equal to the last bytes written to it (per buffer and offset). The wake
  packing reuses its working buffers (`wake::TrailScratch` in the frame scratch).
  `spans,memtrack` builds, convoy-day: wgpu's queued writes 34 → 0 a frame, allocations
  4 230 → 3 630 a frame. Plain builds, interleaved A/B (stock): sea-calm CPU work 1.35 →
  1.29 ms (both runs), harbour 1.83 → 1.75 ms (one of two runs); convoy-day's first run
  was disturbed (3.16 → 2.57 ms in the means; quiet runs 2.39 → 2.56, within the noise).
  About 0.05 ms a frame, less than the 0.15–0.2 ms estimated. Stills (convoy day and
  night storm, harbour, command room) byte for byte the same.
- **A (1), (2). Fewer commands, and the shadows and reflection finished on a worker.**
  (1) Every mesh lives in shared vertex and index buffers (`mesh_pool.rs`, `frame.md`,
  "Mesh buffers"): the forward, reflection and shadow passes draw with
  `first_index`/`base_vertex` and set the buffers only when the slab changes, so a draw is
  one command instead of three. (2) A window frame records the shadow cascades and the
  reflection into an encoder of their own, finished on a worker of the shared pool while
  the render thread finishes the rest (`frame.md`, "Command buffers"). Plain release
  builds, 1920×1080 `high`, interleaved A/B under the benchmark lock, two runs each, three
  rounds on a machine shared with other agents' work (means, `finish` on the render
  thread): (1) alone, stock convoy-day 1.07 → 0.79 ms, harbour 0.80 → 0.61 ms; (1) + (2):
  stock convoy-day 0.79 → 0.49 and 1.24 → 0.73 ms, convoy-night 0.48 → 0.34 ms, harbour
  0.45 → 0.32 ms, command room 0.24 → 0.18 ms (three runs: GPU 1.84 → 1.82 ms), radio room 0.22 → 0.17 ms, OAE convoy-day 0.52 → 0.40 and 0.71 → 0.59
  ms, GWX convoy-day 1.51 → 1.02 and 0.92 → 0.69 ms, GWX harbour (441 draws) 0.66 → 0.40
  and 0.33 → 0.23 ms; only the OAE harbour's runs were too disturbed to read (spread 0.4–1.9
  ms). The CPU work column (which leaves the finish out) and `encode` stayed within the
  runs' spread. GPU: every pass's time is unchanged; the GPU total of a split frame is 0.4–0.6
  ms higher only because the compute recorded before the passes (the sea's blend, the hull
  map), untimed before, now falls inside the timed span (in the reflection's slot,
  `gpu.md`). Stills of stock, OAE and GWX (convoy by day and in a night storm from the
  bridge, the attack periscope, a harbour mission, the command room; 1280×720 headless)
  byte for byte the same.
- **A (3). Render bundles and shared room geometry.** The forward pass replays its
  opaque and masked draws from a render bundle while the draw list repeats (`frame.md`,
  "Render bundles"), and the rooms' equal meshes are converted once, so their repeated
  pieces are instanced (`frame.md`, "Shared geometry"; draws: GWX command room
  441 → 275, OAE 331 → 224, stock 105 → 101, GWX radio room 130 → 100, OAE 33 → 29).
  Plain release builds, 1920×1080 `high`, interleaved A/B under the benchmark lock
  (means, `finish` on the render thread, runs' spread in brackets): stock command room
  0.212 → 0.191 ms (0.17–0.25 / 0.18–0.20), radio room 0.163 → 0.155 ms; OAE command
  room 0.215 → 0.190 ms (three runs each: 0.211–0.218 / 0.189–0.192); GWX command room
  0.234 → 0.193 ms (0.225–0.242 / 0.193–0.194) and 0.236 → 0.202 ms; `encode` −0.01 to
  −0.02 ms with them. Outdoors (the batch lists repeat too) within the noise: stock harbour
  0.322 → 0.319 ms (three runs), OAE harbour 0.349 → 0.338 ms, convoy-day stock 0.55 →
  0.51, GWX 0.396 → 0.370 ms. GPU: the forward pass unchanged within its spread (the GWX
  room's GPU total switches between about 1.4 and 2.3 ms from run to run in both builds).
  Stills (stock, OAE, GWX: the command and radio rooms, the harbour mission, the convoy in
  a night storm; 1280×720 headless) byte for byte the same; a GPU test
  (`gpu_render_bundle_replays_same_picture`) checks that replayed frames equal the
  frames drawn command by command.
- **A (4). Shared unit geometry.** The units' equal meshes (a hull's repeated fittings)
  are converted once and drawn instanced, and equal meshes of different scenes (the same
  equipment on many classes) are uploaded once; the meshes the morph pass writes stay
  each model's own (`frame.md`, "Shared geometry"). Convoy at 1920×1080 `high`, draws
  forward / reflection: stock 258 → 248 / 186 → 177, OAE 259 → 213 / 180 → 142, GWX
  332 → 273 / 219 → 169; meshes on the GPU after the load (`bench-meshes`): stock 1314
  → 1202 (54.5 → 53.4 MB), OAE 1164 → 1028 (95.1 → 90.0 MB), GWX 1253 → 1085 (108.1 →
  102.0 MB); wgpu's allocated GPU memory unchanged (the slabs, `mesh_pool.rs`). Times:
  release `memtrack` builds, interleaved A/B under the benchmark lock, 2–3 runs each, the
  machine busy (other agents' builds): CPU work, `encode` and `finish` within the runs'
  spread in both directions (convoy-day, three runs: `encode` stock 1.34 → 1.42 (1.28–1.39
  / 1.37–1.48), OAE 1.15 → 1.07 (1.05–1.23 / 0.89–1.16), GWX 0.97 → 1.03 (0.94–1.03 /
  0.93–1.09) ms); the fewer draws are worth about 0.02–0.09 ms of `finish` by the fit of
  bottleneck 1, below the noise. Stills (stock, OAE, GWX at 1280×720 headless: the convoy
  by day and in a night storm from the bridge, the attack periscope locked on, a
  merchant close by, the player's boat with OAE's morphing deck crew and gun crew, a ship
  broken in two and sinking, the command room) byte for byte the same.
- **A (5). Shared materials.** Materials equal by content are one GPU material and bind
  group across scenes (`frame.md`, "Shared materials"). After the load: stock 477 → 255
  materials (harbour 255 → 147), OAE 673 → 374 (347 → 221), GWX 676 → 422 (341 → 241).
  Forward draws at 1920×1080 `high`: convoy by day stock 247 → 246, OAE 212 → 210, GWX
  273 → 267; harbour stock 108 → 108, OAE 152 → 150, GWX 275 → 270; command room stock
  102, OAE 224 unchanged, GWX 275 → 270: classes mostly paint their equal fittings with
  their own textures, so few draws join. Allocations per frame 20–30 fewer (stock convoy
  1538 → 1509, harbour 1565 → 1548, GWX convoy 1864 → 1844). Release `spans,memtrack`
  builds, interleaved A/B under the benchmark lock, three runs each (OAE runs disturbed by
  other work): `encode`, `finish`, `submit` and GPU per pass within the runs' spread
  (stock convoy `encode` 1.30 → 1.28 (1.28–1.31 / 1.24–1.31) ms, harbour 0.64 → 0.62
  (0.63–0.66 / 0.60–0.64), GWX convoy 0.97 → 0.97). Load (`load_bench.py`, mission,
  three runs): wall time and GPU and private memory after the load within the spread.
  Stills (stock, OAE, GWX at 1280×720 headless: the convoy by day and in a night storm,
  the harbour by day and at night, the command room, the zoomed attack periscope, a ship
  shelled and one torpedoed with hull marks, a ship sinking mid-way and sunk; viewer:
  the command room at night with bulbs switched, the cracked gauge glass, a harbour's lit
  windows at night) byte for byte the same.
- **Measuring:** `submit_ms` without the finish, `finish_ms`, allocations per frame and
  per stage, wgpu's work per frame (`spans`), the benchmark.

## Proposals

- **A. Fewer commands for wgpu to encode.** (1)–(5) done (above, "Fixed"). Left: equal
  meshes of different classes with different textures still draw apart (a texture array
  or bindless textures per pass would join them).
- **B, C, F:** done (above, "Fixed"). Left of B: the chart window itself is still drawn
  on the CPU each redraw (about 0.7–1.0 ms); drawing the overlays on the GPU would remove
  it.
- **D. Crew posing.** The bridge watch's normals (angle-weighted, about 0.1 ms a body
  pose, `frame-cost.md`) on a worker, or posed only on the 0.1 s lattice steps.
- **E. Particles.** Bound each smoke source (position, lifetime × wind and rise) and skip
  generating groups that cannot reach the view (7 of 42 groups in the convoy are dropped
  only after generation); or build the particles on a worker thread in parallel with the
  world stage.
- **G. A retained HUD draw list**: redraw the data HUD's pages only when their model
  changed (most instruments change a few times a second). 0.12 ms and ~760 allocations.
