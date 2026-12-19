# HUD: 2D pages

## 2D pages
- 2D pages: captain's log (pages of the text by First/Previous/Next/Last, the entry
  editor with OK/Cancel, keyboard text input while open); radio messages (newest first in
  the upper list, a click opens the message, `BackB` returns); recognition manual
  (cover/unit pages, name, silhouette via `UiState::set_image`, data with the units of
  strings 2027–2029, the select check; Prev/Next unit); notepad sheets on the optics
  (range: ship, mast, angle, range, measure button; angle on bow needle; speed: ship,
  chronometer time, speed); crew page at sea (see below); the hydrophone's notepad
  (`hud::hydrophone`: the data's `Page interior` group with its `Bloc notes`, shown while
  `HudModel::hydrophone` is set, i.e. the player mans the sound station: `Bearing val` the
  dial's relative bearing as three digits, `Type val` the type's string 820–823; `Next type`
  and `Accept` give `PageCommand::HydrophoneNextType` / `HydrophoneAccept`,
  `game/controls.md`).

The weapons page (`Page torpedo`, `hud::weapons`) is described in `game/weapons-screen.md`; its
places give a pointer tooltip with the work there and the time left (`ui/hud/strip.md`).

Gaps: the radio page's lower list has no known use (left empty).
