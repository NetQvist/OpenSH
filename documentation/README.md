# OpenSH documentation

Documentation of the **new** engine, kept current as it is built. Original file formats are
described in `notes/formats/`; docs here link there rather than repeating them.

| File | Topic |
|------|-------|
| `architecture.md` | Overall design, crate layout, data flow. |
| `building.md` | Toolchain, build, run and test instructions. |
| `status.md` | What works, what's in progress, next steps. |
| `missing.md` | The backlog: gaps found by playing, shared and per pack. |
| `open-values.md` | Constants marked as guesses that observation of the original could confirm, by area and priority. |
| `roadmap.md` | Phases; deferred features (video, multiplayer, mission editor) and what is designed for them now. |
| `decisions/` | Architecture decision records. |
| `rendering.md` | Renderer design, passes, viewer. |
| `world.md` | `opensh-world`: terrain database, heights, coastlines, sea regions. |
| `ui.md` | The 2D interface crate: layout file, page placement (ADR 0008), draw list, rasterizer. |
| `audio.md` | The sound engine: sound bank, mixer, 3D sound, event → sound mapping for the game. |
| `campaign.md` | The campaign world: layers, spawning, traffic around the player. |
| `saves.md` | Save files: header, versions and upgrades, end marker, career and patrol saves. |
| `game.md` | The `opensh` executable: the playable slice, threads, controls, HUD, headless scripts. |
| `simulation.md` | Simulation core contract and systems (physics, weapons, damage, sensors, missions, AI); value sources. |
| `physics-review-ships.md` | Review of surface-ship physics (surge, stopping, turning, roll, flooding, ramming) against history; ranked problems, proposed model and validation numbers. |
| `physics-review-submarine.md` | Review of the submarine motion model against real hydrodynamics: ranked findings, proposed model, validation numbers. |
| `ocean.md` | Ocean wave model (`opensh-ocean`): spectrum, cascades, simulation queries, render inputs. |
| `animation.md` | Keyframe clips from the controller tracks, poses, binding to model nodes, viewer playback. |
| `astronomy.md` | Sun and moon positions, moon phase, twilight (`opensh-core::astro`). |
