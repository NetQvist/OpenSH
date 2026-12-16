# Roadmap

Phases are ordered by dependency; dates are not promised. `status.md` tracks what is done.
Each phase ends with the milestone review (`instructions/documentation-workflow.md`).

## Phase 1 — Foundations and viewer
VFS (data roots, overlays, case-insensitive lookup), INI dialect, TGA, the shared container
and models (`notes/formats/dat/README.md`), `opensh-viewer` rendering units headless and windowed
(ADR 0006), first renderer passes (ADR 0009).

## Phase 2 — World
Terrain database and coastlines, ocean, sky/atmosphere and weather, ports and locations,
world coordinates (`notes/content/world/world.md`), streaming (ADR 0010).

## Phase 3 — Simulation core
Fixed-step multithreaded simulation (ADR 0010): unit physics and hydrodynamics, sensors,
AI, weapons, damage zones; missions (`.mis`) loaded and run; time compression far beyond
×1024.

## Phase 4 — Player experience
Stations, HUD and 2D UI at any aspect ratio (ADR 0008), interior and crew, orders and
officers, torpedo fire control, sound and speech, single missions, then the career and
campaign, saves.

## Later phases (deferred, but designed for now)
These are not built early, but the earlier phases must not block them.

### Video playback
Intro/academy/menu videos (WMV in ASF, one Bink file; `notes/formats/media.md`,
`notes/content/presentation/menu-assets.md`).
- Considered now: the UI can show a "video" element as a texture that is fed frames;
  playback is optional everywhere (skippable; a missing decoder shows a still or skips), so
  nothing depends on it.
- Later: a decoding crate behind a small trait (`opensh-video`), decoding off the main
  thread (ADR 0010), audio routed through `opensh-audio`. Codec choice (e.g. linking a
  system decoder library vs. a pure-Rust decoder) is an ADR when the phase starts; licences
  must fit GPL-3.0-or-later.

### Multiplayer
The original offers co-op (LAN up to 8, online up to 4) with scripted and generated
missions (`notes/manual/game-modes-and-menus.md`).
- Considered now: the simulation is deterministic and thread-count independent (ADR 0010);
  **all** player input reaches the simulation as commands through a queue; units have
  stable ids; there is no global "the player" singleton (any number of player-controlled
  boats); world state can be serialised (also needed for saves); time compression has a
  policy hook (in multiplayer it must be agreed by all players).
- Built (ADR 0025, `game/multiplayer.md`): direct TCP connections by address (no
  discovery), host-led lockstep on orders, the lobby on the data's pages, multiplayer
  missions and generated battles, hash checks with resync, chat, results and ranking.
- Still open: unlimited torpedoes (a simulation rule), the data's `net_*` key commands,
  the loading screen's synchronising lines.

### Mission editor
The original ships a separate editor (`notes/manual/mission-editor/README.md`).
- Considered now: mission and campaign-layer data get a **data model in `opensh-formats`
  that round-trips** (parse → model → write gives an equivalent file, tested on every
  `.mis` of all three data sets); mission validation lives in a library, shared by game and
  editor; the mission data model is separate from the running simulation state; map
  rendering and UI widgets are reusable outside the game.
- Later: `opensh-editor` executable (new front-end on the same libraries), editing units,
  groups, random groups, waypoints, zones, triggers, events and objectives; preview by
  running the simulation headless.

### Other later items
Campaign editing tools, mod management (OAE/GWX as overlays already in ADR 0003),
localisation beyond the original languages, accessibility options.
