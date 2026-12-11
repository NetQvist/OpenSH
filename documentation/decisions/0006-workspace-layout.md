# 0006 — Workspace layout: shared libraries, several executables

**Status:** Accepted (2026-12-11), revised the same day before implementation — planned, not
yet implemented. Crates are created when first needed, not all up front.

**Context:** Besides the game we need tools (asset viewers, inspectors, batch screenshot
runners) that reuse the same parsing, loading, rendering and simulation code. Visual tools
must run headless and write screenshots so results can be checked automatically (also by an
AI agent looking at the images).

**Decision:** All logic lives in library crates; executables are thin front-ends.

## Library crates (layered; a crate may only depend on crates in lower layers)

| Layer | Crate | Responsibility |
|------:|-------|----------------|
| 0 | `opensh-core` | Shared basics: math types (re-exported vector/matrix crate), units, ids/handles, time and fixed-step clock, common error type, logging/tracing setup. No I/O. |
| 1 | `opensh-formats` | Parsers for original data formats → plain structs. Pure (bytes in, data out), no GPU, no file-system policy. |
| 1 | `opensh-vfs` | Data-root lookup (case-insensitive), ordered overlays, reading files. |
| 1 | `opensh-config` | Settings: defaults < settings file < environment (`OPENSH_*`) < command line. One schema shared by all executables. |
| 2 | `opensh-assets` | Asset manager: resolves names through the VFS, parses with `opensh-formats`, converts to engine resources (meshes, textures, materials, sounds), caching and handles. |
| 3 | `opensh-render` | wgpu context (Vulkan first), resource upload, pipelines, cameras, scene rendering. Two targets, one drawing path: **window surface** and **headless offscreen** (read back to RGBA / PNG). |
| 3 | `opensh-audio` | Sound playback and mixing (3D positioning later). Has a null/headless backend. |
| 3 | `opensh-input` | Input mapping (actions, bindings) independent of the window library. |
| 4 | `opensh-sim` | World state, entities, physics and environment (sea, weather, time of day), game rules. Deterministic, renderer-independent, runs headless. |
| 4 | `opensh-ui` | Menus, HUD, in-game screens. |
| 5 | `opensh-app` | Shared application shell: window + event loop, main-loop timing, wiring of config/vfs/assets/render/audio/input; **headless runner** (render N fixed frames, screenshot, exit) with deterministic settings (fixed size, camera, time, seed). |

## Executables (thin: parse args, build an `opensh-app` setup, run)

| Crate | Purpose |
|-------|---------|
| `opensh` | The game. |
| `opensh-viewer` | Asset viewer (models, textures, scenes, later animations). Windowed, or `--headless --screenshot <png>`. |
| `opensh-inspect` | Text output: list/dump files and parsed structures (for writing `notes/formats`). |
| more tools | Added as needed (e.g. batch screenshot comparison). |

## Shared conventions (all executables)
- Common CLI options from `opensh-config`: `--data`, `--backend vulkan|dx12|gl`, `--size WxH`,
  `--headless`, `--screenshot <path>`, `--frames N`, `--seed N`, `--log <level>`.
- Logging via `tracing`, set up once in `opensh-core`.
- Screenshots and other outputs go outside the repo (scratchpad, `src/target/` or the given
  path), never into `assets/` or `$OPENSH_GAME`.
- Headless output is deterministic so screenshots can be compared between runs.

## Workspace conventions (`src/Cargo.toml`)
- Shared versions in `[workspace.dependencies]`; crates use `dep.workspace = true`.
- Shared `[workspace.package]` metadata and `[workspace.lints]` (crates set
  `lints.workspace = true`).
- Profiles: `dev` with optimised dependencies (`[profile.dev.package."*"] opt-level = 2`) so
  debug builds of a renderer stay usable; `release` with thin LTO.
- Executables live in `src/crates/<name>` like libraries (one crate per executable).

**Consequences:** No crate may depend on a window to work: rendering, audio and simulation
all have headless paths. Dependency direction is enforced by review (and later by a check
script in `tools/`). The exact choice of math, ECS/entity and UI libraries is deferred to
separate ADRs when those crates are created.
