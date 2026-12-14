# Missing features (backlog)

Gaps found by playing OpenSH against what is implemented. `status.md`
tracks what is done; this file tracks what is not. Remove a line when it lands. Pack items
are behaviour from the packs' data, `hsie.ini` and their audited documentation (ADR 0020),
never from how the packs patch the original program.

## Shared by all three sets (most value first)
- **Radar, warning receivers, decoys, partial** (`simulation/sensors.md` "Radar, warning
  receivers and decoys"): the radar page is OpenSH's own scope (the data has no layout for it,
  only the radio room's view). The enemy's reaction to the boat's radar, the report that he
  noticed it, weather clutter and decoys plotted apart work by rules of our own
  (`simulation/sensors.md`).
- **Weather, partial:** the weather changes over missions and patrols and differs by position
  (drifting fronts, `simulation/sensors.md` "Weather"); missing: one sea (wave field) for the
  whole scene. Ships slowing in storms is not built (unobserved; no set's data has a rule).
- **Career between patrols, partial** (`campaign/careers.md` "Between patrols"): the dockyard,
  barracks, awards, aces, transfer and captain's log work from the data with guessed rules
  (`open-values.md`); missing: portraits of petty officers and seamen (the data has officer faces only), the
  wound badge (no rule), the barracks' and crew page's qualification badges on the figures,
  the dockyard's gun pictures over the boat (`conning_barracks` guns), the barracks' awards
  mode and the personnel pages not checked against the original's (the barracks' list mode
  and the dockyard's U-boat tab are, against one 1939 career).
- **Keys:** only commands OpenSH implements follow the data's table (camera zoom steps have
  no function). The fittings' keys (aerial, hatches, flag, crew on deck) work by rules of
  our own and the boat's model does not show them (`simulation/fittings.md`).
- **Settings:** the Graphics page has no temporal AA, upscalers, motion blur or HDR output
  (`rendering/graphics.md`, "Not built"); the MSAA count changes only on restart; a custom
  frame cap is set in the file only (`FrameCap`).
- **Campaign world** (`campaign/living-world.md`, "The living world"; air patrols, shore batteries and
  flak, contact reports, intercept orders with packs, U-tanker and port resupply, other
  boats attacking, ending a patrol at a port, the career requests): the end-of-patrol
  rule and the AI boats' tactics are our own.
- **Hazards and aftermath:** nobody picks up survivors, and a man in the water does not
  move (stock has no survivors, as in the original: `notes/observed/combat/hazards.md`).
- **Stations:** Interiors: the control room, conning
  tower and radio room are the original's only walk-around rooms;
  the torpedo rooms, engines and quarters are 2D (the crew page's boxes, the weapons page).
- **Crew:** some reports text only (the data has no voice line); the walking clip is the
  deck-gun crew's (the data has no other).
- **Modes:** multiplayer, the mission editor and video playback (intro, tutorials) are out of
  scope until asked for, kept possible (`instructions/code-conventions.md`); the
  museum's scene still waits for the museum mission to load (about 0.5 s stock, 2–3 s in
  the mod packs, `game/front-end.md`).

## OAE (on top of the shared gaps)
- Sensor factors (`simulation/sensor-factors.md`): the moon light multiplier (the drawn
  moonlight) and the night fog distances by moon phase (the drawn fog) are not applied.
- Career: Far East (Monsun) relies on the data only.
- Interface: Shift+N and Shift+M are fixed keys (not in its keyboard file); the victory
  pennants its documentation puts on Shift+K are not built (its keyboard file binds Shift+K
  to the flak's "update target").

## GWX (on top of the shared gaps)
- The pack's officer keys (Shift/Ctrl with D, H, F, V) are read as OAE's (crew on deck,
  hatches, flag, aerial; Likely), not confirmed by the pack's file or documentation.
- Partial: the push of near depth charges has a guessed size.
- Interface and content: the pack's launcher and
  options selector (optional mods need layers added by hand); some naval-grid squares guessed.

## Done for OAE and GWX
Values from both packs' `hsie.ini` read and applied: repair ×60, collision damage, diesel
overload, periscope blur and auto-lower, snorkel wind limits, night visibility, torpedo
failure periods, storm reload depth. Compression caps from each pack's `Main.cfg`, fatigue
rates; OAE's hydrophone deaf on the snorkel and depth-charge disturbance. The packs'
compression rules (OAE radio ×16, fog ×16, the ×128 minimum key, OAE's contact-dialog rule,
GWX fatigue only up to ×32: `simulation/attention.md`), fatigue by decorations, GWX's
Knight's Cross raising a compartment and the GWX idle engine room as rest
(`simulation/crew.md`), the oxygen model with bottles, its gauge and the chief's oxygen
reports (`simulation/supplies.md`), the visibility report in the noise meter's place from
the weather, hidden by "No visibility report", GWX's hidden and OAE's clear deep
(`ui/hud.md`), repair estimates in hours, rounded officer
ranges and "smoke on the horizon" (`game/event-log.md`).
