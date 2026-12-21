# Game: tests

## Tests

- Real-data tests skip a set whose variable is unset, except under `OPENSH_REQUIRE_DATA`
  (set by `tools/test.py full`), where they fail (`opensh-testkit`, `data_root`).
- `opensh` unit tests `perf::tests`: the ring buffer, the mean / 95th / worst summary,
  exclusive nested stage scopes (bounded by the test's own clock readings, not fixed
  budgets), the panel size and the CSV header's column count.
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
  salvo from the slice breaks the merchant in two (tube doors opened first, the merchant held
  on her course by hand so she does not dodge; the first seed whose loss is `Break`, a
  draw of the flotation rule: stock seed 2, sunk at 179 s) with stills 15 s and 70 s after the loss
  (`tools/local/game/sink_break_*.jpg`); the `air` scenario's aircraft attacks the
  surfaced boat (attacking, guns, depth charges released, an aircraft report in the log;
  stills `air_attack_close/boat/blasts.jpg` around the release); a deck-gun action on the
  merchant by script (rounds fired, "Firing at will" in the log; stills
  `gun_deck_boat/merchant/station.jpg`, the last through the deck gun page's sight).

- Unit tests next to the code: script parsing, order conversion, pacing and the thread
  (the untaken-mailbox case on a fake clock; the threaded ones wait up to 30 s for progress,
  never a fixed budget),
  interpolation, cameras, pose transforms, HUD text, propeller phases, effects (wakes by
  kind and depth, trails, bursts from events, fires), messages (`printf` forms, flooding
  levels), the crew screen (rows, selection, buttons).
- `tests/it/real_replay.rs` (`#[ignore]`, every set present): replays recorded, read back
  from their text, rebuilt and played back in step (the escort scenario, a ten-minute
  campaign patrol); an altered order parts and names the tick (`replays.md`, "Tests").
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
  chart near Brest and the Atlantic at 50/500/4000/20 000 m per layout pixel (no colour over nine tenths of a
  chart, each scale different), the course
  (ended by a right click, then followed) with a waypoint a plain drag does not move, marks
  and the patrol square at 10/100/500/2000/10 000; `real_map_observed_bight`: the boat put
  at a German Bight place, the grid labels within 16 px of reference positions at
  500 and 2000, the ruler, dividers, protractor and marker by mouse, a course plotted and
  ended (ahead standard ordered); writes JPGs to `tools/local/game/map_*.jpg`,
  `tools/local/game/map/` and `tools/local/game/map2/` (the side-by-sides are made from
  these). Unit tests of `map::style`,
  `map::grid`, `map::contacts`, `map::font` and the tiles in `map::terrain`; the map's own in
  `opensh-map/src/tests.rs`.
- Player data unit tests (`opensh-player`: `controls`, `messages`, `view`): actions to
  commands against the instruments (telegraph steps, tube cycling, the TDC's fire orders, the
  room switches), message filling and value comments, the view modes' names and listening
  places.
- Presentation unit tests (`opensh-present`: `effects`, `sinking`, `hull_marks`, `combat`,
  `station_eye`, `shape`, `clicks`, `launch`): wakes, bursts and trails from events, sinking
  ships, hull marks and their save, gunfire and aircraft, the stations' eyes, launches kept
  for their life.
- Sound unit tests (`opensh-gamesound`: `sound_map`, `speech`, `unit_sounds`, `audio`, `events`): event →
  sound mapping (depth charges by distance, depth and place; torpedo, damage, ping cues),
  listening places, curves and creak bands, dive/surface cues, utterances and their file
  resolution with mood/set/number fallbacks, text and voice of every report naming the same
  officer, priorities from the message files (timeouts in game minutes), intercom choice,
  order echoes from acknowledgements, battery steps, spoken reports from the log, own-boat
  engine gating, `--audio` parsing, the hydrophone's mute set. `opensh-gamesound`
  `tests/it` (`#[ignore]`): `real_report_queue_reads_every_message_file` (each set's six
  message files, every entry's `Priority`/`Timeout` as the bytes give them, the packs
  differing from stock), `real_sound_hydrophone_bed_replaces_the_room_quickly` (null
  output: the hydrophone bed alone after the quick fade, music muted, the room's beds back
  after it). `tests/it/real_speech.rs` (`#[ignore]`, stock/OAE/GWX): every
  voiced report resolves to existing, decodable files in every speech language and mood, and
  its message entry offers all its phrases; an offline render of a short attack's reports
  (`tools/local/speech/attack_<set>.wav`). `tests/it/real_audio.rs` (`#[ignore]`, stock): every unit `.dsd`
  parses (57 files, 382 sources); the slice's 60 s mix has sound every second and is
  identical for the same seed; the escort scenario's 430 s mix has a peak above 5× the
  quiet level at each of its 10 depth-charge detonations (render: 0.4 s / 1 s at 22 kHz,
  release; these renders run without music, whose streams decode on threads);
  `real_audio_music_situations`: the escort scenario's boat crash dives and goes on to
  180 m: her music goes from the Begin track to tension (hunted or under attack submerged)
  and to high tension once her reference point is below 150 m, a piece playing throughout.
  `music::tests`: situations by events (holds, charge range, warship contacts, victory
  only for the player's hits, defeat sticks).
- Front end: `menu::tests` (script syntax), `config::tests` (round trip, defaults for
  missing values, bus volumes), `loading::tests` (picture placement).
  `tests/it/real_menu.rs` (`#[ignore]`, stock): the menus start the first single mission by
  script (realism carried into the simulation) and it runs 5 s; the in-game main menu
  resumes and EXIT quits; a video setting changed on its page survives the settings file.
  Screenshots by `--menu-script … shot:` in `tools/local/game/menu-*.png`.
  `tests/it/real_mission_boats.rs` (`#[ignore]`, all sets): the single missions' boat list
  and each mission's first row; the XXI mission loaded with every row; the page's list and
  a start with another row (`simulation/missions.md`, "The player's boat"). Screenshots
  of the page in `tools/local/misboats/`.
- `tests/it/real_campaign.rs` (`#[ignore]`, stock): a 10-minute patrol off Brest streams
  traffic in (11 updates, 2 groups) and is identical for the same seed; a 20 km patrol
  next to a fast boat sees it leave and removed; six hours at full speed off the Western
  Approaches read no file on the ticking thread (`threads.md`, "Data on the simulation
  thread"). `campaign::tests`: `--at`/`--date`
  parsing and the player unit.
- HUD: `game_hud::tests` (role split, telegraph mapping, HUD commands → actions, stations
  ↔ cameras, camera aim onto the opening, the mask). `tests/it/real_hud.rs` (`#[ignore]`,
  stock): the slice with the station HUD; a click on the telegraph's ahead-full notch and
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
- Faults OpenSH must never have, one test each, named after the rule it holds
  (the files that `fixes.md` lists name each in its row): `tests/it/real_fixes.rs`
  (`#[ignore]`, every set present) in three crates. `opensh-sim`: gun crews at fire at will spare friendly and
  neutral units, the deck gun is offered a surfaced enemy boat, the aft torpedo room's
  men and the damage-control team take their room's hits, medal hit points last, the
  wounded go to the bunks while fatigue is held, a sinking ship's stopped screws fall
  silent on the hydrophone, lock and engage on a lapsed contact do nothing. `opensh`:
  Engage mans the guns, a gun lock on an aircraft goes to the flak, an escort's pings are
  heard from one pinger, lookouts turn at their rate after a load and take a contact
  ahead, the TDC with an empty tube, "moving away" only for a stern aspect, the
  shallow-water look-ahead on the set's own relief, a one-frame click on the telegraph,
  collisions and groundings start the rooms' reactions, no bell for an ignored crash dive,
  the external camera's held contacts. `opensh-fxdata`: the ship fires' wind share and the
  bow spray's speed window; how the renderer applies them is held by `opensh-render`'s
  `effects::data_effect::tests` and `effects::hull_spray::tests`. A test marked
  `#[ignore = "fault: ..."]` holds a rule OpenSH does not keep yet; the reason names what
  goes wrong. Run with `--profile realtest --test it -- --ignored real_fixes`.

## Soak

`tests/stress_soak.rs` (`stress_soak_career_patrol`, `#[ignore]`; a binary of its own: it
installs the tracking allocator, so one run per process) plays a new career's first patrol headless: the career launched as the menus
launch it (the first flotilla entry of the year, `OPENSH_SOAK_RUN=<set>:<year>:<seed>`),
the scenario made ready as the headless runs and the window do (weather, sea, sea floor,
tuning, message log), then a scripted captain giving `--script` orders every 10 simulated
seconds: an A* route over water round the land (800 m cells, 250 km; a course counts as
clear only with water deep enough along it and no quay or pier wall across it, so she
steers round the harbours' platforms, which the sea floor shows as water), astern when aground,
torpedo attacks on merchants (closing at periscope depth, `fire <tube> bearing=` on the lead
course), a turn away from a hull close ahead (in the harbour a stop for a hull under way
ahead on the course to steer, not on her heading, so a boat stopped bow-on beside the
U-tanker gets way on again; a hull lying still counts only within 300 m and is passed on
the side of the course away from it), a dive from aircraft
(a crash dive over deep water, 20 m above the floor over the shelf) and 50 m from escorts
(less over a shallow floor; away from the nearest escort over water 8 m deeper than the keel,
standard going down and slow at depth; a crippled boat does not dive again), a blow (`blow`) when crippled under water (damage water over 30 % of the reserve
buoyancy, or the battery under 3 %) with no other depth order until she is up (given up
after an hour if she does not rise, and not tried again for 6 hours), the watches relieved
(`crew rest <room>; crew man <room>` for the diesel, electric, command and bridge rooms
when their mean fatigue reaches 60 % of the men's maximum or the room's level
is None, at most once an hour per room, counted as `reliefs`: an engine room at None stops
its drive, and OAE's diesel watch gets there after
about 21 hours on the surface; the torpedo rooms are sent to the quarters on the way, so
the quarters hold rested men to relieve the watches with, and the bow room is manned for an attack), the damage-control team called (`crew man damage-control`,
at most once an hour; the soak turns the extra `auto_repair_team` on, so the manned team goes
where it is needed most) while water comes in (damage water over 0.5 % of the reserve buoyancy:
a room's own men alone may not clear a hole, an empty room clears nothing),
the patrol grid kept on its points with more than 40 m of water, a visit to a U-tanker in reach, the
radio reports the set offers; a boat stuck for 3 hours is towed on (counted). After the
patrol: the history and office pages drawn and the next patrol loaded from the office.
Checks: no panic, the clock advances, depth and course orders carried out, the patrol ends
within `OPENSH_SOAK_MAX_DAYS`; save → load → continue at up to five points (left harbour,
on station, attacking, dived, returning) compared table by table after 10 minutes of both
(the patrol that goes on takes the load's resets too, `SimState::apply_load_resets`,
`saves.md`, "Re-made at load");
the heap per unit in play (first against last quarter); the wall time per simulated hour
and, every 12 simulated hours, a tick's systems and the units at each detail level
(`simulation/detail-levels.md`, "Detail levels"; `OPENSH_FULL_DETAIL=1` runs every unit at full
detail for a comparison);
every tick's wall time (`Session::timing`, `session::TickTiming`: the step's systems and
the streaming after it) as the median, 99th percentile, mean and worst over the run and per
hour (a `soak-hour` line every 6 hours), the busiest hour's systems, the systems' share
over the run and the ticks over 1 ms by their slowest system; the compression reached
when the player keeps asking for the set's maximum (the attention events and the game's
`compression_watch` ceilings drop it as the simulation thread does, the player raises it
again after a quiet minute, never above the ceiling held then; each 10 s at the lower of that and what the tick cost allows,
`threads.md`); `OPENSH_SOAK_DUMP=<file>` writes the state's hash every simulated hour and
the end state's save text (two builds' runs compared);
a loss reported with the damage's loss mode and the events of the tick of the boat's last
damage (its cause): a loss within two hours of damage that came with enemy action (a torpedo,
depth charge, bomb, shell or mine hit, or a ramming by a hostile hull) is a valid outcome
(`ended` = `lost_in_combat`, the cause printed with the last shooting unit's name, class, side
and range, not a problem; the patrol phase then reads InBase because ending a patrol, lost
or not, sets it: it does not mean the boat docked); a loss without such damage
(`ended` = `lost`) is a problem, like every engine fault (panic, save round-trip difference,
a stuck boat, an impossible state);
every `warn!`/`error!` grouped and classified (missing text, missing data, failed load,
other); each ship sunk with the last events that named it (for the causes of kills the
career credits). `tools/soak.py` builds it and runs the matrix in parallel with a summary table
(`tools/README.md`).

`stress_soak_harbour_profile` (same file, `#[ignore]`, no checks) launches the same career
start (`OPENSH_SOAK_RUN`), runs a simulated minute alongside and prints the units in the
state by kind, detail level and motion and the simulation's systems per tick (µs, three
rounds of 200 ticks): the harbour's cost, the busiest place of a patrol's start.

