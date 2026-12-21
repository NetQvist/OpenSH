# Architecture

OpenSH is a Rust workspace under `src/`: layered library crates plus executables.

Layers follow the real dependency graph (normal dependencies only; a crate's layer is one
above the highest layer it depends on):

```
 layer 5   opensh  (bin + lib: the game, window loop, headless runner)     opensh-viewer (bin)
              |  depends on every crate below except opensh-inspect, opensh-testkit
 layer 4   opensh-map                 opensh-gamesound          opensh-present        opensh-hud
              (campaign, player, ui,     (player, sim, audio,      (app, player, ui, sim, render,    (map, gamesound, present, player,
               sim, render, world,        assets, core, formats,    assets, save, core, formats,      ui, sim, render, assets, save,
               save, core, formats,       vfs)                      vfs, winit key codes)             core, formats, vfs, winit key codes)
               memtrack, vfs)
 layer 3   opensh-campaign      opensh-player        opensh-app
              (sim, save, assets, (sim, save, assets,  (assets, core, formats, memtrack,
               core, formats,      core, formats, vfs)  ocean, render, vfs, world,
               vfs)                                     fxdata)
           opensh-fxdata (assets, render, formats, core, vfs; used by opensh-app, opensh-present, opensh-viewer)
 layer 2   opensh-sim                  opensh-render             opensh-ui
              (assets, core, formats,     (assets, core, gfx)       (assets, core, formats, gfx,
               ocean, save, vfs)                                     memtrack, vfs)
 layer 1   opensh-assets   opensh-audio   opensh-world   opensh-save   opensh-ocean   opensh-gfx   opensh-testkit
              (core, formats, (core, formats, (core, formats,  (core,        (core)        (core)       (vfs; dev-
               memtrack, vfs)  memtrack, vfs)  memtrack, vfs)   formats)                                 dependency only)
 layer 0   opensh-core   opensh-vfs   opensh-formats   opensh-memtrack   opensh-net
 tool      opensh-inspect (bin; assets, campaign, formats, sim, vfs)
```

A crate depends only on crates in lower layers. `opensh-inspect`, a tool beside the layers,
reads the data through the game's own readers (assets, simulation, campaign) for its `check`
subcommand, so the checker and the game never disagree on a file.
The window event loop and the headless scripted runner live in `opensh` (`window/`,
`headless.rs`), not in a shared crate: `opensh-app` is the shell the game and the viewer
share (logging, data roots, profiles, sea, terrain and harbour setup), not a loop.
`opensh-fxdata` holds unit and effect data turned into renderer inputs (wake strips, sprays,
data effects, sinking, hull extent), read at load by the shell, the presentation and the viewer.
`opensh-ui` depends on `opensh-gfx` (the renderer-neutral graphics types) but on neither the renderer nor the simulation: its GPU drawing goes through `opensh_gfx::ui2d::UiBackend`, which the renderer implements; `opensh-app` and the renderer
do not know the simulation or the campaign. `opensh-player` holds the game's plain data that
the game's library crates share (message text, text ids, the player's actions, view modes)
without the sound engine, so the maps and the presentation do not pull audio in.

| Crate | Kind | Status |
|-------|------|--------|
| `opensh` | bin + lib | the game (`game/README.md`): the whole game: the front end (menus, loading, academy, museum, career), the simulation thread with time compression and snapshot interpolation, unit models, every view and station (external, bridge, periscope, UZO, rooms, maps, crew screen), the HUD and pages bound to game state, the data's keys, sound and speech, saves, headless scripted runs with screenshots and state dumps; the interim text HUD (`--overlay-hud`) is a debugging aid |
| `opensh-core` | lib, layer 0 | `coords`: world positions (`WorldPos` f64 map metres, `GeoPos`, `LocalFrame` origin rebasing, distance/bearing, visual curvature); `angle`: angle wrapping and differences, bearings, heading vectors, horizontal lengths; `units`: knots and nautical miles; `rng`: deterministic random building blocks (SplitMix64, xorshift64, xorshift64*); `calendar`: Gregorian dates as day counts; `astro`: sun and moon positions, moon phase, twilight (`astronomy.md`) |
| `opensh-ocean` | lib, layer 1 | wave model shared by simulation and rendering (`ocean.md`): Pierson–Moskowitz/JONSWAP + Mitsuyasu spectrum with swell, seeded FFT cascades (2000/270/37.5 m × 256²) evaluated into GPU-ready displacement and derivative grids, direct point queries (height, normal, velocity, Jacobian) for the simulation; bit-identical across runs and thread counts |
| `opensh-vfs` | lib, layer 0 | data roots as layers in overlay order (later wins), case-insensitive lookup with `/` or `\` separators, listing, provenance (which layer a file comes from, which lower layers it hides), a file's companions (`Vfs::companion`: the same name with another extension, else the one file of the folder whose name differs only by spaces); read-only |
| `opensh-formats` | lib, layer 0 | byte-slice parsers: `text` (cp1252), `ini`, `tga`, `container`, `scene`, `controllers` (typed property trees, tracks, lip-sync), `off`, `rl`, `raw`, `bfd` (terrain archive index and cells); never panic (checked on cut and flipped bytes, `robust_tests`), `FormatError` with offsets; real-data tests over all three sets |
| `opensh-save` | lib, layer 1 | save files as structured, versioned JSON documents (`saves.md`): header members (format, kind, data profile and layers, build, time), upgrade chain `N → N+1`, atomic writes, `SaveDoc` with errors naming the field's path, the JSON layer for serde-derived state (in-place loads, exact floats, `Mirror` types); knows no save kind (the career save lives in `opensh-campaign`, the patrol save in the game, `opensh::saves`). Layer 1 because it needs only `serde` and `serde_json`, so any crate that saves can use it |
| `opensh-assets` | lib, layer 1 | the one place converting the data's conventions to the engine frame: `frame`, `model` (`ModelBuilder`, `Model`/`Part`/`MeshAsset`/`MaterialAsset`, normals, material mapping), `textures` (lookup order + decode cache), `unit` (`.eqp` mounting, library index, funnels from the `.sim`, paint-scheme textures; real-data group `real_units`), `anim` (keyframe clips from `.anm`/`.dat` in the engine frame, pivots, sampling, `ExtAnimCtl` binding to the node hierarchy, `Pose`), `interior` (submarine rooms: model, dials, hanging items, eye points from the camera library, room light and fog; real-data group `real_interior`), `crew` (crew figures assembled from the crew data, rosters, station sockets and their idle clips, body morphs baked to meshes; real-data group `real_crew`); `surfaces` (rudders and diving planes from the `.sim` node lists or node names, their hinges; real-data group `real_surfaces`); `AssetCache` shared across builds. All 64 stock ship/submarine units build in ~2.8 s single-threaded |
| `opensh-world` | lib, layer 1 | the world from the game's data (`world.md`): `TerrainDatabase` (one-degree cells decoded on demand, thread-safe, LRU `CellCache`), heights (provisional scale), coastlines (marching squares), sea regions, overview relief maps |
| `opensh-gfx` | lib, layer 1 | renderer-neutral graphics types, plain CPU code with no wgpu and no window (depends on `opensh-core` only): `image` (`RgbaImage`, `ColorSpace`), `mipmap` (`generate`, sRGB-correct mip chains, `MipLevel`), `handle` (generational `Handle`, `Slots`), `ui2d` (the 2D interface layer's input `UiFrame`, `UiCommand`, `UiRect`, `UiField`, `UiFieldRect`, `UiTextureHandle`, the rotation helpers, and the trait `UiBackend` that the renderer implements), `options` (`Upscaling`, `UiFilter`, `Reflections`, `CloudQuality`); `opensh-render` re-exports all of it at its own paths |
| `opensh-render` | lib, layer 2 | wgpu renderer v1 (`documentation/rendering/README.md`): engine-neutral `SceneDesc`, generational handles, mip chains and `RgbaImage` (from `opensh-gfx`, re-exported), HDR forward pass (Lambert + GGX sun, hemispheric ambient, light maps, alpha-to-coverage masks), MSAA 4x, ACES tonemap, reverse-Z; headless `render_image` and window surfaces; Vulkan first |
| `opensh-sim` | lib, layer 2 | deterministic fixed-step simulation (`simulation/README.md`): `SimState` tables, 20 Hz ticks, orders → AI → physics → weapons → damage → sensors, events and snapshots; unit classes from `.sim`/`.cfg`, `.mis` missions, AI helmsmen; `pose` (`UnitPose`, the shown pose of a unit, and its rotation) and `orders` (hard over, periscope depth) and `mission_info` (`MissionInfo`: a scenario's start by the mission clock, the frame's origin) shared by the game and its library crates; pairwise queries (sensors, collisions, avoidance) through a spatial broad phase (`broad`), the visual passes on several threads for many units (`simulation/performance.md`, "Performance") |
| `opensh-campaign` | lib, layer 3 | campaign world (`campaign/README.md`): the three campaign layers, random/scripted/land groups placed and dead-reckoned at a time and area (deterministic by seed), streaming in and out around the player, as the sim's mission types; depends on `opensh-sim` |
| `opensh-gamesound` | lib, layer 4 | the game's sound and speech (`game/sound.md`): `audio` (`GameAudio`: output, listener `Ears`, unit loops, event one-shots, beds, creaks, voice lines, music), `sound_map` (what plays when; `Vantage` → listening place, `Vantage` and `GunReport` from `opensh-player`), `unit_sounds` (a model's `.dsd` sound sources), `speech` (the crew's reports as text and voice), `music` (the situation), `events` (the event log), `messages` (the data's officer strings; `opensh_player::messages` re-exported); knows no camera, window or renderer: the game hands in the `Ears` and the shown poses |
| `opensh-ui` | lib, layer 2 | 2D interface from the game's layout file (`ui/README.md`): item tree with per-page canvas (1024x768 / 1920x1080), aspect-ratio placement (centred screen pages, anchored HUD pieces), textures with mips and bitmap fonts, renderer-neutral draw list, CPU rasterizer (`raster`: linear premultiplied, trilinear/bicubic), hover/click state and hit-testing, GPU drawing through `opensh_gfx::ui2d::UiBackend` (`gpu::GpuUi`, generic over the backend; the renderer is a dev-dependency only, for the GPU tests and examples); headless `page` example |
| `opensh-map` | lib, layer 4 | the navigation and attack maps (`game/maps.md`): `MapState` (cameras, course, drawings, tracks, contacts, the navigator, the land sites' designation), the CPU raster (`draw::Canvas`; its text uses the renderer overlay's glyph walk `opensh_render::overlay::text_pixels`), the data's bitmap fonts drawn scaled (`font`), the chart from `opensh_world` (`terrain`), the naval grid (`grid`), `Maps.cfg` and the map art (`style`), the plotting tools (`tools`), the ids of its lines (`text_ids`: `opensh_player::text_ids` re-exported); turns a snapshot into the map image; the game's `opensh::map` is this crate |
| `opensh-player` | lib, layer 3 | the game's plain data below the game and its library crates, without audio, window or renderer: `messages` (`Messages`: the officers' message text and the contact range classes from the data), `text_ids` (ids of the lines the game and the maps show), `controls` (`Action`, fire control, actions → simulation commands, the F1 list), `attack` (`AttackAction`, `NoteField`), `guns` (`GunAction`, `GunReport`, the gun crews' menu orders), `reports` (`SupplyReport`, `StatusReport`, `SonarOrder`), `view` (`ViewMode`, `Vantage`, `FreeMove`, the rooms' fixed eye points); the game re-exports `controls` and `text_ids` at their old paths |
| `opensh-present` | lib, layer 4 | the presentation of simulation state for the renderer (`game/rendering.md`): `shape` (`HullShape`, `pose_transform`), `station_eye` (the surfaced stations' eyes and library cameras), `clicks` (a model's clickable station objects), `effects` (wakes, torpedo tracks, bursts, smoke), `launch` (the launches the effects keep), `sinking` (damaged and sinking ships), `hull_marks` (hull damage marks, saved), `combat` (the gun and air tables per publish, flashes, tracers, bursts, crashes), `keymap` (the key table: what each command of the data's keyboard file does, a pressed chord resolved; the free camera's and the optics' keys), `room_flood` (the flooding a walk-around room shows, from the damage screen's rows); knows no window (only winit's key codes), audio or game loop; the game re-exports these modules at their old paths (`opensh::effects`, …) |
| `opensh-hud` | lib, layer 4 | the game's interface as data (`game/hud.md`), with no window, session or game loop: `camera` (`CameraView`, what the interface reads of the game's camera), `clock` (`format_utc`, `format_elapsed`), `game_hud` (`HudContext` → `opensh_ui::hud::HudModel` from the snapshot, HUD commands → `HudOp`/`GameOp`, stations and their cameras, log lines, the crew screen image; `game_hud::gpu`: the GPU layer `GameHud`, `Under`, `EventCamHud`: texture upload and preload, the image under the pages, the optic mask, the event camera on screen, the renderer passed in as a parameter), `event_cam` (which torpedo the event camera follows, its shots, the impact shake, the window layout, the icons), `overlay_hud` (the `--overlay-hud` text HUD), `periscope`, `eyepiece`, `tdc_panel`, `recognition_ui`, `guns_ui`, `crew_ui`, `radar_page`, `officer_gate`. Uses anyhow, glam, assets, core, formats, gamesound, map, player, present, render, save, sim, ui, vfs, tracing, winit key codes. The game crate keeps only the per-frame wiring (`Scene3d::update_event_cam` renders the secondary view and fills `EventCamHud`; window, keys and input calls) |
| `opensh-app` | lib, layer 3 | shared application shell: logging setup, data roots and mod layers (`--data` / `OPENSH_DATA`, `--mod` / `OPENSH_MODS`), data profiles (`profile`: stock/OAE/GWX detection, per-profile settings from `profiles/<id>.ini` plus the user's override), key bindings (`keys`: the data's keyboard command files, the pack keys, the `keys.ini` overrides read and written; what a command does is `opensh_present::keymap`), screenshot writing (PNG/JPG), unit-to-scene import, renderer options from flags, F1 controls panel and overlay colours, the sea (wave grids on a worker thread or synchronous), the land in a frame (`coast`: ground textures, `TerrainStream` with an upload cap), harbours (`harbour`: `HarbourKit`, `TerrainGround`) and the data's cloud textures (`clouds`); reads the unit and effect data through `opensh-fxdata`; used by the viewer and the game |
| `opensh-fxdata` | lib, layer 3 | unit and effect data as renderer inputs, read at load from a unit's `.dat`/`.val` and the particle library: `wake_strip`, `ship_spray`, `hull_bubbles`, `prop_wash`, `torpedo_bubbles`, `funnel_smoke`, `data_effects` (weapons' effects), `charge_bursts`, `air_effects`, `sinking` (hull halves, debris, particle sprites), `combat_sprites`, `visual_damage`, `hull` (extent, funnel outlets), `textures` (a TGA as a renderer texture); depends on assets, render, formats, core and vfs; used by `opensh-app`, `opensh-present` and `opensh-viewer`; the game reads it through them |
| `opensh-viewer` | bin | orbit and first-person cameras, F1 controls list, model search and swap; demo or data scene, headless `--screenshot` (PNG/JPG) or a winit window with orbit camera; plays model animation clips (`P`, `,`/`.`, `--anim`, `--anim-time`); the model at sea with wake, funnel smoke, fire and torpedo hits (`--ocean`, `--wake`, `--smoke`, `--fire`, `--hit`) |
| `opensh-inspect` | bin | `files`, `ini`, `records`, `scene`, `morphs` (every morph track with its target, keys and frame size), `tga` (`--png` writes the decoded image), `check` (the data checker, `game/data-checker.md`) subcommands over the VFS; `crop` enlarges part of a screenshot (no data root) |
| `opensh-net` | lib, layer 0 | multiplayer networking: the message set (session settings, lobby, start, tick-stamped orders as text, hashes, results), length-prefixed binary frames over TCP (never panics on bad bytes), the host's session (accept, hello checks, lobby, kick, lock, broadcast, keep-alive, slowest acknowledged tick) and the client's connection, on `std` threads with channels; knows no simulation |
| `opensh-memtrack` | lib, layer 0 | memory accounting (`game/memory.md`): an optional counting global allocator that charges live heap bytes to subsystem tags, its report, the process's private bytes; the one crate with `unsafe` (`#![deny]` plus a reasoned `allow` on the allocator and the OS calls) |
| `opensh-audio` | lib, layer 1 | Sound engine (`audio/README.md`): sound bank from the data's sound table (lazy decode, LRU byte budget), own real-time mixer in the device callback (voices, buses, 3D pan and attenuation from the table's radii, Doppler, environment/occlusion low-pass), device / null / offline backends, voice-line index; `play` example |
| `opensh-testkit` | lib, dev-dependency only | test support (`instructions/testing.md`): data-set roots from `OPENSH_DATA`/`_OAE`/`_GWX`, each set indexed once per test process (`data_sets`, `first_set`, `stock_root`), a per-process cache of expensive loads (`shared`); depends on `opensh-vfs` only, so every crate's tests may use it; never a dependency of library code |

`opensh-formats` keeps the file-level model raw (ids, stored Euler angles, the data's
left-handed 10 m-unit frame); conversion to engine conventions (transforms, normals,
texture lookup, unit assembly) belongs to `opensh-assets`. Libraries log through
`tracing`; executables install the subscriber.

Design principles:
- The engine is data-driven and the game data stays the source of truth;
  OpenSH ships no game content.
- `main.rs` files only parse and dispatch; the game crate holds wiring and per-frame
  orchestration; whatever turns simulation state into pictures, sound or text belongs in a
  library crate (`opensh-present`, `opensh-gamesound`, `opensh-map`, `opensh-hud`;
  `instructions/code-conventions.md`).
- Faithful gameplay and data, improved visuals.
- Multithreaded: job system, separate simulation/render/audio threads, fixed-step
  deterministic simulation handing immutable snapshots to the renderer (the newest one plus
  every event since, through a one-slot mailbox at most at the display rate; orders, career
  requests and game rules go in as tick-applied orders; `game/threads.md`), multi-rate
  simulation for robust high time compression.
- Nothing requires a window: render, audio and simulation have headless paths, and every
  visual tool can render deterministically to PNG for screenshot checks.
- No process globals for per-set values: the data set's values the game passes down (the
  profile, the living world's switches, the report rules, the optics and station cameras)
  are chosen once when the data is opened (`opensh::profile::SetRules`) and held by their
  owners (the world run, the event log, the view); the folders and the career desk are the
  front end's data (`FrontEndData`). Stock and the packs can run in one process (the
  real-data tests) without seeing each other's values.

## Runtime topics

Kept in their own files (`game/README.md`):

- `game/memory.md`: How the engine measures and keeps its memory.
- `game/mission-lifetime.md`: What lives for the whole window and what for one mission.
- `game/display-time.md`: How the shown time relates to the simulation clock.
- `game/diagnostics.md`: The performance overlay and log.
