# Game: saving and loading

## Saving and loading

Patrol saves (`saves.rs`; format and rules in `saves.md`, "Patrol saves"). Escape over a
running mission, free campaign patrol or career patrol opens the original's pause page (`Page SaveInGame`,
observed with Options, Save, Continue, Exit Patrol and Save and exit): **Save** opens the
page's name box (the saves listed, a free name `Patrol <n>` proposed, OK; an existing name
asks "Overwrite game save?"), **Save and exit** saves and leaves for the main menu,
**Continue** (or Escape) resumes, **Exit Patrol** asks "Abandon mission?" and ends the game on the debriefing (abandoned, or surrendered while the enemy has the boat detected: `game/patrols.md`, "Leaving a mission"), **Options** opens the
in-game options; OpenSH adds **Save Replay** under them (the game's recording under a name,
`game/replays.md`, "In the menus"). A game that cannot be saved (none at present) keeps the main menu
with GO TO GAME. **SAVED MISSIONS** (single mission sub-menu) lists the saves
(`Page LoadInMission`: Load Save, Delete Save with "Delete game save?"; when saves of the same run (the `[patrol]` source and seed, a career patrol's career file: `saves::run_of`) are later than the chosen one, Load Save asks string 94 and Delete Save string 1778 instead, and a yes removes those later saves too, before loading or with the deleted one). The result lines "Game saved successfully!" and "Save failed!" are strings 3022 and 3023 in the game's message log. Shift+F5 saves to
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
