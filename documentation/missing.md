# Missing features (backlog)

Gaps found by playing OpenSH against what is implemented. `status.md`
tracks what is done; this file tracks what is not. Remove a line when it lands. Pack items
are behaviour from the packs' data, the patch settings file and their audited documentation (ADR 0020),
never from how the packs patch the original program.

## Shared by all three sets (most value first)
- **Radar, warning receivers, decoys, partial** (`simulation/sensors.md` "Radar, warning
  receivers and decoys"): the radar page is OpenSH's own scope (the data has no layout for it,
  only the radio room's view). The enemy's reaction to the boat's radar, the report that he
  noticed it, weather clutter and decoys plotted apart work by rules of our own
  (`simulation/sensors.md`).
- **Weather, partial:** the weather changes over missions and patrols and differs by position
  (drifting fronts, `simulation/sensors.md` "Weather"), and so does the sea: one wave field
  scaled in height by the sea wind of each place, ridden and drawn alike
  (`simulation/sea.md` "Sea by position"); ships ease down in heavy seas by a rule of our own
  ("Heavy weather"; unobserved, no set's data has one); the sensors read the sea and the radar
  clutter where each unit is. Missing: a sea of its own wave lengths far away (the field's
  lengths are kept).
- **Career between patrols, partial** (`campaign/careers.md` "Between patrols"): the dockyard,
  barracks with its awards mode, aces, transfer and captain's log work from the data with
  guessed rules (`open-values.md`); missing: portraits of petty officers and seamen (all three
  sets have the twelve officer faces only); not compared with the original by rendering:
  the barracks of the other observed starts (VIIB 1939, IXC 1943, XXI; their crews, recruits
  and figure badges follow those pages by rule, `notes/observed/crew/crew-screen.md`), the dockyard's
  other tabs, the awards mode and the personnel files (no observations of them).
- **Keys:** only commands OpenSH implements follow the data's table. Keyed commands
  still without a function (all sets): `Console` (Scroll Lock: the data names only a
  console context, nothing of what it shows), `Rise_obs_periscope` / `Lower_obs_periscope`
  (Insert / Delete: OpenSH keeps its torpedo speed and periscope stop there); `Fire_gun`
  (Space) and `Cam_wheel_zoom` (wheel) are done by OpenSH's own Space and wheel handling. Unkeyed ones
  without a function: `Camera_on_unit`,
  the replay camera and its recording (the data has the replay menus, not what a replay
  records; `game/event-camera.md`, "Replay camera"), the museum's `Museum_camera` and the
  network cameras and pages, the conning tower's and radio room's free cameras, `To_*`
  (menu movement), `Cam_tight_toggle` and `Watch_view` (the data names them only); the
  dials' value commands `Set_telegraph`, `Set_telegraph_by_off`, `Set_speed`,
  `Set_throttle`, `Set_course`, `Set_rudder`, `Set_depth`, `Depth_changing`,
  `Set_tgt_sel_value` and `Choose_destination_point` (they carry a value a key has not);
  the officers' root menus `Maneuver_officer`, `Navigation_officer`, `Weapons_officer`,
  `Watch_officer`, `Radio_operator`, `Sonar_operator` (opening a menu by key; GWX's
  Shift+U / Ctrl+U and the packs' Shift+O / Ctrl+O give them keys the observation periscope
  keeps) and `Report_nearest_radio_contact` (stock's string 4809 gives a
  range in km but nothing of what counts as a radio contact, and both packs use the
  string for another line). The officers' commands without a menu entry are done
  (`ui/officer-orders.md`, "Commands without a menu entry"); OpenSH has no player-laid gun
  fire, so `Gun_manual_mode` switches the crew's fire.
- **Settings:** the particles have no motion vectors of their own (TAA counts them by a
  reactive mask instead, and motion blur does not streak them), and the sea's motion
  vectors follow the water, not its crests and glints, which TAA therefore smooths less
  (`rendering/temporal.md`); HDR output is not yet checked on an HDR display.
- **Campaign world** (`campaign/living-world.md`, "The living world"; air patrols, shore batteries and
  flak, contact reports, intercept orders with packs in the packs only, U-tanker and port
  resupply, other boats attacking, ending a patrol at a port, the career requests): the
  observer's answers (2026-12-14) set stock's rules, with estimates for the docking distances
  and the air traffic; the supply's duration, the air coverage formula and the AI boats'
  tactics are our own; the friendly aircraft a contact report brings only search (the
  simulation's aircraft attack no ships); more aircraft for a large target, the data's
  "Re-supply operation on going!" (4609) and the harbour escort lines (4612–4614) are not
  used; of the packs' documented wolfpack rules, late or lost headquarters messages, pack
  boats lost on the way from 1943, the open-ocean limit and wind delays are missing; no
  observation of the original's campaign world yet.
- **Hazards and aftermath:** ships take lifeboats aboard only in passing (our rule, slow
  ships of the sunk ship's side within reach; none steers for them), and men in the water are
  never picked up (they float and drift with their debris; the data gives them no swimming).
  No effect on the player (the packs' documents: the boat cannot help survivors). Stock has
  no survivors, as in the original (`notes/observed/combat/hazards.md`).
- **Stations:** Interiors: the control room, conning
  tower and radio room are the original's only walk-around rooms;
  the torpedo rooms, engines and quarters are 2D (the crew page's boxes, the weapons page).
- **Crew:** some reports text only (the data has no voice line); the walking clip is the
  deck-gun crew's (the data has no other).
- **Modes:** multiplayer, the mission editor and video playback (intro, tutorials) are out of
  scope until asked for, kept possible (`instructions/code-conventions.md`).

## OAE (on top of the shared gaps)
- Career: Far East (Monsun) relies on the data only.
- Interface: the victory pennants fly only on the patrol's own kills
  (`rendering/moving-parts.md`, "Pennants").

## GWX (on top of the shared gaps)
- Partial: the push of near depth charges has a guessed size (no number in the pack's data
  or documents).
- Interface and content: the optional mods have OpenSH's "Mod options" page
  (`game/front-end.md`) but no data of their own in our data set (no mod folders, no
  selector data): the catalogue comes from the documents, the folders from the player's
  install; the launcher's other settings (Commander tool) are not offered; some naval-grid
  squares guessed.

## Done for OAE and GWX
OAE's moon light multiplier (the drawn moonlight) and night fog distances by moon phase (the
watch's and the drawn visibility) from its global tuning file, one source
(`simulation/sensor-factors.md`). The packs' fixed keys in the key table (OAE Shift+M and
Shift+N, GWX Shift+N; `game/controls.md`); GWX's officer keys from its help file, the hatches
interior ones in both packs (`simulation/fittings.md`).
Values from both packs' patch settings file read and applied: repair ×60, collision damage, diesel
overload, periscope blur and auto-lower, snorkel wind limits, night visibility, torpedo
failure periods, storm reload depth. Compression caps from each pack's `Main.cfg`, fatigue
rates; OAE's hydrophone deaf on the snorkel and depth-charge disturbance. The packs'
compression rules (OAE radio ×16, fog ×16, the ×128 minimum key, OAE's contact-dialog rule,
GWX fatigue only up to ×32: `simulation/attention.md`), fatigue by decorations, GWX's
Knight's Cross raising a compartment and the GWX idle engine room as rest
(`simulation/crew.md`), the oxygen model with bottles, its gauge and the chief's oxygen
reports (`simulation/supplies.md`), the visibility report in the noise meter's place from
the weather, hidden by "No visibility report", GWX's hidden and OAE's clear deep
(`ui/hud/strip.md`), repair estimates in hours, rounded officer
ranges and "smoke on the horizon" (`game/event-log.md`).
