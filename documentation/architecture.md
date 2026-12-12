# Architecture

OpenSH is a Rust workspace under `src/`: layered library crates plus thin executables.
Full decision and rules: `decisions/0006-workspace-layout.md`.

```
 executables   opensh (game)   opensh-viewer   opensh-inspect   ...tools
                     \               |               /
 layer 5                         opensh-app  (window/event loop, headless runner)
 layer 4          opensh-sim   opensh-campaign   opensh-ui
 layer 3          opensh-render    opensh-audio    opensh-input
 layer 2                         opensh-assets
 layer 1          opensh-formats   opensh-vfs      opensh-config   opensh-save
 layer 0                         opensh-core
```

A crate depends only on crates in lower layers. `opensh-inspect` needs only layers 0–2.

| Crate | Kind | Status |
|-------|------|--------|
| `opensh` | bin + lib | the game (`game.md`): the vertical slice — simulation thread with time compression and snapshot interpolation, unit models, external/bridge/periscope views, original-style keys, text HUD and event log, headless scripted runs with screenshots and state dumps |
| `opensh-core` | lib, layer 0 | `coords`: world positions (ADR 0013/0014: `WorldPos` f64 map metres, `GeoPos`, `LocalFrame` origin rebasing, distance/bearing, visual curvature); `astro`: sun and moon positions, moon phase, twilight (`astronomy.md`) |
| `opensh-ocean` | lib, layer 0 | wave model shared by simulation and rendering (ADR 0015, `ocean.md`): Pierson–Moskowitz/JONSWAP + Mitsuyasu spectrum with swell, seeded FFT cascades (2000/270/37.5 m × 256²) evaluated into GPU-ready displacement and derivative grids, direct point queries (height, normal, velocity, Jacobian) for the simulation; bit-identical across runs and thread counts |
| `opensh-vfs` | lib, layer 1 | data roots as layers in overlay order (later wins; ADR 0019), case-insensitive lookup with `/` or `\` separators, listing, provenance (which layer a file comes from, which lower layers it hides); read-only |
| `opensh-formats` | lib, layer 1 | byte-slice parsers: `text` (cp1252), `ini`, `tga`, `container`, `scene`, `controllers` (typed property trees, tracks, lip-sync), `off`, `rl`, `raw`, `bfd` (terrain archive index and cells); never panic, `FormatError` with offsets; real-data tests over all three sets |
| `opensh-save` | lib, layer 1 | save files as structured, versioned documents (ADR 0021, `saves.md`): `[save]` header (format, kind, data profile and layers, build, time), upgrade chain `N → N+1`, `[end]` marker with a checksum, atomic writes, `SaveDoc` with errors naming the missing field; knows no save kind (the career save and the patrol save types live in `opensh-campaign`). Layer 1 because it needs only the INI reader of `opensh-formats`, so any crate that saves can use it |
| `opensh-assets` | lib, layer 2 | the one place converting original conventions to the engine frame (ADR 0011): `frame`, `model` (`ModelBuilder`, `Model`/`Part`/`MeshAsset`/`MaterialAsset`, normals, material mapping), `textures` (lookup order + decode cache), `unit` (`.eqp` mounting, library index, funnels from the `.sim`, paint-scheme textures; real-data group `real_units`), `anim` (keyframe clips from `.anm`/`.dat` in the engine frame, pivots, sampling, `ExtAnimCtl` binding to the node hierarchy, `Pose`), `interior` (submarine rooms: model, dials, hanging items, eye points from the camera library, room light and fog; real-data group `real_interior`), `crew` (crew figures assembled from the crew data, rosters, station sockets and their idle clips, body morphs baked to meshes; real-data group `real_crew`); `AssetCache` shared across builds. All 64 stock ship/submarine units build in ~2.8 s single-threaded |
| `opensh-world` | lib, layer 2 | the world from the original data (`world.md`): `TerrainDatabase` (one-degree cells decoded on demand, thread-safe, LRU `CellCache`), heights (provisional scale), coastlines (marching squares), sea regions, overview relief maps |
| `opensh-render` | lib, layer 3 | wgpu renderer v1 (`documentation/rendering.md`): engine-neutral `SceneDesc`, generational handles, HDR forward pass (Lambert + GGX sun, hemispheric ambient, light maps, alpha-to-coverage masks), MSAA 4x, ACES tonemap, reverse-Z; headless `render_image` and window surfaces; Vulkan first |
| `opensh-sim` | lib, layer 4 | deterministic fixed-step simulation (ADR 0013, 0016; `simulation.md`): `SimState` tables, 20 Hz ticks, orders → AI → physics → weapons → damage → sensors, events and snapshots; unit classes from `.sim`/`.cfg`, `.mis` missions, AI helmsmen |
| `opensh-campaign` | lib, layer 4 | campaign world (`campaign.md`): the three campaign layers, random/scripted/land groups placed and dead-reckoned at a time and area (deterministic by seed), streaming in and out around the player, as the sim's mission types; depends on `opensh-sim` |
| `opensh-ui` | lib, layer 4 | 2D interface from the original layout file (`ui.md`): item tree with per-page canvas (1024x768 / 1920x1080), ADR 0008 placement (centred screen pages, anchored HUD pieces), textures with mips and bitmap fonts, renderer-neutral draw list, CPU rasterizer (linear premultiplied, trilinear/bicubic), hover/click state and hit-testing; headless `page` example |
| `opensh-app` | lib, layer 5 | shared application shell: logging setup, data roots and mod layers (`--data` / `OPENSH_DATA`, `--mod` / `OPENSH_MODS`), data profiles (`profile`: stock/OAE/GWX detection, per-profile settings from `profiles/<id>.ini` plus the user's override; ADR 0019), screenshot writing (PNG/JPG), unit-to-scene import, renderer options from flags, F1 controls panel and overlay colours, the sea (wave grids on a worker thread or synchronous), the land in a frame (`coast`: ground textures, `TerrainStream` with an upload cap), harbours (`harbour`: `HarbourKit`, `TerrainGround`) and the data's cloud textures (`clouds`); used by the viewer and the game |
| `opensh-viewer` | bin | orbit and first-person cameras, F1 controls list, model search and swap; demo or data scene, headless `--screenshot` (PNG/JPG) or a winit window with orbit camera; plays model animation clips (`P`, `,`/`.`, `--anim`, `--anim-time`); the model at sea with wake, funnel smoke, fire and torpedo hits (`--ocean`, `--wake`, `--smoke`, `--fire`, `--hit`) |
| `opensh-inspect` | bin | `files`, `ini`, `records`, `scene`, `tga` (`--png` writes the decoded image) subcommands over the VFS; `crop` enlarges part of a screenshot (observation work, no data root) |
| `opensh-memtrack` | lib, layer 0 | memory accounting (see "Memory" below): an optional counting global allocator that charges live heap bytes to subsystem tags, its report, the process's private bytes; the one crate with `unsafe` (`#![deny]` plus a reasoned `allow` on the allocator and the OS calls) |
| `opensh-audio` | lib, layer 3 | Sound engine (ADR 0018, `audio.md`): sound bank from the data's sound table (lazy decode, LRU byte budget), own real-time mixer in the device callback (voices, buses, 3D pan and attenuation from the table's radii, Doppler, environment/occlusion low-pass), device / null / offline backends, voice-line index; `play` example |
| `opensh-testkit` | lib, dev-dependency only | test support (`instructions/testing.md`): data-set roots from `OPENSH_DATA`/`_OAE`/`_GWX`, each set indexed once per test process (`data_sets`, `first_set`, `stock_root`), a per-process cache of expensive loads (`shared`); depends on `opensh-vfs` only, so every crate's tests may use it; never a dependency of library code |
| all others | lib / bin | planned |

`opensh-formats` keeps the file-level model raw (ids, stored Euler angles, the original
left-handed 10 m-unit frame); conversion to engine conventions (transforms, normals,
texture lookup, unit assembly) belongs to `opensh-assets`. Libraries log through
`tracing`; executables install the subscriber.

Design principles:
- The engine is data-driven and the original data stays the source of truth;
  OpenSH ships no original content.
- Executables are thin; all reusable logic is in libraries.
- Faithful gameplay and data, improved visuals (`decisions/0009-modern-renderer.md`).
- Multithreaded: job system, separate simulation/render/audio threads, fixed-step
  deterministic simulation handing immutable snapshots to the renderer, multi-rate
  simulation for robust high time compression (`decisions/0010-multithreaded-engine.md`).
- Nothing requires a window: render, audio and simulation have headless paths, and every
  visual tool can render deterministically to PNG for screenshot checks.

## Memory

**Measuring.** `opensh-memtrack` is a counting global allocator that charges every live heap
byte to the subsystem tagged on the allocating thread (`opensh_memtrack::scope(Tag::…)` at
the loading call sites; worker threads tag themselves), plus the process's private bytes
from the operating system. The game installs it with the `memtrack` feature:

```
cargo run --release -p opensh --features memtrack -- --data ../assets/oae --campaign --at 54.2N,7.5E --script "t=0:telegraph flank"
```

The window logs `memory with the renderer`, `memory after load` and then every 60 s of wall
time: private bytes, GPU memory from wgpu's allocator (allocated / reserved blocks) and the
heap table; `RUST_LOG=opensh::memory=debug` adds the largest GPU allocations by resource
label. Headless runs log after load and after the run. Without the feature only private
bytes (and GPU) are logged. On Windows the private bytes include the GPU memory the driver
commits for the process, so they are heap + GPU reserved + about 120–280 MB of driver and
runtime.

**No fixed budget for now** (the owner, 2026-12-12): cut what is clearly wasted when it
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

Heap by subsystem, OAE after load before → after 2 min after: parsed scene files 800 → 23
(two asset caches holding every parsed `.dat`); decoded textures 180 → 50; terrain tiles
102 → 61; harbours 59 → 7; HUD 13 → 15 (82 before the HUD's uploaded images were freed);
sea 15 → 28; campaign 17; simulation 10 → 16; sound 9 → 16; map 13; renderer and frame
work 4 → 20; other 32 → 21. Headless patrols take about 100 MB private (44 MB heap). The
real-data group `real_memory` (`opensh/tests/real_memory.rs`) holds the headless patrol
plus the unit models near the boat under 150 MB of heap at load, less than 24 MB of
growth over 600 s at flank and 300 MB private, on stock, OAE and GWX.

**Worst-case peaks (2026-12-12, OAE, window 1280x720, Vulkan, release `memtrack` build).**
Private bytes (heap table peak in brackets):

| Scenario | after load | after 1-2 min | GPU alloc / reserved | heap |
|---|---|---|---|---|
| Campaign patrol from the busiest harbour of the data (Wilhelmshaven, the second largest harbour placement; 1941-06-01 22:30, 200 km traffic, flank) | 1,358 | 1,291 (60 s) | 649 / 696 | 275 (peak 462) |
| Single mission "Happy Times" (41 units, flank), before the HUD fix | 1,021-1,044 | 1,393-1,820 (60 s) | 646-785 / 713-875 | 431-434 (peak 501-545), HUD 143-147 |
| The same, after the HUD fix | 1,023-1,058 | 1,233-1,247 (60 s) | 591-601 / 646 | 333-343 (peak 489-499), HUD 46-56 |

The HUD fix (2026-12-12): the HUD heap grew from 12 to about 145 MB in the first minute,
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

GPU rotation (2026-12-12): turned items are now turned by the GPU from their own texture
(`DrawCmd::Rotated`, `ui.md`), so no rotated sprites exist. The old path rotated the ring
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

**Rules** (keep them when adding caches or loaders):
- Caches are capped by bytes, least recently used out first (`opensh_assets::lru::ByteLru`):
  parsed scene files 24 MB of file bytes and decoded textures 24 MB per `AssetCache`
  (`SCENE_CACHE_BYTES`, `TEXTURE_CACHE_BYTES`), resident terrain tiles 48 MB
  (`streamer::RESIDENT_BYTES`), the terrain workers' one shared cell cache 48 cells, the
  chart's decoded cells `MAX_CELLS + 50`, decoded sounds 64 MB.
- Unit models stream around the camera (`World::set_focus`): a model loads when a unit is
  within 30 km (`MODEL_LOAD_RANGE`, beyond the clearest weather's 20 km visibility) and is
  released when none is within 40 km (`MODEL_KEEP_RANGE`); its hull shape stays. The
  loading screen waits only for the near models. Headless stills load every model.
- No CPU copy outlives its use: the HUD uploads only the images a frame draws and frees
  their pixels once they are on the GPU (turned items are turned by the GPU, nothing reads
  the pixels again); the harbour builder drops
  the built library pieces after each area; `Map2` (233 MB) is read in chunks into one
  land bit per sample (29 MB).
- wgpu uses `MemoryHints::MemoryUsage` (8–64 MB device blocks instead of 128–256 MB):
  reserved GPU memory fell from 738 to 495 MB.

**Open.** With the heap and wgpu's allocator flat, private bytes still creep by about
10–15 MB a minute in the window (before and after these changes): memory outside both,
in the driver (per-frame objects or pools); a soak run with the driver's object counts
is the next step. Further cuts: GPU textures are uncompressed RGBA8 with mips and not
shared between models (the boat alone is 49 MB of texels); the HUD's GPU images (137 MB on OAE, 41 of it the big bearing ring);
the shadow cascades (4 × 2048², 67 MB). Reaching well under 1 GB on OAE needs these.
