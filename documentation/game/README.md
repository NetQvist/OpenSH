# The game executable (`opensh`)

`crates/opensh` is the game: started without a mission it opens the stock menus (see "Front end"), and it plays single missions and career patrols, in a window or headless. The crate is a thin `main.rs`
over a library (`src/lib.rs`), so the logic can be unit-tested and used by integration tests.

## Files

| File | Covers | Read when |
|------|--------|-----------|
| `running.md` | Running: command line, scenarios, options, scenario files, the typed trace (`--trace`). | starting the game, adding a flag or a scenario-file key, or reading a trace. |
| `front-end.md` | Front end: menus, loading screen, game screen; naval academy, museum. | touching the menus before a mission. |
| `settings.md` | Settings file. | adding a persisted setting. |
| `accessibility.md` | Accessibility: interface scale (HUD, menus) and the message log's text size. | changing how large the interface or its text is drawn. |
| `languages.md` | Text, speech and keyboard languages: what a set offers, defaults, which files switch, OpenSH's German table, fonts. | touching a per-language file or OpenSH's own strings. |
| `threads.md` | Threads. | touching the sim/render threads or their hand-off. |
| `loading.md` | Start-up and mission loading: what runs on which thread, load times. | changing what loads before a mission starts or how. |
| `rendering.md` | How the game feeds the renderer: models, sea, sky, weather, land, cameras. | connecting a sim value to something drawn. |
| `rendering-effects.md` | How the game feeds the renderer's effects: wakes, tracks, explosions, smoke, sinking ships, gunfire and air combat. | connecting a sim value to an effect. |
| `sea-floor-and-hazards.md` | Depths, sea floor from the world relief, the harbours' quays and piers for the simulation, hazards. | touching depth readings, the seabed or quay source or hazards in the game. |
| `controls.md` | Controls: keys and mouse. | adding or changing a key binding. |
| `controls-stations.md` | Controls: the console, the gun stations and the deck stations. | touching the console, the guns' controls or the deck stations. |
| `script.md` | Scripted orders (`--script`). | writing headless scripts. |
| `hud.md` | HUD: contact dialog, station HUD, interim text HUD, crew and damage screen. | touching in-game HUD wiring. |
| `event-camera.md` | Event camera, remote camera (weapon follow), replay camera status. | changing the event or remote camera. |
| `event-log.md` | Event log. | adding log messages. |
| `periscope-and-tdc.md` | Periscope and TDC stations. | changing aiming and firing in the game. |
| `maps.md` | Navigation map (F5), navigator, attack map (F6), map tools. | changing the maps. |
| `map-inks-and-tools.md` | The maps' inks and the plotting tools' digits by data set (profile `[MAP]`). | changing a map colour, the degree labels or the tools' digits. |
| `sound.md` | Sound in the game. | wiring game events to sounds. |
| `saving.md` | Saving and loading. | changing save/load in the game. |
| `replays.md` | Replays: recording the start and the orders, playback in the window, the headless check. | changing replays, the order stream, or anything that may break determinism. |
| `multiplayer.md` | Multiplayer: joining by address, the lobby, the battle's start, lockstep on orders, resync, chat, results, headless battles. | touching multiplayer, the sim thread's lockstep, or anything that may break determinism. |
| `patrols.md` | Campaign patrol, career patrols, debriefing. | changing a patrol's start, end or debriefing. |
| `debug-panel.md` | Debug panel of weather and time (`--debug`, Ctrl+F9). | testing the renderer, sensors or sound at a chosen weather or hour. |
| `debug.md` | Debug views of the units: labels in the 3D views, the unit list, the map reveal (career included); the debug aids together; the hot reload of changed data files. | watching what the AI units do, or touching `opensh_sim::debug_view`. |
| `memory.md` | Memory: how it is measured (`opensh-memtrack`), what each subsystem holds, the caps and budgets. | adding a cache, a GPU resource or anything that holds memory. |
| `mission-lifetime.md` | What lives for the whole window and what for one mission. | adding state that must (not) survive a mission. |
| `display-time.md` | Display time: the shown clock against the simulation clock. | touching interpolation, pause or time compression on screen. |
| `diagnostics.md` | Diagnostics: the performance overlay's log and what it records; crash and freeze reports, the emergency save. | reading the performance log or a crash report. |
| `performance-overlay.md` | Performance overlay. | measuring frame cost in the game. |
| `load-benchmark/` | The load benchmark (`--bench`, `tools/load_bench.py`): start-up, loads, saves, return to the menu; baseline, findings, proposals. | measuring or changing start-up, loading, saving or what the data costs to read. |
| `tests.md` | Game tests. | adding or running game tests. |
| `interiors.md` | Interiors in the game. | changing interior stations. |
| `data-profile.md` | Data profile (stock/OAE/GWX detection). | behaviour differs per data set. |
| `data-checker.md` | The data checker (`opensh-inspect check`): rules, levels, exit codes, the shipped sets' counts. | checking a data set or a mod, or adding a check rule. |
| `fixes.md` | Faults OpenSH fixes in every data set with no switch: the rule, the columns and the files of rows below. | fixing a fault, or checking whether OpenSH guards against one. |
| `fixes-crew-combat.md` | Fixed faults' rows, each with its sets and its test: crew and career, combat and sensors. | fixing such a fault (add its row). |
| `fixes-world-and-interface.md` | Fixed faults' rows: world and campaign, mission logic, presentation and sound, interface, data reading. | fixing such a fault (add its row). |
| `fixes-saves-multiplayer.md` | Fixed faults' rows: saves and robustness, multiplayer. | fixing such a fault (add its row). |
| `weapons-screen.md` | Weapons screen. | changing the weapons/loadout page. |
| `open-points.md` | Open points. | looking for unfinished game work. |
