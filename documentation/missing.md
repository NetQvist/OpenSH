# Missing features (backlog)

Gaps found by the owner playing OpenSH against what is implemented (2026-12-12). `status.md`
tracks what is done; this file tracks what is not. Remove a line when it lands. Pack items
are behaviour from the packs' data, `hsie.ini` and their audited documentation (ADR 0020),
never from how the packs patch the original program.

## Shared by all three sets (most value first)
- **Supplies, rest:** the engineer's supply reports on keys and on GWX's station gauges
  (stock and OAE ask through the chief's report dials, `game/hud.md`); docking and U-tanker
  resupply.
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
  not built (unobserved, the owner 2026-12-13).
- **Career between patrols, partial** (`campaign/careers.md` "Between patrols"): the dockyard,
  barracks, awards, aces, transfer and captain's log work from the data with guessed rules
  (`open-values.md`); missing: the barracks' compartment pictures filled with the career's
  men and the drag-to-compartment assignment, choosing a qualification on the page (the
  rule exists: `Career::qualify`), the awards mode of the barracks page, the career's gun
  and tower choices applied to the simulation's guns (the fit is carried, the guns are the
  class's), the systems' speed and energy factors (`SpeedBoost`, `Energy`), the captain's
  log in the data's wording (ours, English), the personnel files' layout and photos.
- **Saves:** the notepad's running speed clock, the TDC panel's selection and the crew
  figures' reaction clocks are not saved (`saves.md`).
- **Keys:** only commands OpenSH implements follow the data's table; the keyboard file is
  always the English one; keys with `m`/`n` mouse-capture flags and the free camera's keys are
  not table-driven; no in-game key remapping screen (`keys.ini` only).
- **Settings not applied:** texture quality (no hook); resolution is `--width`/`--height`,
  not in the settings file.
- **Campaign world** (`campaign/living-world.md`, "The living world"; air patrols, shore batteries and
  flak, contact reports, intercept orders with packs, U-tanker and port resupply, other
  boats attacking, ending a patrol at a port, the career requests): no button for surrender
  (none in any set's layout) or for OAE's grid request (strings only); stock's "Report
  contacts" (nearest radio contact) not built (`game/hud.md`, "Requests from the radio
  room"); AI boats in
  the bubble only fire (no diving, evading or shadowing); land sites face north (no heading
  from the layer), a site is targeted only from the gun station's view (no map pick),
  land units that are not defences are neither drawn nor hit; no carriers as
  air bases, no parked vehicles; the end-of-patrol rule is our own.
- **Hazards and aftermath:** an AI ship held at a net does not steer round it; men in the
  water are not tied to the packs' debris pieces (a count by ship length); the lifeboat
  groups' rowing boat is drawn as a raft (stock has no survivors, as in the original: `notes/observed/combat/hazards.md`);
  hazards are not drawn in the event camera's second view.
- **Stations:** TDC values cannot be typed (the dials drag and take the wheel). Interiors: the control room, conning
  tower and radio room are the original's only walk-around rooms (the owner, 2026-12-13);
  the torpedo rooms, engines and quarters are 2D (the crew page's boxes, the weapons page).
- **Crew:** no walking between stations, no eyes following the player (`EyeBall`), the
  lookouts do not turn to a contact (`IsContactTarget`), the cheer's own voice
  (`PlayPhrase`) is silent; some reports text only (the data has no voice line); the crew
  page's seats show silhouettes, not the men's portraits.
- **Modes:** multiplayer; the mission editor; video playback (intro, tutorials); the
  museum's scene has no smoke, wakes or crew (a mod pack's scene takes 5–8 s to appear,
  and each of its three unit models stalls a frame as it uploads).

## OAE (on top of the shared gaps)
- Random weather at campaign start (the campaign layer's weather is used); the pack's random sonar, thermocline and weather options.
- The air model (21 % falling to 17 %, then breathing apparatus and bottled air).
- Sensor factors (`simulation/sensor-factors.md`): the thermal layer's random spread and the
  interior sound attenuation keys (meaning open); the moon's light multipliers and night fog
  keys.
- The aircraft homing torpedo's own warning line; the radar keys; the external reloads'
  message lines; the gauge faults of silent-running depth creep; fatigue immunity needing
  "enough qualifications" (any officer with the German Cross now); the smoke report's
  "by day" (not checked).
- Career: a replacement grid after a base change, status-report replies, a new career
  after an abandoned boat's crew is rescued (ours keeps the career), convoy lane spacing;
  Far East (Monsun) relies on the data only.
- Interface: the pack's extra keys (UZO, radar, hydrophone, decoys, radio; Shift+N is a fixed key); the
  weather meter in place of the noise meter.

## GWX (on top of the shared gaps)
- The air model with its CO2 gauge; the visibility report in place of
  the stealth meter fed from the weather (the HUD shows its `Fog_*` line by
  `HudModel.visibility`, now fed by the weather); the pack's extra keys.
- Partial: the push of near depth charges has a guessed size; the hull-integrity ring is
  not hidden at full realism.
- The Knight's Cross raising a man's compartment efficiency.
- Interface and content: notepad, nomograph, zoomed-map tools; the pack's launcher and
  options selector (optional mods need layers added by hand); some naval-grid squares guessed.

## Done for OAE and GWX
Values from both packs' `hsie.ini` read and applied: repair ×60, collision damage, diesel
overload, periscope blur and auto-lower, snorkel wind limits, night visibility, torpedo
failure periods, storm reload depth. Compression caps from each pack's `Main.cfg`, fatigue
rates; OAE's hydrophone deaf on the snorkel and depth-charge disturbance. The packs'
compression rules (OAE radio ×16, fog ×16, the ×128 minimum key, OAE's contact-dialog rule,
GWX fatigue only up to ×32: `simulation/attention.md`), fatigue by decorations and the GWX
idle engine room as rest (`simulation/crew.md`), repair estimates in hours, rounded officer
ranges and "smoke on the horizon" (`game/event-log.md`).
