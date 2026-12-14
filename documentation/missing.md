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
  barracks with its awards mode, aces, transfer and captain's log work from the data with
  guessed rules (`open-values.md`); missing: portraits of petty officers and seamen (all three
  sets have the twelve officer faces only); not compared with the original by rendering:
  the barracks of the other observed starts (VIIB 1939, IXC 1943, XXI; their crews, recruits
  and figure badges follow those pages by rule, `notes/observed/crew/crew-screen.md`), the dockyard's
  other tabs, the awards mode and the personnel files (no observations of them).
- **Keys:** only commands OpenSH implements follow the data's table (camera zoom steps have
  no function).
- **Fittings:** OAE's crew on deck play their graphs' idle branches only (the orders that
  start and end a wave are not fed); the graphs' other triggers (OAE's reports
  raising the aerial; hits, guns, silent running and flank speed sending the deck crew
  below) are not followed (`simulation/fittings.md`, `rendering/moving-parts.md`).
- **Settings:** the motion vectors have no own motion for the sea's waves and the
  particles (they take the camera's; TAA leans on its clipping there), and the shadows of
  moving objects trail faintly under TAA (`rendering/temporal.md`); HDR output is not yet
  checked on an HDR display.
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
- Career: Far East (Monsun) relies on the data only.
- Interface: the victory pennants do not wave (a vertex morph) and fly only on the
  patrol's own kills (`rendering/moving-parts.md`, "Pennants").

## GWX (on top of the shared gaps)
- Partial: the push of near depth charges has a guessed size (no number in the pack's data
  or documents).
- Interface and content: the pack's launcher and
  options selector (optional mods need layers added by hand); some naval-grid squares guessed.

## Done for OAE and GWX
OAE's moon light multiplier (the drawn moonlight) and night fog distances by moon phase (the
watch's and the drawn visibility) from its global tuning file, one source
(`simulation/sensor-factors.md`). The packs' fixed keys in the key table (OAE Shift+M and
Shift+N, GWX Shift+N; `game/controls.md`); GWX's officer keys from its help file, the hatches
interior ones in both packs (`simulation/fittings.md`).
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
