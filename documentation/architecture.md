# Architecture

OpenSH is a Rust workspace under `src/`: layered library crates plus executables.
Full decision and rules: `decisions/0006-workspace-layout.md`.

Layers follow the real dependency graph (normal dependencies only; a crate's layer is one
above the highest layer it depends on):

```
 layer 5   opensh  (bin + lib: the game, window loop, headless runner)     opensh-viewer (bin)
              |  depends on every crate below except opensh-inspect, opensh-testkit
 layer 4   opensh-map                 opensh-gamesound          opensh-present
              (campaign, player, ui,     (player, sim, audio,      (app, player, ui, sim, render,
               sim, render, world,        assets, core, formats,    assets, save, core, formats,
               save, core, formats,       vfs)                      vfs, winit key codes)
               memtrack, vfs)
 layer 3   opensh-campaign      opensh-player        opensh-ui        opensh-app
              (sim, save, assets, (sim, save, assets,  (assets, core,   (assets, core, formats, memtrack,
               core, formats,      core, formats, vfs)  formats,         ocean, render, vfs, world)
               vfs)                                     memtrack,
                                                        render, vfs)
 layer 2   opensh-sim                              opensh-render
              (assets, core, formats,                 (assets, core)
               ocean, save, vfs)
 layer 1   opensh-assets   opensh-audio   opensh-world   opensh-save   opensh-ocean   opensh-testkit
              (core, formats, (core, formats, (core, formats,  (core,        (core)        (vfs; dev-
               memtrack, vfs)  memtrack, vfs)  memtrack, vfs)   formats)                   dependency only)
 layer 0   opensh-core   opensh-vfs   opensh-formats   opensh-memtrack
 tool      opensh-inspect (bin; formats, vfs)
```

A crate depends only on crates in lower layers. `opensh-inspect` needs only layer 0.
The window event loop and the headless scripted runner live in `opensh` (`window/`,
`headless.rs`), not in a shared crate: `opensh-app` is the shell the game and the viewer
share (logging, data roots, profiles, sea, terrain and harbour setup), not a loop.
`opensh-ui` depends on the renderer but not on the simulation; `opensh-app` and the renderer
do not know the simulation or the campaign. `opensh-player` holds the game's plain data that
the game's library crates share (message text, text ids, the player's actions, view modes)
without the sound engine, so the maps and the presentation do not pull audio in.

| Crate | Kind | Status |
|-------|------|--------|
| `opensh` | bin + lib | the game (`game/README.md`): the vertical slice — simulation thread with time compression and snapshot interpolation, unit models, external/bridge/periscope views, original-style keys, text HUD and event log, headless scripted runs with screenshots and state dumps |
| `opensh-core` | lib, layer 0 | `coords`: world positions (ADR 0013/0014: `WorldPos` f64 map metres, `GeoPos`, `LocalFrame` origin rebasing, distance/bearing, visual curvature); `angle`: angle wrapping and differences, bearings, heading vectors, horizontal lengths; `units`: knots and nautical miles; `rng`: deterministic random building blocks (SplitMix64, xorshift64, xorshift64*); `calendar`: Gregorian dates as day counts; `astro`: sun and moon positions, moon phase, twilight (`astronomy.md`) |
| `opensh-ocean` | lib, layer 1 | wave model shared by simulation and rendering (ADR 0015, `ocean.md`): Pierson–Moskowitz/JONSWAP + Mitsuyasu spectrum with swell, seeded FFT cascades (2000/270/37.5 m × 256²) evaluated into GPU-ready displacement and derivative grids, direct point queries (height, normal, velocity, Jacobian) for the simulation; bit-identical across runs and thread counts |
| `opensh-vfs` | lib, layer 0 | data roots as layers in overlay order (later wins; ADR 0019), case-insensitive lookup with `/` or `\` separators, listing, provenance (which layer a file comes from, which lower layers it hides); read-only |
| `opensh-formats` | lib, layer 0 | byte-slice parsers: `text` (cp1252), `ini`, `tga`, `container`, `scene`, `controllers` (typed property trees, tracks, lip-sync), `off`, `rl`, `raw`, `bfd` (terrain archive index and cells); never panic (checked on cut and flipped bytes, `robust_tests`), `FormatError` with offsets; real-data tests over all three sets |
| `opensh-save` | lib, layer 1 | save files as structured, versioned documents (ADR 0021, `saves.md`): `[save]` header (format, kind, data profile and layers, build, time), upgrade chain `N → N+1`, `[end]` marker with a checksum, atomic writes, `SaveDoc` with errors naming the missing field; knows no save kind (the career save lives in `opensh-campaign`, the patrol save in the game, `opensh::saves`). Layer 1 because it needs only the INI reader of `opensh-formats`, so any crate that saves can use it |
| `opensh-assets` | lib, layer 1 | the one place converting original conventions to the engine frame (ADR 0011): `frame`, `model` (`ModelBuilder`, `Model`/`Part`/`MeshAsset`/`MaterialAsset`, normals, material mapping), `textures` (lookup order + decode cache), `unit` (`.eqp` mounting, library index, funnels from the `.sim`, paint-scheme textures; real-data group `real_units`), `anim` (keyframe clips from `.anm`/`.dat` in the engine frame, pivots, sampling, `ExtAnimCtl` binding to the node hierarchy, `Pose`), `interior` (submarine rooms: model, dials, hanging items, eye points from the camera library, room light and fog; real-data group `real_interior`), `crew` (crew figures assembled from the crew data, rosters, station sockets and their idle clips, body morphs baked to meshes; real-data group `real_crew`); `surfaces` (rudders and diving planes from the `.sim` node lists or node names, their hinges; real-data group `real_surfaces`); `AssetCache` shared across builds. All 64 stock ship/submarine units build in ~2.8 s single-threaded |
| `opensh-world` | lib, layer 1 | the world from the original data (`world.md`): `TerrainDatabase` (one-degree cells decoded on demand, thread-safe, LRU `CellCache`), heights (provisional scale), coastlines (marching squares), sea regions, overview relief maps |
| `opensh-render` | lib, layer 2 | wgpu renderer v1 (`documentation/rendering/README.md`): engine-neutral `SceneDesc`, generational handles, HDR forward pass (Lambert + GGX sun, hemispheric ambient, light maps, alpha-to-coverage masks), MSAA 4x, ACES tonemap, reverse-Z; headless `render_image` and window surfaces; Vulkan first |
| `opensh-sim` | lib, layer 2 | deterministic fixed-step simulation (ADR 0013, 0016; `simulation/README.md`): `SimState` tables, 20 Hz ticks, orders → AI → physics → weapons → damage → sensors, events and snapshots; unit classes from `.sim`/`.cfg`, `.mis` missions, AI helmsmen; `pose` (`UnitPose`, the shown pose of a unit, and its rotation) and `orders` (hard over, periscope depth) and `mission_info` (`MissionInfo`: a scenario's start by the mission clock, the frame's origin) shared by the game and its library crates; pairwise queries (sensors, collisions, avoidance) through a spatial broad phase (`broad`), the visual passes on several threads for many units (`simulation/core.md`, "Performance") |
| `opensh-campaign` | lib, layer 3 | campaign world (`campaign/README.md`): the three campaign layers, random/scripted/land groups placed and dead-reckoned at a time and area (deterministic by seed), streaming in and out around the player, as the sim's mission types; depends on `opensh-sim` |
| `opensh-gamesound` | lib, layer 4 | the game's sound and speech (ADR 0023, `game/sound.md`): `audio` (`GameAudio`: output, listener `Ears`, unit loops, event one-shots, beds, creaks, voice lines, music), `sound_map` (what plays when; `Vantage` → listening place, `Vantage` and `GunReport` from `opensh-player`), `unit_sounds` (a model's `.dsd` sound sources), `speech` (the crew's reports as text and voice), `music` (the situation), `events` (the event log), `messages` (the data's officer strings; `opensh_player::messages` re-exported); knows no camera, window or renderer: the game hands in the `Ears` and the shown poses |
| `opensh-ui` | lib, layer 3 | 2D interface from the original layout file (`ui/README.md`): item tree with per-page canvas (1024x768 / 1920x1080), ADR 0008 placement (centred screen pages, anchored HUD pieces), textures with mips and bitmap fonts, renderer-neutral draw list, CPU rasterizer (linear premultiplied, trilinear/bicubic), hover/click state and hit-testing; headless `page` example |
| `opensh-map` | lib, layer 4 | the navigation and attack maps (`game/maps.md`): `MapState` (cameras, course, drawings, tracks, contacts, the navigator, the land sites' designation), the CPU raster (`draw::Canvas`), the original's bitmap fonts drawn scaled (`font`), the chart from `opensh_world` (`terrain`), the naval grid (`grid`), `Maps.cfg` and the map art (`style`), the plotting tools (`tools`), the ids of its lines (`text_ids`: `opensh_player::text_ids` re-exported); turns a snapshot into the map image; the game's `opensh::map` is this crate |
| `opensh-player` | lib, layer 3 | the game's plain data below the game and its library crates, without audio, window or renderer: `messages` (`Messages`: the officers' message text and the contact range classes from the data), `text_ids` (ids of the lines the game and the maps show), `controls` (`Action`, fire control, actions → simulation commands, the F1 list), `attack` (`AttackAction`, `NoteField`), `guns` (`GunAction`, `GunReport`, the gun crews' menu orders), `reports` (`SupplyReport`, `StatusReport`, `SonarOrder`), `view` (`ViewMode`, `Vantage`, `FreeMove`, the rooms' fixed eye points); the game re-exports `controls` and `text_ids` at their old paths |
| `opensh-present` | lib, layer 4 | the presentation of simulation state for the renderer (`game/rendering.md`): `shape` (`HullShape`, `pose_transform`), `station_eye` (the surfaced stations' eyes and library cameras), `clicks` (a model's clickable station objects), `effects` (wakes, torpedo tracks, bursts, smoke), `launch` (the launches the effects keep), `sinking` (damaged and sinking ships), `hull_marks` (hull damage marks, saved), `combat` (the gun and air tables per publish, flashes, tracers, bursts, crashes), `keymap` (the key table: what each command of the data's keyboard file does, a pressed chord resolved; the free camera's and the optics' keys); knows no window (only winit's key codes), audio or game loop; the game re-exports these modules at their old paths (`opensh::effects`, …) |
| `opensh-app` | lib, layer 3 | shared application shell: logging setup, data roots and mod layers (`--data` / `OPENSH_DATA`, `--mod` / `OPENSH_MODS`), data profiles (`profile`: stock/OAE/GWX detection, per-profile settings from `profiles/<id>.ini` plus the user's override; ADR 0019), key bindings (`keys`: the data's keyboard command files, the pack keys, the `keys.ini` overrides read and written; what a command does is `opensh_present::keymap`), screenshot writing (PNG/JPG), unit-to-scene import, renderer options from flags, F1 controls panel and overlay colours, the sea (wave grids on a worker thread or synchronous), the land in a frame (`coast`: ground textures, `TerrainStream` with an upload cap), harbours (`harbour`: `HarbourKit`, `TerrainGround`) and the data's cloud textures (`clouds`); used by the viewer and the game |
| `opensh-viewer` | bin | orbit and first-person cameras, F1 controls list, model search and swap; demo or data scene, headless `--screenshot` (PNG/JPG) or a winit window with orbit camera; plays model animation clips (`P`, `,`/`.`, `--anim`, `--anim-time`); the model at sea with wake, funnel smoke, fire and torpedo hits (`--ocean`, `--wake`, `--smoke`, `--fire`, `--hit`) |
| `opensh-inspect` | bin | `files`, `ini`, `records`, `scene`, `morphs` (every morph track with its target, keys and frame size), `tga` (`--png` writes the decoded image) subcommands over the VFS; `crop` enlarges part of a screenshot (observation work, no data root) |
| `opensh-memtrack` | lib, layer 0 | memory accounting (see "Memory" below): an optional counting global allocator that charges live heap bytes to subsystem tags, its report, the process's private bytes; the one crate with `unsafe` (`#![deny]` plus a reasoned `allow` on the allocator and the OS calls) |
| `opensh-audio` | lib, layer 1 | Sound engine (ADR 0018, `audio.md`): sound bank from the data's sound table (lazy decode, LRU byte budget), own real-time mixer in the device callback (voices, buses, 3D pan and attenuation from the table's radii, Doppler, environment/occlusion low-pass), device / null / offline backends, voice-line index; `play` example |
| `opensh-testkit` | lib, dev-dependency only | test support (`instructions/testing.md`): data-set roots from `OPENSH_DATA`/`_OAE`/`_GWX`, each set indexed once per test process (`data_sets`, `first_set`, `stock_root`), a per-process cache of expensive loads (`shared`); depends on `opensh-vfs` only, so every crate's tests may use it; never a dependency of library code |

`opensh-formats` keeps the file-level model raw (ids, stored Euler angles, the original
left-handed 10 m-unit frame); conversion to engine conventions (transforms, normals,
texture lookup, unit assembly) belongs to `opensh-assets`. Libraries log through
`tracing`; executables install the subscriber.

Design principles:
- The engine is data-driven and the original data stays the source of truth;
  OpenSH ships no original content.
- `main.rs` files only parse and dispatch; the game crate holds wiring and per-frame
  orchestration; whatever turns simulation state into pictures, sound or text belongs in a
  library crate (`opensh-present`, `opensh-gamesound`, `opensh-map`;
  `instructions/code-conventions.md`).
- Faithful gameplay and data, improved visuals (`decisions/0009-modern-renderer.md`).
- Multithreaded: job system, separate simulation/render/audio threads, fixed-step
  deterministic simulation handing immutable snapshots to the renderer (the newest one plus
  every event since, through a one-slot mailbox at most at the display rate; orders, career
  requests and game rules go in as tick-applied orders; `game/threads.md`), multi-rate
  simulation for robust high time compression (`decisions/0010-multithreaded-engine.md`).
- Nothing requires a window: render, audio and simulation have headless paths, and every
  visual tool can render deterministically to PNG for screenshot checks.
- No process globals for per-set values: the data set's values the game passes down (the
  profile, the living world's switches, the report rules, the optics and station cameras)
  are chosen once when the data is opened (`opensh::profile::SetRules`) and held by their
  owners (the world run, the event log, the view); the folders and the career desk are the
  front end's data (`FrontEndData`). Stock and the packs can run in one process (the
  real-data tests) without seeing each other's values.

## Memory

**Measuring.** `opensh-memtrack` is a counting global allocator that charges every live heap
byte to the subsystem tagged on the allocating thread (`opensh_memtrack::scope(Tag::…)` at
the loading call sites; worker threads tag themselves), plus the process's private bytes
from the operating system. The game installs it with the `memtrack` feature:

```
cargo run --release -p opensh --features memtrack -- --data ../assets/oae --campaign --at 54.2N,7.5E --script "t=0:telegraph flank"
```

The window logs `memory with the renderer`, `memory after load`, then every 60 s of wall
time and `memory at exit` when `--exit-after-frames` ends the run: private bytes, GPU memory
from wgpu's allocator (allocated / reserved blocks) and the heap table;
`RUST_LOG=opensh::memory=debug` adds the largest GPU allocations by resource label (a model
texture's label is its file name, so a count above one there is an image uploaded twice),
`=trace` all of them and every HUD texture on the GPU with its size. Headless runs log after
load and after the run, and after the menus of a `--menu-script`. Without the feature only private
bytes (and GPU) are logged. On Windows the private bytes include the GPU memory the driver
commits for the process, so they are heap + GPU reserved + about 120–280 MB of driver and
runtime.

**No fixed budget for now**: cut what is clearly wasted when it
costs no frame time or image quality. The measurements below stay as reference.

**Reference** (campaign patrol, 1941-06-01 12:00 at 54.2N 7.5E, 200 km of traffic, boat at
flank from the start, window 1280×720, Vulkan on a discrete GPU; MB):

| | OAE before | OAE after | stock before | stock after |
|---|---|---|---|---|
| private, after load | 2,244–2,288 | 1,098 | 1,069–1,080 | 801 |
| private, after 2 min | 2,281 | 1,067 | 1,105 | 834 |
| heap, after load | 1,264 | 263 | — | 228 |
| heap, after 2 min | — | 296 | — | 257 |
| GPU allocated / reserved, after 2 min | — | 456 / 495 | — | 269 / 315 |

**Where it goes** (window 1280×720 at render scale 200 %, MSAA 4×; campaign patrol; MB):

| | OAE open sea | OAE harbour (Kiel) | GWX harbour (Kiel) | stock harbour |
|---|---|---|---|---|
| private, after load | 2,241 | 2,650 | 2,843 | 1,593 |
| GPU allocated, after load | 1,231 | 1,526 | 1,658 | 686 |
| heap, after load | 477 | 505 | 561 | 467 |

On Windows the private bytes count the GPU memory again (the driver commits it in the
process), so the GPU side is most of them. GPU, GWX harbour: model and room textures 646,
HUD textures 436 (every station's pages are uploaded behind the loading screen, RGBA8 with
mips: OAE 414, GWX 388, stock 68; now 311 / 291 / 51 with the chains made on demand, below), frame targets 314 (they grow with the window, the
square of the render scale and the MSAA count: here a 4× MSAA HDR target 121, its depth 60,
the resolved HDR image 32, the shadow cascades 67, compose and bloom 26), meshes 105,
terrain 84, sea and sky 31. Heap: decoded textures 90-130 (the asset caches' 24 MB each,
the crew kit's 30), models 110 (rooms and crews kept for posing), parsed scene files 72-94
(the caches' 24 MB each, then by file size; now by parsed size, below), sea grids up to 90 (the grid sets blended ahead at
high compression, bounded), terrain tiles 60. Runs at 32× (OAE 10 min, GWX 5 min) level off
after the first minute: no leak.

**HUD and caches** (memtrack runs: OAE open sea `--campaign --at 54.2N,7.5E`, GWX and
stock harbour `--at 54.32N,10.14E`, window 1280×720, after load; MB, before → now):

| | OAE open sea | GWX harbour | stock harbour |
|---|---|---|---|
| private | 2,096 → 1,884 | 2,737 → 2,327 | 1,392 → 1,226 |
| GPU allocated | 1,067 → 933 | 1,495 → 1,368 | 523 → 500 |
| HUD textures on the GPU | 468 → 355 | 436 → 322 | 75 → 53 |
| heap | 423 → 352 | 542 → 458 | 424 → 350 |
| decoded textures (heap) | 64 → 46 | 108 → 83 | 60 → 40 |
| parsed scene files (heap) | 47 → 0.1 | 91 → 42 | 71 → 22 |

What changed: the 2D textures upload level 0 only and get their mip chain on the GPU when
first drawn minified (`ui/gpu-backend.md`); the menu's textures are dropped when a game
begins or resumes and read again when the menu opens (`Ui::unload_textures`,
`GpuUi::release_all`; their CPU pixels are freed after upload); the scene cache is capped
by parsed size (`Scene::heap_bytes`, about 3–10× the file size) instead of file size; the
rooms' and crews' caches are 8 MB (`FEW_MODELS_CACHE_BYTES`) and emptied after the preload
(textures still held by a model are found through the process-wide map of held textures,
keyed by data roots, so no texture is decoded twice); the embedded-texture index is one per
data roots for the process. Exit after 400 frames: OAE 2,033 / 927 / 452, GWX
2,439 / 1,374 / 569, stock 1,531 / 494 / 450 (private / GPU / heap).

Each image is decoded and uploaded once: a model's textures resolve through the
`TextureLibrary`, which hands out a texture still held by some model even after it left
its byte-capped cache (before, a room's 2048² textures fell out of the 24 MB cache while
the room was built and were decoded and uploaded again, three or four times each); the
renderer shares an uploaded texture between scenes with the same pixels, size, colour
space and mip filter (`TextureTable`, counted references); a room drops its decoded images
once its scene is built. Together −150 to −420 MB of GPU memory and −200 to −260 MB of heap
(GWX harbour: private 3,483 → 2,843, GPU 2,075 → 1,658, heap 818 → 561; OAE open sea:
2,660 → 2,241, 1,405 → 1,231, 676 → 477).

Heap by subsystem, OAE after load before → after 2 min after: parsed scene files 800 → 23
(two asset caches holding every parsed `.dat`); decoded textures 180 → 50; terrain tiles
102 → 61; harbours 59 → 7; HUD 13 → 15 (82 before the HUD's uploaded images were freed);
sea 15 → 28; campaign 17; simulation 10 → 16; sound 9 → 16; map 13; renderer and frame
work 4 → 20; other 32 → 21. Headless patrols take about 100 MB private (44 MB heap). The
real-data group `real_memory` (`opensh/tests/real_memory.rs`) holds the headless patrol
plus the unit models near the boat under 150 MB of heap at load, less than 24 MB of
growth over 600 s at flank and 300 MB private, on stock, OAE and GWX.

**Worst-case peaks (OAE, window 1280x720, Vulkan, release `memtrack` build).**
Private bytes (heap table peak in brackets):

| Scenario | after load | after 1-2 min | GPU alloc / reserved | heap |
|---|---|---|---|---|
| Campaign patrol from the busiest harbour of the data (Wilhelmshaven, the second largest harbour placement; 1941-06-01 22:30, 200 km traffic, flank) | 1,358 | 1,291 (60 s) | 649 / 696 | 275 (peak 462) |
| Single mission "Happy Times" (41 units, flank), before the HUD fix | 1,021-1,044 | 1,393-1,820 (60 s) | 646-785 / 713-875 | 431-434 (peak 501-545), HUD 143-147 |
| The same, after the HUD fix | 1,023-1,058 | 1,233-1,247 (60 s) | 591-601 / 646 | 333-343 (peak 489-499), HUD 46-56 |

The HUD fix: the HUD heap grew from 12 to about 145 MB in the first minute,
nearly all of it the OAE big bearing ring (a 2772 × 2772 canvas-pixel `Display=5` item):
its rotated sprite (3921² with mips, 82 MB) and its base image (41 MB with mips) kept their
CPU pixels, and the base was uploaded too though only the CPU rotation reads it. Now the
HUD uploads only what a frame draws (`GpuUi::upload_ids`), frees the pixels of uploaded
rotated sprites as well as file images, and keeps only level 0 of a rotation base (a
rotation that misses the cache reads a released base again, once). HUD textures on the GPU
170-221 → 125 MB; the 98 MB of wgpu staging the big uploads left behind is gone. Frames
(`frames:` line at exit): before mean 9.7-11.5 ms (median 9.2-10.0, 95th percentile
10.9-16.7), after 9.4-10.9 ms (median 9.1-9.8, 95th 9.8-12.4): unchanged within the run
to run noise. The variation between runs is whether the boat turned the ring to angles
not cached. No duplicate uploads were found (one texture per path).

GPU rotation: turned items are now turned by the GPU from their own texture
(`DrawCmd::Rotated`, `ui/screens.md`), so no rotated sprites exist. The old path rotated the ring
on the CPU at every new 0.25° step: with the boat turning (full ahead, rudder 30°) the
bearing dials changed step every frame, about 20 sprites a frame (~0.75 Gpx rotated in
20 s on OAE), which was the "periscope screen is extremely bad" report. Window, attack
periscope, view spinning 60°/s, boat turning, 20 s measured after 20 s (release build,
temporary probes; CPU ms per frame, HUD = draw-list build + upload):

| Set, window | frame median / 95th before | after | HUD build median before → after | HUD GPU images before → after |
|---|---|---|---|---|
| OAE 1280×720 | 720 / 1441 ms | 8.3 / 9.5 ms | 604 → 0.40 ms (+48 → 0.05 ms upload) | 223 → 137 MB |
| OAE 2560×1440 | 531 / 595 ms | 8.9 / 15.8 ms | 469 → 0.41 ms (+33 → 0.06 ms upload) | 223 → 137 MB |
| stock 1280×720 | 9.4 / 21.3 ms | 8.3 / 8.5 ms | 0.27 → 0.23 ms | 21 → 7.5 MB |
| stock 2560×1440 | 8.8 / 22.1 ms | 8.3 / 9.3 ms | 0.27 → 0.24 ms | 21 → 7.5 MB |

HUD CPU pixels after the uploads: 37 → 0 MB (OAE), 4.5 → 0 MB (stock). The OAE ring's
base (41 MB with mips) is now on the GPU instead of its 82 MB sprite. A night convoy action
with star shells and fires was not measured (no data mission with a big night convoy
was found among the 19 mission files; the AI escorts do fire star shells in the simulation).

Map redraws ("the map screen is extremely laggy"): the navigation map is
rasterised on the CPU (`opensh-map`, `game/maps.md`, "Maps") and every redraw after a mouse move
rebuilt the whole chart: the paper times the relief tints (a `powf` per pixel), the naval
grid through three newly allocated full-screen layers merged pixel by pixel, places and
patrol area, then a full-screen copy and an upload that copied the image again. Now the
chart is two layers: the tinted paper (tints per relief byte worked out once, row bands
on several threads) and the marks (grid, labels, patrol area, places) on a transparent
layer that a drag moves by whole pixels, redrawn every 250 ms while dragging and once the
drag ends; the grid's line layers are kept while the map is open and cleared only where
lines lay; missing chart tiles render on several threads; the window hands the image to
the renderer without a copy: the map draws into its own reused buffer
(`MapState::render`) and `GameHud::set_under` writes it into the same texture while the
size stays (`Renderer::write_ui_texture`); a bare mouse move redraws only when something
drawn follows the pointer. A settled chart differs from
the old one by at most one level in 0.2-6 % of the pixels (rounding of the marks layer;
compared on 28 stills, stock and OAE). The 3D frame still renders under the map: measured headless it adds only
about 1 ms at 2560 × 1440 (6.6 ms blank vs 7.6 ms with the scene, incl. readback).
Release build, `MapState::draw` of the slice scenario, temporary probes; the machine was
fully loaded by parallel builds, so the numbers are inflated and noisy (two runs each;
read them as relative costs). Mean ms per redraw:

| Scenario (2560 × 1440; 1280 × 720 in brackets) | stock before | after | OAE before | after |
|---|---|---|---|---|
| still (cached chart) | 3.0-3.3 (1.0-4.7) | 2.4-3.9 (0.9-1.0) | 3.5-3.8 (1.1) | 1.8-2.9 (0.9) |
| drag, 60 mouse moves | 109-151 (30-36) | 11-18 (3.3-4.9) | 128-129 (28) | 11-21 (2.7-5.1) |
| zoom, one wheel step (until complete) | 155-223 (48-52) | 37-50 (9-13) | 173-210 (47-48) | 37-55 (9-17) |
| time compression ×256 | 3.6-4.5 (1.3-2.1) | 2.6-2.9 (1.1) | 3.0-4.4 (1.4-2.1) | 1.9-2.5 (0.7-1.6) |
| 20 000-point track, 200 drawings, still | 16-21 (7-9) | 13-14 (5-7) | 9-11 (5) | 6-9 (3.5-4.7) |
| the same, drag (far zoom, dense grid) | 177-224 (79-84) | 30-54 (12-13) | 207-251 (83-89) | 27-53 (7-10) |
| texture upload per redraw | 6-12 (1.5-2) | 1.5-3 (0.3-0.6) | 7-11 (1.4-1.7) | 1.5-2.4 (0.2-0.5) |

Where a drag redraw's time went before (stock, 2560 × 1440): tints 62-66 %, grid 27-30 % (most
of it the three fresh layers and their merge), storing the chart 4 %, terrain tiles 2 %.
After: tints about half, the moved marks layer's blend about a fifth, the rest terrain
tiles, overlays and the marks refresh. A zoom step still rebuilds everything (new tiles,
tints, grid). The stress group `stress_map_frame` (`opensh/tests/it/stress_map.rs`) times
still, drag, full rebuild, zoom and ×256 redraws at 2560 × 1440 and checks a drag redraw
against a full rebuild (under 0.8 of it; measured 0.5-0.75) and still / ×256 redraws
(under 0.3; measured 0.05-0.15), with loose absolute caps.

**Rules** (keep them when adding caches or loaders):
- Caches are capped by bytes, least recently used out first (`opensh_assets::lru::ByteLru`):
  parsed scene files 24 MB of file bytes and decoded textures 24 MB per `AssetCache`
  (`SCENE_CACHE_BYTES`, `TEXTURE_CACHE_BYTES`), resident terrain tiles 48 MB
  (`streamer::RESIDENT_BYTES`), the terrain workers' one shared cell cache 48 cells, the
  chart's decoded cells `MAX_CELLS + 50`, decoded sounds 64 MB.
- Unit models stream around the camera (`World::set_focus`): a model loads when a unit is
  within 30 km (`MODEL_LOAD_RANGE`, beyond the clearest weather's 20 km visibility) and is
  released when none is within 40 km (`MODEL_KEEP_RANGE`); its hull shape stays. The
  loading screen waits only for the near models (built on worker threads, each with an
  `AssetCache` forked from one holding the library index; `game/loading.md`); later ones
  build on the model loader's thread (`world::loader`, its own `AssetCache`) and show once
  uploaded. Headless stills load every model.
- No CPU copy outlives its use: the HUD uploads only the images a frame draws and frees
  their pixels once they are on the GPU (turned items are turned by the GPU, nothing reads
  the pixels again); the harbour builder drops
  the built library pieces after each area; `Map2` (233 MB) is read in chunks into one
  land bit per sample (29 MB).
- wgpu uses `MemoryHints::MemoryUsage` (8–64 MB device blocks instead of 128–256 MB):
  reserved GPU memory fell from 738 to 495 MB. The blocks are 8–16 MB
  (`MemoryHints::Manual`; host and staging 4–8 MB): a new block costs about 0.1 ms per MB
  when allocated, and 32–64 MB blocks stalled scene upload steps 3–6 ms (`rendering/gpu.md`,
  the `SceneUpload` row). Reserved memory with the smaller blocks not yet measured.

**Open.** With the heap and wgpu's allocator flat, private bytes still creep by about
10–15 MB a minute in the window (before and after these changes): memory outside both,
in the driver (per-frame objects or pools); a soak run with the driver's object counts
is the next step. Further cuts: GPU textures are uncompressed RGBA8 with mips and not
shared between models (the boat alone is 49 MB of texels); the HUD's GPU images (137 MB on OAE, 41 of it the big bearing ring);
the shadow cascades (4 × 2048², 67 MB). Reaching well under 1 GB on OAE needs these.

## Mission lifetime (window)

The window (`opensh/src/window/`) has two scopes. **Window-wide** (`Shell`, `window/shell/`): the renderer
and its surface, the data (`Vfs`), the settings, the front end, the sound output
(`GameAudio`, with its loaded sounds and music playlists), the world data for the land
(`LandData`), the original HUD's loaded interface (kept between missions), the data
profile's limits and tuning, the performance overlay. **Per mission** (`Game`, held as
`Shell::game: Option<Game>`): everything else, created by `Game::new` at the start and
dropped on leaving: the simulation thread (stopped and joined on drop), the sea worker
thread, the interpolator, event log, radio and captain's log, maps and drawings, effects,
sinking and combat trackers, crews, interiors, the camera and station, time compression,
the event camera, the 3D world and land on the GPU. Nothing mission-scoped lives outside
`Game`, so nothing survives by accident. `Game` owns its parts by concern: `SimLink`
(`sim_link.rs`: simulation thread, interpolator, time compression, `--script`), `Scene3d`
(`scene.rs`: world, land, sky, sea, effects, ships, combat, crews, interiors, event camera;
the headless still drives the same scene, `game/rendering.md`, "One frame-assembly path"),
`HudLayer` (`hud_layer.rs`, `hud_ops.rs`: the HUD, its pages and logs) and `Input`
(`input.rs`, `keys.rs`: keys and pointer; a key press runs through the stage table
`KEY_STAGES`). `frame.rs` draws a frame, `stations.rs` switches stations, `lifecycle.rs`
starts, loads and releases a mission; the shell's saves, loading and menus are in
`shell/saves.rs`, `shell/loading.rs` and `shell/menu.rs`.

Every way out of a mission (Exit To Menu on the debriefing, also after the boat's loss;
another mission started from the menu; the career patrol over; a failed load; closing
the window) goes through `Shell::leave_game`: `Game::release` frees the mission's GPU
resources and clears every per-frame renderer input (sea, weather, night sky, effects,
ships, combat, propellers, hull water, terrain, interior, secondary view, UI, overlay;
the auto-exposure forgets its adaptation), hands back the HUD with its state reset
(`GameHud::release`: a fresh `Hud` binding, no event camera window), and the sound's
`GameAudio::stop_mission` stops every mission sound, forgets its units, beds, voice
queue, music situation and boat state, and plays the menu track. Escape over a running
game only pauses it (`Game::pause_for_menu`; sound `enter_menu`). The test
`window::tests::mission_reset_tests::real_mission_reset_a_menu_b_equals_a_fresh_b` plays one
mission hard, goes to the menu, starts another and compares it with a fresh start.

## Display time

The window shows the simulation through one smooth clock (`opensh/src/interp.rs`,
`Interpolator::advance`, once per frame): simulated seconds that advance by the frame's wall
time × the published rate, gently corrected (+10 % / −50 %) to stay a delay behind the
snapshots' timeline. The delay is one mean publish interval plus the worst recent lateness
of a snapshot (so it grows under load, up to 0.3 s, and shrinks over about 30 s). Poses are
interpolated at the clock's time between the held snapshots; the sea, effects, propellers,
gun lays and sound take the same time; crew clips run on the frame's wall time with their
bodies blended between baked frames (`opensh-assets` `crew.rs`, `BODY_BLEND_STEPS`). The
sea worker evaluates grids ahead of that time and each frame blends the two around it
(`opensh_app::sea::SeaWorker::present`, `game/rendering.md`, "Sea"). Headless runs do not use the
clock (they step and evaluate at exact ticks).

Measured on a fake clock (`interp.rs` tests; temporary probe), per frame the
shown-time step divided by wall dt × rate (ideal 1): arrivals 2–32 ms late with 5 % a further
80 ms ("loaded"), frames ±15 % with 3 % 30 ms hitches; sea evaluations 5–12 ms idle,
8–30 ms loaded.

| Case | Before: sd / frozen frames / sea frozen | After: sd / frozen / sea frozen |
|---|---|---|
| 60 Hz ×1 idle | 0.000 / 0 / 0 | 0.000 / 0 / 0 |
| 144 Hz ×1 idle | 0.168 / 0 / 974 of 2306 | 0.003 / 0 / 0 |
| 144 Hz ×8 idle | 0.288 / 4 / 977 | 0.002 / 0 / 0 |
| 60 Hz ×1 loaded | 0.655 / 99 / 359 of 902 | 0.014 / 0 / 0 |
| 144 Hz ×1 loaded | 0.990 / 260 / 1421 of 2042 | 0.024 / 0 / 0 |
| 144 Hz ×8 loaded | 2.008 / 899 / 1493 of 2048 | 0.009 / 0 / 0 |

Before, the shown time was `prev + (curr − prev) × alpha` with `alpha` over the smoothed
arrival interval: a late snapshot froze it at the newest, an early one jumped it, and at
×8 (publishes every 6 ms) it ran a sawtooth; the sea showed the newest finished grids,
which at 144 Hz advanced only every second frame (one frame still, the next a double step).

## Diagnostics

The game's performance overlay and log (`opensh/src/perf.rs`; keys, flags and what it shows
in `game/performance-overlay.md`, "Performance overlay"):

- **Stage timers**: `perf::scope(Stage::…)` guards at the stage boundaries of the window
  frame (`window/frame.rs` and `window/scene.rs`, one line per stage); a guard charges the time since the last boundary
  to the running stage, so nested stages are exclusive and the stages add up to the CPU
  frame. Thread-local clock on the main thread; off, a guard is one relaxed atomic load.
- **Simulation thread**: `perf::sim_clock` / `sim_ticks` / `sim_snapshot` add the tick and
  snapshot times to atomics (`sim_thread.rs`), read by the panel four times a second.
- **Frames**: a fixed-capacity ring buffer (`perf::Ring`, 2048 frames) of per-frame samples
  (interval, CPU time, stages, the renderer's wait / encode / present times), summarized
  as mean / 95th percentile / worst (`perf::summarize`).
- **Renderer**: `FrameStats` (draw counts, `acquire_micros`, `cpu_micros`,
  `present_micros`), GPU pass times from timestamp queries (`Renderer::set_gpu_timing`,
  `gpu_times`; `rendering/gpu.md`, "GPU timing"), `gpu_memory`.
- **Memory**: private bytes and the heap by subsystem from `opensh-memtrack` (see
  "Memory"), the HUD's GPU images (`GameHud::texture_bytes`).
- **Drawing**: the panel is drawn on the CPU with `OverlayCanvas` (8×8 font), uploaded as
  one interface texture and shown with `Renderer::set_ui_top` over whatever interface the
  screen sets (menus, HUD, interim HUD); `--perf-log` writes the same per frame as CSV.
