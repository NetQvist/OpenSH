# Game: saving and loading

## Saving and loading

Patrol saves (`saves.rs`; format and rules in `saves.md`, "Patrol saves"). Escape over a
running mission, free campaign patrol or career patrol opens the stock pause page (`Page SaveInGame`,
with Options, Save, Continue, Exit Patrol and Save and exit): **Save** opens the
page's name box (the saves listed, a free name `Patrol <n>` proposed, OK; an existing name
asks "Overwrite game save?"), **Save and exit** saves and leaves for the main menu,
**Continue** (or Escape) resumes, **Exit Patrol** asks "Abandon mission?" and ends the game on the debriefing (abandoned, or surrendered while the enemy has the boat detected: `game/patrols.md`, "Leaving a mission"), **Options** opens the
in-game options; OpenSH adds **Save Replay** under them (the game's recording under a name,
`game/replays.md`, "In the menus"). A game that cannot be saved (none at present) keeps the main menu
with GO TO GAME. An ironman career saves to its one save whatever name is given (below,
"Ironman careers"). **SAVED MISSIONS** (single mission sub-menu) lists the saves
(`Page LoadInMission`: Load Save, Delete Save with "Delete game save?"; when saves of the same run (the `patrol` source and seed, a career patrol's career file: `saves::run_of`) were written after the chosen one, Load Save asks string 94 and Delete Save string 1778 instead). The result lines "Game saved successfully!" and "Save failed!" are strings 3022 and 3023 in the game's message log.

## Loading before discarding

- **Later in the run** is by the time stored in each save (the header's `written`, UTC to
  the second), not by the file date, so a save copied back into the folder keeps its
  place. Saves written in the same second, and saves that do not say, compare by file
  date (`opensh_ui::screens::saves::later_in_run`).
- **Delete Save**'s yes removes the chosen save and its later saves at once.
- **Load Save**'s yes removes nothing: the later saves travel with the load
  (`Action::LoadGame`'s `discard`, `saves::PendingLoad`). Only when the loaded game runs
  (the loading screen's end) do they move into the `discarded` folder inside the saves
  folder (a free name there; the newest 32 are kept, the oldest written go, *ours*). They
  no longer show in the list and can be moved back by hand.
- **A refused load** keeps every save and shows the data's "Error while loading the
  saved game!" (string 3026) with the reason in a message box over the menus:
  - at the file read, before anything changes (the running game goes on): not a patrol
    save, a newer format, made with other data or mod layers, cut off, or damaged (below);
  - on the loader or while the game is made (a changed mission file, a save that does
    not fit the rebuilt scenario): the running game was left at the load's start, so the
    menus return to the main menu.
- **A mod changed under the same folder name.** Each save records a fingerprint of the
  base data and of every mod layer (`saves.md`, "The framework", Layer fingerprints).
  A save whose layers kept their names but changed since loads when every unit's
  compartments, zones, mounts, tubes and storage slots still fit the changed data, with a
  warning in the log naming the changed layers. Otherwise it is refused before the running
  game changes, with a reason naming the layer, the unit, the list and both lengths:
  ``layer `name` changed since this save was made: cannot restore the save: the units'
  lists do not fit the data: unit 12 `<name>`: 9 compartments in the save, 3 in the data
  (...)``. Every save stays on disk.
- **Damaged saves.** Every patrol save carries a check value (`check`: 64-bit FNV-1a over
  the header and every other member, walked as values: `saves::check_value`). A save cut
  off, with a flipped bit, or edited by hand is refused with the reason; the layout of the
  text (spaces, line breaks) does not count. A save without a check value (written before
  saves had one) loads unchecked.
- **Emergency save.** After a crash or freeze the crash report writes `emergency.patrol`
  through the same capture as Save (`game/diagnostics.md`, "Crash and freeze reports").

- Saves are `<name>.patrol` in the `saves` folder next to the settings file.
- Saving is never refused for danger (`saves.md`, "When saving is allowed"). The result
  goes to the message log with the data's strings ("Game saved successfully!", "Save
  failed!" plus the reason); an autosave and an ironman career's save say so with their
  own lines (91670, 91671); a refused load says why in a message box (above).
- Loading rebuilds the scenario from the save's source with its seed on the loader thread
  (the loading screen of the mission), restores the simulation, the campaign traffic, a
  career patrol's career and run, the maps' drawings and plotted course, the message log,
  radio page and captain's log, the attack notepad and the station and camera, and the
  game resumes paused-free at the saved moment. A career patrol that has ended (back in
  base) is not saved. A single mission saved before it had the campaign's world around it
  (`simulation/missions.md`) goes on without it.

## Autosaves

On by default (`[Saves] Autosave`, `game/settings.md`, "Saves"). A running game writes an
autosave at three points (`window/lifecycle/autosave.rs`, `AutosaveWatch`):

- **leaving port**: a career patrol, which starts in port, once the boat is 5 km from
  where it started (the distance at which a home port offers to dock again,
  `campaign::world::LEFT_START_M`, *ours*); and every time the boat leaves a port it docked
  at;
- **at sea**: every `AutosaveHours` game hours (default 6, *ours*) since the last autosave
  point or the game's start or load, while the boat is not in port. The hours are the
  simulation's clock, so time compression speeds them and a pause stops them;
- **before docking**: as the boat docks at a port where the patrol may end, before the
  dock prompt opens.

Autosaves are `Autosave 1`, `Autosave 2`, ... in the saves folder, `AutosaveSlots` of them
(default 3, *ours*) per career (a career's patrols share them) or per game (the run,
above). A new one takes the lowest free number until the career or game has its number of
autosaves; then the oldest of them by the time stored in the save (not the file date) is
written over. Another career's or game's autosaves are never touched. An autosave is
written as any save (a temporary file renamed over the old one), so the oldest stays whole
until its replacement is complete. The message log says "Autosaved: Autosave 2" (91670).

Nothing is written while saving is not allowed: a replay played back, a multiplayer
battle, a game without a recorded source or without a saves folder, the boat
lost, or a career patrol that has ended (`Game::may_save`, `Shell::may_save`). A timer
point then waits for saving to be allowed again; a port left or reached meanwhile passes.

## Quick save and quick load

OpenSH's own commands `Quick_save` and `Quick_load` have no key until the player binds
them (the controls page or `keys.ini`, `game/controls.md`). Quick save writes the running
game to `quicksave` in the saves folder (the name a save given no name takes; an ironman
career's to its one save) with the usual message log line; it says "Save failed! This game cannot be
saved now" (91674) when saving is not allowed. Quick load loads `quicksave` as Load Save does: the same checks
first, the later saves of its run moved to `discarded` only once the loaded game runs
(above, "Loading before discarding"); without a quick save the log says "No quick save to
load" (91673), and a refused load says why there, the running game going on.

## Ironman careers

Chosen on the new-career page's "Saves" row ("Free saving" or "Ironman: one save, no going
back", 91667–91669) at the career's start and never switched off; the career save keeps it
(`Career::ironman`) and the career that follows a lost or retired captain's is one too.

- **One save.** Every save of an ironman career's patrol goes to `Ironman <career file>`
  in the saves folder, whatever name was asked for (Save, Save and exit, the quick-save
  key, the autosave points; the log says "Ironman career: saved as ...", 91671). The
  autosave points write it even with autosaves off, and so does leaving the patrol (the
  window closing, another game or a save loading).
- **No going back.** A save of an ironman career loads only while it is the newest save of
  the career in the folder (by stored time) and the career has not gone on past it (the
  career file holds more finished patrols, or the career has ended). Any other loads with
  "This ironman career has gone on since this save was made" (91672) and stays on disk.
  The saved missions list does not show those saves
  (`opensh_ui::screens::saves::shown_saves`, `saves::ironman_superseded`).

Tests: `saves/tests.rs` `autosaves_rotate_and_keep_the_newest`, `autosave_names_and_slots`,
`an_ironman_career_saves_only_to_its_one_save`, `ironman_refuses_an_older_save`,
`a_saves_owner_matches_its_written_mark`; `window/lifecycle/autosave.rs`
`the_timer_at_sea_fires_on_game_time_not_wall_time`, `leaving_port_and_docking_are_points`,
`no_autosave_while_saving_is_not_allowed`; `keymap/tests.rs`
`quick_save_and_quick_load_have_no_key_until_bound`; `screens/saves.rs`
`the_list_hides_an_ironman_careers_older_saves`.
