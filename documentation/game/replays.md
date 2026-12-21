# Game: replays

A replay is a mission or patrol recorded as its start plus the orders given at each tick
(`crate::replay`). The simulation is deterministic from its state and the tick-stamped orders
(`simulation/core.md`), and every input reaches it through the order channel
(keys, the HUD, the maps, the officers, the debug panel, the career requests of the radio
room and the dock prompt; `threads.md`), so feeding the same orders at the same ticks to the
same start gives the same game. Cameras, the HUD and time compression never touch the world, so a playback can be watched freely.
Snapshots in the file let a playback begin anywhere (seek), a save taken during a playback
continues as a normal game ("take command here"), and a full-speed run of a replay draws the
after-action map.

## Recording

- **Off by default.** Recording is a feature the player turns on: the "Record replays" row
  of the Graphics page (Next on, Apply; `ui/screens/front-end.md`), saved as `[Replays] Record=1` in
  the settings file (`settings.md`); it takes effect from the next game. The command-line requests
  below (`--record`, `--replay`) work whatever the setting.
- **Window (when on):** every game the window starts (a mission, a career or free patrol, a
  loaded save) records from its first tick to its end, when the simulation thread stops (Exit
  To Menu, another mission, the window closed). The file goes to `replays/game-<UTC stamp>.replay`
  beside the `saves` folder of the settings file; with no settings folder nothing is
  recorded. Only the newest 20 of these `game-*` files are kept; files the player renamed or
  copied in are never removed.
- **Headless:** `--record <file>` records the run (`--seconds`/`--ticks`) into that file.
- **What is recorded** (`sim_thread`, `session::Session::recorder`): the orders and career
  requests passed to each step, in order, including the game's own (the fatigue hold a data
  set's compression rule orders, a headless run's periscope kept up); the state hash every
  600 ticks (30 s); a snapshot every 6,000 ticks (5 minutes; `replay::SNAPSHOT_EVERY`,
  *ours*): the patrol save body of that tick, the campaign streaming included (none once a
  career patrol is over); at the end the hash of the whole state.
- **Size.** A snapshot is one line of compact JSON; with the packs' career traffic (about 120
  units) it is 0.8-1.0 MB, so a 2-hour patrol's file grows by some 20-25 MB (24 snapshots;
  a stock patrol less). The orders and hashes stay small. A seek runs at most 5 minutes of
  simulation after rebuilding a snapshot.
- **The start** is a patrol save body captured at the first tick (`saves::capture`: the
  simulation, the campaign streaming, a career patrol's run and career; `documentation/saves.md`),
  with the source it is rebuilt from and the seed. A replay therefore starts from a save as
  well as from a mission's beginning, and a career's file is never needed. The start's `sim`
  member carries the fidelity setting and any tunable overrides (`--fidelity`, `--switch`,
  `--tune`; `../saves.md`, "What is in it"), so the playback runs with the recorded ones whatever
  its own command line says.

## File format

A save document of kind `replay` (`opensh_save`): one JSON object with the header
members (format, data profile and mod layers) and the members below; written atomically.
Format 2 (current) adds the snapshots and `replay.seconds`; format 1, the base version
(`saves.md`, "Development phase"), still reads, without snapshots.

```
format, kind, ...       the header (kind "replay")
replay                  data (fingerprint, 16 hex digits), start, end (ticks), hash_every (600),
                        final (hash, 16 hex digits), seconds (the time covered; for the menu)
patrol                  source, seed, title (as in a patrol save)
orders                  "<tick>": ["<order>", ...]      per tick with orders
requests                "<tick>": ["<request>", ...]    career requests (NewGrid, StatusReport, ...)
hashes                  "<tick>": "<hash> <hash> ..."   up to 32 hashes, 600 ticks apart from <tick>
snapshots               "<tick>": "<patrol save body as one line of JSON>"   every 6,000 ticks
sim, campaign, career   the start (a patrol save's body)
```

- **Orders** (`opensh_sim::order_text`): the unit's number, the command's variant name, its
  fields in order, nested commands alike, `_` for an absent value:
  `0 Telegraph Full`, `0 Tdc Lock 5`, `0 Guns Range Deck _`, `0 Fire 2 0.5235987755982988 4 0`.
  Numbers use the shortest text that reads back to the same bits. Every command type is
  listed once in that module; a new command variant does not compile until it is listed.
- **State hash** (`replay::state_hash`, 32 bits): the tick, the unit count, every unit's
  life and its body (position, heading, speeds, pitch, roll) to the bit. Cheap; a difference
  anywhere in the simulation soon moves some body.
- **Final hash** (`replay::full_hash`, 64-bit FNV-1a): the JSON text of a patrol save's `sim` and
  `campaign` members (the campaign streaming) at the last tick.
- **Data fingerprint** (`replay::data_fingerprint`): FNV-1a over every visible file's
  lower-case path and size, in path order.

Reading refuses, with the save framework's messages: a file of another kind (a patrol
save), a damaged or cut-off file, a format newer than the build reads or older than the
oldest it reads, and a file made with another data profile or other mod layers. A different
data fingerprint (same profile, changed files) is only warned about: the playback may part
from the recording, and the check says when.

## Playback

- **Window:** `opensh --replay <file>` rebuilds the start as a loaded save is rebuilt
  (`saves::rebuild`; the weather and visibility stay as recorded) and starts the game
  paused, as any mission. The simulation thread then gives the recorded orders and requests at
  their ticks; the channel's orders and requests are dropped (`sim_thread::ReplayMode::Play`),
  so keys and buttons change nothing in the world. The player watches from any station and
  camera (the free camera, the external and ship cameras, the maps) and sets the time
  compression and pause as usual. At the recording's last tick the simulation holds still.
- **Messages** in the message log (own lines 90840–90845, English and German): the playback
  started; the data differs from the recording's; out of step at a time; ended in step;
  ended out of step since a time; ended with another final state.
- **Headless check:** `opensh --replay <file> --verify` opens the data as the flags say,
  rebuilds and prepares the start as the window does (`replay::prepare`: the sea, the
  torpedo failure date, the world's sea floor unless `--no-land`, the data set's tuning)
  and runs the ticks at full speed on the calling thread (`replay::run_to_end`). It prints
  `match: in step to tick N` or `divergence: first difference at tick N (in step at tick M)`
  (the first hash that differs and the last that matched; the difference lies between) and
  exits with an error when out of step or when the final state differs.

## Seek

`replay::seek` puts a playback at a tick: it rebuilds the last snapshot at or before it
(`saves::rebuild_in_step`: the state exactly as saved, as a multiplayer resync, so it goes on
in step with the recording), prepares it as the start is prepared (`replay::prepare_tuned`)
and runs the recorded orders forward to the tick at full speed (`replay::run_until`), the
hashes checked on the way. The state reached is the one a playback from the start reaches
(test `seeking_to_a_tick_gives_the_state_playing_to_it_gives`). With no snapshot before the
tick (a replay of format 1, or a tick in the first 5 minutes) the seek starts from the start;
a snapshot that does not read or rebuild is passed over the same way, with a warning. A tick
past the end stops at the end.

In the window the replay list's seek bar chooses the tick (below): Start with the bar past
the start seeks before the game is made (the menus wait for it), then plays from there.

## Take command here

A save made during a playback (the pause menu's Save) is a patrol save of the playback's
state at that tick, through the patrol save's own path (`replay::take_command`,
`saves::capture`, `saves::compose`): the replay's source, seed and title. Loading it
continues as a normal game: the recorded orders stop and the player's start (test
`taking_command_saves_the_playback_state_as_a_patrol_that_loads`: its state hash equals the
playback's). Its name carries a note of the game time it was taken at
(`replay::command_name`: `Night attack (replay 1h02m05s)`), also for a replay of an ironman
career: it never goes to the career's one save (`window/shell/saves.rs`, *ours*: a branch
must not put the career back). Quick saves and autosaves are not written during a playback
(`game/saving.md`). A multiplayer battle's replay is refused (*ours*: only single-player
games branch).

## After-action map

`replay::after_action` plays a replay through at full speed and collects the battle
(`opensh_map::after_action::Battle`): every unit's track (a point every 10 s, every 2 s for a
torpedo; *ours*), the torpedoes fired, the depth charges where they entered the water, the
torpedo hits and the sinkings. The battle is over, so it is the truth, not the crew's
contacts. `AfterActionView` draws it (`maps.md`, "After-action map"), and
`Battle::outcome` sums it up for the fixtures (below).

## In the menus

The data's replay pages and strings, on OpenSH's
replays (`opensh_ui::screens::replays`):

- **The replay list** (`Page Replay`: its list box, "Delete" 1971, "Start" 4010, the title
  "REPLAY" 1452): the `*.replay` files of the replays folder, newest first, by name ("Nothing
  to load." 157 when there are none). Start plays the chosen one (`Action::PlayReplay`):
  the window reads its header (a refused file is reported in the log and the menus stay),
  rebuilds its start on the loader thread behind the loading screen (`menu::Launch::Replay`)
  and plays it as `--replay` does. Delete asks "Delete replay?" (1972), then removes the file.
- **The seek bar** (*ours*): under the list, as wide as it, a copy of the video settings
  page's slider, with a copy of a text line of the page under it reading where the
  playback begins (an empty line if the pages have one, otherwise the page's title "REPLAY",
  1452, as on stock's and OAE's page: its font and colour) ("From 0:12:00 of 1:30:00", own line 91900). Dragging the bar, Left/Right
  (a minute) and Shift+Left/Shift+Right (ten minutes) move it within the chosen replay; a
  new choice puts it back at the start. Start plays from there (`Action::PlayReplay`'s
  `from`, seconds after the start; the window seeks, above). The replay's length is the
  file's `replay.seconds`, read line by line up to that member (`replays::replay_span`); a
  file without it (format 1) shows no bar and plays from its start.
- **The entry to it** (*ours*: no page of the data leads there): "REPLAY" (1452) under
  SAVED MISSIONS on the SINGLE MISSION menu, a copy of that button one row down. Not added
  when the data set's replay page has no place on screen (GWX empties its items).
- **"Save Replay"** (1921; no page of any set places it): an added copy of the pause menu's
  buttons under the column's lowest one, the column's gap apart. With the game recorded
  (`[Replays] Record`) or played back it opens the page's name box over the replays
  ("Replay <n>" proposed; a taken name asks "Overwrite replay?", 2047) and keeps the game's
  replay under that name (`Action::SaveReplay`): the recording up to now (the simulation
  thread's `SimControl::ReplayCopy`, `Recorder::so_far`; the recording goes on), or the
  replay being played; the name made safe for a file (`replay::named_path`). The result is
  the data's "Replay saved successfully!" / "Replay save failed!" (3024 / 3025, with the
  reason) in the message log, and the game resumes. With recording off it says so instead
  (own line 90846) and saves nothing. Named replays are never pruned.
- **The replay camera** (`Replay_camera`, the `Replay` key context): in a playback the ship
  camera on the next ship or boat afloat (`game/event-camera.md`, "Replay camera").

## In step

A playback is in step while every recorded hash matches. It parts when the data differs
(another file, a mod), when the build simulates differently (a changed rule), or when
something reaches the world outside the orders: that is a determinism bug, and the replay
tests catch it (`real_replay`, `tests.md`). Things that would break replays:

- state changed between ticks other than through an order or the campaign streamer's
  `after_tick` (both recorded);
- a simulation or streaming value read from the wall clock, the frame or the compression
  (the simulation never reads the compression; the game turns its rules into
  orders, which are recorded);
- state a patrol save does not hold: the start is a save, so restoring it must give the
  saved game exactly (`saves.md`, "Patrol saves").

## Tests

- Menus: the list from SINGLE MISSION, Start and Delete, the entry's place; Save Replay's
  name box, overwrite question and the message with recording off (`opensh-ui`
  `screens::replays`); the recording so far from the simulation thread, going on
  (`sim_thread`); a copy of the recording ended now, the safe names and the replay camera's
  order (`replay`).
- Unit: order lines read back bit for bit for every command shape, bad lines refused
  (`opensh_sim::order_text`); the file reads back; newer, older, foreign-kind, other-data and
  damaged files refused; a playback gives the orders at their ticks and reports the first
  hash that differs; only the game's own oldest recordings are pruned; a window game
  records only with the setting on, off by default (`replay`, `config`); the Graphics
  page's row turns it on and off and its label and note are own lines past the graphics
  block (`graphics`).
- Seek, take command, after-action (`replay`, synthetic scenario): a recording has a
  snapshot every 6,000 ticks and reads back with them; seeking to a tick gives the full hash
  playing to it gives, from the right snapshot or the start; a replay of format 1 plays and
  seeks from its start; the take-command save loads to the playback's state, a multiplayer
  replay is refused; the after-action run tracks every unit. The battle's points, marks,
  outcome, drawing and slider (`opensh_map::after_action`). The seek bar's place, keys,
  click and the action's `from`; no bar for a format-1 file (`opensh-ui`
  `screens::replays`).
- Real data (`real_replay`): the escort scenario recorded with helm, depth, a torpedo and
  silent running, read back from its text, rebuilt and played back in step; the same with one
  telegraph order changed parts and names the tick; a ten-minute free campaign patrol
  (traffic streaming in and out) plays back in step; eleven minutes of the escort scenario
  seek to a tick past the second snapshot and match playing to it, and the take-command save
  rebuilds to the playback's state. **Fixtures** (`real_replay_engagements_as_fixtures`):
  recorded engagements regenerated from the built-in scenarios and fixed order scripts on
  every set (no replay file is kept in the repository), each played back in step through
  the after-action run; the outcome (ships sunk, the boat sunk, torpedoes fired and hits,
  depth charges dropped, the boat's hull integrity) goes to the test output, and a change
  from the previous run's outcome (kept in the test build's temporary folder) prints the
  difference. The seek bar on each set's replay page (`real_ui_replays`).
