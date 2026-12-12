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
 layer 1          opensh-formats   opensh-vfs      opensh-config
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
| `opensh-assets` | lib, layer 2 | the one place converting original conventions to the engine frame (ADR 0011): `frame`, `model` (`ModelBuilder`, `Model`/`Part`/`MeshAsset`/`MaterialAsset`, normals, material mapping), `textures` (lookup order + decode cache), `unit` (`.eqp` mounting, library index, funnels from the `.sim`, paint-scheme textures; real-data group `real_units`), `anim` (keyframe clips from `.anm`/`.dat` in the engine frame, pivots, sampling, `ExtAnimCtl` binding to the node hierarchy, `Pose`), `interior` (submarine rooms: model, dials, hanging items, eye points from the camera library, room light and fog; real-data group `real_interior`); `AssetCache` shared across builds. All 64 stock ship/submarine units build in ~2.8 s single-threaded |
| `opensh-world` | lib, layer 2 | the world from the original data (`world.md`): `TerrainDatabase` (one-degree cells decoded on demand, thread-safe, LRU `CellCache`), heights (provisional scale), coastlines (marching squares), sea regions, overview relief maps |
| `opensh-render` | lib, layer 3 | wgpu renderer v1 (`documentation/rendering.md`): engine-neutral `SceneDesc`, generational handles, HDR forward pass (Lambert + GGX sun, hemispheric ambient, light maps, alpha-to-coverage masks), MSAA 4x, ACES tonemap, reverse-Z; headless `render_image` and window surfaces; Vulkan first |
| `opensh-sim` | lib, layer 4 | deterministic fixed-step simulation (ADR 0013, 0016; `simulation.md`): `SimState` tables, 20 Hz ticks, orders → AI → physics → weapons → damage → sensors, events and snapshots; unit classes from `.sim`/`.cfg`, `.mis` missions, AI helmsmen |
| `opensh-campaign` | lib, layer 4 | campaign world (`campaign.md`): the three campaign layers, random/scripted/land groups placed and dead-reckoned at a time and area (deterministic by seed), streaming in and out around the player, as the sim's mission types; depends on `opensh-sim` |
| `opensh-ui` | lib, layer 4 | 2D interface from the original layout file (`ui.md`): item tree with per-page canvas (1024x768 / 1920x1080), ADR 0008 placement (centred screen pages, anchored HUD pieces), textures with mips and bitmap fonts, renderer-neutral draw list, CPU rasterizer (linear premultiplied, trilinear/bicubic), hover/click state and hit-testing; headless `page` example |
| `opensh-app` | lib, layer 5 | shared application shell: logging setup, data roots and mod layers (`--data` / `OPENSH_DATA`, `--mod` / `OPENSH_MODS`), data profiles (`profile`: stock/OAE/GWX detection, per-profile settings from `profiles/<id>.ini` plus the user's override; ADR 0019), screenshot writing (PNG/JPG), unit-to-scene import, renderer options from flags, F1 controls panel and overlay colours, the sea (wave grids on a worker thread or synchronous), the land in a frame (`coast`: ground textures, `TerrainStream` with an upload cap), harbours (`harbour`: `HarbourKit`, `TerrainGround`) and the data's cloud textures (`clouds`); used by the viewer and the game |
| `opensh-viewer` | bin | orbit and first-person cameras, F1 controls list, model search and swap; demo or data scene, headless `--screenshot` (PNG/JPG) or a winit window with orbit camera; plays model animation clips (`P`, `,`/`.`, `--anim`, `--anim-time`); the model at sea with wake, funnel smoke, fire and torpedo hits (`--ocean`, `--wake`, `--smoke`, `--fire`, `--hit`) |
| `opensh-inspect` | bin | `files`, `ini`, `records`, `scene`, `tga` (`--png` writes the decoded image) subcommands over the VFS; `crop` enlarges part of a screenshot (observation work, no data root) |
| `opensh-audio` | lib, layer 3 | Sound engine (ADR 0018, `audio.md`): sound bank from the data's sound table (lazy decode, LRU byte budget), own real-time mixer in the device callback (voices, buses, 3D pan and attenuation from the table's radii, Doppler, environment/occlusion low-pass), device / null / offline backends, voice-line index; `play` example |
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
