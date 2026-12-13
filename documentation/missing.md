# Missing features (backlog)

Gaps found by the owner playing OpenSH against what is implemented (2026-12-12). `status.md`
tracks what is done; this file tracks what is not. Remove a line when it lands. Pack items
are behaviour from the packs' data, `hsie.ini` and their audited documentation (ADR 0020),
never from how the packs patch the original program.

## Shared by all three sets (most value first)
- **Supplies, rest:** the engineer's supply reports bound to keys and the chief's station
  page (`EventLog::engineer_report`, `simulation/supplies.md` "Supplies"); docking and U-tanker
  resupply.
- **Radar, warning receivers, decoys, partial** (`simulation/sensors.md` "Radar, warning
  receivers and decoys"): the radar page is OpenSH's own scope (the data has no layout for it,
  only the radio room's view); the packs' snorkel-head receivers fitted by the
  snorkel (they work by name only) and FuMB 37 (not in the sensor libraries); AI reaction
  to the boat's radar (no AI warning receiver in the data); weather clutter (the hook
  `RadarState::clutter` is not fed yet); the escorts do not plot a decoy apart (they hunt
  the fix wherever it lands).
- **Weather, partial:** the weather changes over missions and patrols (`simulation/sensors.md`
  "Weather"); missing: per-position weather (one weather for the whole sea), the spotted
  pop-up kept away in storms, the gun crews' storm limit reading the weather's wind (they read
  the lagging sea), the radio's "Send weather report". Ships slowing in storms is not built
  (unobserved, the owner 2026-12-13).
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
  flak, contact reports, intercept orders with packs, U-tanker and port resupply landed
  2026-12-13): the dock prompt's choice (always continues; no ending the patrol at a foreign
  port); AI boats do not attack; land sites cannot be hit and are not drawn; no carriers as
  air bases, no parked vehicles; radio orders other than intercepts; the patrol grid's
  one-day rule; the end-of-patrol rule is our own.
- **Hazards and aftermath:** ships are not affected by mines or nets; a campaign patrol
  has the minefields and nets of its start date only; men in the water are not tied to
  the packs' debris pieces (a count by ship length); the lifeboat groups' rowing boat is
  drawn as a raft (stock has no survivors, as in the original: `notes/observed/combat/hazards.md`);
  hazards are not drawn in the event camera's second view; the mine and net reports are
  text only.
- **Realism options doing nothing:** realistic sinking time, realistic sensors, the
  noise-meter and weapons-officer toggles (plus the limited O2/air/fuel above).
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
- Time compression: radio messages and fog starting or ending drop it to ×16; the ×128
  minimum key and the warning-dialog rules.
- Random weather at campaign start (the campaign layer's weather is used); the pack's random sonar, thermocline and weather options.
- The air model (21 % falling to 17 %, then breathing apparatus and bottled air).
- Silent-running depth creep; no crash dive with too little water under the keel.
- Repair estimates in 1-hour steps.
- Enemy sensor factor by war year (1.0 down to 0.1); thermal layers by region; shallow-water
  sonar; moonlight affecting visibility *(daylight to the sim in progress)*.
- Officers' range reports rounded; radar back on after high waves; aircraft acoustic
  torpedoes from July 1943; fixed front radar plus rotating side radar and their keys;
  external reloads limited by speed and interrupted; the "smoke on the horizon" report.
- Career: abandon ship and surrender, asking HQ for a grid change (may be
  refused), HQ replies graded by tonnage, a replacement grid after a base change, convoy lane
  spacing; Far East (Monsun) relies on the data only.
- Interface: the pack's extra keys (UZO, radar, hydrophone, decoys, radio, ×128 minimum); the
  weather meter in place of the noise meter.

## GWX (on top of the shared gaps)
- The air model with its CO2 gauge; rounded officer ranges; the visibility report in place of
  the stealth meter fed from the weather (the HUD shows its `Fog_*` line by
  `HudModel.visibility`, now fed by the weather); radar back on after high waves; bad-weather and speed limits on external
  reloads; the pack's extra keys.
- Partial: near depth charges pushing the boat up or
  down; hull-integrity ring colours.
- Fatigue changes only at ×32 or below; fog cut to ×16; the compression minimum key; awards
  affecting fatigue; the idle engine room counting as rest space.
- Grid changes, "smoke on the horizon", abandon ship, surrender; wolfpack boats that attack
  (the reports and packs landed, `campaign/living-world.md` "The living world").
- Interface and content: notepad, nomograph, zoomed-map tools; the pack's launcher and
  options selector (optional mods need layers added by hand); some naval-grid squares guessed.

## Done for OAE and GWX
Values from both packs' `hsie.ini` read and applied: repair ×60, collision damage, diesel
overload, periscope blur and auto-lower, snorkel wind limits, night visibility, torpedo
failure periods, storm reload depth. Compression caps from each pack's `Main.cfg`, fatigue
rates; OAE's hydrophone deaf on the snorkel and depth-charge disturbance.
