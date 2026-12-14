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
- **Keys:** only commands OpenSH implements follow the data's table. Keyed commands
  still without a function (all sets unless named): `Console` (Scroll Lock),
  `Focus_on_event_cam` (V), `Rise_obs_periscope` / `Lower_obs_periscope` (Insert / Delete:
  OpenSH keeps its torpedo speed and periscope stop there), `Go_back_to_prev_cam` (the
  packs' numpad 0 / Ins), OAE's `Propulsion_recharge` / `Propulsion_standard` (Shift+E /
  Ctrl+E), `Report_weather` (Ctrl+W), `Report_nearest_visual_contact` (Ctrl+Q) and
  `Radar_rotate` (wheel), GWX's `WP_Identify_target` (Shift+L); `Fire_gun` (Space) and
  `Cam_wheel_zoom` (wheel) are done by OpenSH's own Space and wheel handling. Unkeyed ones
  without a function: the officers' root menus, the TDC and torpedo setters
  (`Set_TDC_*`, `Set_torpedo_*`, `Select_*_tube_index`, `Set_salvo_mode`,
  `Set_spread_angle`), the gun crews' range and aim orders (`DGuns_*`, `AAGuns_*` but
  fire / hold / target), the navigator's reports and search patterns, the gramophone, the
  officers' damage / tube / range reports, the event-camera, replay, remote, museum and
  network cameras and pages, the conning tower's and radio room's free cameras, the
  hydrophone switches, `To_*` (menu movement) and `Cam_tight_toggle`.
- **Settings:** the particles have no motion vectors of their own (TAA counts them by a
  reactive mask instead, and motion blur does not streak them), and the sea's motion
  vectors follow the water, not its crests and glints, which TAA therefore smooths less
  (`rendering/temporal.md`); HDR output is not yet checked on an HDR display.
- **Campaign world** (`campaign/living-world.md`, "The living world"; air patrols, shore batteries and
  flak, contact reports, intercept orders with packs, U-tanker and port resupply, other
  boats attacking, ending a patrol at a port, the career requests): the end-of-patrol
  rule and the AI boats' tactics are our own.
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
- Fittings: the flag graph's raising in port (`UboatState InHarbor`) is not followed
  (`simulation/fittings.md`).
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
