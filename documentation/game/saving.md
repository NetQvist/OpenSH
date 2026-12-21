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
with GO TO GAME. **SAVED MISSIONS** (single mission sub-menu) lists the saves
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
- Saving is never refused for danger (`saves.md`, "When saving is allowed"); there is no
  quick-save key. The result goes to the message log with the data's strings ("Game saved
  successfully!", "Save failed!" plus the reason); a refused load says why in a message
  box (above).
- Loading rebuilds the scenario from the save's source with its seed on the loader thread
  (the loading screen of the mission), restores the simulation, the campaign traffic, a
  career patrol's career and run, the maps' drawings and plotted course, the message log,
  radio page and captain's log, the attack notepad and the station and camera, and the
  game resumes paused-free at the saved moment. A career patrol that has ended (back in
  base) is not saved.
