# Missing features (backlog)

Gaps found by playing OpenSH against what is implemented. `status.md`
tracks what is done; this file tracks what is not. Remove a line when it lands. Pack items
are behaviour from the packs' data, `hsie.ini` and their audited documentation (ADR 0020),
never from how the packs patch the original program.

## Shared by all three sets (most value first)
- **Radar, warning receivers, decoys, partial** (`simulation/sensors.md` "Radar, warning
  receivers and decoys"): the radar page is OpenSH's own scope (the data has no layout for it,
  only the radio room's view); the packs' FuMB 37 sets, read from their other library files,
  not yet checked on the real data; the fixed forward radar not shown. The enemy's
  reaction to the boat's radar, weather clutter and decoys plotted apart work by rules of
  our own (`simulation/sensors.md`); no radar report or event tells the player he was
  intercepted.
- **Weather, partial:** the weather changes over missions and patrols and differs by position
  (drifting fronts, `simulation/sensors.md` "Weather"); missing: one sea (wave field) for the
  whole scene, headquarters doing anything with a weather report. Ships slowing in storms is
  not built (unobserved).
- **Career between patrols, partial** (`campaign/careers.md` "Between patrols"): the dockyard,
  barracks, awards, aces, transfer and captain's log work from the data with guessed rules
  (`open-values.md`); missing: portraits of petty officers and seamen (the data has officer faces only), the
  wound badge (no rule), the barracks and personnel pages not checked against the
  original's.
- **Saves:** the notepad's running speed clock, the TDC panel's selection and the crew
  figures' reaction clocks are not saved (`saves.md`).
- **Keys:** only commands OpenSH implements follow the data's table; the keyboard file is
  always the English one; keys with `m`/`n` mouse-capture flags and the free camera's keys are
  not table-driven; no in-game key remapping screen (`keys.ini` only).
- **Settings not applied:** texture quality (no hook); resolution is `--width`/`--height`,
  not in the settings file.
- **Campaign world** (`campaign/living-world.md`, "The living world"; air patrols, shore batteries and
  flak, contact reports, intercept orders with packs, U-tanker and port resupply, other
  boats attacking, ending a patrol at a port, the career requests): AI boats in
  the bubble only fire (no diving, evading or shadowing); land sites face north (no heading
  from the layer), a site is targeted only from the gun station's view (no map pick),
  land units that are not defences are neither drawn nor hit; no carriers as
  air bases, no parked vehicles; the end-of-patrol rule is our own.
- **Hazards and aftermath:** an AI ship held at a net does not steer round it; men in the
  water are not tied to the packs' debris pieces (a count by ship length; stock has no
  survivors, as in the original: `notes/observed/combat/hazards.md`);
  hazards are not drawn in the event camera's second view.
- **Stations:** TDC values cannot be typed (the dials drag and take the wheel). Interiors: the control room, conning
  tower and radio room are the original's only walk-around rooms;
  the torpedo rooms, engines and quarters are 2D (the crew page's boxes, the weapons page).
- **Crew:** men moving between stations glide in their station pose (no walking clip,
  not facing the way); some reports text only (the data has no voice line).
- **Modes:** multiplayer, the mission editor and video playback (intro, tutorials) are out of
  scope until asked for, kept possible (`instructions/code-conventions.md`); the
  museum's scene appears only after the mission's unit catalogue loads (5–8 s in the mod
  packs).

## OAE (on top of the shared gaps)
- Random weather at campaign start (the campaign layer's weather is used); the pack's random sonar, thermocline and weather options.
- Sensor factors (`simulation/sensor-factors.md`): the thermal layer's random spread and the
  interior sound attenuation keys (meaning open); the moon's light multipliers and night fog
  keys.
- The gauge faults of silent-running depth creep (the gauge not set to the surface by a
  blow, no shallower order a little above a deep one).
- Career: Far East (Monsun) relies on the data only.
- Interface: the pack's extra keys (UZO, radar, hydrophone, decoys, radio; Shift+N and
  Shift+M are fixed keys).

## GWX (on top of the shared gaps)
- The pack's extra keys.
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
