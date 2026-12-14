# Game: loading a mission

What happens between the start (or a menu launch) and the first playable frame, which
thread does what, and how long it takes. The loading screen itself (picture, bar) is in
`front-end.md`; what the stations preload in `ui/gpu-backend.md`, "Preloading the stations".

## Start-up (`window/shell/mod.rs`, `run`)

The data is indexed and the data profile and settings read on the main thread. Then three
things run at once (`std::thread::scope`):

- the main thread opens the sound and starts the renderer (GPU adapter, pipelines,
  built-in textures);
- a worker reads the data's cloud textures and builds the cloud map from them
  (`opensh_app::clouds::load_map`, `opensh_render::weather::cloud_map`: its three channels
  on three threads; the mod packs' 2048² map took 1.2 s on one) and the wake foam frames
  (`opensh_app::foam::load`);
- a direct start (`--mission`, `--scenario`, `--campaign`) reads its scenario on another
  worker (`session::load_from_args`); its errors still end the run before the window opens.

The main thread then hands the cloud map (`Renderer::set_cloud_map`) and the foam frames to
the renderer, reads the funnel smoke look and opens the window.

Reading a mission (`opensh_sim::mission::load_mission_with`) reads the combat libraries
(guns, aircraft; `UnitCatalog::combat_libraries`) on a second thread while the units are
built.

## The loading steps (`window/shell/loading.rs`, `Game::load_step`)

Each step runs in a redraw of the loading screen with a budget of about 40 ms
(`LOAD_BUDGET`); a minimized window gets no redraws, so then the steps run from
`about_to_wait` without drawing (before, the load stopped until the window was restored).

1. A menu launch reads the mission on a worker (`Load::Reading`).
2. The original HUD (once per run), the game (`Game::new`: weather, sea worker, simulation
   thread paused, maps, log, an empty `World`, the land) and the first snapshot.
3. At the first model step three kinds of work start, all on worker threads:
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
   - **Stations** (`crate::preload`): the HUD textures of the boat's stations decode on all
     cores, the boat's rooms build with their crews on another worker, the room scene's
     upload prepared there too.
   - **Debris** (`World::prefetch_debris`): the sinking debris library, its men in the water
     and the data's particle sprites build on the model loader's thread (`world::loader`)
     in the background; it is uploaded when it arrives (on the loading screen or in play) and
     is needed only when a ship sinks. Headless stills still load it with the first ship
     (`World::prepare`).
4. The main thread uploads what is finished: the models strictly in job order
   (`Batch::step`; a model that finishes early waits for the ones before it, so the
   renderer's handles come out in the same order whatever the thread timing; a large
   model's upload is split over several steps by the budget), the HUD textures and the
   rooms as they come (`Preload::step`), the crews on the bridge and guns as soon as the
   boat's model is in.
5. The land around the start (`land.md`, tiles on their own workers), then the first sea;
   time runs.

The world does not depend on the threads: the same mission gives the same slots, models and
upload order with any number of threads. Test: `real_loading_parallel_models_match_serial`
(`opensh/src/world/batch.rs`, stock): the convoy mission's models built on eight threads
with forked caches equal the models built one after another on one cache (scenes, hull
shapes, rigs, in order).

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

("Models in" before: the end of the serial model loads.) The model batch takes 0.31 s
stock, 0.94–1.04 s OAE, 1.17–1.27 s GWX on 13–15 threads, 64–160 ms of it on the main
thread (the GPU copies).

Where the time went before: the models one after another on the main thread (OAE 1.3 s,
GWX 1.7 s, the mip chains of their textures the larger part), the debris library on the
main thread with the first ship (0.4–0.7 s), each worker cache scanning the library, the
cloud map (GWX 1.2 s) and the scenario read before the renderer started. The earlier
profile's 46 s OAE load was the same work on a machine at 84–100 % load from other builds.

Now the longest path is the boat's room on its worker (OAE 1.75 s from the first model
step: reading the room and its textures about 1 s, the crew 0.25 s, the view 0.13–0.31 s,
the upload's mip chains 0.25–0.35 s) next to the models (1.0–1.3 s); before them, reading
the mission (0.9–1.0 s on the mod packs: units 0.27 s, the electronics library of the
sensors 0.22 s, combat libraries 0.29 s now beside the units).

**Open.** The room build could decode its textures on several threads (inside
`ModelBuilder`); the sensors' electronics library could be read beside the units like the
combat libraries; a menu launch reads the mission before anything else starts.
