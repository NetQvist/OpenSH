# Game: loading a mission

What happens between the start (or a menu launch) and the first playable frame, which
thread does what, and how long it takes. The benchmark of start-up, loads, saves and the
return to the menu, with the data each reads: `load-benchmark/README.md`. The loading screen itself (picture, bar) is in
`front-end.md`; what the stations preload in `ui/gpu-backend.md`, "Preloading the stations".

## Start-up (`window/shell/mod.rs`, `run`)

The data is indexed and the data profile and settings read on the main thread. Then three
things run at once (`std::thread::scope`):

- the main thread opens the sound and starts the renderer (GPU adapter, pipelines,
  built-in textures);
- a worker reads the data's cloud textures and builds the cloud map from them
  (`opensh_app::clouds::load_map` → `CloudMaps`: the deck's map,
  `opensh_render::weather::cloud_map`, and the clear-weather layer; the map's three channels
  on three threads; the mod packs' 2048² map took 1.2 s on one) and the wake foam frames
  (`opensh_app::foam::load`);
- a direct start (`--mission`, `--scenario`, `--campaign`) reads its scenario on another
  worker (`session::load_from_args`); its errors still end the run before the window opens.

The main thread then hands the cloud layers (`CloudMaps::apply`: `Renderer::set_cloud_map`,
`set_cloud_layers`) and the foam frames to
the renderer, reads the funnel smoke look and opens the window.

Reading a mission (`opensh_sim::mission::load_mission_with`) reads the combat libraries
(guns, aircraft; `UnitCatalog::combat_libraries`) and the other tables of the data set
every load reads (the anti-submarine library, the lamps, the hazards' sizes, the library
scan; `UnitCatalog::hold_set_tables`) on a second thread and the sensors' equipment tables
and electronics library (`sensors::library::Equipment::read`, handed to
`finish_scenario_with`) on a third while the units are built. The load holds the shared
data (`opensh_assets::shared::hold`) itself, so the units' readers share their files and
models whoever loads (`simulation/performance.md`, "Mission loading").

## The loading steps (`window/shell/loading.rs`, `Game::load_step`)

Each step runs in a redraw of the loading screen with a budget of about 40 ms
(`LOAD_BUDGET`); a minimized window gets no redraws, so then the steps run from
`about_to_wait` without drawing (before, the load stopped until the window was restored).

1. The original HUD (once per run, and again when the text language changes) loads on a
   worker from the load's start (`start_hud`: the interface's pages, fonts and bitmaps
   read and decoded there; it took one 80–130 ms main-thread step on the mod packs). A
   menu launch reads the mission on another worker (`Load::Reading`); meanwhile the main
   thread opens the land data.
2. When the scenario is in, what the game needs from the data alone starts on workers
   (`lifecycle::Prelude`): the log's messages, the recognition manual and the map; the
   ground textures of the season, resampled and mipmapped (`TerrainLook::prepare`); the
   hull washes' strips; the boat's rooms (`preload::spawn_rooms`). The loading screen
   draws while they run.
3. Once the prelude and the HUD's worker are done, the game (`Game::new`: weather, sea
   worker, simulation thread paused, the prelude's parts, the HUD, an empty `World`, the
   land with the ground textures' GPU writes only) and the first snapshot.
4. At the first model step four kinds of work start, all on worker threads:
   - **Unit models** (`World::start_batch`, `world/batch.rs`): every model of a unit within
     `MODEL_LOAD_RANGE` of the camera. The slots are assigned in the snapshot's unit order
     (the same order the serial load used), then one thread per core but one builds them
     (`batch::build_all`; each worker takes the next model): reading and assembling the
     unit, decoding its textures, and the CPU half of the upload (mip chains, vertex
     interleaving; `BuiltModel::prepared`, `SceneUpload::prepare`, whose mip chains are
     themselves spread over the cores for texture-heavy scenes). Every worker has its own
     `AssetCache`, forked from one in which the library index is built first
     (`AssetCache::fork`, `opensh_assets::unit::warm_library`; the embedded-texture index
     is shared and built by whichever needs it first): without that each worker scanned
     the whole library again and the build was no faster than the serial one.
   - **Stations** (`crate::preload`): the boat's rooms (started with the prelude) build
     on another worker: their models two at a time (`ROOM_THREADS`, a fork of the cache
     each; all at once held every room's textures and scenes together), their crews one
     room after another with the one crew kit (rooms share figures and clips), their
     views and the CPU half of their uploads two at a time again, in the order building them in turn gave (test
     `real_loading_station_rooms_match_building_in_turn`). A room's textures (dozens, many 2048²) are read and
     decoded on all cores before the room is built (`ModelBuilder::prefetch_textures`,
     `TextureLibrary::prefetch`: in request order, the same textures with any thread
     count); on one thread they were most of the room's time.
   - **The HUD's textures** (`preload::hud_job`): the textures the boat's stations show
     (hundreds of megabytes decoded in the mod packs' first mission) decode on a few
     threads in parts of about 16 MB, at most one part ahead of the uploads, and each
     part's pixels are freed once on the GPU (`ui/gpu-backend.md`, "Preloading the
     stations"): beside the model build without adding their size to the load's peak.
   - **Debris** (`World::prefetch_debris`): the sinking debris library (assembled once for
     its pieces and their men in the water, `sinking::debris_kinds`; it was assembled
     twice), its men in the water
     and the data's particle sprites build on the model loader's thread (`world::loader`)
     in the background; it is uploaded when it arrives (on the loading screen or in play) and
     is needed only when a ship sinks. Headless stills still load it with the first ship
     (`World::prepare`).
5. The main thread uploads what is finished: the models strictly in job order
   (`Batch::step`; a model that finishes early waits for the ones before it, so the
   renderer's handles come out in the same order whatever the thread timing; a large
   model's upload is split over several steps by the budget), the HUD textures' parts and
   the rooms as they come (`Preload::step`, each a part of the step's budget the models
   left, at least `preload::MIN_STEP`: `GameHud::upload_some`, `Interiors::upload_step`),
   the crews on the bridge and guns as soon as the boat's model is in (built on a
   worker, `Crews::prepare_job`, then uploaded in steps).
6. The land around the start (`rendering/terrain.md`, tiles on their own workers), then the first sea;
   time runs.

The world does not depend on the threads: the same mission gives the same slots, models and
upload order with any number of threads. Test: `real_loading_parallel_models_match_serial`
(`opensh/src/world/batch.rs`, stock): the convoy mission's models built on eight threads
with forked caches equal the models built one after another on one cache (scenes, hull
shapes, rigs, in order).

The workers share what they derive from the data (`load-benchmark/README.md`): one index of the
data folders per root list (`Vfs::shared`), the library index and its lookups by node
name and id, the gun, ASW, air and electronics libraries and the scene files too large
for a cache, the library files that readers parse for a few values (the sensor
libraries, the anti-submarine and hazard libraries: `opensh_assets::shared::scene`), each
unit class's model, damage-zone, look and simulation files (`.dat`, `.zon`, `.val`,
`.sim`), which the scenario's readers (guns, fire zones, keel, armour and collision
hulls) and the prelude's (wash strips, spray, visual damage) parse once, light (nodes,
names, controllers, the meshes' bounds: `shared::unit_scene`; the model build parses the
whole file itself, and `AssetCache::scene` takes only whole files another reader parsed,
`shared::live_scene`), and one read of the library for the readers that look for a few controller
classes in every library file (the gun, anti-submarine and air libraries, the
electronics' missing sets, the state-graph index: `opensh_assets::library_scan`). The
shell holds them (`opensh_assets::shared::hold`) from the load's start until no worker
reads them any more (`Game::load_reads_done`: the models in view are in and the stations'
preload has built everything), before the stations' last uploads and the land, so nothing
stays for the menus and the rest of the load runs on a smaller heap. A hold keeps only
what was made or found while it lived: the museum's preload in the menus (which holds
its own while it loads) keeps nothing alive through a mission's load.

The index of textures embedded in `.dat` files (built once per process by the first model
that names a texture the data does not have as a file, an OAE room) scans every `.dat` in
runs of at most 160 MB (`INDEX_SCAN_BYTES`; a larger file alone): all cores reading the
largest files at once (the mod packs' room files are about 70 MB each) held them all
together. The library index's scan of every library file parses the large ones for
itself (`AssetCache::scene_once`), not through the shared cache, where the load's hold
kept them all though few are needed again.

The model loader (`world::loader`, one thread with its own cache) builds the models first
seen during play the same way, upload prepared, so the main thread only copies bytes.

## Measured

Happy Times (41 units; 13 distinct models, GWX 17), direct start at the bridge, window
1920×1080, release build, RTX 4090 / Vulkan, a machine shared with other builds; the run
with the earliest playable frame of three, seconds from the first log line:

| Phase | stock before → after | OAE before → after | GWX before → after |
|---|---|---|---|
| Mission read | 0.33 → 0.28 | 1.12 → 0.95 | 1.23 → 0.96 |
| Renderer ready (menu) | 1.04 → 0.61 | 1.77 → 1.05 | 2.83 → 1.12 |
| Models in | 2.16 → 1.64 | 4.44 → 2.70 | 5.93 → 3.01 |
| Rooms in | 2.25 → 1.93 | 4.95 → 3.15 | 6.48 → 3.10 |
| Playable | 2.45 → 2.01 | 5.43 → 3.27 | 7.02 → 3.44 |
| Start to the main menu (wall, best of 3) | 1.50 → 1.03 | 1.72 → 1.09 | 2.34 → 1.51 |

Measured again with the code of the frame-cost work (`rendering/frame-cost.md`; same
mission, start and machine, best of three; "Rooms in" is the stations' preload ready):
mission read 0.20 / 0.53 / 0.56 s, models in 1.34 / 2.15 / 2.45 s, rooms in 1.64 / 2.45 /
2.83 s, playable 1.72 / 2.58 / 2.91 s (stock / OAE / GWX), the same with the code before
that work: no regression since the parallel loading, each set faster than the table's
"after".

("Models in" before: the end of the serial model loads.) The model batch takes 0.31 s
stock, 0.94–1.04 s OAE, 1.17–1.27 s GWX on 13–15 threads, 64–160 ms of it on the main
thread (the GPU copies).

Where the time went before: the models one after another on the main thread (OAE 1.3 s,
GWX 1.7 s, the mip chains of their textures the larger part), the debris library on the
main thread with the first ship (0.4–0.7 s), each worker cache scanning the library, the
cloud map (GWX 1.2 s) and the scenario read before the renderer started. The earlier
profile's 46 s OAE load was the same work on a machine at 84–100 % load from other builds.

The boat's rooms (`interior: type … built in …` in the log, best of three; before the
textures were decoded on all cores and the data's embedded-texture index was shared):

| Room build | stock | OAE | GWX |
|---|---|---|---|
| Command room, before | 0.34 s | 2.07 s (textures 1.04, crew 0.64, view 0.38) | about 2 s |
| Command room, now | 0.30–0.33 s (textures 0.10) | 0.94–1.25 s (textures 0.47–0.72) | 0.93–0.96 s (textures 0.37–0.41) |
| Conning tower, now preloaded too | 0.09–0.10 s | 0.11–0.17 s | 0.13–0.14 s |

A texture missing from the data (an OAE room names one) made the room's own cache scan
every `.dat` of the data for embedded textures (about 0.5 s); the index is now one per data
roots for the process and built on all cores. Reading the mission: OAE 1.0 → 0.7 s, GWX
1.1 → 0.8 s (best of three; the electronics library beside the units). Playable, best of
three, same mission and machine: stock 1.7 → 2.1 s (the conning tower now built too, and
run-to-run noise of ±0.4 s), OAE 3.4 → 3.1 s, GWX 3.8 → 3.5 s. The longest path is now
the model batch (0.9–1.4 s) beside the room (0.9–1.3 s) and the HUD's 2D upload; the
crew's figures (0.2–0.36 s) and the room view (0.05–0.32 s) are serial on the room's worker.

**Open.** The crew figures and the room view build serially after the room; the HUD
textures still get their CPU mip chains while decoding (the GPU makes them now, `ui/gpu-backend.md`).
A menu launch's overlap (land data and the HUD while the mission reads) was not timed
separately.
