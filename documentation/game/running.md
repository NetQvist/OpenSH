# Game: running

## Running

```
cd src
cargo run --release -p opensh -- --data ../assets/stock                  # window, main menu
cargo run --release -p opensh -- --data ../assets/stock --scenario slice # window, slice scenario
cargo run --release -p opensh -- --data ../assets/stock --mission <vpath.mis> --seed 3
cargo run --release -p opensh -- --data ../assets/stock --seconds 5 \
    --menu-script "click:4; click:1941; click:0x66000002"               # menus, then 5 s headless
cargo run --release -p opensh -- --data ../assets/stock --campaign --date 1941-06-01T12:00 --at 47.5N,5W
cargo run --release -p opensh -- --data ../assets/stock --replay <file.replay> --verify  # headless check
cargo run --release -p opensh -- --data ../assets/stock --seconds 60 \
    --script "t=0:telegraph full; t=5:periscope; t=30:fire 0" \
    --view periscope --look 45 --zoom --screenshot ../tools/local/game/shot.png
```

| Flag | Meaning |
|------|---------|
| `--data <dir>` (repeatable) | data roots, later overlay earlier; default `OPENSH_DATA` (with the `OPENSH_MODS` layers) |
| `--mod <dir>` (repeatable) | a mod layer over the data (a folder laid out like a root), later layers win (`opensh_app::data::open_layers`) |
| `--profile stock\|oae\|gwx` | the data set's profile (default `OPENSH_PROFILE`, else detected from the data); see "Data profile" |
| `--mission <vpath>` | a `.mis` file (window default: the main menu; headless default: the built-in slice scenario) |
| `--scenario slice\|escort\|air` | built-in scenario when no mission is given (headless default `slice`; `escort`: the slice with a hunting escort, `asw::slice_escort_scenario` (the data set's Flower-class corvette, `simulation/escorts/contacts-and-crews.md`); `air`: the slice with the data's longest-ranged depth-charge patrol aircraft 8 km north at 300 m flying south at 60 m/s, `session::air_scenario`) |
| `--menu` | window: start in the main menu (also the default without `--mission`, `--scenario`, `--campaign`) |
| `--menu-script "<steps>"` | headless: drive the menus first (see "Front end"); a launched mission then runs for `--seconds`/`--ticks` (alone: 0 ticks) |
| `--config <file>` | the user settings file (see "Settings file"); headless runs read one only when given |
| `--campaign`, `--date <YYYY-MM-DD[THH:MM]>`, `--at <lat>N\|S,<lon>E\|W`, `--boat <class>`, `--radius-km <km>` | campaign patrol (see "Campaign patrol"): start time (default 1941-06-01T12:00), position (default 47.5N,5W), boat class (default `SSTypeVIIC`), traffic radius (default 200 km) |
| `--debug` | window: allow the debug panel of weather and time (Ctrl+F9; `debug-panel.md`) and the units' debug views (Ctrl+F10 labels, Ctrl+Shift+F10 list, Ctrl+Shift+F9 map reveal; `debug.md`) |
| `--unit-labels compact\|detailed`, `--unit-list`, `--map-reveal [unit id]`, `--unit-range-km <km>` | headless: draw the units' debug labels, the unit list, the map reveal (with an id: the mouse on that unit) in the screenshot; range default 20 km (`debug.md`) |
| `--markers` | show the debug marker poles over torpedoes and dived boats (window: Shift+F12) |
| `--perf-overlay` | show the performance overlay (window: Ctrl+Shift+F12 toggles it; headless: drawn over the `--screenshot` after 30 timed frames of it); see "Performance overlay" |
| `--bench "<steps>"` | window: the load benchmark, steps separated by `\|` (`launch:<menu script>`, `play:<n>`, `idle:<n>`, `save:<name>`, `menu`, `load:<name>`, `mem`, `exit`); `bench-…` lines on stdout (`load-benchmark/README.md`) |
| `--perf-log <file.csv>` | window: write one CSV row of timings per frame (a path outside the repository); see "Performance overlay" |
| `--crew` | headless: open the crew and damage screen (F7) for the screenshot |
| `--spotting <kind>[:hover\|:ticked]` | headless: show the contact dialog (warship, merchant, submarine, aircraft) in the screenshot, with the pointer on its first line or its tick box ticked |
| `--seed N` | simulation seed (default 1; also seeds the waves) |
| `--host [PORT]`, `--mp-mission <name>`, `--mp-generated`, `--mp-players N`, `--mp-name <name>` | headless multiplayer (`multiplayer.md`): host a battle on PORT (default 47624) with the multiplayer mission's folder name (default: a generated battle with `--seed`), wait for N players (host included, default 2), run `--seconds` and print the end state's hashes |
| `--join <address[:port]>` | headless multiplayer: join the battle hosted there, follow it for `--seconds` and print the end state's hashes |
| `--port N` | window: the port the multiplayer Create game listens on (default 47624, *our choice*) |
| `--replay <file>` | play a replay back (`replays.md`): in the window, with free cameras and time compression, no orders taken; with `--verify` headless at full speed, printing `match` or the tick of the first difference (exit code 1) |
| `--import-career <folder>` | import a career saved in the stock data set's format from a stock install's career folder into the careers folder next to the settings file, print the save and what was not carried over, and exit (`../campaign/career-import.md`) |
| `--record <file>` | headless: record the run as a replay into this file (window games record themselves only with the setting `[Replays] Record=1`, off by default; `replays.md`) |
| `--wind <m/s>` | override the mission's wind speed (sea state; a testing aid) |
| `--start-weather <weather>` | headless, start a fresh scenario at settled conditions using any preset or levels from `--weather-at`. Includes wind, mutually exclusive with `--wind`. Timed changes still follow their usual rates. |
| `--weather-at "<changes>"` | force weather changes on simulation time, `t=<s>:<weather>` separated by `;`; the weather a preset (`calm`, `clear`, `partly`, `overcast`, `fog`, `rain`, `storm`) or `fog,clouds,precip,wind[,heading]`; the conditions still follow at their rates (`simulation/sensors-light-weather.md` "Weather"; a testing aid) |
| `--flash-age <s>` | headless screenshot: show the lightning schedule's next flash in front of the camera this many seconds into it (a storm only; `rendering/storm.md`; a testing aid) |
| `--compression N` | starting time compression (window) |
| `--ticks N` / `--seconds S` | headless: simulate this long without a window, print the state dump |
| `--script "<orders>"` | scripted orders (headless and window), see below |
| `--scenario-file <file.scn>` | a run and its checks from one text file ("Scenario files"); flags on the command line win over the file, a `--script` is appended to its entries |
| `--screenshot <png\|jpg>` | headless: render the final state with the HUD (alone: at tick 0) |
| `--dump <file>` | write the state dump to a file instead of stdout |
| `--dump-every S` | headless: also write the dump every S simulated seconds (a time series) |
| `--dump-format text\|json` | the dump's format: `text` (default) or `json` (one JSON object per sample, JSON Lines) |
| `--debrief <image>` | end the mission after the run, print its debriefing and render the debriefing page (missions with a script; "Debriefing") |
| `--view external\|bridge\|periscope\|remote`, `--look <deg>`, `--look-pitch <deg>`, `--zoom` | start camera (`remote`: the remote camera on the newest of the player's weapons in flight, `game/event-camera.md`); `--look` is relative to the bow, `--look-pitch` the first-person view's elevation (+ up) |
| `--station <name>` | start station of the station HUD (overrides `--view`; with neither, a windowed mission with the station HUD starts in the command room): `command-room`, `command-free` (the command room's free camera, Shift+F2, at its start; also `command-aft`), `attack-periscope`, `obs-periscope`, `bridge`, `uzo`, `binoculars`, `nav-map`, `attack-map`, `crew`, `orders`, `captains-log`, `radio-messages`, `radio-room`, `deck-gun`, `flak-gun`, `free-camera` |
| `--overlay-hud` | the interim text HUD instead of the station HUD and its pages (a debugging aid) |
| `--yaw`, `--pitch`, `--distance`, `--focus <unit id>` | external camera |
| `--width`, `--height`, `--backend`, `--msaa`, `--exit-after-frames`, `--show-controls` | as in the viewer; given on the command line, the size wins over the settings file's `[Video] Resolution` (`game/settings.md`) |
| `--no-land` | no terrain and no harbours (open sea everywhere; a testing aid) |
| `--start-hour <h>` | start the mission at this hour (UTC, 0–23; headless and window; a testing aid for night scenes and profiling) |
| `--star-shell <bearing>,<range>` | headless: a star shell fired over the boat at the start, at a true bearing (degrees) and range (m) from it (a testing aid for the night effects) |
| `--searchlight <unit>` | headless: give that ship a searchlight at the start; it burns by the simulation's rule (dark, a held contact within reach; a testing aid for its look) |
| `--time-frames N` | headless, with `--screenshot`: render N more frames and print the mean frame time (with readback) with the land and without it |
| `--audio device\|null\|off\|offline:<file.wav>` | sound output: the device (window default), the null output (quiet mode's: the mixer runs in real time, nothing is heard), none (headless default), or headless: the run's sound rendered at simulation pace into a WAV file (48 kHz stereo, never into a data root); headless runs never open a device |
| `--quiet` | quiet mode, as `OPENSH_QUIET=1` (see "Quiet mode") |
| `--mute`, `--volume`, `--sfx-volume`, `--ambience-volume`, `--speech-volume`, `--music-volume` | master off; master, effects, ambience, voice and music volumes 0..1 (default 1; in a window the settings file's, the flags given on top) |

## Quiet mode

For automated runs (agents, `tools/` scripts): `OPENSH_QUIET=1` (any value but empty, `0`,
`false`, `no`, `off`; `opensh_core::quiet`) or `--quiet` on the game, the viewer
(`opensh-viewer`) and the window examples (`opensh-ui --example frontend`, and
`opensh-audio --example play` for its sound).

- The window is created invisible and unfocused (`with_visible(false)`, `with_active(false)`):
  it never comes to the front. It still has its swap chain and presents every frame (Vulkan
  on Windows presents to an invisible window; vertical sync still paces it), so the frame
  path, the frame cap and the perf log are those of a visible window. An invisible window
  gets no redraw events (Windows sends it no paint message), so in quiet mode the frames
  are drawn from the event loop's idle step instead (`about_to_wait`).
- Never full screen (the settings' full screen and the Graphics page's switch are ignored),
  and the viewer never grabs or hides the cursor.
- Sound goes to the null output: the mixer runs in real time on the game thread and its
  output is discarded, so the sound code paths and their costs are exercised; no sound
  device is opened (logged: `audio output: null (quiet mode; no sound device opened)`). An
  explicit `--audio off` or `--audio offline:...` still wins.
- Headless runs (`--seconds`, `--ticks`, `--screenshot`, `--menu-script`, `--debrief`)
  never open a window or a sound device, quiet or not.
- There is no hidden desktop: putting the window on a separate desktop would need raw
  platform calls (`unsafe`), which only `opensh-memtrack` may contain.

Agents run headless by default and set `OPENSH_QUIET=1` for any windowed run; the game is
launched visibly only when asked (`instructions/test-runs.md`).

The state dump (stdout; logs go to stderr) lists the tick and the mission clock (`UTC`, or a mission file's zone such as `UTC-1`), every unit
(position, heading, speed in knots, reference-point depth, integrity), the player's helm
(with keel depth) and tubes, contacts and the event log, one item per line with fixed
formatting, so runs can be compared as text.

After the plain lines the dump carries the AI's inner state (`opensh_sim::inspect`, formatted by
`opensh::dump`), one item per line: `ai <id> <kind> ...`, the kind being the AI's role (`Escort`, `HeavyWarship`, `Merchant`,
`Submarine`, `Aircraft`, `Shore`, `None`) and a sunk unit's line ending in `sunk` (else: hunt mode, target, datum error
in metres, plan and fix ages, sonar on/off with its last reading strength/threshold, hydrophone
fix age, attacks, goal, alert, damage, `label="..."` as the debug view shows it), `gun <id> m<n>
<name> target= fired= rounds= ready|reloading|empty out_of_action=`, `contacts <id>
<target>:eye(Ns),hydro(Ns),sonar(Ns),radar ...`, `torpedo`, `shells <id> in_flight=` and
`depth_charge`. With `--dump-every` each sample is a full dump (text samples separated by a blank
line) and the last tick is always sampled; with `--dump-format json` each sample is one line with
`units`, `player`, `contacts`, `events` and `inspect` (the report). Reading the state changes
nothing in the run.

## Scenario files

`--scenario-file <file.scn>` reads a headless run from a text file, one item per line (`#`
starts a comment at the start of a line or after a space):

| Line | Meaning |
|------|---------|
| `data stock\|oae\|gwx\|<path>` | a data root, as `--data`: the words are `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX`; repeat the line for layers |
| `mission <vpath>` or `scenario <name>` | what runs, as `--mission` / `--scenario` |
| `seconds <n>`, `seed <n>`, `dump-every <s>` | as the flags (`seconds` is required here or on the command line) |
| anything else | a script entry in the `--script` syntax, including `expect` checks (`script.md`, "Checks") |

A flag on the command line replaces the file's setting of the same name (`--mission` or
`--scenario` replaces both of the file's); `--script` entries are added to the file's. A file
that does not parse stops the start with exit code 2. Exit codes of a headless run: 0 all
checks held (or there were none), 1 a check failed or the run failed. Examples:
`tools/scenarios/` (`tools/README.md`).
