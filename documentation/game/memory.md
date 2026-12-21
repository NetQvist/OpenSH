# Memory: measuring and budgets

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

**Long patrols.** A patrol of any length keeps its heap flat: the heap's least-squares slope
from simulated day 10 to the end stays under 1 MB per simulated day (*ours*, an open
point). Two soaks check it: the career soak's long mode (`OPENSH_SOAK_DAYS=60`, a whole
patrol of 60 days or more in each set and start year) and the open-sea soak
(`real_memory_slow_open_sea_soak_heap_slope`, run only with
`OPENSH_MEMORY_SOAK=<set>:<year>[:<days>]`: the headless patrol at 50N 15W for weeks,
without career and captain). Both report the heap by tag and the simulation's tables, and
where the growth went (`simulation/performance-long-patrols.md`, "Patrols of any length").
In a career patrol the simulation's state is the small part (1.4 MB of tables after the
first hour of an OAE start, with some 80 units in play): the heap is the patrol's data and
the classes met, and it follows the traffic.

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
(`DrawCmd::Rotated`, `ui/screens/front-end.md`), so no rotated sprites exist. The old path rotated the ring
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
- wgpu allocates 8–16 MB device blocks (`MemoryHints::Manual`; host and staging 4–8 MB;
  `rendering/gpu.md`, "GPU memory"): a new block costs about 0.1 ms per MB when allocated,
  so scene upload steps stall only briefly (`rendering/frame.md`, the `SceneUpload` row).
  Reserved GPU memory with these blocks is not yet measured.

**Open.** With the heap and wgpu's allocator flat, private bytes still creep by about
10–15 MB a minute in the window (before and after these changes): memory outside both,
in the driver (per-frame objects or pools); a soak run with the driver's object counts
is the next step. Further cuts: GPU textures are uncompressed RGBA8 with mips and not
shared between models (the boat alone is 49 MB of texels); the HUD's GPU images (137 MB on OAE, 41 of it the big bearing ring);
the shadow cascades (4 × 2048², 67 MB). Reaching well under 1 GB on OAE needs these.
