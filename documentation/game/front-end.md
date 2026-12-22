# Game: front end

## Front end

Window mode has three screens (`window/shell/`, `Shell`): the menus, the loading screen and the
game, all on one renderer and one sound output.

- **Menus** (`menu.rs`, `FrontEnd`): the data's pages through `opensh_ui::screens`
  (`documentation/ui/screens/front-end.md`, "Screens and the front end"): a `ScreenStack` rooted at
  `MainMenu`, its draw list set with `GpuUi::set_over` (opaque black under it) over
  `ui2d::blank_frame()`. Window input goes in as `Input`s (pointer, wheel, Escape, Enter,
  Backspace, text); the menu ticker runs on `Input::Tick`. The menu data: settings from
  the settings file, realism presets and weights of the data (`GameplaySettings.cfg` via
  `opensh_sim::realism`), the single missions of the text language.
- **Music**: the menu track is the sound table's `Menu.Music.Track1` (a ` LOOP` file of
  `data/Sound/Music`), played looping through
  `MusicPlayer::play_file` when a menu opens and through the loading screen; the
  situation music takes over in the game by the config's timing. Game sounds stop while a
  menu shows (`GameAudio::enter_menu`, `update_menu`). Playing a file (the menu track)
  forgets the situation asked for (`MusicPlayer::play_file`), so a mission's battle music
  never comes back over the menu, and the menu track plays at full volume even when the
  game was left above the music's compression limit.
- **Leaving a mission** (Exit To Menu on the debriefing, the boat-lost debriefing's
  exit, a new mission started from the menu, the career patrol's end): the whole mission
  goes (`Shell::leave_game`; `game/mission-lifetime.md`): the
  simulation thread is stopped and joined, the event log, radio, maps, effects, fires,
  debris, crews, station, camera and time compression go with the game; the HUD is kept
  loaded with its state reset; the sound stops every mission sound and returns to the
  menu track (`GameAudio::stop_mission`). The next mission starts as from a fresh
  program start: compression ×1, the command room, its own music (Begin).
- **Actions**: `StartMission(MissionLaunch)` ends a running mission and loads the chosen
  one: the mission file with the chosen boat in place of the mission's
  (`menu::load_launch` → `session::load_scenario_as`; `simulation/missions.md`, "The
  player's boat"), the campaign's world around a single mission (same file, "The world
  around a single mission"), the launch's realism switches (`SimState::set_realism`) and the
  settings' game rules (the fidelity setting, `menu::Launch::load_with`; a career patrol
  too, a loaded save or replay keeps its own; `game/settings.md`, "Game rules"). `ResumeGame` (GO TO GAME) returns to the paused mission.
  `SettingsChanged` applies the sound volumes (General → master, Music → music, FX →
  effects and ambience, Speech → speech, music off → 0), full screen (borderless) and the
  menu text language (strings, OpenSH's own lines and mission list reload; `languages.md`), and saves the settings file;
  realism and the game rules apply at the next start (a lobby the window hosts takes the
  game rules at once). `Quit` (EXIT GAME, confirmed) closes the window.
- **Escape in the game** (when no station, map, manual or help uses it) pauses the
  simulation and opens the main menu with GO TO GAME; GO TO GAME resumes (time runs
  again unless it was paused before); SINGLE MISSION starts another mission; EXIT quits.
  The menu's textures are dropped while a game runs (when it begins or resumes) and read
  again as the menu draws them; their CPU pixels are freed once uploaded.
- **Mod options** (`opensh_app::mod_options`, page `screens/mod_options.rs`, *ours*: in the
  stock install a pack's optional mods are enabled by a separate launcher): the
  profile's catalogue `[MOD OPTION LIST]` (`<name>=<exclusive group or -> | <description>`,
  optionally `| after <name>, <name>`: the options it must be laid above, *ours*, which no
  catalogue uses yet; in layer order; GWX: 15 optional mods; OAE: 23 optional mods and
  submods; described in our own words; stock has none) matched with the
  mod folders on disk: the settings file's `[ModOptions] Folder=`, else the profile's
  `[MOD OPTIONS] Folder` (GWX and OAE `MODS`, the mod enabler's default) inside each data root next
  to its `data/`; each folder below it is one mod laid out like a data root
  (`<mod>/data/...`) and belongs to the entry with the longest name its own name contains
  (letters and digits, any case); folders outside the catalogue are listed under their
  own names. Exclusive groups (*ours*): `crew badges`
  (No Medals on Crew, No Medals or Ranks on Crew) and `aircraft skins` (the North Africa
  and RAAF packs, one theatre each); OAE `campaign` (the Black Sea, Indian Ocean and
  Mediterranean campaigns), `environment` (the Arctic and Atlantic waters and the pack's
  earlier environment) and `screen layout` (the 1360x768 and 1366x768 interfaces). The
  packs' default is none enabled, so is ours. The page (options → "Mod options", shown only when the
  set has options; all of it *ours*) lists them in the player's layer order, bottom layer
  first (later layers win), with `[x]`/`[  ]`/`[-]` (not installed) and, for a chosen one,
  how many files of the layers below it replaces; turns the selected one on or off (on
  turns the others of its group off), None, Apply.
  - **Order**: "< Previous" moves the selected option one place towards the bottom layer
    (up the list), "Next >" one place towards the top (`mod_options::step`); an option the catalogue says must be laid above another
    cannot move below it. The order applies to every option, chosen or not, and changes no
    choice. A saved order is made valid at load (`mod_options::layer_order`): its names
    the catalogue knows in their order, the others after them in catalogue order, then
    every option moved just above the last one it must be laid above.
  - **Conflicts**: the files more than one chosen option supplies (`opensh_app::mod_options::conflicts`),
    one row per file with the option whose copy is read and those it hides, under a first
    row with the data fingerprint of the choice; the status line counts them.
  - **Mod sets**: named choices of this data profile, each row with its number of mods and
    its data fingerprint (`replay::data_fingerprint` of the data with the set's layers,
    the value the multiplayer hello and replays carry, so players can compare theirs before
    a game; worked out when the view shows). Save set keeps the current choice and order
    under the name typed in the box (a copy of the save page's name box; empty: "Set N";
    the separators `= ; | [ ]` dropped; a name another data profile's set has is refused),
    Load set takes a set's order and its installed options (one per group) back to the list
    for Apply, Delete set asks first. Sets are saved at once; the lobby's fingerprint check
    is unchanged.
  - The layers (per-option counts, conflicts, fingerprints) are worked out off the
    interface thread (the page's worker runs the game's `LayerInspector`,
    `profile::ModLayers`: the data roots and `--mod` layers with the options laid over them
    in a VFS of its own, `Catalogue::layered`, nothing written); the page shows them as they arrive (`Screen::tick`).

  The choice is saved per data profile (`[ModOptions] gwx=A|B`, bottom layer first), the
  order too when it differs from the catalogue's (`Order.gwx=...`), and the sets
  (`Set.<name>=<profile>; <chosen>; <order>`; `game/settings.md`). At the next start
  `session::open_data` (`GameProfile::apply_mod_options`) lays the chosen, installed
  options over the data as mod layers (`Vfs::add_root`) in the player's layer order (the
  catalogue's when none is saved), above the `--mod`/`OPENSH_MODS` layers, at most one per
  group (the first named); what each adds and replaces is logged. Nothing in a data root or
  mod folder is written. The GWX and
  OAE data sets in `assets/` hold no optional-mod folders and no selector data (the packs'
  options selectors are programs; its switches are executable-patch settings, which
  the patch settings file covers), so there the page lists the catalogue as not installed. Real-data
  tests: `opensh-app` `real_mod_options` (the GWX list; one per group; a chosen option's
  file overrides the data; for OAE each option alone swaps in its own file, none leaves the
  data, one per group, and the two music options show one conflict on the music list whose
  winner follows the layer order; mod folders made in the temporary folder, named as the
  catalogue spells them).
- **Advanced realism** (page `screens/advanced_realism.rs`, *ours*): options → "Advanced
  realism" (a copy of "Video settings" right of "Mod options") opens a list page like the
  graphics page. On top the fidelity profile (Faithful, OpenSH+) and the escort doctrine
  (Faithful, Hard); then the switches the game offers (`config::fidelity_page` from the data
  set's tuning) in two groups: "Data set options", the pack options the active data profile
  carries (stock carries none and its heading says so), and "OpenSH extras". A switch row
  reads `label:  on/off (pack default: on/off)`, an extra's `(default: on/off)` by the
  profile; selecting a row shows its one-line note (the switch's description, in OpenSH's
  own words). Previous / Next step the selected row (a switch stepped back to its default
  drops the choice, a heading does nothing), "Pack defaults" clears every override (each
  pack option back to the data set's shipped state, each extra to the profile's; the profile
  and the escorts stay), Apply saves (`game/settings.md`, "Game rules"): `[Fidelity]`, the
  pack options in the data profile's `[Fidelity.<profile>]`. New missions, patrols and
  careers start with it. Bug fixes never appear: they have no switch
  (`simulation/fidelity.md`). The texts are OpenSH's own lines: the page's 91500–91512, the
  pack options' labels and notes 91530–91589, the profile and escort rows and the other
  switches' 90520–90599 (`config::switch_lines`). Tests: `advanced_realism.rs` unit tests
  (rows and groups, a row's value and default, steps, the reset restoring the defaults,
  notes).
- **Loading screen** (`loading.rs`): the layout has no loading page. The picture is the
  mission folder's `Media.cfg` `[Loading] Map=` (stock: `SingleMissions.tga` for every
  single mission) in `data/Menu/Loading/`, centred on a
  page of the data layout's own shape (`loading::screen_canvas`: stock 4:3, the packs 16:9),
  sides extended. The pictures carry the empty progress
  bar frame at a place that differs per data set (stock bottom left, OAE middle left, GWX
  shorter at the bottom); OpenSH detects the frame in the picture's pixels (once, when the picture loads, kept with it;
  the stock position as fallback) for the caption under the bar only. The progress is a
  route (`loading::route_spec`, `curve_dots`):
  a smooth curve through the points (a Catmull-Rom spline, the bends *ours*), x from the
  left and y **downwards from the top** of the screen, filled with one `Point.tga` dot per
  screen unit that is revealed from the first point with the progress, each dot at its
  picture's own size hanging down from the curve (its top-left corner on the curve, A),
  tinted by the section's `Color` (`r,g,b,a`, white when missing), with `EndZone.tga` at
  `EndZone=x,y` (none when empty): its top-left corner on the spot, y lines below the
  picture's top, at its own 64x64 size in the top-left corner of its 76x76 box, not
  stretched. The picture is drawn unscaled with its bottom-left corner
  in the screen's, while the route counts in screen pixels from the screen's top, so on a
  screen H lines high a point at y lies y − (H − picture height) down the picture.
  OpenSH scales the picture with the 2D interface (*our choice*) and lays the
  route on it as on a screen of the data set's own height
  (`loading::screen_canvas`: the tallest page canvas of the layout, stock 768, the packs
  1080; `loading::route_on_picture`); dots and marker scale with the picture. The route is
  the museum `Media.cfg`'s active `Path` (GWX's, y 1001) or, with none, the
  built-in default (`loading::default_path`): stock and OAE `59,690 250,690 550,690`, GWX
  `59,999 250,999 550,999` (999 as read in the pack, its change of stock's 690). The route
  is laid on the picture reduced to the 1024-wide canvas, as every
  picture is reduced to a power of two when it loads (a 1440 picture to 1024, its top 1080 lines on
  the 768 shown), and is scaled with the picture (loadbar
: `loading::lay_route`). So stock's line lies on stock's painted frame (690), OAE's 378
  down its pictures inside OAE's frame (376-416), and GWX's 18-line
  dots (999 and the museum's 1001 at 1080 lines) at about line 966 and 969 of the 1440
  pictures, inside the 30-line frames at 964-993 and 966-995, the first dot's x 59 at about
  83 against the frame's 80. The fit to the frame found in the picture (`frame_offset`;
  *ours*) stays as a guard and moves none of the three sets' routes.
  The art is the top 1024 × 768 (GWX 1440 × 1080) of the square texture in every set, black
  below. The packs' is squeezed sideways for their 16:9 screen (OAE's round seal is round only
  at 16:9), so it is stretched to that page, and the bar, the dots and the marker with it; the
  caption's text keeps its shape. The orders are typed on the picture's paper
  (`loading::draw_orders`): a mission's `Briefing`, a career patrol's orders line once its
  patrol is made (*ours*); black, in layout font 5, word-wrapped in a box at 648,188 of
  344 × 340 on the 1024 × 768 canvas (*reference*), laid out there and stretched with the
  picture, so the lines break alike on every screen. The pictures' one-bit alpha is clear everywhere,
  so the picture is drawn opaque. Progress: progress is real work, not a pace from `Cfg/progress.cfg`: 20 % when the mission file is read (on a
  worker thread), the rest by unit models uploaded (built on worker threads, uploaded about
  40 ms per frame, so the window stays responsive; `loading.md`). The simulation thread
  starts paused and runs once everything is loaded. A load error returns to the menu
  (logged). A minimized window goes on loading without drawing.
- **Direct starts** (`--mission`, `--scenario`, `--campaign`) read the scenario on a worker
  while the renderer starts, before the window opens, then show the same loading screen for
  the models; Escape opens the menu.

`--menu-script` steps, separated by `;`: `click:<target>` (target: a decimal menu string
id, e.g. `4` = SINGLE MISSION; `0x…` an item id; else an item name), `row:<target>:<n>`
(visible row `n` of a list), `answer:<n>` / `yes` / `no` (the message box), `key:escape|
enter|backspace|up|down|left|right|pageup|pagedown|home|end|tab`, `text:<characters>` (typed into the edit box clicked before), `tick:<seconds>`, `shot:<file>` (renders what the front end shows on
the GPU, also the loading screen after a launch), `progress:<0..1>` (sets the loading
bar, for screenshots) and `pause` / `pause:detected` (the in-game pause menu as over a
running mission without figures, the enemy unaware or aware of the boat: stills of the
pause page, `click:1925; shot:<file>` its leave question, `yes; shot:<file>` the results
page after it). `menu::START_FIRST_MISSION` = `click:4; click:1941;
click:0x66000002` starts the first single mission (stock: Barham, 29 % realism);
`menu::START_ACADEMY` = `click:2; click:1350; click:4010` the first academy course
(Navigation, training); `menu::START_CAREER` = `click:3; click:212; click:0x3000001;
click:4010; click:Mission; click:4010` a new career with the first year and flotilla
(CAREER, Accept on the profiles page, NEW CAREER, Start, the office's wall map, Start on
the orders; stock: September 1939, Type IIA from Wilhelmshaven). A script's launch is a `menu::Launch`: `Mission` (a mission
file, as single missions and the academy) or `Career` (a campaign patrol, below).

- **Naval academy** (`opensh-ui` `screens/academy.rs`, `ui/screens/academy-museum.md`): the five courses start
  the course's mission from `data/NavalAcademy/<course>/<language>/` like a single
  mission (the player's realism, the mission's boat; an exam's boat carries what its course gives,
  `AcademyFit` (`AcademyFit::of_course`, applied by `menu::load_launch` through
  `opensh_sim::mission::retain_player_guns`;:
  the boat first gets its type's standard fit for 1939 (`fit_class_boat`: tower, the six
  gun slots and the dated equipment, replacing the mission's; which type the academy sets
  up is a *guess*, the mission's own class is used), then only the gun slots change: Navigation and Torpedoes none, Naval Artillery the deck gun only,
  Flak Artillery the first flak mount of that fit only (`A01`; none when its 1939 fit has none), Convoy Attack the mission's own; Navigation, Naval Artillery and Flak Artillery
  carry no torpedoes, tubes, reserves and deck containers empty (`course_has_torpedoes`,
  `opensh_sim::mission::remove_player_torpedoes`, *reference*); training and exam
  alike (`MissionLaunch::course`; the course page's check box chooses which). The clock is the
  course's mission's own, date and time *(reference)*; a course dated before the war keeps
  the sides of its file (`simulation/missions.md`, "Sides"); the crew is one fixed set-up for every course: every course sets the boat family to the
  Type VII and loads `data/Cfg/crew_config_VII_1.cfg` directly (`menu::ACADEMY_CREW_FAMILY`,
  `ACADEMY_CREW_TIER`, `crew::load_player_crew_roster`), exactly that file's entries (ranks,
  qualifications, experience, morale, fatigue, hit points), not the roster of the course
  date's or the mission's year (OAE dates two courses 1942 and one 1941) nor the mission's boat; the dated fit is the Type VII
  family's 1939 fit (which variant of the family: *guess*)), as
  Training or Exam
  (`MissionLaunch::exam` = the course). When an exam ends (Exit To Menu on the
  debriefing, after the boat's loss too) `modes::record_exam` scores it from the
  `Debriefing`: the completed objectives' `RenownAwarded` plus the class `RenownAwarded`
  (`Debriefing::kill_awards`) of each kill the course counts, aircraft for the flak course and
  ships and submarines for the others (`ExamOutcome`, `KillKind`), with no side factor; the
  grade comes from the first three of the course's four `Basic.cfg` `[NAVAL_ACADEMY]` levels
  (strings 1411..1414): below level 0 Not satisfactory, from level 0 Satisfactory, from
  level 1 Average, from level 2 Excellent (stock Navigation 100/200/350/500: 350 is
  Excellent; the fourth value is unused); a lost boat fails (*ours*);
  the profile's best result per course is kept in the settings file (`[Academy]`
  `<profile>=<grade:score per course>`) and shown on the certificate and the course page.
  Every course passed (Satisfactory or better): a new career starts with `[PLAYER_RENOWN]
  AcademyBonus` more renown (1000 in all sets; `campaign/careers/flotilla-and-grids.md`).
- **Museum** (`screens/museum.rs`, `modes::MuseumView`, `museum_world.rs`, `ui/screens/academy-museum.md`): the
  data's units by country, category, class and year with their museum text; the game
  draws the chosen model under the page's open top (`Capture mouse` area) in the live
  scene of the data's museum mission (`data/Museum/Museum.mis`): its date, time and weather, its sea and sky, its units moving
  (stepped on the render thread) with the game's smoke, wakes and hull washes
  (`EffectsTracker`) and the surfaced boat's bridge watch (`world::crew::Crews`). A ship or aircraft is a unit of the scene itself (`MuseumWorld::show`, spawned from the
  chosen class by `spawn_group` and fitted for the version's date, neutral, heading north, starting 8 km west of the scene's origin so it never meets the mission's own boat and merchant, *ours*)
  under way on a straight course: ships at 0.4 of their top speed, aircraft at their top
  speed 130 m up (`UnitCatalog` of the scene's
  load), with the wake and spray of every unit; the camera follows it. Until its model has
  built on its own thread, the page's model stands at the scene's origin (aircraft 20 m over
  its own size above the sea, *ours*), as a U-boat does throughout (a 40 m depth is
  to be checked first). An orbit
  camera aimed into the area turns slowly (0.15 rad/s, *ours*) until the player drags it
  (left button) or zooms (wheel, 0.3–3× the framing distance); the data's `Museum_camera` key
  (none in any set; the controls page binds it) returns it to the framed view and the
  turntable (*ours*); the model carries the
  equipment of the chosen year (1 June, inside the class's dates). The mission (about 0.5 s
  stock, 2–3 s in the mods; most of it the unit catalogue's weapon and sensor libraries:
  the gun range tables are worked out in parallel, the sensor sets the electronics library
  lacks are searched for once each, never the decoys, and the aircraft and gun libraries
  read only the node names of their models) and the models load on threads of their own;
  the scene starts loading when the main menu opens (`modes::ScenePreload`, no game
  running; again after the museum is left, which frees it), so the page opens on it at
  once; a mission starting cancels it (the load stops after its current step, the model
  builders not yet started do nothing). Until the scene arrives (the museum opened within
  the load's time) the model shows on a plain background. The scene's unit models
  and the particle sprites build on worker threads (one per model, started with the
  mission, `PreparedModel`) and the main thread uploads one per frame; the sea's first
  grids are not waited for. The units carry the mission's smoke, wakes and hull washes
  (`EffectsTracker`) and the surfaced boat its bridge watch (`Crews`).
  The 3D view is drawn at the output's own size under the whole page (`modes::view_camera`:
  the orbit's target on the area's centre, its field of view over the area's height, a
  turned symmetric frustum, so the orbit's top ray lands up to a seventh of the area above
  its edge); the render origin follows the unit the camera follows (`set_view_origin`, for
  the temporal history). Each museum frame first clears what a game's view leaves on the
  renderer and the museum has none of (`modes::clear_game_views`: the periscope's scene
  blur, a map page's hidden world, the event camera's inset, the interior, the launches,
  the storm's lightning and lens drops); a game paused under the menu sets its own again
  with its next frame.
  Headless stills: `--menu-script "click:6; row:0x0C00000A:6; shot:<file>"` (the
  `shot:` step draws the museum's model, `modes::Modes::front_image`: 60 frames at a steady
  60 frames per second before the one kept, so the turntable, the scene and the temporal
  history run as on the live page; the graphics of `--config`, TAA included, as the window
  applies them).
- **Career** (`screens/career.rs`, `menu.rs` `career_of`/`patrol_of`): CAREER → PROFILES (the profiles list, Delete profile, a new
  name, Accept; the profile names are kept in the settings file) → NEW CAREER → year and
  flotilla (`data/Cfg/Flotilla.cfg`) → Start (the new career is made and saved at once
  through the desk, `CareerDesk::new_career`: its boat one of the flotilla entry's names,
  its renown with any academy bonus; without a careers folder it stays unsaved until its
  first patrol) → the office of the new career (captain = the profile's name) → the wall map → the patrol orders page (the first grid drawn from
  the pool's first row) → Start loads the campaign (as `--campaign`) with a `PatrolStart`:
  the 1st of the entry's month at a time of day drawn from the career's seed
  (`departure_minute`),
  **in harbour**: at the base's naval base unit of the campaign's land layer
  (`CareerData::berth`, `menu::start_point`: the boat lies at a quay in
  Wilhelmshaven), stopped, with its heading (else the base's departure point and heading),
  its boat class and name, the campaign radius 200 km (*our choice*). The loading picture is `data/Menu/Loading/Map.tga`
  when present. The patrol then runs as a career patrol
  (below). After the patrol the front end shows the patrol report and the office.
- **Career office** (`screens/career.rs`): CONTINUE (shown only when a save has next
  orders) opens the newest such save, SAVED CAREER lists the saves (Load Save, Delete
  Save). In the office the wall map opens the next patrol's orders page, the desk the logs
  (the patrol history; transfer, awards, personal files, aces and career history as
  stubs), the radio the sound and video settings, the door the main menu, the small desk the
  U-boat page and the filing cabinets the barracks (`ui/screens/career.md`, "Career pages"; both
  work on a new career before its first patrol). Every control of these screens
  that has a tooltip text shows it beside the pointer after half a second (`ui/screens/front-end.md`,
  "Pointer tooltips"). Saves live in
  `careers/` next to the settings file (`OPENSH_CONFIG`, else `%APPDATA%\OpenSH`), never
  in the data; scripted runs without `OPENSH_CONFIG` use no careers folder.
