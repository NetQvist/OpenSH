# The game executable (`opensh`)

`crates/opensh` plays the vertical slice (`simulation.md`): the player's boat and a merchant
from the built-in slice scenario or a single mission, in a window or headless. Started
without a mission it opens the original's menus (see "Front end"). Threads:
ADR 0010; simulation contract: ADR 0016; maths: ADR 0013. The crate is a thin `main.rs`
over a library (`src/lib.rs`), so the logic can be unit-tested and used by integration tests.

## Running

```
cd src
cargo run --release -p opensh -- --data ../assets/stock                  # window, main menu
cargo run --release -p opensh -- --data ../assets/stock --scenario slice # window, slice scenario
cargo run --release -p opensh -- --data ../assets/stock --mission <vpath.mis> --seed 3
cargo run --release -p opensh -- --data ../assets/stock --seconds 5 \
    --menu-script "click:4; click:1941; click:0x66000002"               # menus, then 5 s headless
cargo run --release -p opensh -- --data ../assets/stock --campaign --date 1941-06-01T12:00 --at 47.5N,5W
cargo run --release -p opensh -- --data ../assets/stock --seconds 60 \
    --script "t=0:telegraph full; t=5:periscope; t=30:fire 0" \
    --view periscope --look 45 --zoom --screenshot ../tools/local/game/shot.png
```

| Flag | Meaning |
|------|---------|
| `--data <dir>` (repeatable) | data roots, later overlay earlier; default `OPENSH_DATA` (with the `OPENSH_MODS` layers) |
| `--mod <dir>` (repeatable) | a mod layer over the data (a folder laid out like a root), later layers win (ADR 0019, `opensh_app::data::open_layers`) |
| `--profile stock\|oae\|gwx` | the data set's profile (default `OPENSH_PROFILE`, else detected from the data); see "Data profile" |
| `--mission <vpath>` | a `.mis` file (window default: the main menu; headless default: the built-in slice scenario) |
| `--scenario slice\|escort\|air` | built-in scenario when no mission is given (headless default `slice`; `escort`: the slice with a hunting escort, `asw::slice_escort_scenario` (the data set's Flower-class corvette, `simulation.md`); `air`: the slice with the data's longest-ranged depth-charge patrol aircraft 8 km north at 300 m flying south at 60 m/s, `session::air_scenario`) |
| `--menu` | window: start in the main menu (also the default without `--mission`, `--scenario`, `--campaign`) |
| `--menu-script "<steps>"` | headless: drive the menus first (see "Front end"); a launched mission then runs for `--seconds`/`--ticks` (alone: 0 ticks) |
| `--config <file>` | the user settings file (see "Settings file"); headless runs read one only when given |
| `--campaign`, `--date <YYYY-MM-DD[THH:MM]>`, `--at <lat>N\|S,<lon>E\|W`, `--boat <class>`, `--radius-km <km>` | campaign patrol (see "Campaign patrol"): start time (default 1941-06-01T12:00), position (default 47.5N,5W), boat class (default `SSTypeVIIC`), traffic radius (default 200 km) |
| `--markers` | show the debug marker poles over torpedoes and dived boats (window: Shift+F12) |
| `--perf-overlay` | show the performance overlay (window: Ctrl+Shift+F12 toggles it; headless: drawn over the `--screenshot` after 30 timed frames of it); see "Performance overlay" |
| `--perf-log <file.csv>` | window: write one CSV row of timings per frame (a path outside the repository); see "Performance overlay" |
| `--crew` | headless: open the crew and damage screen (F7) for the screenshot |
| `--spotting <kind>[:hover\|:ticked]` | headless: show the contact dialog (warship, merchant, submarine, aircraft) in the screenshot, with the pointer on its first line or its tick box ticked |
| `--seed N` | simulation seed (default 1; also seeds the waves) |
| `--wind <m/s>` | override the mission's wind speed (sea state; a testing aid) |
| `--weather-at "<changes>"` | force weather changes on simulation time, `t=<s>:<weather>` separated by `;`; the weather a preset (`calm`, `clear`, `partly`, `overcast`, `fog`, `rain`, `storm`) or `fog,clouds,precip,wind[,heading]`; the conditions still follow at their rates (`simulation.md` "Weather"; a testing aid) |
| `--compression N` | starting time compression (window) |
| `--ticks N` / `--seconds S` | headless: simulate this long without a window, print the state dump |
| `--script "<orders>"` | scripted orders (headless and window), see below |
| `--screenshot <png\|jpg>` | headless: render the final state with the HUD (alone: at tick 0) |
| `--dump <file>` | write the state dump to a file instead of stdout |
| `--debrief <image>` | end the mission after the run, print its debriefing and render the debriefing page (missions with a script; "Debriefing") |
| `--view external\|bridge\|periscope`, `--look <deg>`, `--zoom` | start camera; `--look` is relative to the bow |
| `--station <name>` | start station of the original HUD (overrides `--view`): `command-room`, `command-aft` (the command room's second spot, Shift+F2), `attack-periscope`, `obs-periscope`, `bridge`, `uzo`, `binoculars`, `nav-map`, `attack-map`, `crew`, `orders`, `captains-log`, `radio-messages`, `radio-room`, `deck-gun`, `flak-gun`, `free-camera` |
| `--overlay-hud` | the interim text HUD instead of the original's HUD and station pages (a debugging aid) |
| `--yaw`, `--pitch`, `--distance`, `--focus <unit id>` | external camera |
| `--width`, `--height`, `--backend`, `--msaa`, `--exit-after-frames`, `--show-controls` | as in the viewer |
| `--no-land` | no terrain and no harbours (open sea everywhere; a testing aid) |
| `--time-frames N` | headless, with `--screenshot`: render N more frames and print the mean frame time (with readback) with the land and without it |
| `--audio device\|off\|offline:<file.wav>` | sound output: the device (window default), none (headless default), or headless: the run's sound rendered at simulation pace into a WAV file (48 kHz stereo, never into a data root) |
| `--mute`, `--volume`, `--sfx-volume`, `--ambience-volume`, `--speech-volume`, `--music-volume` | master off; master, effects, ambience, voice and music volumes 0..1 (default 1; in a window the settings file's, the flags given on top) |

The state dump (stdout; logs go to stderr) lists the tick and UTC time, every unit
(position, heading, speed in knots, reference-point depth, integrity), the player's helm
(with keel depth) and tubes, contacts and the event log, one item per line with fixed
formatting, so runs can be compared as text.

## Front end

Window mode has three screens (`window.rs`, `Shell`): the menus, the loading screen and the
game, all on one renderer and one sound output.

- **Menus** (`menu.rs`, `FrontEnd`): the original's pages through `opensh_ui::screens`
  (`documentation/ui.md`, "Screens and the front end"): a `ScreenStack` rooted at
  `MainMenu`, its draw list set with `GpuUi::set_over` (opaque black under it) over
  `ui2d::blank_frame()`. Window input goes in as `Input`s (pointer, wheel, Escape, Enter,
  Backspace, text); the menu ticker runs on `Input::Tick`. The menu data: settings from
  the settings file, realism presets and weights of the data (`GameplaySettings.cfg` via
  `opensh_sim::realism`), the single missions of the text language.
- **Music**: the menu track is the sound table's `Menu.Music.Track1` (a ` LOOP` file of
  `data/Sound/Music`, `notes/formats/music-cfg.md`), played looping through
  `MusicPlayer::play_file` when a menu opens and through the loading screen; the
  situation music takes over in the game by the config's timing. Game sounds stop while a
  menu shows (`GameAudio::enter_menu`, `update_menu`). Playing a file (the menu track)
  forgets the situation asked for (`MusicPlayer::play_file`), so a mission's battle music
  never comes back over the menu, and the menu track plays at full volume even when the
  game was left above the music's compression limit.
- **Leaving a mission** (Exit To Menu on the debriefing, the boat-lost debriefing's
  exit, a new mission started from the menu, the career patrol's end): the whole mission
  goes (`Shell::leave_game`; `documentation/architecture.md`, "Mission lifetime"): the
  simulation thread is stopped and joined, the event log, radio, maps, effects, fires,
  debris, crews, station, camera and time compression go with the game; the HUD is kept
  loaded with its state reset; the sound stops every mission sound and returns to the
  menu track (`GameAudio::stop_mission`). The next mission starts as from a fresh
  program start: compression ×1, the command room, its own music (Begin).
- **Actions**: `StartMission(MissionLaunch)` ends a running mission and loads the chosen
  one: the mission file with the launch's realism switches (`SimState::set_realism`;
  the boat list's configuration year is logged, not applied: the simulation fits the boat
  for the mission year). `ResumeGame` (GO TO GAME) returns to the paused mission.
  `SettingsChanged` applies the sound volumes (General → master, Music → music, FX →
  effects and ambience, Speech → speech, music off → 0), full screen (borderless) and the
  menu text language (strings and mission list reload), and saves the settings file;
  realism applies at the next start. `Quit` (EXIT GAME, confirmed) closes the window.
- **Escape in the game** (when no station, map, manual or help uses it) pauses the
  simulation and opens the main menu with GO TO GAME; GO TO GAME resumes (time runs
  again unless it was paused before); SINGLE MISSION starts another mission; EXIT quits.
- **Loading screen** (`loading.rs`): the layout has no loading page. The picture is the
  mission folder's `Media.cfg` `[Loading] Map=` (stock: `SingleMissions.tga` for every
  single mission; `notes/formats/cfg.md`) in `data/Menu/Loading/`, placed like a stock
  screen page (4:3, centred, sides extended). The pictures carry the empty progress
  bar frame at a place that differs per data set (stock bottom left, OAE middle left, GWX
  shorter at the bottom); OpenSH detects the frame in the picture's pixels (cached per
  picture, the stock position as fallback) and fills its inside dark red from the left (the loading
  screens observed in the owner's screenshots of the original, 2026-12-11,
  `notes/observed/loading-screens.md`). Their one-bit alpha is clear everywhere,
  so the picture is drawn opaque. Progress: 20 % when the mission file is read (on a
  worker thread), the rest by unit models loaded (one at a time, about 40 ms of loading
  per frame, so the window stays responsive). The simulation thread starts paused and
  runs once everything is loaded. A load error returns to the menu (logged).
- **Direct starts** (`--mission`, `--scenario`, `--campaign`) read the scenario before the
  window opens, then show the same loading screen for the models; Escape opens the menu.

`--menu-script` steps, separated by `;`: `click:<target>` (target: a decimal menu string
id, e.g. `4` = SINGLE MISSION; `0x…` an item id; else an item name), `row:<target>:<n>`
(visible row `n` of a list), `answer:<n>` / `yes` / `no` (the message box), `key:escape|
enter|backspace`, `text:<characters>` (typed into the edit box clicked before), `tick:<seconds>`, `shot:<file>` (renders what the front end shows on
the GPU, also the loading screen after a launch) and `progress:<0..1>` (sets the loading
bar, for screenshots). `menu::START_FIRST_MISSION` = `click:4; click:1941;
click:0x66000002` starts the first single mission (stock: Barham, 29 % realism);
`menu::START_ACADEMY` = `click:2; click:1350; click:4010` the first academy course
(Navigation, training); `menu::START_CAREER` = `click:3; click:212; click:0x3000001;
click:4010; click:Mission; click:4010` a new career with the first year and flotilla
(CAREER, Accept on the profiles page, NEW CAREER, Start, the office's wall map, Start on
the orders; stock: September 1939, Type IIA from Wilhelmshaven). A script's launch is a `menu::Launch`: `Mission` (a mission
file, as single missions and the academy) or `Career` (a campaign patrol, below).

- **Naval academy** (`opensh-ui` `screens/academy.rs`, `ui.md`): the five courses start
  the course's mission from `data/NavalAcademy/<course>/<language>/` like a single
  mission (the player's realism, the mission's boat), as Training or Exam
  (`MissionLaunch::exam` = the course). When an exam ends (Exit To Menu on the
  debriefing, after the boat's loss too) `modes::record_exam` scores it from the
  `Debriefing`: the completed objectives' `RenownAwarded` plus each of the player's kills'
  class `RenownAwarded` (`Debriefing::kill_awards`) times the `[RENOWN]` side multiplier;
  the grade comes from the course's four `Basic.cfg` `[NAVAL_ACADEMY]` levels (strings
  1411..1414): below level 0 Not satisfactory, level 0 the pass mark (Satisfactory, from
  OAE's torpedo course message "the minimum required to pass"), levels 1–2 Average
  (*ours*), level 3 Excellent (`notes/content/rules-career.md`); a lost boat fails (*ours*);
  the profile's best result per course is kept in the settings file (`[Academy]`
  `<profile>=<grade:score per course>`) and shown on the certificate and the course page.
  Every course passed (Satisfactory or better): a new career starts with `[PLAYER_RENOWN]
  AcademyBonus` more renown (1000 in all sets; `campaign.md`). Evidence and open points:
  `notes/content/rules-career.md`, "[NAVAL_ACADEMY]".
- **Museum** (`screens/museum.rs`, `modes::MuseumView`, `museum_world.rs`, `ui.md`): the
  data's units by country, category, class and year with their museum text; the game
  draws the chosen model under the page's open top (`Capture mouse` area) in the live
  scene of the data's museum mission (`data/Museum/Museum.mis`, as in the original; the
  owner, 2026-12-13): its date, time and weather, its sea and sky, its units moving
  (stepped on the render thread). The model sits at the scene's origin, a ship or boat
  riding the waves, an aircraft 20 m over its own size above them (*ours*). An orbit
  camera aimed into the area turns slowly (0.15 rad/s, *ours*) until the player drags it
  (left button) or zooms (wheel, 0.3–3× the framing distance); the model carries the
  equipment of the chosen year (1 July, inside the class's dates). The mission (its unit
  catalogue: 1 s stock, 5–8 s in the mods) and the models load on threads of their own;
  until the scene arrives the model shows on a plain background, and the scene's unit
  models then load one per frame; no smoke, wakes or crew yet.
  Headless stills: `--menu-script "click:6; row:0x0C00000A:6; shot:<file>"` (the
  `shot:` step draws the museum's model, `modes::Modes::front_image`).
- **Career** (`screens/career.rs`, `menu.rs` `career_patrol`; flow observed by an agent playing the
  original stock game (2026-12-12), `notes/observed/career.md`): CAREER → PROFILES (the profiles list, Delete profile, a new
  name, Accept; the profile names are kept in the settings file) → NEW CAREER → year and
  flotilla (`data/Cfg/Flotilla.cfg`) → Start → the office of the new career (captain =
  the profile's name) → the wall map → the patrol orders page (the first grid drawn from
  the pool's first row) → Start loads the campaign (as `--campaign`) with a `PatrolStart`:
  the 1st of the entry's month at 08:00 (ours; the starts observed in that play were at about 11:34 and 13:46),
  **in harbour**: at the base's naval base unit of the campaign's land layer
  (`CareerData::berth`, `menu::start_point`; observed in that play: the boat lies at a quay in
  Wilhelmshaven), stopped, with its heading (else the base's departure point and heading),
  its boat class, the campaign radius 200 km (*our choice*). The loading picture is `data/Menu/Loading/Map.tga`
  when present. A new career is saved at once; the patrol then runs as a career patrol
  (below). After the patrol the front end shows the patrol report and the office.
- **Career office** (`screens/career.rs`): CONTINUE (shown only when a save has next
  orders) opens the newest such save, SAVED CAREER lists the saves (Load Save, Delete
  Save). In the office the wall map opens the next patrol's orders page, the desk the logs
  (the patrol history; transfer, awards, personal files, aces and career history as
  stubs), the radio the sound and video settings, the door the main menu; the U-boat and
  barracks pages are stubs. Saves live in
  `careers/` next to the settings file (`OPENSH_CONFIG`, else `%APPDATA%\OpenSH`), never
  in the data; scripted runs without `OPENSH_CONFIG` use no careers folder.

## Settings file

`config.rs`: what the options pages edit (languages, video, sound, realism switches,
profile), as a small INI file written by the game, never in a data root or the original
install. Location, first match: `--config <file>`, `OPENSH_CONFIG` (a file path),
`%APPDATA%\OpenSH\settings.ini` (Windows), `$XDG_CONFIG_HOME/opensh/settings.ini`,
`$HOME/.config/opensh/settings.ini`. Sections `[Languages]` (`Text`, `Voice`, `Keyboard`:
`en`/`de`/`fr`; without a `Voice` entry the data profile's `[LANGUAGES] DefaultVoice`: German on
OAE (German speech only) and GWX, English on stock), `[Video]` (`EventCamera`, `FullScreen`, `VSync`, `HighTextures` 0/1,
`ParticleDensity` 0..100: `VSync` and `ParticleDensity` apply at once, `FullScreen` too; `HighTextures` has no hook yet, and the window size is `--width`/`--height`), `[Sound]` (`Music` 0/1, `General`, `MusicVolume`, `Effects`,
`Speech` 0..1), `[Realism]` (the 17 `GameplaySettings.cfg` keys, 0/1), `[Profile]`
(`Rank`, `Name`, `Names`: the profiles list, `|`-separated; default one profile "Player",
observed by an agent playing the original stock game, 2026-12-12, `notes/observed/career.md`;
an empty `Name` keeps it), `[Spotting]` (the contact dialog's default answers set
with "Set as default action": `Warship`, `Merchant`, `Submarine`, `Aircraft`, `GroundUnit` =
`Engage`/`Maintain`/`Dive`; a missing key asks; written only when one is set; the
in-game options' "Reset default action" clears them all). Missing or malformed values keep the defaults: the menus' values in the owner's screenshots of the original (2026-12-11, `notes/observed/front-end-menus.md`),
the data's Normal realism, and a window rather than full screen (ours). Window mode reads
it at start and writes it on every `SettingsChanged`; headless runs read it only with
`--config` (and never write it).

## Threads (ADR 0010)

- **Simulation thread** (`sim_thread.rs`) owns the `SimState`. It computes the ticks due
  from the wall time since an anchor (20 Hz × compression; re-anchored on every compression
  or pause change, so ticks never drift), runs them in batches of at most 2048 ticks, and
  publishes an `Arc<Snapshot>` plus the batch's events, the compression and the achieved
  rate. If it falls behind by more than one batch the backlog is dropped and the HUD shows
  the lower achieved rate ("running x…") instead of stalling (ADR 0010, "budget, not
  breakage"). Between batches it sleeps on the order channel (at least 4 ms, which caps
  the publish rate at high compression), so an order applies at the next tick.
- **Main thread** (`window.rs`): winit events, input → `Order`s over the channel, drains
  the published snapshots each frame and renders. Orders given while paused apply when
  time runs again.
- **Interpolation** (`interp.rs`): a display clock gives the simulation time shown each
  frame; poses are interpolated (positions linearly in `f64`, angles the short way round)
  between the two held snapshots around it. The clock advances by the frame's wall time ×
  the published rate (`effective`; 0 paused), 10 % faster or up to 50 % slower to stay a
  delay behind the snapshots' timeline (the upper envelope of `tick time − rate × arrival`,
  since snapshots can arrive late but never early): one mean publish interval plus the
  worst recent lateness (decaying over 30 s), at most 0.3 s. It never goes back or steps
  (except forward after a 0.5 s stall, or a new state), never passes the newest snapshot
  (no extrapolation). Poses, the sea, effects, propellers and sound all use it
  (`documentation/architecture.md`, "Display time").
- **Headless** runs (`headless.rs`, `session.rs`) step the same `opensh_sim::step` directly
  on the calling thread: deterministic for a given seed and script.

Time compression levels: ×1, 2, 4, 8, 16, 32, 64, 128, 256, 512, 1024 (the original's range,
`notes/manual/player-interface.md`). As in the original, values above ×32 can be set only
while the navigation map (F5) is open; leaving it drops a higher compression to ×32 (window
mode, `window.rs`). The ×32 and ×1024 limits are the data set's `3DRender` and `Maximum`
where it has them ("Data profile").

**Event-driven slow-down** (ADR 0010): the simulation decides, the game applies. Each tick
can end with `SimEventKind::Attention` events (enemy contact, damage, explosions or torpedo
launches nearby, the player's torpedo hitting, a sinking, a depth order reached; reasons and
limits in `simulation.md`, "Attention"), each with the highest compression it allows. The
simulation thread checks every tick of a batch with the data set's limits
(`profile::CompressionLimits::limit`: the data's `EnemyDetected`, `AirEnemyDetected` and
`CriticalDamage` for those situations, else the simulation's own); when the limit is below the current compression it drops to it at once, ends the batch and publishes
(the HUD and the window take the new compression from the publication). Raising it again is
the player's choice. Headless runs have no compression, so nothing changes there.
Attention events are not written to the event log (the matching report, e.g. the sighting,
already is).

## Rendering

- **Models** (`world.rs`): each distinct unit model (`UnitView::model`) is assembled once with
  `opensh_assets::load_unit` (equipment for the mission date) and uploaded; every live
  unit is one set of instances at its pose. A unit whose model fails to load is drawn as a
  magenta box. Sunk units keep being drawn at the pose the simulation gives them (they go
  under).
- **Weapon models** (`world/weapons.rs`, `notes/content/weapon-models.md`): a running
  torpedo is its class's root node of the torpedo library (`UnitView::model`, the root
  whose designation is `UnitView::class`), cut out with its origin at the root, at the
  torpedo's pose (heading, pitch); its two screws (`…_propeller01`/`02`) counter-rotate
  about the body's axis (model Z through the model's bounds centre across: the screw
  nodes' origins lie off the shaft) at speed in knots × 34 rpm (*guess*, about 1,500 rpm
  at 44 kn). Charges and stores outside the unit table (`world::weapon_poses`: the
  snapshot's `depth_charges`, the combat view's falling stores) are drawn with the library
  root of their name (`DepthChargeView::name`, `StoreView::name`): hedgehog bombs and
  aircraft bombs and depth charges nose (model −Z) along their velocity; a depth charge
  whose root has no geometry (every set's) as the drum the stern rack rolls off (the
  `DCRack_BarrelFall` node, its origin at its centre) in the rack's attitude. Models load
  on first sight (`World::prepare`, `World::prepare_weapons`); a load failure is logged
  once and leaves the placeholder: a 7 m grey box for a torpedo, a small dark box for a
  drum, the combat pass's streak for a bomb (`CombatInput::modelled` says which stores
  the world draws).
- **Debug markers** (`world.rs`, off by default; Shift+F12 or `--markers`): an orange pole
  (0.6 m × 5 m) over a running torpedo and a yellow pole (1.5 m × 10 m) over a live
  submarine deeper than 4 m, standing on the waves. They are a testing aid only: what the
  player sees of a torpedo is its bubble track, of a dived boat its periscope feather
  (Effects). Dragging the external camera below the surface shows the units themselves,
  against the underside of the sea drawn as flat dark water (no underwater rendering yet).
  Depth charges sinking are drawn with their models (above).
- **Propellers** (`world.rs`, `propeller_axes`, `PropellerPhases`): the drawn nodes whose
  name (trimmed, lower case, spaces as `_`) contains `propeller` (not the `aud_` sound
  anchors; a bracket node such as `sup_propeller…` that holds a propeller node is skipped)
  turn about their own shaft: through the node's origin (the hub; the node's geometry
  includes the shaft, so its bounds centre lies metres forward of the hub) along the
  node's Z axis (the stock shafts are toed out about 3°, ships' nodes point the other
  way: the axis is taken pointing aft). Angle += rpm/60 · 2π · seconds of simulation time
  shown, rpm = speed through the water in knots × 28 for submarines, × 8 for ships
  (*guesses*; the data gives no shaft rpm), sign from ahead/astern, and a port screw (name
  ending `_l`, also `PROPELLER L`) turns the other way. `tests/it/real_propellers.rs` checks
  hubs, axes and radii of the stock models. Torpedo screws: see Weapon models.
- **Hulls in the water** (`EffectsTracker` → `Renderer::set_hull_water`, `rendering.md`
  "Hulls in the water"): every live ship and every boat less than 15 m down deforms the
  sea round it; the tracker smooths each boat's vertical speed and times its deck (0.3 ×
  beam above the reference point, *our choice*) crossing the sea level, so surfacing and
  diving show water draining off or closing over the hull.
- **Propeller wash** (`World::screws` → `Renderer::set_screws`, `rendering.md`): every
  turning screw of a live ship or boat within 1.5 km of the camera's origin (not of a ship
  broken in two): hub and thrust axis in the render frame, radius from the node, the
  unit's velocity, signed rpm as above and a load of 0.3, raised towards 1 by
  acceleration (0.15 m/s² = 1) and falling back over about 4 s (*our choices*). The phase is per unit
  and integrated over the shown time, so it stops when paused and speeds up with time
  compression. Aircraft: nodes named `…helix…` turn at 22 turns per second (*guess*) while
  the aircraft is alive (port engines, `_L0…`, the other way); the data's drawn blur quads
  (`fake_helix…`) stay as they are, and each propeller also gets a renderer `PropDisc`
  (hub, shaft axis, radius from the node's bounds).
- **Effects** (`effects.rs`, renderer `effects` API, `rendering.md`): built every frame from
  the interpolated poses and the sim events (`EffectsTracker`, owned by the session):
  - wakes: a hull wake (bow wave, stern wake, Kelvin arms; scaled by speed and the unit's
    length and beam from the snapshot, else the model's bounds) for ships and for a boat
    as far as its hull pierces the sea (`piercing_span`: the casing, `0.3 beam` above the
    waterline from stem to stern, and the tower, 14 % of the length round the bridge watch
    up to 0.2 m under the watch's mount (the bulwark's top), posed with pitch and roll against the local
    wave height at 65 points): a diving boat's surface wake and its hull-water footprint
    cover only the part still out, their front retreating aft with the point where the
    casing goes under, the tower's alone once the deck is under
    (`a_diving_boats_wake_starts_where_its_hull_pierces_the_sea`); the wave height over a
    point is that of the displaced surface drawn there (the horizontal displacement
    inverted, as the renderer draws it), at the frame's shown time like the poses. The
    wake's width is the exposed part's breadth (the beam with the casing out, 0.4 beam with
    only the tower) times how far it stands out (full at 1 m), smoothed in time (rising
    over 1.5 s, falling over 3 s, per boat in the tracker), and its trail starts when the
    exposure began: a trough baring the tower at periscope depth gives a brief wash of
    the tower's size, never the whole hull's with its old trail lit up
    (`a_trough_baring_the_tower_gives_a_brief_tower_sized_wash`); with nothing out a
    submerged wake down to 25 m (fading with depth), none deeper; a periscope feather (a
    narrow hull wake 2 m long, 0.4 m wide) whose stem is 0.1 m behind the drawn scope head
    (`View::periscope_eye`; else the watch point under the head) while the head is above
    the surface and the hull is under, nothing ahead of the scope
    (`no_foam_ahead_of_the_periscope`); torpedo bubble tracks (steam
    torpedoes, class `G7a…`: visible; electric: 0.05, nearly invisible), all with trails
    sampled every 5 s of simulation time, and while the unit turns whenever its heading
    has changed by 6° (at most every 0.25 s, `TRAIL_TURN_STEP`: the renderer's trail curve
    keeps the arc of a hard turn or a torpedo's gyro turn), and kept 600 s (newest first,
    at most 128; with ages: the
    renderer derives each point's speed from them, so a speed change lags along the wake;
    each sample is
    moved from the unit's reference point to the wake's own point by the offset turned to
    the sample's heading; a unit that jumps more than 30 m beyond twice its speed since
    the last sample, or a sample from a later time, starts a new trail, so no foam band
    joins an old place to a new one; a stopped unit, a removed one or one no longer
    reported frees its trail; a spent torpedo's trail (hit, ran out, sank) stays as a
    bubble wake with speed 0 at its end point, fading from its oldest end, and is freed
    90 s after the end, `TORPEDO_TRAIL_LIFETIME`, *open value*); the wake foam pattern is the data's
    `Misc/foam01.tga` (`opensh_app::foam::apply`, once per data set, window and headless);
    effects particles stay on (the hull wash of surface hulls is particles);
  - hits: `TorpedoHit` → a big water column at the hit (strength 2.5) and two more 14 m
    fore and aft along the hull (1.5; the ship's last heading), plus a fire burst 3 m above
    (strength 1.0) *(fitted to the C2 hit observed by an agent playing the original stock
    game, 2026-12-12: a white column and a fire column over about a third of the hull)*; a
    ship lost within 10 s of its hit (a keel break) bursts again at the hit (strength 2.5)
    and three times more along the hull (14 m aft at 0.8 s, 11 m forward at 1.7 s, 4 m aft
    at 3.2 s; strengths 0.8, 0.6, 0.5; `BREAK_SECONDARIES`) *(our fit to the observation's
    shots 2–10 s after the impact: flash and smoke filled the binocular view, burning
    wreckage thrown out)*;
    `DepthChargeLaunched` → a small splash; `DepthChargeDetonated` (at the charge's
    depth: the simulation places it there, test `a_charge_goes_off_at_its_set_depth_after_sinking_there`)
    → `depth_charge_bursts`: at once an `UnderwaterBlast` at the charge itself, strength 0.5
    (a 290 lb amatol charge against the 280 kg torpedo warhead,
    `notes/history/convoy-escort-practice.md`): flash, gas bubble, rising bubbles, a lit
    patch on the sea over a shallow one; never a fireball. Then on the sea above it,
    lower and later the deeper: a white `Dome` (8 m × e^(−d/25 m) high, after
    0.1 s + d / 150 m/s, none below 90 m), a column above 40 m (6 + 34 × (1 − d/40 m)² m)
    or a boil down to 200 m (6 m → 1.2 m), both after 0.4 s + d / 12 m/s (the gas rising);
    nothing on the sea below 200 m (all *guesses* in the spirit of period films; test
    `a_depth_charge_bursts_at_its_depth_and_the_sea_answers_later`). Until 2026-12-13
    the column rose at the surface the moment the charge went off and nothing showed at
    its depth, so charges looked as if they burst on the surface. The data's own effect
    links of the charge (`splash`, `bubbles`, `water_explosion`, `under_explosion`,
    `above_explosion`, `notes/formats/sim.md`) are not read yet: no particle-generator
    reader;
  - bombs: `StoreHit` → an explosion burst (strength 0.25, *guess*);
  - smoke: funnel smoke for ships under way (density from speed, full at 7.7 m/s; from the
    model's funnel outlets, else 0.7 of the height at the centre). Ship fires are the
    sinking pass's (below);
  - burning oil on the sea (`UnitView::burning_oil`, `simulation.md` "Fires"): fire
    emitters (`SmokeKind::Fire`) at the sea surface, one per 15 m of the patch's radius, at
    most three (the centre and seeded points at 0.55 of the radius), each `0.6 × radius / n`
    wide (3–8 m; *our fit* to the observed fire on the water: one tall column) × √intensity
    (the flames shrink as it dies down), density the patch's intensity; drawn while the
    patch burns, after the ship has gone, about 4 min in all (`oil_fires`).
  Window: wind from the sea state; headless: the same, built at the final tick (the log
  line "effects: N wakes, N bursts, N smoke sources").
- **Sinking ships** (`sinking.rs`, renderer `set_ships`, `rendering.md` "Sinking ships"):
  `SinkTracker` (owned by the session and by the window's game) records the first damage
  (`Damaged`) and the loss (`Sunk`, or a unit seen dead in a snapshot) of every ship and
  submarine; every frame `ShipsInput` builds a `ShipVisual` for each damaged or sinking one:
  pose from the interpolated body, the hull box from the model bounds (draught from the
  model's bottom; freeboard 6 % of the length, 1–12 m, *guess*), velocity from heading and
  speed, `loss` from `UnitView::loss`, the times since loss and first damage, `break_z`
  where the model's hull halves meet, the fires from the simulation (`UnitView::fires`:
  zone position in model space, raised to the deck (the hull box's freeboard) when the zone
  lies under it, a hold or bunker burning out through the deck; size, intensity; oil fires
  make `oil` 1, else 0.3), a seed
  from the unit id. A wreck deeper than 100 m with no fire left is dropped. The model loader
  (`world.rs`) appends the ship's hidden fore/aft hull meshes (`opensh_app::sinking::
  load_halves`) to the importer and tags every node: whole hull, a half, or a part by its
  Z. Afloat, the halves stay hidden; broken (`ShipVisual::is_broken`), the whole hull hides,
  the halves are drawn at `half_poses`, every other part at `part_pose(z)`, and the
  propellers stop. Debris (`ShipVisual::debris`, 24 pieces per lost ship) uses the data's
  debris models (`opensh_app::sinking::debris_models`, uploaded at the first ship) lifted
  onto the waves. The data's smoke, flame and bubble sprites are set once
  (`opensh_app::sinking::data_sprites`). The headless log prints "ships: N damaged or
  sinking (N broken), N debris pieces".
- **Gunfire and air combat** (`combat.rs`, renderer `set_combat`, `rendering.md` "Gunfire
  and air combat"): the snapshot has no guns or aircraft state, so the sim thread (and the
  headless session) also publishes a `CombatView` (`Published::combat`, captured from the
  `SimState` with the batch): the player's gun stations (`guns::station_views`), deck
  clearing, shells in flight (shooter, origin, end, fire and impact times, calibre parsed
  from the gun's name, else 0.1 m surface / 0.02 m AA; one AA round in three a tracer),
  stores falling (`air.stores_in_air`), the aircraft views and every unit's gun mounts
  with their targets (`mount_targets`: the gun models train on them, `rendering.md` "Gun
  mounts"). `CombatTracker` turns events
  into timed effects: `GunFired` → muzzle flash aimed at the target; `ShellBurst` → splash
  or flak burst; `ShellHit` → hit flash; `AircraftDestroyed` → the aircraft trails smoke
  (also any aircraft below 60 % health); `AircraftCrashed` → crash splash. Each is kept for
  its renderer life constant (`FLASH_LIFE`, `SPLASH_LIFE`, `FLAK_LIFE`, `HIT_LIFE`,
  `CRASH_LIFE`); store sizes are *guesses* (bomb 1.4 × 0.3 m, depth charge 1.3 × 0.45 m).
  The headless log prints "combat: N flashes, N shells, …".
- **Star shells and hedgehogs** (`combat.rs`, through the same combat frame): each burning
  star shell (`CombatView::flares` from `asw.flares()`) is a muzzle flash kept at its first
  instant (bore 0.3 m: the light's size, *our choice*) and a small burning trail, hanging
  from about 350 m down to 50 m at 5 m/s as it burns out (*guess*); the sea and hulls
  round it get a warm ambient light, the simulation's illumination there × 0.12
  (`light_by_flares`, *tuned on screenshots*). A `HedgehogFired` salvo makes a ring of
  small splashes (bore 0.18 m) where its bombs went in, spread over 1.5 s; the bombs
  sinking (`DepthChargeView.contact`) are drawn by the world with their model, as
  1.2 × 0.18 m streaks (*historical*) only where it has none; the depth-charge drums by
  the world.
- **Frame**: the mission frame has the engine axes, so a pose becomes `translate(position −
  origin) · Ry(−heading) · Rx(pitch) · Rz(−roll)` (bow = −Z, ADR 0011). The subtraction is
  done in `f64` against the camera's origin (orbit target or eye) before converting to
  `f32` (ADR 0013).
- **Sea** (`sea.rs`): the renderer's ocean pass (`rendering.md`, "Ocean") fed with wave grids
  from `opensh-ocean` (`ocean.md`, ADR 0015).
  - Sea state: a fully developed wind sea, `U₁₀` = the mission's `WindSpeed` (m/s),
    direction from `WindHeading`. Whether that heading is where the wind comes from or goes
    to is not known (ADR 0015); we take it as the direction of travel, the wave model's
    convention (`wind_direction`), until an observation settles it. The built-in slice
    scenario sets no weather; the game gives it 5 m/s (the mission editor's default)
    blowing south (`sea::scenario_weather`) until the slice carries its own. `--wind`
    overrides the speed. Seed: the simulation's seed. The field is rebuilt
    (`WaveField::set_sea_state`, same random numbers) when the requested sea state changes;
    today the weather is fixed for a mission.
  - Time: the display clock's simulation time (`interp.rs`), so waves move at the time
    compression's rate.
  - Window: a worker thread (`SeaWorker`, thread "sea") runs `evaluate_into` with half the
    cores (1–8; the result does not depend on it). `SeaWorker::present` asks for grids
    ahead of the shown time (`SeaPacer`: 3 mean or 2.2 worst recent turnarounds ahead,
    request times at least a fifth of that apart) and each frame blends the two finished
    sets around the shown time (`blend_grids`, per texel, about 1 ms), so the sea is at the
    exact shown time every frame; only a worker later than the lead holds the nearest set.
    At most 8 sets are held; buffers are recycled. Before the first frame the window waits
    up to 5 s for the first grids. The viewer keeps `SeaWorker::update` (newest grids).
  - Headless: `sea::evaluate` synchronously at the exact final tick, so screenshots are
    deterministic.
  - Every frame `Renderer::set_ocean` gets the grids with `origin` = the render frame's
    mission-frame `(x, z)` origin in `f64` and `sea_level = −origin.y` (ADR 0013, 0014; the
    mission frame's `(x, z)` stand in for world coordinates). It is skipped when grids and
    origin are both unchanged.
  - Wave motion of units (`ride_waves`), cosmetic only: a surface unit's pose is raised by
    the mean wave height at its centre and 25 m ahead and astern, and pitched by the bow
    minus stern height over 50 m, fading out over the first 4 m of depth (not torpedoes, no
    roll). The bridge eye rides with it. The simulation does not know about the waves; true
    hull motion is the simulation's job later (ADR 0015, Deferred).
  - Cost (release, RTX 4090 desktop, 16 threads, default 3 × 256² cascades; window run
    600 frames): FFT 6.8 ms average on the worker thread, `set_ocean` (mips, foam quantile,
    upload) 1.9 ms per frame on the render thread. Headless: 40–120 ms for the field plus
    one evaluation.
- **Sun and sky** (`sky.rs`): `opensh_core::astro::sky_state` for the mission start plus
  the elapsed time at the mission origin's latitude/longitude, turned into
  `Lighting::daylight`; recomputed every 10 simulated seconds, with the night sky
  (`NightSky`: the moon's direction, the stars turned by the local sidereal time). Auto-exposure as the renderer
  sets it (headless frames snap, window frames adapt). The simulation computes its own
  sensor daylight from the same `sky_state` (`simulation.md`, "Daylight"): the game passes
  no light to it, the mission loader sets the clock.
- **Weather** (`sky.rs`, `MissionSky`; renderer: `rendering.md`, "Weather and night"): the
  mission's `Fog`, `Clouds`, `Precip` and wind through `Weather::from_mission`, with the
  sea region at the mission origin (`SeaRegions`) as the sea type and the mission month
  (snow in the Arctic outside summer). Fixed for the mission (the random weather changes are
  not simulated yet). Every frame `set_weather` gets the shown simulation time (rain,
  cloud drift) and the world position of the render origin (clouds stay put), and
  `set_night_sky` the night sky. The data's cloud textures are set once per renderer
  (`opensh_app::clouds`). The headless log prints the weather (cover, deck, visibility).
- **Land and harbours** (`land.rs`; `world.md`, "Using the terrain in a frame"): the world
  data of a data set (`LandData`: terrain database, land cover, harbour locations by
  area) is opened once (window: at the first mission start). Per mission `Land` sets the
  ground textures of the mission date (`opensh_app::coast::terrain_look`), runs a
  `TerrainStream` (`opensh_app::coast`: `TerrainStreamer` on half the cores, 1–8) with a
  120 km range around the camera's world position (mission-frame point + the world position
  of the mission origin), and gives the renderer the draw list each frame.
  - Upload cap while playing: at most 16 tiles or 3 ms per frame (`UploadCap::FRAME`); tiles
    waiting for upload are drawn as their nearest uploaded ancestor, so the coast has no
    holes. Tiles that stay below −40 m are kept off the GPU while the eye is above the sea
    and uploaded when it dives.
  - Harbours: the map is cut into 60 km squares; every location with a placement file
    belongs to the square of its position. Squares within 30 km of the eye are built on
    the "harbours" worker thread (`opensh_app::harbour::HarbourKit`: library index and
    library files kept between builds; heights from `TerrainGround`, the tiles' own rule)
    into one scene each; the worker also prepares its upload (`SceneUpload::prepare`: mip
    chains, vertices), and the render thread creates the GPU resources a slice per frame
    (`Renderer::step_scene_upload`, 1.5 ms budget while playing, unlimited when loading;
    one area at a time); the finished scene is drawn as instances relative to the frame's
    origin; squares beyond 45 km are released (an upload under way is cancelled).
  - Loading: the loading screen waits (at most 30 s) until the terrain around the start is
    built and uploaded and the harbour squares near it are uploaded; headless stills wait
    for all of it (at most 120 s). `--no-land` turns it off.
- **Unit models stream by range** (`World::set_focus`, `MODEL_LOAD_RANGE` 30 km,
  `MODEL_KEEP_RANGE` 40 km): the window loads a unit's model (and the loading screen waits)
  only when it is within 30 km of the camera, and releases a model with no unit within 40 km
  (its hull shape stays for the simulation). Headless stills load every model. Budget and
  caches: `documentation/architecture.md` "Memory".
  - Cost (release, RTX 4090, 16 threads, 1920 × 1080, MSAA 4×, 2026-12-12): a harbour
    start (Lorient, campaign `--at 47.735N,3.355W`) loads in 0.5–0.7 s (about 300 tiles,
    0.6–0.9 ms each on the workers; one harbour square of 4,241 instances built in
    0.3–0.4 s on the worker, uploaded in 125–150 ms). Headless frame plus readback:
    4.0–5.0 ms with the land (≈ 94 terrain tiles, 0.82 M terrain triangles, 4,300
    instances) against 3.0 ms without; open sea 2.9 ms either way. Window (vsync-bound
    120 Hz display, 600 frames): median 8.3 ms with the land, without it and on the open
    sea alike. Moving into a new harbour square cost one frame of about 150–200 ms on the
    render thread with the one-shot upload; with the budgeted upload the slowest land
    update is 11–60 ms (`real_land`, the step that completes the upload). The window prints the frame times on exit (mean,
    median, 95th percentile, worst).

- **Cameras** (`view.rs`):
  - external: orbit around the focused unit (default the player's boat), mouse drag and
    wheel; `,`/`.` cycle the focus through all units;
  - bridge: eye 5 m above the boat's reference point (at sea level when surfaced), looking
    along the bow plus the view offset (drag to look around), `Tab` or `B` binoculars;
  - attack (F3) and observation (`O`) periscope: at the drawn head of that periscope on the
    boat's model (`World::mast_head`, its x/z on the tower and its height, riding with the
    hull's heading, pitch and roll; `View::periscope_eye`, every frame), which rises and
    falls with its mast; the same height above the reference point as the simulation's
    `PeriscopeView::head_above_reference` (`session::periscope_camera_height`, the camera
    straight above the reference point for a model without that mast). Under water when
    lowered or deeper (the camera then sits under the sea level: the under-water look,
    "Under water" in `rendering.md`). The scope's own tube stays below the eye and out of
    its view (VIIC stock, OAE, GWX, fore and aft, 2026-12-13); the own boat is
    drawn (its deck, bow, stern and wake when looking fore or aft, as in the original:
    owner's report, 2026-12-12); UZO (`U`): the bridge eye (below), own boat drawn (hidden
    only for a model without a UZO mount, whose eye would sit inside the tower). Optics, fields and zoom levels: "Periscope and TDC".
  - deck gun (F10) and flak (F11): first person at the gun's camera dummy (below);
    `Tab` or the wheel step the zoom. Horizon level, the eye rides with the boat's pose
    and with the gun: the gun looked from trains and elevates to the view (at its own
    speed and limits) and its camera dummy moves with it (`rendering.md`, "Gun mounts").
  - eyes from the boat's model (`HullShape::of`, `station_eye.rs`, `View::set_eyes`): the
    bridge eye at the conning-deck dummy (`Dummy_…conning_deck…`) moved 0.3 m to port
    (*fitted to the observation by an agent playing the original stock game, 2026-12-12*: the UZO straight ahead, `BRIDGE_EYE_FIT`), else 1.6 m
    above the watch mount point (`DMY_…Watch…`); the deck gun at its `DMY_…Deck_Gun…_Camera`
    and, zoomed, its `…_ZoomCamera` dummy (a plain `DMY_Camera` / `DMY_ZoomCamera` counts
    for the gun above it, as on GWX's deck gun); each flak gun at its `DMY_…Flak…_Camera` dummy
    (looking along the dummy's axis: on the type VIIC aft over the wake), its position
    (main, `A01`, `A02`, title strings 3709–3711) from the `cfg#…` node above it; the UZO eye 0.1 m above the top of the
    model's UZO geometry (nodes named `…uzo…`) and 0.3 m aft of it, else 1 m above the
    `DMY_UZO` mount. Both rotate with the boat's pose, so the own bow is in view. Without
    a model the fixed heights above apply. Offsets are our estimates.
  - station cameras (`station_eye::read_cameras`, `data/Library/Cameras.dat`, the camera
    nodes `_Dummy_Cam_ConningDeck`, `_DeckGun`, `_DeckGunZoom`, `_AA20mmPortGun`,
    `_AA37mmGun`): `CameraParams.AngularAngle` is the horizontal field at 4:3 (stock 75°;
    OAE 69°, GWX 72°), `Optical.ZoomLevels` the zoom steps (stock deck gun 1/2/4, 20 mm
    1/2), `RestrictedRotation`/`AxisRotation` the look-up/down limits (stock deck gun
    −10..70°, bridge −30..90°), `CameraParams.Clip` the near plane. The deck gun's zoom
    steps: 1× at the gun camera, then the sight camera's steps above 1× with the page's
    sight frame (our reading; the 1× observed by an agent playing the original stock game,
    2026-12-12, has no frame).

## Depths

The simulation's body position is the boat's reference point, at sea level when surfaced;
depth orders and the depth gauge use keel depth (`simulation.md`, physics). The game takes
them from the snapshot's `PlayerView`: `keel_depth` for the gauge, the dump and the order
echoes, `depths.periscope` for the periscope-depth order (11 m when the class gives none,
`session::periscope_depth`); the optic camera stands at the head of the periscope looked
through, from the model and the simulation (`session::periscope_camera_height`, "Cameras").

## Sea floor

`seabed` (`src/crates/opensh/src/seabed.rs`): `WorldSeabed` answers the simulation's
`SeabedSource` from the world relief, exactly as the drawn terrain is shaped
(`opensh_world::tiles::height_at` through `opensh_app::harbour::TerrainGround`, own 16-cell
cache behind a mutex): depth = − terrain height at world `origin + p` (the mission frame's
origin, `SimState::mission_origin`). So the floor the boat touches is the floor the player
sees; at a coast the tiles' waterline rule gives at least about 20 m of water 100 m out where the 200 m
mask says sea; the deep ocean (relief byte 0) is 1,000 m. `seabed::install(state, land)`
is called in `Game::new` before the simulation thread starts and in headless runs before
the session starts (nothing without land data: `--no-land` keeps the deep ocean). Cells decode on the
simulation thread on first use (0.1-0.5 ms each); the simulation queries only every few
metres of travel (`simulation.md`, "Sea floor").

Messages and sound: a `SeabedContact` of the player's boat brings the navigator's
`NA: We're in shallow waters, sir!` (`Report::ShallowWaters`: the data's string 4409, the
nearest the data has, our fallback "We've touched the bottom, sir!"; voice
`NaO_*_We_are_in_shallow_waters_sir`, which only the navigator has); a damaging contact's
`Damaged` event brings "Hull damaged, sir!" and the damage sounds as for collisions. Inside
the boat the hull creaks (creak level 2 for a gentle touch, 4 for a damaging one;
`audio.rs`). The navigator reports "Depth under keel is N meters" (`Report::DepthUnderKeel`,
string 4705, voice `Depth_under_keel_is`; the navigator has no digit lines, so the number is
text only) when asked (a navigator officer order with "keel" in its name) and once when
less than 20 m of water is under a submerged boat's keel (*our threshold*; again after more
than 30 m).

Real data (`tests/it/real_seabed.rs`, with the sea fill, 2026-12-12): floor depths stock / OAE /
GWX at Dogger Bank 44 / 33 / 44 m, central North Sea 100 / 74 / 100 m, western Channel
105 / 69 / 105 m, the open Atlantic and the Biscay abyssal plain 1020 m (byte 0, the fill and
the shelf ramp), the Paris basin −38 m (land); about 0.1-0.5 ms for a query in a new cell,
0.1 µs after. Single missions with the floor installed, first minute: stock 20 missions,
322 ships and boats, 0 start below the floor, 0 contacts; OAE 7 / 134 / 0 / 0; GWX 153 /
2758 / 2 exempt / 0 contacts. Player boats start with about 1000 m median water under the
keel (minimum stock 7 m, OAE 85 m, GWX −2 m). The academy navigation course (stock) starts
over 20 m of water, 14.2 m under the keel (`real_seabed_academy_navigation_start`; the
original shows 10–20 m, `world.md` Heights).

## Hazards

`hazards` (`src/crates/opensh/src/hazards.rs`; the rules in `simulation.md`, "Hazards and
aftermath"). A campaign patrol adds the campaign layers' minefields and nets active at its
start (`add_campaign_fields`, `campaign.rs`); a mission's own come with the mission loader.

- *Models* (`HazardModels`, loaded the first time the snapshot's `HazardView` lists
  anything): the mine `NavalMine` and the net panel `Col_AntiSubNet` from the library (all
  sets), the rafts `Dmy_Raft01/02`, the lifeboat crews (`LifeBoat1_crew.dat`, GWX also
  `LifeBoat2_crew.dat`, the whole file) and the men in the water `Dummy_Survivor/2`
  (OAE, GWX). A missing model is logged and left out.
- *Drawing* (`World::prepare_hazards`, `draw_hazards`, in the window and headless after the
  units): mines within 400 m of the boat with their chains, net panels within 3 km along
  each net's line, lifeboats with their crew and men in the water riding the waves (the
  sea's height at their point; a man's middle at the surface, *guess*). A model whose data
  `VisibleUnderWater` flag is false is left out below the surface (the mine and the net
  are true: a mine is seen through the periscope or from the bridge in clear water, its
  only sign, the owner, 2026-12-13). Not yet in the event camera's second view.
- *Reports* (`events.rs`, `speech.rs`; our wording, the data has none, text only): the
  weapons officer's "We've hit a mine, sir!" (`Report::MineHit`) and "We're caught in an
  anti-submarine net, sir!" (`NetCaught`), both alarms; the watch officer's "Survivors in
  the water, sir!" (`Survivors`) for a sinking the boat saw.
- *Sound and effects*: a mine goes off with the depth-charge explosion cue and its bursts
  under water (`sound_map.rs`, `effects.rs`; the data has no mine sound); a net contact plays
  the data's `Collisions.AntiSubmarineNet_int` inside the boat, `_ext` outside. Each
  lifeboat within its sound's radius (30 m) plays the packs' lifeboat loop
  (`audio::LIFEBOAT_SOUND`, linked by the lifeboat library's sound file; not inside the
  hull, as its `CameraInterior` volume 0).
- *Dump*: `--dump` writes `hazards mines_in_view=… net_panels_in_view=… survivors=…` when any.

Headless stills (scratch missions in a local mod layer: a net 250 m ahead, a dense
minefield, a merchant sunk by four torpedoes): the boat stopped against the drawn net with
"We're caught in an anti-submarine net, sir!" and flooding; moored mines with their chains
and the burst at the bow with "We've hit a mine, sir!" (the boat sank); OAE rafts with
their crews, men in the water, crates and barrels round the wreck, "Survivors in the water,
sir!" also seen through the binoculars.

Tests: `tests/it/real_hazards.rs` (three sets): the mine (3.81 m across) and the net panel
(87.39 × 37.84 m) load in all; OAE and GWX have both rafts, both men and 1 / 2 crew files;
stock has no lifeboats; the packs' lifeboat sound is a looping table entry heard within
30 m and its file decodes (10.0 s OAE, 14.9 s GWX).

## Controls

The original's default keys (`notes/manual/controls.md`, `notes/observed/stations.md`) are
kept where the function exists. F1 shows the list in the window.

**The data's own keys** (`keymap.rs`): the game reads the data set's keyboard command file
(`Cfg/Commands_en.cfg`, `notes/content/rules-commands.md`) into one table, command to keys
with Shift/Ctrl, so each set and pack binds its own keys (for example the packs' Ctrl+Enter for
"fire torpedo", their radar sweep keys R / Shift+R / Ctrl+R and snorkel keys Shift+G / Ctrl+G).
The table below lists the stock keys; the handler is written against them, and a pressed key is
first turned into the stock chord of the command the set bound it to (a key the set moved away
from an implemented command does nothing; Enter and Space always pass, the screens use them).
Commands OpenSH does not implement are ignored, and keys the table does not claim keep our own
meaning (quick save and load, Shift+R radar, mute, ...). **Overrides:** `keys.ini` in the folder
of the settings file, lines `Command=Key, Key` (command names as in the data, any case; keys
`F5`, `Shift+F9`, `Ctrl+PageUp`, `A`, `Numpad4`, `Comma`...; an empty list unbinds; a listed
command's keys replace the set's; `;` comments). The keyboard file language follows `en`
(the `Keyboard` setting is not used yet). **Print Screen** writes a PNG of the frame under
`$OPENSH_BUILD/screenshots/` (else `tools/local/screenshots/`); the data has no screenshot
command and binds no Print Screen.

| Key | Action | Original key? |
|-----|--------|---------------|
| `` ` `` | all stop | yes |
| `1`–`5` | ahead slow, 1/3, standard, full, flank | yes |
| `6`, `7`, `8`/`9` | slow, half, full astern | yes (the original has four astern steps) |
| Up / Down | telegraph one step ahead / astern | new |
| `[` / `]` / `'` | hard to port / starboard, amidships | yes |
| Left / Right (Shift) | ordered course −/+10° (1°); in an optic: turn it 1° (10°); in the open manual: page | new (the original turns the periscope with the arrows) |
| `S` | surface | yes |
| `E` | blow ballast (emergency surface, the original's key help): `Command::BlowBallast`, the HP blow at once and up at about 15° until the bow breaks ("Blow ballast", text 1034) | yes |
| `P` | periscope depth (the class's `PeriscopeDepth`; 11 m if the class has none) | yes |
| `D` / Shift+`D` | 10 m deeper / shallower | `D` = dive in the original |
| `A` | maintain current depth | yes |
| `C` | crash dive | yes |
| Enter | fire the selected tube (or the salvo) along the TDC's solution; while measuring: accept the stadimeter | yes |
| `Y` / Shift+`Y` / Ctrl+`Y` | next tube / next bow tube / next stern tube (wraps; the lamps also select by click) | yes ("cycle tubes"; the data's `Cycle_fore_torp_tube`, `Cycle_aft_torp_tube`) |
| `Q` / `W` | open / close the selected tube's door (the weapons officer reports it; tubes open by themselves when firing, every torpedo `.sim` has `auto_open`) | yes (the data's `Open_sel_torpedo_tube`, `Close_sel_torpedo_tube`) |
| `I` | weapons screen (again or Esc: close; the weapons officer's "Weapons" order opens it too) | yes (`Weapons_mng`) |
| Home / End | torpedo running depth ±1 m (1–25 m) | new |
| Insert | next torpedo speed setting | new |
| `L` | lock the TDC on the contact nearest the crosshair inside the optic's field (external view: the nearest contact, camera turned to it); again: unlock | yes ("lock view to target") |
| `N` | recognition manual (Left/Right page, Space identify, `N`/Esc close) | yes (manual p. 17; p. 39 says `M`) |
| F2 / F3 / F4 | command room (the boat's interior, camera 3) / attack periscope / bridge view (surfaced only, see "Deck stations" below) | yes |
| Shift+F2 | the command room's second spot at the periscope column (camera 4; else the conning tower) | yes (observed by an agent playing the original stock game, 2026-12-12) |
| F9 | radio room (camera 8) | yes |
| Mouse drag / wheel in a room | look round inside the eye point's limits / zoom | yes |
| F12 | free camera (below) | yes |
| `O` / `U` / `B` | observation periscope / UZO / bridge binoculars (UZO and binoculars surfaced only) | yes |
| Mouse on the TDC panel | notepad, stadimeter, clock, send, reset, TDC dials, tubes, LOCK, FIRE (Shift: coarse steps) | the original's station panels are mouse-driven |
| F5 / F6 | navigation map / attack map (again: close); map keys and Ctrl+key tools in "Maps" | yes (F6 is the TDC station there, whose chart is the attack map) |
| Tab, wheel | zoom | Tab yes |
| `,` / `.` | previous / next unit (external camera) | yes |
| `Z` | silent running on / off | yes |
| Shift+`H` | active sonar ping along the view bearing (sent even if the boat has no sonar; the snapshot does not say) | new |
| `R` | the radar page: a heading-up scope over the 3D view (the data's `Radar_view`; the data has no layout for it, only the radio room's view; `opensh::radar_page`): rings at quarters of the range, the beam, the echoes; `Esc` closes | new |
| Ctrl+`R` | on the radar page, the next range scale (the data's `Radar_toggle_range`, no key in any set; the set's range, a half, a quarter: *guess*) | new |
| Shift+`R` | radar on / off (the data binds no key to `Radar_toggle_on_off`; ours); the HUD line shows the set, its contacts, the warning receiver's state (no bearing) and the decoys left | new |
| Ctrl+`J` | deploy a sonar decoy (the data's `Deploy_decoys`); "Deploying decoys!" (chief, voice), "Decoys not available!" when none is fitted or left | yes (`Commands_en.cfg`) |
| F7 | crew and damage screen (below; again or Esc: close) | yes (crew management) |
| Shift+F12 | debug marker poles on / off | new |
| Shift+F5 / Shift+F9 | quick save / quick load (`saves/quicksave.patrol`; "Saving and loading") | new (the original has no quick keys; Shift+F5 and Shift+F9 are unbound in the command tables of all three sets) |
| Ctrl+Shift+F12 | performance overlay on / off (also in the menus) | new (F12, Ctrl+F12 and Shift+F12 are bound in the command tables of all three sets, Ctrl+Shift+F12 in none) |
| Numpad `+`/`−` (also `=`/`-`) | time compression up / down (above ×32 only on the navigation map) | yes |
| Backspace or Pause | pause | yes (Backspace) |
| `\` or Numpad `*` | sound off / on (message in the log) | new (both keys are unbound in the stock command table, `notes/content/rules-commands.md`) |
| PgUp / PgDn (Ctrl: all the way) | raise / lower the periscope one step (a quarter of its travel, *guess*); the observation periscope at its station (`O`), else the attack periscope (`Command::Periscope`, `simulation.md` Periscopes) | yes (the original's Insert/Delete for the observation periscope: Insert is the torpedo speed here, Delete stops the periscope) |
| Delete | stop the station's periscope where it is (`Action::PeriscopeStop`; on the crew screen: to quarters) | new (the data's `Stop_periscope` and `Stop_obs_periscope` have no key in the stock, OAE or GWX command files; the original's Delete lowers the observation periscope) |
| Shift+PgUp / Shift+PgDn | master volume ±10 % (unmutes) | new (PgUp/PgDn raise/lower the periscope there; Shift is unbound) |
| F1 | controls list | yes |
| Esc | cancel the stadimeter, close the manual or the list, quit | Esc opens the options there |

**Guns** (`guns_ui.rs`; at the deck gun F10 or the flak gun F11 station): Space targets the
locked contact (else the one nearest the view bearing) and fires at will, again holds fire
(the original's Space locks the target and fires by hand; OpenSH's crews aim and fire
themselves), `Shift+G` man the gun / crew below, `V` next ammunition (AP, HE, AA, SS), `Tab`
or the wheel zoom; F11 again the next flak gun, `F`/`T`/`G` the main, `A01`, `A02` flak gun
(the original's defaults).

**Deck stations** (`game_hud::{on_deck, bridge_above_water, station_available,
available_station}`): the bridge (F4), binoculars (`B`), UZO (`U`), deck gun (F10) and flak
(F11, `F`/`T`/`G`) can be manned only while the bridge is above water: the boat's reference
point (the surfaced waterline, `Depths::reference_depth` of the gauge) at most the
simulation's surfaced tolerance (0.5 m, `sensors::SURFACED_MAX_DEPTH`) under the sea, the
rule that also sends the bridge watch and the gun crews below (stock VIIC: keel depth up to
about 5 m). Dived, their keys and stations-column buttons do nothing and the view stays
(observed by an agent playing the original stock game, 2026-12-12, at 12 m:
`notes/observed/stations.md`; the UZO and binoculars were not tried, *ours by the same
rule*). The data has no message for it (the menu strings' "submerged" refusals are for the
crew screen, burials, repairs, the radio and returning to base), so none is shown; the
program log notes it. The column's buttons for these stations are disabled while dived
(`HudModel::unavailable`, the layout's disabled look). A player on one of them when the
boat goes under is moved to the command room (*ours*: not observed; the crew leave the
bridge and the guns at the same moment, `crew` `on_dive`, and a dive order with gun crews on
deck waits for them, below). A headless `--station` the dived boat cannot man shows the
command room (the log says so). The contact dialog does not offer the guns while dived
(`spotting::GunGate`). In the simulation a dived boat's guns cannot be manned, laid or fired,
scripted orders included, and any men at the guns are gone, however she went under
(`guns::update`; they must be manned again after surfacing). The gun page (`opensh-ui` `GunPage`): the four shell pictures with
the chosen kind lit, the loading bar and the counts (ready in the clip white, the kind's
rounds aboard grey, in the page's shell-number font), the deck gun's red aim mark at 1×
(observed by an agent playing the original stock game, 2026-12-12,
`notes/observed/stations.md`). The officer orders "man
deck gun", "man flak", "clear deck", "fire at will" and "hold fire" do the same. Orders go
out as `Command::Guns`; the gunner answers in the log ("WO: Firing at will", strings
1054/1055 deck, 1063/1064 flak). Before a dive with the crews on deck the simulation's
`DeckClearing` gives "Clear the deck! Gun crews below, diving in N seconds!" (fallback
text).

Enter fires through the TDC (`simulation.md`, "TDC"): the fire control's tube, running
depth and speed setting go to the TDC (also whenever `Y`, Home/End or Insert change them),
then, unless the TDC is locked, the view's compass bearing as the optic bearing (in the
external view: the direction the camera looks), then the fire order. Unlocked with no
target data the torpedo runs along the view bearing; after `L` the TDC gets the
contact's data (without manual targeting) and leads the target. The HUD's `TDC:` line
shows the lock, bearing, range, AOB (S/P = starboard/port), speed, the gyro angle and run
time, with warnings beyond the gyro limit or the torpedo's range. Scripted `fire` orders
bypass the TDC (`Command::Fire` with the given bearing).

## Scripted orders (`--script`)

Entries separated by `;` or newlines, each `t=<seconds>:<order>` (the time prefix is
optional, default 0); entries are given at the start of the first tick at or after their
time, same-time entries in their written order.

The window carries out the same script on simulation time (`Game::run_script`): an entry
is given with the first snapshot at or after its time (from the start of the mission, the
clock that starts when loading ends), so at high time compression it can come up to one
published snapshot late; `tdc …` orders go through the attack station as in headless runs
and `fire` goes straight to the tube, bypassing the TDC, as headless. Example:
`--campaign --at 54.2N,7.5E --script "t=0:telegraph flank"`.

| Order | Meaning |
|-------|---------|
| `telegraph stop\|slow\|third\|standard\|full\|flank\|slow-astern\|half-astern\|full-astern` | telegraph |
| `course <deg>` / `turn <deg>` | steer to a course / change the ordered course |
| `rudder <deg>` | hold the rudder (positive = starboard) |
| `depth <m>`, `deeper`, `shallower`, `surface`, `periscope`, `crash` | depth orders |
| `periscope up` / `periscope down` / `periscope stop` [`obs`] | raise / lower the attack (with `obs` the observation) periscope all the way, or stop it where it is (`Action::PeriscopeStop`); a headless run looking through a periscope (`--view periscope`, `--station attack-periscope`/`obs-periscope`) starts with it raised and keeps it up as a player at the station would: on a data set with a periscope speed limit (GWX 7 kn, OAE 7.5 kn) the simulation lowers it while the boat is faster, and the run orders it up again once she is slow enough (`Session::station_scope`); a scripted order for that periscope ends this |
| `fire [tube] [bearing=<deg>] [depth=<m>] [speed=<n>]` | fire; tubes count from 0; the default bearing is the start view's |
| `tdc lock` / `tdc unlock` | lock on the contact nearest the view bearing / unlock |
| `tdc range <m>`, `tdc aob <deg>[s\|p]`, `tdc speed <kn>`, `tdc mast <m>` | notepad entries (AOB: `s`/no sign starboard, `p`/negative port) |
| `tdc book`, `tdc page <n>`, `tdc identify` | recognition manual: open/close, open page n (0-based), identify (mast to the notepad) |
| `tdc stadimeter [deg]` | stadimeter with the masthead angle; without: a perfect reading of the locked target (its true mast at its true range, divided by the notepad's mast) |
| `tdc clock` | speed clock: first a sighting, the second gives speed and AOB |
| `tdc send`, `tdc reset`, `tdc fire` | the card's tick (estimate or notepad → TDC), reset, fire along the solution |
| `tdc open`, `tdc close` | open / close the selected tube's door (`Q` / `W`) |
| `tdc weapons`, `tdc card <type>` | open the weapons screen; open the card of torpedo type n (`[TORPEDO_TYPEn]`) |
| `tdc tube <n>`, `tdc salvo <n,n,…>`, `tdc single`, `tdc spread <deg>`, `tdc depth <m>` | tube, salvo tubes (salvo on), single shot, spread, running depth |
| `silent [on\|off]` | silent running (no argument: on) |
| `ping` | active sonar ping along the start view's bearing |
| `radar` [`on`\|`off`\|`focus`\|`sweep`] | radar on, off or toggled; `focus` rests the beam on the start view's bearing, `sweep` resumes the sweep |
| `decoy` | launch a sonar decoy |
| `crew man\|rest <compartment>` | man a compartment / send its men to quarters; names `bridge radio command diesel electric bow-torpedo bow-quarters stern-quarters stern-torpedo deck-gun flak damage-control` |
| `torpedo auto on\|off` | the weapons page's "Auto Loading" switch (`WeaponsCommand::AutoLoading`) |
| `torpedo move <from> <to>` | drag a torpedo (`WeaponsCommand::Move`); places `tube:<n>` (from 0, bow first), `fore:<n>`, `aft:<n>` (room stores; the bow room's extra places last), `fore-deck:<n>`, `aft-deck:<n>` |
| `gun deck\|flak <order>` | guns (`Command::Guns`): `man`, `rest` (crew below), `fire` (fire at will), `hold`, `target` (the TDC's lock, else the contact within 15° of the view bearing), `clear`, `ammo ap\|he\|aa\|ss` |

## HUD

The default is the original's HUD and station pages (`game_hud.rs` on `opensh_ui::hud`,
`documentation/ui.md`, "In-game HUD and stations"); `--overlay-hud` keeps the interim
text HUD described further below.

### Contact dialog (`spotting.rs`)
The rules are the owner's (2026-12-12; they rank above guesses). When the boat's lookouts
gain sight of a hostile unit (`ContactGained` with the player as observer; neutral units
and torpedoes excepted) the game asks whether to fight it on the surface: the HUD's
contact dialog ("WARSHIP / MERCHANT / SUBMARINE / AIRCRAFT SPOTTED!",
`opensh_ui::hud::spotting`) opens and time compression drops to ×1. It opens only when a
gun could fight that contact (`GunGate`): for a ship or a submarine a deck gun fitted and
not wrecked, for an aircraft at least one flak gun fitted and working (the damage page's
`DeckGun` / `FlakGun1..3` items: damaged works, not working or destroyed does not; the
first *n* flak items in name order count as the *n* fitted guns, ours); not when that
gun's crew is already at it; not when the sea is too rough to man the guns (the boat's
storm limit, `opensh_sim::guns::guns_too_rough`, captured as `CombatView::guns_too_rough`).
Otherwise there is no box, only the usual "Ship spotted, sir!" report. Ground units never
get it (the "GROUND UNIT SPOTTED!" string exists but is unused). One box at a time: a
contact seen while a box is open is not asked about (it may be on a later sighting); a
contact that slips out of sight (`ContactLost`) or sinks before the answer closes its box
quietly, nothing happens. Each unit is asked about once. While the dialog is open no key
works and pointer input reaches only its three lines and the tick box (observed by an
agent playing the original stock game, 2026-12-12: modal, up for 12 minutes, the game
running on behind it; it does not pause the game).

Answers: "Engage target!" sends the gun crew up to fight that contact (`GunCommand::Man`,
`Target` = the contact, `Mode` fire at will; deck gun for ships and submarines, flak for
aircraft); "Maintain current orders!" closes it and changes nothing; "Dive to periscope
depth!" orders periscope depth at once. "Set as default action" is kept per kind
(warship, merchant, submarine, aircraft): ticked, the answer is saved in the settings
file (`[Spotting]`) and carried out automatically from then on without a box (ticking it
with Maintain turns the pop-up off for that kind); unticked, answering clears the kind's
saved answer (it asks again). "Reset default action" in the in-game options dialog (the
main menu's OPTIONS while a mission runs, `GameOptions`; the layout's
`Page Ingame Options`) wipes the saved answers of every kind at once and reaches the
running game (`Spotting::set_defaults`). Not done: the OAE add-on's rule that repeat
warship dialogs no longer drop compression (`notes/content/oae-behaviour.md`); whether
the original's dialog also opens for sound contacts or only for sightings, and whether it
opens while submerged, is not known (OpenSH asks whenever the rules above allow it).
Headless stills: `--spotting <kind>[:hover|:ticked]`. Tests: `spotting.rs` (gate, one box
at a time, lost contact, defaults set/cleared/reset, engage orders, wrecked guns),
`config.rs` (`[Spotting]` round trip), `opensh-ui` `screens::frontend::tests` (reset, the full-settings button, greying) and
`real_ui_hud_spotting_dialog` (the drawn dialog on all three sets).

### Event camera (`event_cam.rs`)
A picture-in-picture window at the bottom left following the player's torpedo, and one
torpedo icon per own torpedo in the water at the top left. Observed by an agent playing the
original stock game (2026-12-12; `notes/observed/torpedo-camera.md`, `sinking.md`).
- **When.** A launch by the player opens it on the new torpedo (the newest is followed).
  When the followed torpedo ends it moves to the newest one still running or closes: a
  hit is watched for `HIT_LINGER_S` = 5 s first (*guess*), a dud, premature detonation,
  end of run or a torpedo vanishing from the snapshot closes at once. The layout's close
  button (or `/`) closes it until the next launch; the icons stay while torpedoes run.
  Switched by the `EventCamera` video option and the `NoEventCamera` realism setting
  (icons off too). Only with the original HUD; the text HUD shows nothing.
- **Camera** (*guesses* fitted to the observed shots): cuts between three shots in the
  torpedo's frame — 0–3.5 s behind and below looking up (7 m behind, 3.5 m below), 3.5–7 s
  ahead and above (6 m ahead, 2 m up), then the side (11 m off) — kept 1 m under the local
  wave height while the torpedo runs submerged; the hit from 28 m back, 14 m off and 5 m
  above the sea, looking 6 m above the impact. Vertical field 55°.
- **Window.** `Page event camera` drawn from the layout with OpenSH's HUD placement (group
  `Event cam`, its `Border` and `Close`) on the HUD page's canvas (`UiTree::set_canvas`:
  the mods rebuilt the page for their 1920x1080 HUD without a wide item; on 768 lines
  OAE's frame and button would run off the top). The picture fills the frame art's
  rectangle: stock stretches `EvCamB.tga` over the `Border` = the group (228x150); the
  mods draw a larger frame 1:1 from the crop (OAE 340x255 texels of a 363x258 item, GWX
  356x265, both above the stock-sized group, which keeps 228x150; a `Cam Area` item of
  180x175 has no material and is not used). The frame's transparent opening is 8–9
  texels inside the crop in all three sets, so its edge covers the picture's rim. The
  picture is the renderer's secondary view (`documentation/rendering.md`, "Secondary
  view") at that rectangle's pixel size (so its aspect), drawn under the border and over
  the HUD. Indoors, or with the own boat hidden in a first-person view,
  the view gets the outdoor world's draw list and lighting.
- **Icons.** On the optics pages (periscopes, UZO) the layout's own `Launched torp` icons
  show (`documentation/ui.md`; on stock where the original showed the icon, OAE moves
  them to canvas 285,18); the event camera's icons are drawn only on other stations. They
  are a row of the weapons screen's torpedo sprite sheet (`Gui/Layout/tmstor00.tga`,
  rows of 0.0742 of its height as the layout's torpedo items crop it): the first row (silvery,
  blue-green warhead) for steam torpedoes — the observed icon — and the yellowish third row
  for electric ones (*guess*), drawn 1:1 at 768 lines with the row's corner at 54,5, the
  next ones 12 px lower (*guess*: one icon observed). The HUD's black `torpsh.tga` is the
  sprites' shadow, not the icon.
- **Mods.** OAE and GWX rebuild the page: OAE puts the window at the left a fifth of the
  way down (canvas 2,197), GWX at the bottom left (9,748), each with the close button in
  the frame's top right (GWX also a `Full screen` button, not bound). Read from the
  layout's bytes; the mods' window was not observed in the original.
- The external view's next-unit keys (`,` `.`) skip torpedoes (observed).
- Not done: the manual's V key (enlarge the window; the gun station uses V), the
  `EventCamera.cfg` impact shake and blur, the trail's look under water.
- Tests: `event_cam.rs` (open on launch, close at the end, a hit lingers, newest and
  fallback, close button and option, others' launches ignored, shots around the torpedo
  under water); `real_eventcam::real_eventcam_layout` (`tests/it`): the picture's rectangle
  per set at its canvas size, on screen with the button in its top right and the frame's
  aspect at 4:3, 16:9 and an ultra-wide screen.

### The original HUD (`game_hud.rs`)
- **Model.** Each frame `game_hud::model` fills the `HudModel` from the newest snapshot:
  clock (UTC, like the log; whether the original shows zone time is not known), compression
  (red when the achieved rate is below 90 % of the requested one or paused), heading,
  ordered course, speed and ordered speed in knots, telegraph (the order handle at once,
  the answering needle at the crew's answer: `PlayerView.answered_telegraph`), rudder and
  the ordered rudder (`PlayerView.ordered_rudder`, the rudder dial's second needle), keel and ordered
  depth, periscope depth, crush depth (readout red at 90 %), battery (submarines), silent
  running, the noise meter (`PlayerView.noise`), contacts, tubes (lamp: reloading → loading,
  loaded → ready, else empty; the torpedo name), the selected tube, own torpedoes running,
  the TDC (bearing relative to the bow, range, AOB, target speed, gyro and run time of the
  solution, depth, speed setting and speed, pistol, salvo, spread, auto-update, lock, the
  identified class from the recognition manual; the FaT/LuT pattern dials and buttons:
  `HudModel.attack` from `TubeView.guidance`, the TDC's pattern settings and the solution's
  run as the automatic straight run), the damage page (`HudModel.damage` from
  `PlayerView.damage`: each location's colour, flooding, repair and flood clocks, the
  equipment not working, the damage-control team; the clocks drawn as `mm:ss` in the
  layout's first font after the page, `Hud::damage_clocks`, our colours), periscope up, zoom, night (sun below
  −6°), the chronometer (running from the player's last launch), the recognition manual
  open, the last 40 log lines (`CE: ...` split into role and text; the game's own notices
  an empty role) and the mission orders (the single mission's briefing). Fuel, compressed air
  and the CO₂ / bottled-oxygen dial show the simulation's supplies (`simulation.md`,
  "Supplies"; `PlayerView::supplies`).
- **Wide screens.** The HUD pieces follow `opensh_ui::placement` (`ui.md`, "Placement"):
  pieces reaching a canvas edge stick to it, the rest move with the centred canvas, so the
  GWX strip (log, four dials, time box) stays one block at any aspect and its chart tabs
  stay at the right edge (fitted to the owner's side-by-side screenshot with GWX,
  2026-12-12; stills at 1280x720 and 2576x1040 in `tools/local/game/gwx-hud/`).
- **Drawing.** The HUD's draw list goes to the renderer's interface layer (GPU, over the
  tonemapped frame) every frame. Under it: nothing on the 3D stations; on the optics black
  around the page's opening and a circular mask in it (periscopes), the 3D view showing
  through; on the maps and the crew screen OpenSH's own image (the map raster, the crew
  screen) as a texture, redrawn at the HUD interval and at once after input (handed to
  the renderer without a copy, `GameHud::set_under_image`). The navigation and attack map pages
  (tool buttons, the TDC dials) lie over our chart; the crew page (`Page barracks`) shows
  the crew model (see "Pages"; OpenSH's crew screen only for a boat without one). The
  recognition manual (our pages, when the original book lacks the class) and the F1 list
  are on the overlay above.
- **Optics.** The camera's field follows the opening (`optic_radius_of`: its radius as a
  share of the screen height, `periscope::fov_y`), and the camera is turned so its view
  direction lands on the opening's centre (`aim_camera`; the projection stays centred, so
  the picture is rotated rather than shifted: a slight tilt towards the rim of an opening
  far off-centre; an off-axis projection in `opensh-render` would make it exact).
- **Input.** Mouse events go to the HUD first (`Hud::handle`); only those it does not use
  reach the camera, map or crew screen (a camera drag that started off the HUD continues
  over it). Commands map through `game_hud::ops` to the same actions as the keys
  (`controls::to_commands`, `AttackUi::apply`) or game operations. The pattern dials send
  `TdcCommand::StraightRun`/`PatternLeg` (metres), `SecondGyro` and `PatternAngle` (the
  dial's size; degrees to radians); a damage-page click sends the damage-control team
  (`CrewCommand::Repair`), refused with string 504 without a team and 109 for a place
  outside the hull while submerged. Telegraph, speed (knots
  → m/s), course, rudder, depth, surface, periscope depth, crash dive, emergency surface
  (`Command::BlowBallast`), silent running, TDC dials (relative bearing
  → true, optic input off; range, AOB, target speed, pistol, auto-update directly; depth,
  tube, salvo, spread through the attack station), fire, lock, notepad accept/reject,
  recognition manual, stations, time compression, pause, periscope up/down, map tools by
  name (zoom, ruler, compass, protractor, eraser, mark, course, speed). Officer orders:
  raise/lower snorkel (`Command::Snorkel`), knuckles (hard rudder), return to course,
  fire torpedo, the target-nearest orders (lock), the sound man's sweeps (a ping); the
  others log "Not available in OpenSH yet".
- **Stations and keys** (original defaults): F2 command room, F3 attack periscope, F4
  bridge, F5 navigation map, F6 attack map, F7 crew, F8 mission orders, F9 radio room, F10
  deck gun, F11 flak gun, F12 free camera, U UZO, O observation periscope, B binoculars, M
  radio messages, K captain's log; X raises/lowers the snorkel, Page Up/Down raise/lower
  the station's periscope a step (Ctrl: all the way; Shift: volume), the HUD lever, held,
  raises (upper half) or lowers (lower half) it and stops it where it is when let go, a
  click does nothing (`ui.md`, Periscope lever); the periscope stations' cover slides over
  the view below 0.3–0.8 m of raised travel and while out of action (observed: black before
  the scope rose, opening from the top, `notes/observed/periscope-raise.md`); once it leaves the well the
  view shows, from the head's real height: water while the head is under (rising, a wave
  over it, or the boat deeper than periscope depth; *open value*), the world above once it
  clears the surface (`game_hud::optic_open`, `mast_shows`), Esc closes a 2D page before opening the menu. The command
  room and radio room show the boat's interior (see "Interiors"; a boat without the room
  keeps the external camera and the log says so once); the deck and flak gun look from
  the gun (see "Cameras"). The UZO page gets the engine-drawn reticle, the scrolling
  bearing strip and the lock triangle fitted to the observation by an agent playing the
  original stock game (2026-12-12, `notes/observed/stations.md`) (`UzoPage`); the
  periscope and binocular pages' bearing strips scroll with the look too (relative
  bearing, `documentation/ui.md`). The station shown is the last one picked while the camera is
  still the one it set.
- **Free camera** (F12, label EXTERNAL VIEW; `view.rs` `ViewMode::Free`; the owner's
  account of 2026-12-13 in `notes/observed/external-cameras.md`, key names in
  `notes/content/rules-commands.md`): starts 3 m over the fore deck (5 m ahead of the
  reference point) looking along the heading, and keeps its place in the water when the boat
  drives on. Up/Down (numpad 8/2) move along the view direction (*our choice*) with a ramp
  that accelerates with the hold time (`FREE_ACCEL` 156 m/s2, distance 78 t^2: 3 / 28 /
  38 m after 0.2 / 0.6 / 0.7 s; top 150 m/s), Left/Right (numpad 4/6) turn at 55 deg/s,
  Home/End (numpad 7/1) step the height 1.5 m per 0.1 s held (start, near the water, the
  waterline, under), numpad 9/3 and a left drag tilt, the wheel moves 10 m (*ours*); kept
  between 300 m below and 50 m above the sea. While it is active those keys move the camera
  (Home/End then do not set the torpedo depth); letter keys stay boat orders. `--view free`
  starts in it (headless: from the external orbit given by `--yaw/--pitch/--distance`).
- **Ship camera** (F12 then `,`, label SHIP CAMERA; `ViewMode::Ship`): orbits the own boat
  and rides with it (azimuth counted from the heading); a left drag swings it round and
  over (about 150 px up for 45 deg), Home moves it away (30 m/s; End back is *our choice*);
  the wheel, PgUp/PgDn, Ins/Del do nothing in it. Its title is menu string 3714.
- **Pages** (`ui.md` follow-ups): log lines without a role pass an empty role; the crew
  page (`Page barracks`) shows the crew model (`HudModel::crew`: compartments by the menu
  strings 245–256 with efficiency and one figure per man by grade, the boat line, date,
  hull integrity and the cutaway by class: Type II/VII/IX/XXI), drawn with
  `Hud::draw_except` only for a boat without a crew model (then OpenSH's crew screen shows
  under it); `GameHud::tick` runs the slide-out panels every frame; the recognition page
  shows the original book (`recognition::load_book`) for the open class of our manual
  (ticked when identified; our overlay manual only for a class the original book lacks);
  the notepad's range sheet gets the mast and range (`StadimeterModel`); the 2D pages'
  commands (`take_page_commands`) turn pages, identify, start the stadimeter, add a captain's
  log entry, and send a status or contact report (a radio message line plus a log line);
  on a map page with the original tool buttons (`Hud::map_view`, `MapState::set_page`) our
  chart leaves out its own tool strip and info panel and fits its paper, scale bar and zoom
  to the page's chart rectangle.
- **Gaps.** The mods' extra optic and TDC panels all show (their toggles are unknown) and
  the GWX observation periscope has no opening, so it shows the scene without a mask; no
  stadimeter line or optic reticle of ours in the original's optics (the page art has its
  own); the gun pages' ammunition buttons and range dial are not bound (keys and officer
  orders do it); radio messages are only the reports the player sent; the right mouse
  button does not leave a station yet.

### The interim text HUD (`--overlay-hud`)

Plain overlay text (ADR 0008's styled UI comes later): mission UTC time and elapsed time,
compression (or PAUSED, or the achieved rate when lower), speed in knots, heading, ordered
course, rudder, depth and ordered depth, telegraph, tubes (`>` marks the selected one;
ready / reload seconds / empty) with the torpedo settings, up to four contacts (bearing and
range), sound contacts (`Sound: Warship 113 Long closing`, up to three), the noise meter
from `PlayerView.noise` (`Noise [##........] 20%`, SILENT RUNNING when rigged), battery and
crush depth, the view and its bearing, and the event log. In the optic views the tube and TDC
lines move to the TDC panel and the text uses the panel's scale ("Periscope and TDC").

### Crew and damage screen (F7)

`crew_ui.rs`, drawn on the overlay between the top of the screen and the event log at the
largest text scale that fits: title (id 2168) and hull integrity (589); one row per crew
compartment in hull order (stern torpedo room to bow torpedo room, then watch tower, deck
gun, flak, damage control) with men/slots, efficiency level and bar, fatigue bar, and for
the hull zones the damage and the flooding state (none, leaking, light, serious,
critical; thirds of the zone's flooding, leaking below 2 %); then the systems list with
health (DESTROYED in red) and the men aboard/ashore. Keys: Up/Down select, Enter man the
selected compartment (`CrewCommand::Man`), Delete or `R` send its men to quarters
(`CrewCommand::ToQuarters`), Esc or F7 close; F2–F6/F12 close it and switch view. Mouse: the
Man/Rest buttons, a row selects it, right click sends to quarters. Refusals come back as CE
log lines. Moving single men and burying the dead are on the layout's crew page (dragging a
man to another box, a click on a dead man: `documentation/ui.md`, "Crew page"), not on this
fallback screen.

### Event log

Lines read `HH:MM ROLE: text` (game clock; the last four are shown, the newest orange, older
white; `src/crates/opensh/src/{events,speech,messages}.rs`). Every line is a `speech::Report`:
its text (data string or fallback) and its voice line come from the same report. Roles: CE
chief engineer, WO watch officer, WE weapons officer, SO sonar man. Sensor and damage reports (string ids of
`Menu/en_menu.txt`): SO sound contact with type, speed word, closing/moving away, bearing and
range class (815, 821/822, 4240+, 841/842), "Enemy is pinging us" (598), "Depth charges in
the water" (603), sonar echo (fallback text); CE flooding in a compartment (635 with the
compartment names 636+ of the hull compartment's location, for a leak and for a
compartment's flooding rising, `FloodingChanged`; the same line is said once), compartment
destroyed (634), system damaged/destroyed (633/634 with the system names), each piece of
equipment damaged/destroyed (633/634 with its name 451+slot, `EquipmentDamaged`) and
repaired (707, `EquipmentRepaired`; said by the officer whose voice line it is: periscopes,
tubes and guns the weapons officer, radio and radar the radio man, hydrophone the sound man,
the rest the chief), "We cannot stop the flooding!!!" (4518, `FloodingUncontrolled`; the
weapons officer, whose line it is in the data), "We're taking damage" at crush depth (604), the worst flooding level
rising (592–594), a warning at 90 % of crush depth (514), "We are diving too deep" below
crush depth (515), the battery passing 30/20/10 % (4420, *our steps*) and empty (4421),
rig/secure for silent running (1003/1004), crew refusals (the refusal strings); WE tube
ready (659), "We've been spotted" when an enemy gains contact on the boat (596), "We're under
attack" when shells hit it (602), "Enemy ship is ramming us" on a collision with an enemy ship
(606); SO "Enemy ship engaging us" when a warship fires at the boat (599). Reports: WO sightings of ships, submarines and aircraft
("Ship spotted, sir! Bearing 045! Medium range!", 810–812; the range class comes from the contact
range limits in `Contacts.cfg` `[ContactRange]`, defaults 1000/3000/20000 m), "Enemy aircraft
engaging us" (600), "Firing at will" / "Holding fire" for gun orders (1054+, with the
watch officer's voice lines), "Star shell, sir!" when an escort's star shell burns within
12 km and the boat can look (surfaced or at periscope depth; *our text and range*); WE
tube fired and "Torpedo in the water" (706), torpedo impact, dud, missed; for the boat's
own torpedoes "Torpedo detonated prematurely, sir!", "Detonation under the keel!" and
"Torpedo running in circles, sir!" (*our texts*: the data has none); SO "Splashes close by,
sir! Hedgehog!" for a hedgehog salvo within 3 km (*our text and range*); SO ship sinking. WO
for a periscope order the simulation cancels (`SimEventKind::PeriscopeStopped`; *our texts*,
no data string has one): "Cannot raise the attack periscope, we are too fast, sir! Slow to
7.5 knots or less." (the data set's periscope speed limit, named in knots; "Lowering the
... periscope" when a raised one comes down), "..., we are diving, sir!", "..., it is out
of action, sir!"; text only.
Mod-pack lines (the two files at the root of OAE's and GWX's speech folder; no data file
names them, so the situations are *our reading*): SO "Incoming torpedo, sir!" when an
enemy's torpedo is fired from within 6 km running within 15 degrees of the bearing to the
boat (`IncomingTorpedo`), WO "Smoke on the horizon, sir!" when a ship at long range range
class is sighted with at least two others of its side within 4 km and the visibility is at
least 10 km (`SmokeOnHorizon`, said before the sighting); neither has a data string, and
stock has no voice file for them (silent text-only lines there). The docking and "follow
the escort" lines (WO; texts 4612-4615 of the menu strings; no trigger is defined in data) await the harbour flow
(follow-up). The escorts' and convoys' own decisions (an escort called in or giving up, a convoy's
emergency turn, scatter, stragglers) are nobody aboard's knowledge: debug log only; CE "Hull damaged, sir!" for the player's boat. Order echoes come from
the crew's acknowledgements (`SimEventKind::OrderAcknowledged`, after the crew's delay): CE
"Ahead full", "Set speed 8 knots!" (4426), "New course 045 degrees!" (4428), "Hard to port" /
"Rudder 15 degrees to starboard!" / "Rudder amidships" (1026–1028, 4400/4401), "Surface the
boat", "Periscope depth", "Snorkel depth" (1033), "New depth 25 meters!" (4427), "Crash
dive", "Rising/Lowering snorkel!" (4415/4416); only from the acknowledgements (the snapshot
shows an order at once, the crew answers seconds later: echoing both said the first order
twice). "Current depth 11 meters" when an ordered depth is reached. Identical lines are not repeated within 10 s (60 s for pinging,
engaging, under attack and spotted; 30 s for star shells, hedgehogs and uncontrolled
flooding).

A ship of another unit lost: "Enemy Unit Destroyed" / "Friendly Unit Destroyed" / "Neutral
Unit Destroyed" (strings 4140–4142, Navigator "NA", no voice; `Report::UnitDestroyed`,
`events::allegiance`: a neutral side, a side other than the player's, else friendly), as
observed by an agent playing the original stock game (2026-12-12): "NA: Enemy Unit
Destroyed" about 2 s after "WE: Torpedo Impact!" on a C2 broken in two, and no "Ship
sinking" or tonnage line. `Report::ShipSinking` (SO) stays in the speech table but is no
longer sent. The TDC card blanks when its target is lost (the lock is released), as
observed: the card still showed the target at the impact and was blank with the message.

Wording comes from the original's English string table (`Menu/en_menu.txt`) read through the
VFS at load (`Messages::load`): sighting templates, range words, telegraph names, depth and
surface phrases, torpedo messages, hull damaged. Hard-coded English fallbacks (the data has
no string): the sonar echo, aircraft shot
down and deck-clearing reports; the
whole set is also the fallback when the table is missing. Window mode builds its log the same
way and calls `EventLog::observe` for every published snapshot.

## Periscope and TDC

The attack stations (`periscope.rs`, `tdc_panel.rs`, `recognition_ui.rs`; manual:
`notes/manual/attack-stations.md`, `torpedo-attacks.md`; observed in the owner's screenshots of the original (2026-12-11)
and by an agent playing the original stock game (2026-12-12): `notes/observed/stations.md`). Drawn with the overlay canvas, plain and readable; the
art-styled panels of ADR 0008 come later.

**Optics** (`periscope::Optic`). Zoom levels and field angle are the data set's
(`data/Library/Cameras.dat`, `Optical.ZoomLevels`, `CameraParams.AngularAngle`;
`notes/formats/controllers.md`), read at start (`profile::read_optics`, "Data profile");
the stock values below are the fallback (OAE: attack periscope 60°, observation 1.5/6×,
UZO 1/6.6×, binoculars 8× 90°; GWX: attack periscope 50.75°, UZO 7.1×, binoculars 8×). The
reticle marks and the stadimeter/speed-clock maths are the simulation's
(`opensh_sim::tdc::notepad`):

| Optic | Key | Zoom | Field at 1× | Reticle marks (manual p. 39) | Mask |
|---|---|---|---|---|---|
| attack periscope | F3 | 1.5× / 6× | 57.265° | 1° / 5°, high power 0.25° / 1.25° | circle |
| observation periscope | `O` | 1× / 4× | 57.265° | same | circle |
| UZO (surfaced only) | `U` | 7× | 57.265° | 0.2° / 1° | two eyepieces |
| bridge binoculars | `B`, F4 + Tab | 7× | 91.8° | cross | two eyepieces |

Geometry (ADR 0008): the optic circle is centred, radius 0.36 × the screen height
(`periscope::optic_radius`; smaller, down to 0.26, when the screen is too narrow for the TDC
panel at its smallest scale beside it, e.g. 1024 × 768); the field
across its diameter is the field angle / magnification (Likely: the original's periscope
viewport is square at 4:3 and the angle spans it); the camera's vertical field of view is
derived from it (`periscope::fov_y`), so reticle marks, the lock pick and the stadimeter
use the camera's projection and read the same at 4:3, 16:9 and 21:9. Around the optic a
mask (opaque outside, a dark band inside the rim) is composited under the overlay
(`apply_mask`, one pass over the image). The optic shows a relative-bearing scale on top
(1°/5°/10° ticks as space allows, labels every 10°), the reticle (horizontal ruler with the
graduations, labels in degrees; ticks on the centre post for heights), the readout "BRG
true, REL relative, zoom" under it, brackets on the locked contact, and the stadimeter line
while measuring. Dark with a note when the periscope is lowered or out of action, or the
UZO is used submerged; a raised head under water shows the water (the under-water look)
with the note "periscope head under water" (`periscope::awash_note`; the sensor side,
`PeriscopeView::sees`, is blind then too). A dive takes the scope down once its head is
2 m under (`AUTO_LOWER_SUBMERGENCE`, while sinking), and the view goes black; held at a
depth, the scope can be raised again and shows the water. With a lock the optic follows the target (from the interpolated poses);
turning it is then ignored until unlocked.

**Lock.** `L` (or LOCK) locks the TDC (`TdcCommand::Lock`) on the live ship or submarine
contact closest to the crosshair within half the optic's field; outside the optics on the
nearest contact. The lock gives the bearing only (the TDC follows it every tick); range,
course and speed stay what they were until the card is sent. Observed by an agent playing
the original stock game (2026-12-12): the optics' card (ship, range, AOB, speed) is filled
from the crosshair's contact before any lock, and only its tick (accept) passes the data to
the TDC; without it the TDC keeps its previous (or zero) inputs and the shot misses.

**Card** (`HudModel.card`, the notepad's SHIP/RANGE/ANGLE ON BOW/SPEED rows). Assisted
(the default, `TdcConfig::manual_targeting` off): the crew's estimate of the locked contact,
else of the contact under the crosshair (`tdc_panel::AttackUi::card`; ship = the
recognition entry's display name), drawn as `2942m`, `46Port`, `8Kts`. Its tick (Accept,
`tdc send`) sends `TdcCommand::Estimate(target)`: range, course and speed taken once, then
dead-reckoned by the TDC's auto-update. Manual: the card shows the notepad and the tick
sends the notepad (below); `Estimate` is refused. The gyro-angle counter shows the TDC's
solution and so changes when the card is sent. The weapons officer's "target nearest"
orders lock and send. No realism setting for the tick was found in the data.

**Recognition manual** (`N`, "Manual"). One page per ship class of the data (stock: 56;
`UnitCatalog`, figures from the class's `ShipParams`): class id, merchant/warship, the unit's
`<folder>_sil.tga` page (side view on a height grid plus 0°/20°/45° views), length, beam,
tonnage (mass), top speed, draught and mast (the cfg's `Mast`; estimated as 0.15 × length +
8 m when missing, marked "est."). Merchants first. Buttons X, <, >, ID. Identify ("ID",
Space) writes the page's mast height onto the notepad. Display names and nationalities are
not shown yet (not available to the game).

**Notepad** (top of the panel): ship and mast, range (m and hm), AOB (S/P), speed, each
with −/+ (100 m, 5°, 0.5 kn; Shift ×10, ×3, ×4) and P/S; buttons:
- **Stadi**: the stadimeter (manual p. 39): put the crosshair's horizontal line on the
  target's waterline, the red line follows the mouse (or Up/Down) to the masthead; click or
  Enter takes range = mast / tan(α) (the manual prints sin; equal to 0.1 % below 2.5°).
  Needs an identified mast (wrong identification → wrong range, as in the original).
- **Clock** / **Stop**: two timed sightings (bearing from the TDC when locked, else the
  view; range from the notepad, so measure it again before stopping; at least 5 s apart)
  give the target's displacement → speed and course → AOB at the current bearing.
- **Send** (the card's tick): assisted, the crew's estimate (above); manual, the view
  bearing (when not locked), then range, AOB and speed to the TDC.
- **X**: clears range, AOB, speed and the clock (keeps the identification) and resets the
  TDC (target speed 0 = point and shoot).

**TDC panel** (right edge, anchored; text scale chosen so it fits beside the optic; on
narrow screens the optic shrinks instead of being covered): lock, bearing, range (hm), AOB, target speed; torpedo speed
at the speed setting, depth, pistol (buttons Spd, Dp−/Dp+, Pistol); single/salvo (S/S) and
spread (−/+ 1°, 0–20°); the FaT/LuT pattern dials (straight run with auto, leg with auto,
first turn P/S; LuT second gyro angle ±180° and pattern angle 0–180°; shown only while a
tube holds a FaT or LuT torpedo, `TubeView.guidance`, the LuT row only for LuT); "SALVO IN
PROGRESS (n to go)" while `PlayerView.salvo_pending` > 0; one row per tube: lamp state
(ready, reload seconds, reload stopped, empty), bow/stern, torpedo, gyro angle, run time and
VALID / GYRO LIMIT / OUT OF RANGE. Each tube shows its own solution from the snapshot
(`TubeView.solution`: its mouth, facing and torpedo); without one, tubes firing the same
way with the same torpedo share the TDC's solution (a salvo adds its fan offset, as the
simulation fires it), others read "select to solve". Clicking a row selects the tube
(salvo: adds or removes it). Then the gyro-angle line, UNLOCK/LOCK and FIRE (Enter).

**Headless.** `tdc …` script orders (above) run the same `AttackUi::apply` as the window;
headless screenshots in a first-person view point the optic at the locked target and show
the panel and the open manual. Example (16:9, attack periscope at periscope depth):
`--seconds 70 --view periscope --look 45 --script "t=0:telegraph stop; t=0:periscope;
t=55:tdc lock; t=60:tdc book; t=60:tdc page 0; t=60:tdc identify; t=60:tdc stadimeter;
t=62:tdc send" --screenshot ../tools/local/game/periscope.png`.

**Tests.** Unit tests: optic projection and fov, graduations, stadimeter, mask; notepad →
TDC commands, speed clock maths, per-tube rows and salvo fan, button hits; manual pages;
`tdc` script parsing. `tests/it/attack.rs`: `attack_assisted_lock_tick_and_fire_hits` (lock,
send, fire), `attack_ticked_card_hits_a_7_knot_crossing_ship_at_500_m` and
`attack_unticked_card_misses_a_7_knot_crossing_ship_at_500_m` (lock and fire without the
tick: the TDC aims along the bearing with zero speed and misses), and `attack_manual_stadimeter_clock_send_fire_hits` (manual targeting: lock, identify,
stadimeter, clock twice, send, fire) hit a synthetic crossing merchant;
`real_attack_slice_manual_hits_the_merchant` (`#[ignore]`, `OPENSH_DATA`) does the manual
attack on the slice scenario's merchant (stock: identified KLS, stadimeter 2832 m at 60 s,
clock 8.0 kn AOB 52 P, fired at 122 s, impact at 272 s).

**Open:** the depth meter (the head height is in `PeriscopeView::head_height`); the chronometer and
launched-torpedo panel; the AOB tool; display names and nationalities
in the manual; the manual-targeting realism switch in the game's options; reading the optic
values from the camera library at run time.

## Maps

Two full-screen 2D plots in the window (`src/crates/opensh/src/map*.rs`), drawn on the CPU
into the overlay image with the HUD over them (the HUD at its small text size, so the chart
shows); the 3D view keeps running underneath. Sources: `notes/manual/sensors-and-radio.md`
(navigation map and its tools), `notes/manual/attack-stations.md` (attack map),
`notes/observed/navigation-map.md` (observed by an agent playing the original stock game,
2026-12-12) and `notes/observed/stations.md` (the owner's screenshots of the original,
2026-12-11, and the same agent's play) (look and behaviour); what was not observed is ours.

| Module | Content |
|--------|---------|
| `map.rs` | `MapState`: the open map, cameras, input, drawing both screens, tracks; `compose`, `hud_size` |
| `map_course.rs` | `PlottedCourse`: waypoints and the navigator |
| `map_tools.rs` | Tools and their geometry (range/bearing, AOB, timed speed), drawings, eraser picking |
| `map_view.rs` | `MapFrame` (mission frame ↔ latitude/longitude), `MapCamera` (centre, metres per pixel), scale bar, grid steps, labels |
| `map_terrain.rs` | `Chart`: land coverage, coast ink and relief from `opensh_world` (`Map1`, `Map2`, cells by zoom), in 256-pixel tiles cached per scale |
| `map_style.rs` | `MapSettings` (`Maps.cfg` `[Map0]`/`[Map1]`, `TerMaps.cfg`), `MapArt` (paper, unit symbols, city dot, wreck and selection marks, fonts, the tools' mouse pictures) |
| `map_font.rs` | `ChartFont`: the original's bitmap fonts (`FPCond12` labels, `FPPencil12` tools) drawn scaled on the canvas |
| `map_grid.rs` | Naval grid (`opensh_campaign::grid`): lines in three strengths, labels by zoom; the fine net of the close zooms; prime meridian and equator |
| `map_contacts.rs` | `ContactBook`: the crew's contacts with the time of their last fix; grouping |
| `map_draw.rs` | `Canvas`: anti-aliased lines, circles, discs, convex polygons, text over an RGBA image |

**Geometry.** Map positions are mission-frame plane points (east, north) in metres; the
chart is the data's flat map space (ADR 0014), so map distances are the simulation's metres
and the latitude/longitude grid is straight. North is up.

**Navigation map (F5).** Reference: the map observed by an agent playing the original stock
game (2026-12-12; `notes/observed/navigation-map.md`, stock, 1024 × 768); "observed" in this
paragraph, under "Navigator" and under "Tools" means that play; side-by-side comparison shots in `tools/local/game/map2/`
(`real_map_observed_bight`), second pass in `tools/local/game/navmap3/` (side by side with the observation; the chart rectangle is the page's 1024 x 656 layout).
- **Opening**: centred on the boat in the middle of the page's chart rectangle (not the
  screen's), the first time at `InitialZoom`; while the player has not moved the view, a
  change of the chart rectangle centres it again. `NAVIGATION MAP` (string 2153) shows at
  the top left for 3 s (*ours*: "a moment").
- **Zoom** follows `Maps.cfg` `[Map0]` (`map_style.rs`): levels in metres per *layout*
  pixel (stock 1 … 40 000, OAE/GWX to 20 000), the chart `Resolution` (stock 1024 × 656,
  OAE 1920 × 1057, GWX 1920 × 950) mapped onto the page's chart rectangle, so a level
  shows the same ground at any window size; start at `InitialZoom` (500). Zoom in/out
  buttons, the wheel (one level per notch, at the cursor) and Tab/Shift+Tab (wrapping)
  step through the levels; with no tool in hand a left drag pans.
- **Second pass (2026-12-12)**: no coast ink; grid lines pixel-snapped; grid squares AA..AC, AP..AS, CL, CM not drawn, BG/BH outline only (`map_grid::NOT_DRAWN`, `OUTLINE_ONLY`), PB/PC added; two-digit numbers only in the boat's and the patrol area's large square; equator and meridian from the plane's zero lines; ports are the land layer's naval bases by name (Locations only as fallback), shown below `CityZoom`; a contact gets a fading tail astern instead of a vector; no hull for the own boat on this map; with a tool in hand a drag never pans (ruler: the far end follows the cursor after the release, a marker lands where the button comes up); ruler labels right-aligned, with a small labelled dot every scale-bar length along the line (observed at four zooms: 125, 25, 5 and 500 km, about 250 px apart; none on a line shorter than one step, none right at the end; `map::ruler_dots`).
- **Chart**: the paper `Gui/StrTactMap.tga` stretched over the chart rectangle (it carries
  the printed header and the compass rose of the observed chart), times a tint per
  channel by the relief byte under the pixel (`Map2`, else `Map1`; 46 = sea level): sea
  from (0.72, 0.905, 1.03) at sea level to (0.50, 0.70, 0.83) at byte 0 (depth share to
  the power 1.5), land from (1.12, 1.08, 1.035) to (0.97, 0.91, 0.78) at 140 bytes above
  sea level (end colours measured on the observation, curves *ours*). Land comes from the raster `TerMaps.cfg` gives the zoom: `Map1` from
  10 000, `Map2` (2 km pixels: the observed blocky coast) from 500, the terrain cells
  below (bilinear 200 m mask with the cells' vector coastlines as a faint ink, *ours*).
  `Map2` (233 MB) is read on a thread when first needed (`Map1` meanwhile); cells load
  nearest first within 12 ms per redraw. Land/ink come from 256-pixel tiles cached per
  scale (at most 320 tiles; missing tiles are rendered on several threads), so a pan
  reuses them. The chart is built in two layers (*ours*): the paper times the tints (row
  bands on several threads, the tints of each relief byte worked out once) and, over it,
  the marks (naval grid, prime meridian and equator, labels, patrol area, places) on a
  transparent layer drawn for one camera. The composed chart is cached until the view,
  page rectangle or goal changes. While the chart is dragged the marks layer moves with
  it by whole pixels and is redrawn at most every 250 ms (`MARKS_REFRESH`) and once the
  drag ends; meanwhile the map reports itself incomplete, so the window draws it again.
  The grid's three line layers are kept while the map is open and cleared only where
  lines lay (`map_grid::GridScratch`). The overlays (tracks, contacts, course, drawings,
  tools, frame) are drawn over a copy of the cached chart at each redraw. The layered
  chart differs from the earlier single-pass one by at most one level in about 0.2–6 %
  of the pixels (rounding of the marks layer). Costs: `architecture.md`, "Memory" (map redraws).
- **Naval grid** (`map_grid.rs`, `opensh_campaign::grid`, `cells_in`/`squares_in`; AN
  irregular as seen in game): one-pixel dark green lines (40/108/80) at 25 % between the
  two-digit squares, 48 % between blocks, solid on the large squares' outlines (each edge
  classed by the names on both sides). From `KriegZoom` (2000) up the letters once per
  large square (black) and the digits per square (grey); below it each square's whole name
  (`AN95`); labels that do not fit their square are left out. Below 50 m per layout pixel
  (observed: squares at 50, the net at 20; the threshold between is *ours*) a fine net
  replaces the squares: lines 50 layout pixels apart on the plane (`PixPerUnit`), every
  fifth darker (`MinorSqrs`), no labels. No graticule; the prime meridian blue and the
  equator red, translucent.
- **Patrol area**: the career's goal square (`PatrolBoard.goal`, via
  `BoardReader::goal` into `MapState::goal` when the game starts) outlined in red with a
  light fill and its name in the pencil face (*ours*: not observed).
- **Places**: harbours with `ShowOnMap` (`Locations.cfg`, one per name) as the city dot
  and a blue name, from `CityZoom` (10 000) down, as observed; red for an enemy port: the
  nearest naval base within 0.3° in the campaign's land layer (`Campaign_LND.mis`,
  `Class=NavalBase`) active at the mission's start has side 0 (British, American, ...;
  German bases are side 2). Observed: Southend and Dover red.
- **Scale bar** at the chart's lower left (27, 51 layout pixels from the corner): always
  250 layout pixels in five parts (one major square of the net), labelled in whole units,
  metres below a 10 km bar, else km (string 2698): `0 25 50 75 100 125 KM` at 500,
  `0 3 5 8 10 13 KM` at 50, `0 1000 .. 5000 M` at 20, as observed. Without the paper art
  our compass rose.
- **Own boat**: a black ring with a short fading line astern, inside a blue ring from
  `HarborZoom` (50) up (the switch zoom is *ours*); a hull outline once 67 m is over 14 px;
  its track dashed.
- **Contacts** (`map_contacts.rs`): only the crew's knowledge — held contacts
  (`Snapshot::contacts`, at their last known position) and the sound man's bearings
  (`PlayerView::sound_contacts`, a dashed line from the boat as long as the range word's
  band: 1/3/8 km, *ours*) and, while the radar is on and working, its beam (a green line
  from the boat to the set's range) and its contacts not also in sight (green squares at
  the echo's bearing and range; `PlayerView::radar`, *ours*: the original's radar plot is
  not observed; the radio man reports new ones, "Radar contact, sir! Bearing NNN! <range>
  range!", string 814, and the receiver "Detecting radar signals!", 817). Type and side as the lookouts see them; course and speed only
  while in sight. A fix is current while the reported position is the unit's this tick;
  otherwise the symbol fades and shows its age (`12 min`); contacts the sensors dropped
  stay remembered for an hour (*ours*). Symbols: the data's `Gui/Units` art by
  `Maps.cfg` `MatSymb<type><size>` (warship diamond, merchant square, submarine circle,
  aircraft triangle) tinted by side (enemy red, own blue, neutral green: *ours*), wrecks
  the destroyed marks; below `SymbolZoom` (10) each contact as its hull; from `GroupsZoom`
  (100) contacts of one type and side within 16 layout pixels share one symbol sized by
  their number (1, 2-4, 5+; *ours*) with the count, so a convoy shows as the group the crew
  sees. A current single contact gets a 10-minute course vector when
  `MapRealism::contact_vectors` allows. The TDC's target carries the selection ring. With
  the realism option **No map contact update** (`PlayerView.realism.no_map_update`; its
  help text: it disables the map's "god's eye mode") no contacts or bearings are drawn
  (*Likely*).
- **Plotted course** (as observed): thin black legs from the boat; at each waypoint a small
  flag, the distance along the course beside it (`204KM`) and over that the time still to
  go at the present speed (`hh:mm`, `N/A` below 0.05 m/s, string 2046); passed legs
  dimmed. New waypoints go after the end of the course, even a click on the boat
  (observed); the labels count down while sailing (distance along what is left, time at
  the present speed: observed pairs fit one steady speed). While plotting, the newest
  waypoint's text is red and a translucent compass card (points turned about: S up) lies
  round it. With the course tool a press on a waypoint drags it (*ours*); with no tool a
  drag pans, waypoints and all (observed).
- **Marks**: a small black X with a red `Mark <n>` (string 2254), no time.

**Navigator** (`map_course.rs`; our model, the manual only describes plotting and
following). Ending the plotting (right click, another tool, closing the map) starts the
following (NA "Following plotted course!", observed) and, with the engines stopped, orders
ahead standard (observed: the CE's "Ahead standard" follows). For each new snapshot (window: the newest every frame, map open or not) the
navigator orders `Command::Course` to the next waypoint when the ordered course is off by
more than the larger of 2° and atan(125 m / distance) (keeps the CE's course echoes rare).
A waypoint is reached within 250 m, or abaft the beam within 1 km (the AI's rule). After
the last one the boat holds its course (NA "Last waypoint reached!"). A helm order by the
player (course keys, rudder) stops the following; Ctrl+R resumes it (NA "Returning to
course, sir!", or "No course plotted, sir!"). Wording: string table ids 4712, 4713, 4722,
4723. Headless runs and scripts have no navigator yet.

**Attack map (F6).** Pale blue paper centred on the boat (a pan offset is kept), no grid
(as in the owner's screenshots of the original, 2026-12-11, `notes/observed/stations.md`); range rings at a 1-2-5 step (labelled) and a bearing fan every 30°; the own
hull with the heading line to the edge; contacts as above with a label (type, bearing,
range, speed if vectors are allowed); the player's torpedo tracks (green, the running
torpedo labelled with its run time, finished tracks faded; the player's are those whose
`UnitView.launcher` is the boat, else one first seen within 300 m of it); the TDC: a
dashed bearing line to its target (bearing and range as entered), the target as a green
ring with a dashed line to the predicted hit, and the **solution**: each firing tube's
whole torpedo path as the simulation would run it (gyro turn, run, FaT/LuT pattern legs;
`opensh_sim::tdc::plot::attack_plot`, captured on the simulation thread with the
`CombatView`), red and solid when valid, orange and dashed when not, and the hit point with
a cross and `gyro +NN  run M:SS` (GYRO LIMIT / OUT OF RANGE); the boat's running torpedoes
show the path still ahead of them dashed green. Without a plot (no tube) the solution is a
red line from the boat to the hit point.

**Tools** (both maps). The original page's buttons (`Buttons` group of the page; tooltips
2242-2256) map through `MapState::tool_named`: Zoom in, Zoom out, Waypoints (plot course),
Ruler, Range (compass), Marks, Angle (protractor), Eraser, Clear map (removes the drawings
and finished torpedo tracks; the plotted course stays, as observed), Help (the tool helper: the
tool's next step beside the cursor). Without the page: OpenSH's strip at the top right
(`+`, `-`, Boat, the tools, To TDC); also Ctrl+key. Marks, lines, circles and the course
are kept in `MapState` for the whole patrol (the game session). A chosen tool stays in
hand until another is chosen; its picture from `Menu/MouseCurs` (`Mouse.cfg` names and hot
spots: Line, Compass, Course, Pencil, Protractor, Eraser, Square for the timed speed) is
drawn at the cursor and the window's cursor hidden meanwhile. Left click uses the tool; a
drag with the ruler or the dividers draws from the press to the release, other drags of
more than 4 px pan; the wheel zooms at the cursor; Tab / Shift+Tab step through the zoom
levels; right click cancels the drawing, then puts the tool down (with no tool it does
nothing, as observed); Esc does the same and then closes the map; F5/F6 again closes it,
F2/F3/F4/F12 leave it for that view. The newest drawing is red, earlier ones black with
grey writing (observed). Drawings are shared by both maps and stay until erased.

| Tool | Key | Clicks | Shows |
|------|-----|--------|-------|
| Mark | Ctrl+M | one | a small X and `Mark <n>` |
| Line (manual: liner) | Ctrl+L | start, end (or a drag) | `0.0` at the start, the length in km at the end, a tick and label every 50 km |
| Circle (manual: compass) | Ctrl+K | centre, edge (or a drag) | the circle, an arrowheaded radius, the radius in km left of the centre |
| Course (navigation map) | Ctrl+W | one per waypoint | the plotted course |
| AOB (protractor) | Ctrl+P | target (the corner), a point ahead on its course, own boat | two arrowheaded arms and the angle between them at the corner (observed); to the TDC as the angle on bow, S/P as the TDC (positive = boat on the target's starboard side) |
| Speed (timed) | Ctrl+T | target now, target later | speed and course from the two fixes and the game time between them; a running timer while waiting |
| Erase | Ctrl+E | one | removes the nearest waypoint or drawing within 8 px |

Ctrl+Z removes the last waypoint (Course tool) or drawing, Ctrl+X clears the drawings and
finished torpedo tracks, Ctrl+C centres on the boat. **To TDC** (button, Ctrl+S) sends the
newest measurement: a line starting at the boat as `TdcCommand::Bearing` + `Range`, an AOB
as `AngleOnBow`, a timed speed as `TargetSpeed` plus its course as the AOB at the TDC's
current bearing (the TDC stores the course). With the optic input on, the optic overrides
the bearing. While a map is open, Ctrl+key never falls through to the plain-key orders.

**Open / differs from the original.** The original's grid beyond AN: other large squares
are irregular too (stepped outlines along coasts, BG and BH elsewhere), only some carry the
two-digit net at the far zooms, and the grid ends east of AG and AO (no AR, AS, CL, CM);
ours draws the regular bands everywhere (`tools/local/game/map2/sbs_z1.jpg`). The tool
drawer's tab and buttons are the HUD's; the page frame around the chart is not drawn by the
map; friendly ships' blue symbols carry no fading line; Eraser, Clear map and Tool helper
were not settled by the observation; the patrol-area marking, contact colours, sound
bearings, grouping thresholds and the "No map contact update" reading are not observed; the
attack map's `Maps.cfg` levels are not used; search patterns; a loader thread for chart
cells; a navigator for headless scripts.

## Sound

`audio.rs` (`GameAudio`) over `opensh-audio` (`documentation/audio.md`, ADR 0018); what
plays when is in `sound_map.rs` (pure), a model's sound sources in `unit_sounds.rs`, the
crew's reports and their voice lines in `speech.rs`. Window: updated every frame from the interpolated poses, events
and voice lines taken as the snapshots arrive. Headless with `--audio offline:…`: one
update per tick (`Session::run_observed`), the mix rendered up to the tick's time, so the
WAV is deterministic for a seed (without music, `--music-volume 0`: music streams decode on threads). Thresholds and curves marked *our choice* in the code are
ours; the data gives names, files, loop flags, volumes and radii.

| What | When / how |
|------|------------|
| Listener | at the camera every frame (mission-frame metres as `f32`). Place: **inside the hull** at a station (periscopes, maps F5/F6, crew F7, recognition manual) — exterior sounds low-passed at 800 Hz, ×0.55; **deck** (bridge, UZO); **outside** above water; **under water** (camera below sea level: 1200 Hz, ×0.8, sound speed 1500 m/s). |
| Unit loops | every unit's looping `SoundSource`s from its model's `.dsd` (`notes/formats/dsd.md`; not the `_hyd`/`_mix` channels), else engine/propeller/wake of a table class by category and length. Started within the sound's `MaxRadius` of the listener, stopped beyond 1.15×, faded out when the unit dies. Ships: engine pitch 0.7-1.15 and volume from revolutions = `StdByMaxRpm` (idle share) + rest × speed / 9 m/s; propeller and wake volume √(speed share). Running torpedoes: `Torpedo.Cruise`. Sunk ships: `Ship.Sink` for 45 s. |
| Own boat | its `.dsd`: one engine loop at a time by the simulation's engine state (diesels `DieselEx`, `DieselUw` for an under-water camera; motors `ElectricEx`), pitch and volume from the shaft revolutions over the plant's `eng_rpm`, the screws alongside, wake and wave lap by keel depth (`audio.md`, `notes/observed/engine-sounds.md`). Inside the hull its voices play muffled at 86 % (restarted when the listener moves in or out). |
| Guns and aircraft | `GunFired` at the gun: each gun its own report, the table's sound of its muzzle effect (`wpn_Cannon` `Fire.effect`, *data*: light flak `P02` machine gun, 3- to 8-inch guns `P09` gun, battleship turrets `P03` big gun, the mods' siren `P26`; `sound_map::report_sound`), by the bore when the effect has none (under 45 mm `P02`, under 160 mm `P09`, else `P03`; *our choice*); the window passes each batch's `CombatView::gun_reports` to the sound (`GameAudio::observe_guns`). Without them (headless runs, whose observer has no `CombatView`): aircraft guns and any gun firing at an aircraft the machine-gun report, a submarine's deck gun the gun report, ships' guns the big gun's (*our choice*). Every one-shot passes the one-shot gate (`documentation/audio.md`, "One-shot limits"); `ShellBurst` the shell's water explosion (`P08`) or the flak burst (`P19`); `ShellHit` the shell fire explosion (`P10`; on an aircraft the small splinter explosion `P06`; on the player's boat heard inside when the listener is aboard); `StoreHit` the bomb explosion (`P17`); `AircraftDestroyed` the plane splinter explosion (`P13`), `AircraftCrashed` its version on the water (`P12`). Aircraft engines are their models' `.dsd` loops like any unit's. |
| Events | torpedo fired by the player: tube door, then launch 0.8 s later; hit: the great torpedo explosion at the impact; dud at the torpedo; depth charges: inside the hull within 300 m the near interior blast, else the deep-water blast; outside the outside blast (deep-water version below 60 m); player damaged: two interior damage sounds (pipes, glass) in the hull, system damage sparks, leaks a pipe break, at most one per 0.35 s; enemy ping on the boat: the ping (+ the hull "coat" ping submerged); own ping echo: the ping. |
| Diving | dive ordered on the surface or crash dive: dive alarm, tanks flooding 1.5 s later; leaving the surface: the diving sound; surfacing ordered submerged: tanks blowing; reaching the surface: the surfacing sound (not repeated within 20 s: a boat at the surface line). Alarm and tanks play in the boat when the listener is aboard, else from the boat. |
| Hull creaks | inside the hull, submerged, at 1×: `opensh_audio::creaks` (`HullCreaks` + `CreakSounds`, the four unreferenced `Creaks_Level1..4` files; `documentation/audio.md`) with the stress = keel depth / current crush depth + diving speed + hull damage (the scheduler's test depth is 1, so its thresholds 0.35/0.55/0.75/0.95 are shares of the crush depth); seeded; below crush depth the level-4 creak with each warning. |
| Sound sources | a unit's looping sources play at their node of the model (`SoundSource` targets a node of the paired `.dat`; `unit_sounds::resolve_offsets`, the node's transform chain in model space, turned with the unit's pose); stock: every source of the slice and escort models placed. |
| Music | `opensh_audio::music::MusicPlayer` over `Music/music.cfg` (the config's certainty time, minimum play time and fade). The situation (`music.rs`, `MusicDirector`, *our rules and hold times*): **Defeat** once the boat is lost; **Victory** 90 s after a ship hit by the player's torpedoes sinks; **Battle** while any torpedo runs and 45 s after a torpedo was fired, hit or ran out; **High tension** 120 s after depth charges in the water, a charge within 2 km or damage to the boat; **Tension** while a hostile warship is among the contacts and 180 s after the boat was pinged or detected by an enemy; **Begin** for the first 90 s; else **Normal**. Music plays on through a pause; `--music-volume 0` turns it off entirely. |
| Ambience | outside/deck: ocean skyline (calm version below 7 m/s wind), wind (volume by wind), rain when the mission has precipitation (the local rain on the bridge); under water: the underwater bed; inside: the interior hum. Cross-faded over 1.5 s on a change of place. |
| Voice lines | the reports the log prints that have a voice form (`EventLog::take_spoken`, `speech::Report::utterance`): order echoes (telegraph, course with digits, rudder hard over or with degrees, depth with digits, periscope/snorkel depth, surface, crash dive; `Yes_Sir` for speed, snorkel, amidships and securing silent running), current depth, firing tube N, torpedo in the water, impact/dud/missed, tube N ready, ship and aircraft sightings (the watch officer has no digit files: no bearing), enemy aircraft engaging, sound contacts (type, closing, bearing digits, range), pinging, depth charges, enemy ship engaging, ramming, spotted, under attack, hull damaged, taking damage, flooding levels, critical depth, too deep, rig for silent running, system damage with a phrase, ship sinking, the gunners' "Firing at will" / "Holding fire" (watch officer), "We are in shallow waters" and "Depth under keel is" (navigator). Played by `opensh_audio::speaker::SpeechPlayer` (`documentation/audio.md` "Crew speech"): priority and timeout from the data's `Cfg/Message_*.cfg` entry offering the line's first phrase (else orders 3 / 6 s, others 5 / 20 s, *our choice*); one officer speaks at a time, priority 1-2 interrupts the others. The speech language is the settings' `[Languages] Voice` (`de`/`ge`: German, else English; `GameAudio::set_voice_language`, also when the options change it), the other folder if one is missing; one voice set per officer (`VoiceCast`: chief engineer 1, weapons officer 2, sound man 3, watch officer 4, navigator 5, radio man 6: our choice); mood `S` when rigged for silent running, `P` for alarms and within 60 s of a charge or damage, else `K`, falling back to the other moods and sets. Officers in another compartment over the intercom (band-limited): from the bridge everyone below, from inside the watch officer when surfaced, from an outside camera everyone. Equipment damaged, destroyed and repaired (`speech::equipment_phrase`: the system's `…_damaged`, `…_destroyed`, and `…_repaired`, `…_ready` or `…_intact` lines by damage slot; none for the radio antenna's own, the active sonar and the unnamed tubes 32–34), uncontrolled flooding (`We_cannot_stop_the_flooding`; German voices only, silent in English: no set's English folder has it) and the rough-sea refusals for the deck gun and flak (the watch officer's lines) speak the data's lines (2026-12-13; the owner: almost every report is spoken). Other reports (flooding in a compartment, compartment destroyed, battery, sonar echo, submarine sighting, torpedo failures, star shells, hedgehogs, the other refusals) stay text only: the data has no voice line. |
| Time compression | 1×: everything; 2-8×: effects ×0.6, ambience ×0.5, no creaks; above 8×: effects, ambience and music silent, voice lines kept (the queue's timeouts drop stale ones). Pause stops every voice but the music; loops and beds restart on resume. |
| Keys | `\` / Numpad `*` mute toggle, Shift+PgUp/PgDn master volume (see "Controls"). |

## Saving and loading

Patrol saves (`saves.rs`; format and rules in `saves.md`, "Patrol saves"). Escape over a
running mission, free campaign patrol or career patrol opens the original's pause page (`Page SaveInGame`,
observed with Options, Save, Continue, Exit Patrol and Save and exit): **Save** opens the
page's name box (the saves listed, a free name `Patrol <n>` proposed, OK; an existing name
asks "Overwrite game save?"), **Save and exit** saves and leaves for the main menu,
**Continue** (or Escape) resumes, **Exit Patrol** ends the game, **Options** opens the
in-game options. A game that cannot be saved (none at present) keeps the main menu
with GO TO GAME. **SAVED MISSIONS** (single mission sub-menu) lists the saves
(`Page LoadInMission`: Load Save, Delete Save with "Delete game save?"). Shift+F5 saves to
`quicksave`, Shift+F9 loads it.

- Saves are `<name>.patrol` in the `saves` folder next to the settings file.
- Saving is refused in danger (`saves.md`, "When saving is allowed"); `--save-anywhere`
  lifts the rule. The result goes to the message log with the data's strings ("Game saved
  successfully!", "Save failed!" plus the reason; a load error "Error while loading the
  saved game!").
- Loading rebuilds the scenario from the save's source with its seed on the loader thread
  (the loading screen of the mission), restores the simulation, the campaign traffic, a
  career patrol's career and run, the maps' drawings and plotted course, the message log,
  radio page and captain's log, the attack notepad and the station and camera, and the
  game resumes paused-free at the saved moment. A career patrol that has ended (back in
  base) is not saved.
- Not saved yet: the notepad's running speed clock and the TDC panel's selection.

## Campaign patrol

`--campaign` (`campaign.rs`) starts the boat (`--boat`, default the Type VIIC) stopped and
surfaced at `--at` on `--date` with the mission editor's default weather. The scenario is
built by the sim's mission loader from a mission file holding only the boat (which fixes
the mission frame at the start). A `PatrolStreamer` then runs `opensh_campaign::Streamer`
around the boat at the start and every game minute (after the tick that passes it; in the
window on the simulation thread, headless in `Session::run_observed`): groups within
`--radius-km` (default 200) enter through `mission::spawn_group` (`SpawnGroup::to_mis_group`,
routes and stations as in missions), groups beyond 1.2× the radius or gone from the
campaign leave through `mission::remove_units` (the units stay in the snapshot flagged
`removed`; drawing, effects, sound, target picks, focus cycling and the dump skip them).
Groups the sim cannot run (land units, aircraft) are kept as active without units so they
are not offered again. Deterministic for `--seed`. The HUD shows the date and time as in
missions; the maps show contacts as usual.

Stock, 1941-06-01 12:00 at 47.5N 5W, 200 km: one group at the start (a patrol boat 183 km
off), a trawler enters after 4 minutes; land units at Brest and Lorient are skipped.
Loading the campaign and building the patrol takes about 0.6 s; 10 simulated minutes
0.2 s (release). With 20 km at 49.0N 5.1W the patrol boat nearby leaves after 27 minutes.

## Career patrols

`campaign/career.rs` (`CareerRun`, attached to the `PatrolStreamer`) follows a career
patrol after every simulation tick, once per game second (`opensh_campaign::career`
`PatrolTracker`). The patrol is outbound until the boat is inside its orders' grid square
("Reach grid X" complete). It is then on station; the time inside the square counts up to
24 hours (*our choice*), and then "Patrol grid X for 24 hours" is complete and a
headquarters signal orders the boat home. Kills are dead ships and submarines that are not
the player's. Their tonnage and renown come from the unit's cfg (`Displacement`,
`RenownAwarded`), scaled by `Basic.cfg` `[RENOWN]` for the side. Headquarters radio
messages from `data/Campaigns/Campaign/messages_<lang>.txt` arrive by date while the boat
can listen (surfaced or at periscope depth). The patrol ends when the boat, having been
more than 16 km out, is surfaced within 8 km of the base's departure point (*our choice*),
or when the boat is lost. The patrol starts at the berth in harbour (8.6 km from the
departure point at Wilhelmshaven), so the boat must first leave past 16 km; the departure
point is where the patrol leaves and comes back. When the flotilla moves base while the
boat is at sea, the run's tracker (given the flotilla's bases) sends the boat to the new
base (`campaign.md`, "Getting home").

**Between patrols** (`campaign/outfit.rs`, `campaign/desk.rs`; `campaign.md` "Between
patrols"): a career patrol's boat carries the career's outfit. `menu::load_career` builds
the scenario with `campaign::patrol_scenario_with`: the career's torpedo load replaces the
year's default in the boat's torpedo fit before the boat is built (`outfit::apply_load`:
tubes first, then the internal reserves; the deck containers keep theirs), then
`outfit::equip_player` puts the fit on `SimState::fit` (a boat without a snorkel cannot
snorkel: `SimState::snorkel_fitted`), sets the active sonar when the `Sonar` slot holds
one, converts the radar, warning-receiver and decoy ids through the sensors' equipment
table and applies them (`library::fit_unit`), and makes the career's men the crew
(`career_crew`: the data's rank rules and the class's layout, every man rested; the
simulation's `roster_slot` is the man's career id). Once per check the run records the
men's health; at the end, before `finish_patrol`, `Career::crew_returned` takes it (the
wounded to hospital, the dead struck off). A save loaded for a patrol is completed
(`CareerData::complete`). `desk::GameDesk` is the interface's `CareerDesk` (registered by
`FrontEnd::open`; `CareerData` loaded on first use). Test: `real_refit` (two patrols, a
system bought on the U-boat page between them, carried by the second patrol's boat).

The end writes the save: the patrol record, renown, the date after the base days, the
re-equipped boat, the torpedo load and the next orders. The window shows the objectives on
the orders page (`BoardReader` → `OrdersModel`), and the signals on the radio page and in
the message log. When the patrol ends it goes back to the menus with the report.
`board.goal` (the grid square) is marked on the navigation map (`BoardReader::goal`).

## Debriefing

Single missions and academy courses carry a mission script (`documentation/simulation.md`,
"Mission script"): objectives complete or fail, messages arrive (`SimEventKind::MissionMessage`),
held-back groups enter, and the mission is accomplished, failed or ended by the boat's loss
(`MissionStatusChanged`). `opensh_sim::mission::debrief::Debriefing::of(state, end)` collects
the end data: status and end reason (boat lost, or `EndReason::Quit` passed by the game when
the player leaves), the objectives shown to the player with Incomplete / Complete / Failed,
the player's kills (name, class, tons, time), tons sunk and units lost per side, the crew at
the start and the end, the renown of the completed objectives and each kill's class
`RenownAwarded` (`kill_awards`, for the academy's exam score); `to_text()` gives a plain
report.

The page is the data's own: the menu layout's `Page final` (group 0x20), filled by
`opensh_ui::screens::debrief::Debrief` from a `DebriefModel` the game fills from the
`Debriefing` (`documentation/ui.md`): the summary lines of string
582 ("Mission ended", Allied / Axis / Neutral tonnage sunk, units lost, starting and ending
crew) with the numbers in the right-hand column (string 583 and the crew counts as the
observed page writes them, "23 healthy, 0 wounded, 0 dead"), "Primary Objectives" and
"Secondary Objectives" (577, 578) over scroll texts listing each objective with its state
(579..581), "Mission completed" (33) in the outcome line when accomplished *(placement ours)*,
the mission title on the line under "MISSION RESULTS" *(ours)*, "Continue mission" (575;
hidden once the mission has ended) and the second button relabelled "Exit To Menu" (175), as
in the observed single-mission summary (`notes/observed/front-end-menus.md`). Continue sends
`ResumeGame`; Exit goes to the main menu with no mission running.

The game (`menu::debrief_model` turns a `Debriefing` into the page's `DebriefModel`:
accomplished when the status is, ended once there is an end reason, tons and units rounded,
crew as healthy/wounded/dead):

- The simulation thread publishes `Debriefing::of(state, None)` with every snapshot
  (`Published::mission`; `None` without a script, so career patrols keep their own report).
- Leaving: Escape opens the main menu as before; over a running mission with a script its
  EXIT GAME opens the debriefing (the page observed on leaving a mission, with "Continue
  mission" and "Exit To Menu"; reaching it through EXIT GAME is *ours*: the data's in-game
  pages offer no mission exit the game uses). Continue goes back to the paused game; Exit To
  Menu ends the mission (`Action::EndMission`: the game is released and its debriefing,
  ended `Quit`, is logged) and shows the main menu. An accomplished or failed mission plays
  on until the player leaves this way.
- The boat lost: the debriefing opens by itself 8 s (wall time, *ours*) after the loss is
  published, without Continue; Exit To Menu (or Escape) ends the mission.
- Message log (`EventLog::mission_lines`): a mission message is the radio man's
  `RA: Radio Message Received` (string 4191; observed line) followed by `RA: <text>`
  (*ours*), and the text also goes to the radio messages page with the radio man's code; an
  objective shown is `Mission objectives: <name>` (2719), completed or failed
  `<name> - Complete|Failed` (580, 581, as the page lists it); the mission accomplished
  `Primary Objectives Completed` (4215), failed `Mission failed` (no data string). The
  log's colours are its own (newest line orange); objective and status lines have no
  officer code.
- Attention: mission messages and the mission accomplished or failed drop time compression
  to the data's `RadioReport` (8; 1 for a message marked critical, *guess*;
  `documentation/simulation.md`, "Attention").
- Headless: `--debrief <image>` ends the mission after the run (`Quit`, unless the boat was
  lost), prints `to_text()` and renders the page at `--width`×`--height`, e.g.
  `cargo run --release -p opensh -- --data ../assets/stock --mission
  "data/SingleMissions/English/Barham/Barham.mis" --seconds 60 --debrief out.jpg`.
- Tests: `menu::tests::debriefing_to_page_model`, the page's screen test, and
  `tests/it/real_debrief.rs` (`python tools/test.py area debrief`: the battleship mission won
  with scripted torpedo hits fills the model and the page on the stock layout; the harbour
  mission, its warship tonnage credited to the player's record (the file holds only the
  boat), sends its message, which drops time compression and reaches the log).

## Performance overlay

`perf.rs`; for the owner to see what is heavy when the game lags, and to send a log.
Ctrl+Shift+F12 (window, menus included) or `--perf-overlay` shows a small panel at the top
right (8×8 text, doubled from 1440 lines up; 40 columns, so it fits 4:3 to 21:9), redrawn
four times a second:

- **FPS and frame time** (start to start of the window frames): mean, 95th percentile and
  worst over the last 5 s, and a graph of the last frames (one bar each, newest right,
  0–50 ms; lines at 60 and 30 FPS; green, yellow above 16.9 ms, red above 34.5 ms).
- **CPU frame by stage**, mean and worst over the last 2 s (`perf::Stage`, exclusive:
  nested stages are not counted in their parent, and the stages add up to the frame):
  `sim` (taking the simulation's snapshots and events, script orders), `hud_build` (the
  HUD's draw list), `audio`, `world` (unit models, ships, guns, crews, draw list),
  `land` (terrain and harbours), `effects`, `sea` (wave grids to the GPU), `hud_upload`
  (the HUD and the screens under it to the renderer), `map` (the map image, while a map
  is open), `render` (split into `gpu wait`: waiting for the swap-chain image, i.e. the GPU
  or the display's refresh; `encode`: recording the frame; `present`: submitting and
  presenting), `other` (everything else on the main thread).
- **GPU frame** and time per pass (shadow, forward, effects, precip, exposure, bloom, ui,
  tonemap) from timestamp queries, a frame or two old; "no timestamp queries" where the
  device lacks them (`rendering.md`, "GPU timing").
- **Simulation**: mean tick time and ticks per second on the simulation thread, snapshot
  capture time, the time compression asked for and achieved (or "paused").
- **Draws**: draw calls, instances, triangles, shadow draw calls, interface draw calls,
  particles of the last frame.
- **Memory (MB)**, sampled once a second: private bytes, the HUD's images on the GPU,
  wgpu's allocated / reserved GPU memory, and in a `memtrack` build the heap and its six
  largest subsystems (`architecture.md`, "Memory").

`--perf-log <file.csv>` writes one row per window frame (also with the overlay hidden),
times in ms and memory in MB: `time_s, frame_ms, cpu_ms`, one `<stage>_ms` column per
stage, `gpu_wait_ms, encode_ms, present_ms`, `gpu_<pass>_ms` per pass and `gpu_total_ms`
(empty without timestamp queries), `draw_calls, instances, triangles, shadow_draw_calls,
ui_draw_calls, particles`, `sim_tick_ms, sim_ticks_per_s, sim_snapshot_ms` (per panel
interval), `compression, effective, paused`, `private_mb, gpu_allocated_mb,
gpu_reserved_mb, hud_textures_mb` (per second). Example:

```
cargo run --release -p opensh -- --data ../assets/oae --campaign --perf-overlay --perf-log ../../opensh-perf.csv
```

Cost: off, each stage boundary is one relaxed atomic load and nothing is recorded; on,
two clock reads per boundary, a 400 × 300 panel drawn and uploaded four times a second
and the timestamp queries.

## Tests

- `opensh` unit tests `perf::tests`: the ring buffer, the mean / 95th / worst summary,
  exclusive nested stage scopes, the panel size and the CSV header's column count.
  Headless still with the overlay: `cargo run --release -p opensh -- --data ../assets/stock
  --seconds 5 --perf-overlay --screenshot <out.jpg>` (`--width`/`--height` 1024×768,
  1920×1080 and 2560×1080 for 4:3, 16:9 and 21:9).
- `tests/it/real_weapon_models.rs` (`#[ignore]`, stock/OAE/GWX, each skipped when its root
  is unset): every torpedo class has its library model (5-9 m along Z, origin inside the
  body, screws aft on the body's axis); every depth charge and hedgehog bomb of the ASW
  library and the four common aircraft stores resolve to a model under 3 m (the list,
  with each store's fuller end, is printed). Stills: `tools/local/game/torpedo/` (torpedo
  under water and from above per set, the stock periscope, sinking drums per set, the air
  scenario's depth charges falling).

- `tests/it/real_combat_game.rs` (`#[ignore]`, stock; `--test-threads 1`): a four-torpedo
  salvo from the slice breaks the merchant in two (the first seed whose loss is `Break`;
  stock seed 0, sunk at 200 s) with stills 15 s and 70 s after the loss
  (`tools/local/game/sink_break_*.jpg`); the `air` scenario's aircraft attacks the
  surfaced boat (attacking, guns, depth charges released, an aircraft report in the log;
  stills `air_attack_close/boat/blasts.jpg` around the release); a deck-gun action on the
  merchant by script (rounds fired, "Firing at will" in the log; stills
  `gun_deck_boat/merchant/station.jpg`, the last through the deck gun page's sight).

- Unit tests next to the code: script parsing, order conversion, pacing and the thread,
  interpolation, cameras, pose transforms, HUD text, propeller phases, effects (wakes by
  kind and depth, trails, bursts from events, fires), messages (`printf` forms, flooding
  levels), the crew screen (rows, selection, buttons).
- `tests/it/sim_slice.rs`: `sim_slice_*` run a synthetic two-unit scenario for 60 simulated
  seconds through the scripted loop and check determinism (no data needed);
  `real_game_slice_60s` and `real_game_headless_binary` (`#[ignore]`, `OPENSH_DATA`) run
  the built-in slice scenario on the data, the second through the executable.
- Map unit tests (`map*::tests`): drawing primitives, camera and frame round trips, tool
  geometry (AOB sign against the TDC's, timed speed), the navigator, keys, both maps drawn
  without data. `tests/it/real_map.rs` (`#[ignore]`, needs a data root in `OPENSH_DATA`; passes
  on stock, OAE and GWX): the slice, AI guns ordered to hold fire (the mod packs arm the
  merchant, whose deck gun otherwise wrecks the surfaced boat within 40 s), with a plotted
  course followed for 600 s, a TDC attack with a torpedo running, and the
  chart near Brest and the Atlantic at 50/500/4000/20 000 m per layout pixel, the course
  (ended by a right click, then followed) with a waypoint a plain drag does not move, marks
  and the patrol square at 10/100/500/2000/10 000; `real_map_observed_bight`: the boat put
  at the German Bight place observed by an agent playing the original stock game (2026-12-12), the grid labels within 16 px of the observed ones at
  500 and 2000, the ruler, dividers, protractor and marker by mouse, a course plotted and
  ended (ahead standard ordered); writes JPGs to `tools/local/game/map_*.jpg`,
  `tools/local/game/map/` and `tools/local/game/map2/` (the side-by-sides are made from
  these). Unit tests of `map_style`,
  `map_grid`, `map_contacts`, `map_font` and the tiles in `map_terrain`.
- Sound unit tests (`sound_map`, `speech`, `unit_sounds`, `audio`, `events`): event →
  sound mapping (depth charges by distance, depth and place; torpedo, damage, ping cues),
  listening places, curves and creak bands, dive/surface cues, utterances and their file
  resolution with mood/set/number fallbacks, text and voice of every report naming the same
  officer, priorities from the message files, intercom choice, order echoes from
  acknowledgements, battery steps, spoken reports from the log, own-boat engine
  gating, `--audio` parsing. `tests/it/real_speech.rs` (`#[ignore]`, stock/OAE/GWX): every
  voiced report resolves to existing, decodable files in every speech language and mood, and
  its message entry offers all its phrases; an offline render of a short attack's reports
  (`tools/local/speech/attack_<set>.wav`). `tests/it/real_audio.rs` (`#[ignore]`, stock): every unit `.dsd`
  parses (57 files, 382 sources); the slice's 60 s mix has sound every second and is
  identical for the same seed; the escort scenario's 430 s mix has a peak above 5× the
  quiet level at each of its 10 depth-charge detonations (render: 0.4 s / 1 s at 22 kHz,
  release; these renders run without music, whose streams decode on threads);
  `real_audio_music_situations`: the escort scenario's music goes from tension (the escort
  is in contact at once) to high tension at the attack, a piece playing throughout.
  `music::tests`: situations by events (holds, charge range, warship contacts, victory
  only for the player's hits, defeat sticks).
- Front end: `menu::tests` (script syntax), `config::tests` (round trip, defaults for
  missing values, bus volumes), `loading::tests` (picture placement).
  `tests/it/real_menu.rs` (`#[ignore]`, stock): the menus start the first single mission by
  script (realism carried into the simulation) and it runs 5 s; the in-game main menu
  resumes and EXIT quits; a video setting changed on its page survives the settings file.
  Screenshots by `--menu-script … shot:` in `tools/local/game/menu-*.png`.
- `tests/it/real_campaign.rs` (`#[ignore]`, stock): a 10-minute patrol off Brest streams
  traffic in (11 updates, 2 groups) and is identical for the same seed; a 20 km patrol
  next to a fast boat sees it leave and removed. `campaign::tests`: `--at`/`--date`
  parsing and the player unit.
- HUD: `game_hud::tests` (role split, telegraph mapping, HUD commands → actions, stations
  ↔ cameras, camera aim onto the opening, the mask). `tests/it/real_hud.rs` (`#[ignore]`,
  stock): the slice with the original HUD; a click on the telegraph's ahead-full notch and
  a drag of the depth dial to 20 m go through the HUD's input path into the simulation,
  which speeds up and dives; a station button switches the station. Station screenshots
  by `--station <name> --screenshot ../tools/local/game/hud-<name>.png`.
- Land and sky: `land::tests` (harbour squares), `sky::tests` (mission weather keys, the
  night sky turning), `opensh_app::coast::tests` (ancestor fallback of the draw list).
  `tests/it/real_land.rs` (`#[ignore]`, stock, GPU): the Narvik single mission's land settles
  with the per-frame cap (about 35–65 frames: 367 tiles uploaded, the harbour square with
  4,241 instances; the five slowest updates are printed; slowest 11–60 ms over four runs,
  on the frame that completes the harbour's budgeted upload, down from ≈ 190 ms for the
  one-shot upload) and is freed on release;
  headless stills of a campaign start off Lorient from the bridge and outside
  (`tools/local/game/land_harbour_*.jpg`, frame times printed).

## Interiors

`interior.rs`: the command room (F2, library camera 3), the radio room (F9, camera 8; in
boats whose radio room is part of the command room model, the command room's camera 8) and
the command room's second spot (Shift+F2, camera 4 at the periscope column; else the
conning tower's eye) of the player's boat type (`data/Interior/<type>`: 2, 7, 9, 21 from
the class name). Both main views were compared with the original
(`notes/formats/interior.md`, "Cameras"). The boat's rooms are read and built on a
worker thread while the mission loads and uploaded behind the loading screen
(`documentation/ui.md`, "Preloading the stations"); they stay loaded for the mission. A
station change asks for the room; the next frame shows it (a room not preloaded loads
then) and draws only the room (`Renderer::set_interior`, the auto-exposure compensation of the
room while indoors, restored outside). Mouse drag looks round inside the eye's limits,
the wheel zooms. Gauges (`interior::gauges`): keel depth, speed, rudder, course,
telegraphs at the answering needle, shaft rpm from the speed share, battery, water under
the keel, the local clock, tube switches lit for loaded tubes. The room sways with the
hull's roll and pitch; the night colour (red in stock) when the sun is below −6°. Headless:
`--station command-room|command-aft|radio-room --screenshot` renders the room.

## Data profile

`profile.rs` (ADR 0019): the data opens with `opensh_app::data::open_layers` (`--data`,
`--mod`; else `OPENSH_DATA` and `OPENSH_MODS`), the profile is `--profile`, else
`OPENSH_PROFILE`, else detected (`opensh_app::profile::choose`), with the user's override
file next to the settings file. From the data set:

- Time compression limits (`CompressionLimits`, `opensh_app::profile::time_compression_limit`:
  `Main.cfg [TIME COMPRESSION]` in the mod packs, the profile's values for stock):
  `EnemyDetected` caps on an enemy ship contact, `AirEnemyDetected` on an aircraft,
  `CriticalDamage` on damage and collisions (the simulation's own cap for every other
  attention event), `3DRender` above which only the navigation map runs (*Likely*;
  default 32), `Maximum` (default 1024). The simulation thread applies them
  (`SimControl::Limits`).
- Optics (`read_optics`, `periscope::set_optics`): zoom levels and field angle of the attack
  and observation periscopes, the UZO and the binoculars from `data/Library/Cameras.dat`
  (`Optical.ZoomLevels`, `CameraParams.AngularAngle` of the `_Dummy_Cam_*` nodes); the
  stock values where a node has none.
- Simulation tuning (`load_tuning` → `opensh_sim::tuning::Tuning`, set on the scenario's
  state before the simulation thread starts, headless before the first tick): the attention
  caps (`EnemyDetected`, `CriticalDamage`, `RadioReport` for a reached depth); the
  depth-charge disturbance time from a data set's global tuning file in `data/Cfg`
  (`opensh_app::profile::GlobalTuning`, the OAE data), else `[SENSORS] DisturbanceTime`;
  `[SENSORS] HydrophoneDeafOnSnorkel`; `[REPAIR] EquipmentFactor`, `RealisticFactor`;
  `[TORPEDOES] FailurePeriods`, `WaveDepthFailure`, `StormReloadWind`/`StormReloadDepth`
  (keys: ADR 0019; per pack: `notes/content/oae-behaviour.md`, `gwx-behaviour.md`). Keys a
  profile lacks keep the stock defaults.

Mission and career dates set the simulation's torpedo date (`WeaponsConfig::date`: dated
pistol and depth faults).

## Weapons screen

`I` (or the weapons officer's "Weapons" order, `Page torpedo` in the layout) opens the
weapons screen over the station (`opensh_ui::hud::weapons`, `HudModel.weapons` filled by
`game_hud::weapons_model`): the boat's side view (`Submarine`, cell by boat type), the bow
and stern tubes with their lamps (grey empty, red loading, green ready), the bow and stern
room stores and the external containers place by place (`StoresView`), each torpedo drawn as
its type's picture (`tmstor00.tga`, cell = `[TORPEDO_TYPEn]` index; the bow-facing slots
mirror it), the "Auto Loading" tick (string 29; a click sends `PageCommand::ToggleAutoLoading`,
the game orders `WeaponsCommand::AutoLoading`; on at the start), and a click on a torpedo opens
its card (menu string 622 + type: name, propulsion, speeds, ranges, guidance, note; a second
click closes it). Observed by an agent playing the original stock game (2026-12-12).
**Dragging**: a press on a torpedo and a move of 4 px or more drags it (its picture follows the
pointer, `Hud::weapon_drag`); dropping it on another place's picture or plate (an empty place keeps its picture, drawn
clear, as the target: the OAE layout has no plates) sends
`PageCommand::MoveTorpedo { from, to }` (group and store place), the game orders
`WeaponsCommand::Move` (`game_hud::move_command`) and the simulation decides (rules:
`simulation.md`, "Stores and moves"); the picture springs back and the next snapshot shows the
result; a refusal logs "Transfer not possible!" (string 721), a drop on a loaded tube springs
back silently. **Extra reserves**: the bow room's `ForeResExtra` places are drawn on red plates
in the row beside the layout's "Extra Reserves" label (string 621: slots `Torpedo6_6`,
`Torpedo6_12`), the normal places in the other slots in order. *Deliberate deviation*: the
original draws the extra torpedoes among the normal reserves, so they can look like normal
ones (observed by an agent playing the original stock game, 2026-12-12); OpenSH follows the
layout's group. The plate colour is ours; the OAE layout has no plates, so there the extra places show only by their row. Script: `torpedo auto on|off`, `torpedo move <from>
<to>`. Tests: `opensh-ui/tests/it/real_ui_weapons.rs` (drags on the real layouts, a screenshot of
a drag in progress in `tools/local/ui-hud/<set>-weapons-drag.jpg`). Open: the deck gun
ammunition markers; a port state for the in-port rules.

## Open points

- Enemy pings: the sim emits `Pinged` at most every 180 s per boat (a report, not each
  ping), so the ping sound plays only that often; each ping needs a per-ping event (sim).
- Offline mixes with music are not sample-exact (stream pumps run on threads); a
  synchronous pump for the offline backend would fix it (audio).
- Music: Joy (back in port) and how the original picks situations.
- Front end: the boat's configuration year is not applied (the simulation fits the boat
  for the mission year); vertical sync, particle density, event camera and texture
  quality are stored but not applied; no resolution choice (the window size); the voice
  and keyboard languages are stored only; texts already on screen change language when
  their page is entered again; the in-game menu is the main menu, whose OPTIONS opens the
  layout's `Page Ingame Options` dialog while a mission runs, as the original does (the
  owner, 2026-12-12; "Reset default action" wired, the multiplayer group hidden). OpenSH
  adds one button the layout lacks there, "Options" (string 1928, a copy of the reset
  button placed to its right, item id 0x3D010002), opening the full settings; opened
  mid-mission they grey out (disabled, still shown) what cannot change before a restart
  or a renderer reset: the text language (the HUD's texts load at the mission's start),
  Synchronized and Texture Quality High; voice and keyboard language, sound, event
  camera, full screen and particle density stay live; no start-up
  logo screen (`Intro.tga`) and no intro video; multiplayer and saved missions are
  stubs; the museum's scene has no smoke, wakes or crew; career: the barracks' compartment pictures and awards mode, the personnel files'
  layout (`missing.md`); the
  base/flotilla markers on the new-career chart hidden (the chart's projection is not
  known); the departure hour is ours (08:00); the office's hotspot labels (tooltips) are
  not drawn; a new career is saved only when its first patrol starts; saves
  hold only the start of a patrol (no mid-patrol save); academy: no tutorial video, the
  which middle level starts Average is ours; loading pictures of the mod packs are drawn by the stock
  frame position.
- Interiors: no crew figures, no clickable instruments, no free cameras inside, no
  flicker on damage; the planes' angles read 0 (fuel, air and the CO2 dial show the simulation's
  supplies, the air dial on the type-7 room's 0–200 scale); the telegraph step order (stop 5, ahead 6-10, astern
  2-4) and the shaft rpm (470 at flank) are guesses; the conning tower is only the fall
  back of Shift+F2.
- Campaign: no air traffic or land units; streaming leaves are judged by the campaign's
  dead reckoning, not by where the sim moved the group; sunk groups' wrecks are removed
  when the group leaves.
- Models load on the main thread (at start one per loading-screen frame; a model that
  first appears in play stalls a frame); move to a loader thread when missions have many
  classes.
- Sea: `set_ocean` re-uploads the grids every frame (≈ 1.9 ms on the render thread) even
  when only the origin moved; an origin-only update or GPU mips would remove most of it.
  No hull masking, no roll from the waves, no underwater view; the weather does
  not change during a mission.
- Propeller rpm per knot is a guess (28 boats, 8 ships); shaft rpm from the engine data
  when the simulation exposes it. Smoke does not follow the engine state, only speed.
- Sonar ping is sent without knowing whether the boat has active sonar (no field in
  `PlayerView`); the simulation decides.
- Sound: no sound station, so the `_hyd` hydrophone versions are not used; the escort's
  pings are heard only when the simulation reports "pinging us" (every 180 s), not each
  ping; no periscope/bridge up-down sounds (the table has none outside the 2D menu
  sounds); the crew configs' voice index per officer is not read (the cast stays
  `VoiceCast::default`); the original's mood
  selection, mix levels and attention rules for sound are not known; sound positions use
  the unit's reference point, not the `SoundSource` node; the `.dsd` reader lives in the game crate (move to `opensh-assets`
  when a second crate needs it).
- `world::HullShape` (model bounds, funnels, eye mounts) overlaps the viewer's `hull.rs`;
  candidate for a shared helper in `opensh-app`.
- Combat effects: the gun sprites (`EffectSprite::Spray`, `Glow`) are not set by the game
  (their loader is in the viewer's `gunfire.rs`; move it to `opensh-app` and call it once
  like the sinking sprites), so the renderer's procedural sprites show. Shell calibres
  come from gun names; the store sizes, the sinking hull's freeboard (6 % of the length)
  and the aircraft propeller speed are guesses. The gun station looks from the bridge,
  not from the gun; the gun page's ammunition buttons and range dial are not bound.
- The `air` scenario's aircraft reports "engaging us" before the watch has sighted it
  (the simulation's attack decision comes from its radar); one pass sinks the stopped
  boat in stock.
