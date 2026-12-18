# OpenSH documentation

Documentation of the **new** engine, kept current as it is built. Original file formats are
described in `notes/formats/`; docs here link there rather than repeating them.

Paths in backticks inside `documentation/` are relative to `documentation/` (e.g.
`simulation/sensors.md`); a folder's own `README.md` lists its files by bare name.

## Folders (one topic per file; each has a `README.md` index)

| Folder | Topic | Read when |
|--------|-------|-----------|
| `simulation/` | `opensh-sim`: core contract, value sources, physics (speed, steering, depth, battery), sea, supplies, weapons, TDC, damage, fires, sensors, missions, AI, aircraft, guns, escorts, convoys, sea floor, collisions, hazards, crew; the two physics reviews. | changing anything the simulation computes, or looking up where a sim constant comes from. |
| `rendering/` | `opensh-render` / `opensh-viewer`: scene API, passes, ocean, terrain, under water, effects and wakes, hulls, interiors, animation, moving parts, periscope, lighting, sky, weather, GPU, screenshots, tests. | changing how something is drawn or making a render image. |
| `game/` | The `opensh` executable: running, front end, settings, threads, how the game feeds the renderer, controls, scripts, HUD, event camera and log, periscope/TDC, maps, sound, saving, patrols, tests, open points. | wiring sim, renderer, UI and sound together in the game, or adding a key or flag. |
| `ui/` | `opensh-ui`: layout pipeline, placement on modern screens (ADR 0008), screens, GPU backend and preloading, in-game HUD and station pages. | changing a menu, station page or HUD piece. |
| `campaign/` | `opensh-campaign`: layers and spawning, streaming, air patrols, the living world, careers, statistics. | changing career play or the traffic around the player. |
| `open-values/` | Constants marked as guesses that observation of the original could confirm, by area and priority (`open-values.md` points here). | adding or confirming a guessed value. |
| `decisions/` | Architecture decision records (ADRs). | making a non-trivial design choice, or asking why something is built the way it is. |

## Standalone files

| File | Topic | Read when |
|------|-------|-----------|
| `architecture.md` | Overall design, layers and crate table; runtime topics (memory, mission lifetime, display time, diagnostics) are in `game/`. | first, to find the crate that owns something. |
| `building.md` | Toolchain, build, run and test instructions; environment variables. | building, running or testing. |
| `status.md` | Where the project stands: what exists, what is not done. | picking the next task or at a milestone review. |
| `missing.md` | The backlog: gaps found by playing, shared and per pack. | looking for known gaps. |
| `open-values.md` | A pointer to `open-values/`. | following an old reference. |
| `roadmap.md` | Phases; deferred features (video, multiplayer, mission editor) and what is designed for them now. | planning beyond the current phase. |
| `world.md` | `opensh-world`: terrain database, heights, coastlines, sea regions. | touching land, coasts or sea regions. |
| `ocean.md` | Ocean wave model (`opensh-ocean`): spectrum, cascades, simulation queries, render inputs. | changing the wave model (drawing it: `rendering/ocean/README.md`). |
| `astronomy.md` | Sun and moon positions, moon phase, twilight (`opensh-core::astro`). | touching day/night or celestial positions. |
| `audio.md` | The sound engine: sound bank, mixer, 3D sound, event → sound mapping for the game. | changing sound playback or which event plays which sound. |
| `saves.md` | Save files: header, versions and upgrades, end marker, career and patrol saves. | changing what a save file holds. |
