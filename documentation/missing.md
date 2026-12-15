# Missing features (backlog)

Everything still missing, partial or known to differ from the original, ranked by value.
`status.md` tracks what is done; this file tracks what is not. Remove a line when it lands.
Pack items are behaviour from the packs' data, the patch settings file and their audited
documentation (ADR 0020), never from how the packs patch the original program.

Each item: what is missing, where it is recorded, size (**S** a day or less, **M** a few days,
**L** more), the crates it touches, and **Blocked** when only an observation of the original
can settle it (the questions are gathered in "Questions for the observer" at the end).
Constants that observation could confirm, by priority: `open-values.md`.

## Actionable (not blocked), most value first

1. **Data presentation not read** (main rule): the clear-weather cloud layer's own colour
   (only its alpha is drawn) and the data's cloud-dome mesh (`rendering/weather.md`), the
   moving parts' `eject_effect` (`rendering/moving-parts.md`), the flak and aircraft effects
   of the particle library (`effects/particles.md`, "Effects from the data"). The charges',
   shells' and guns' effect links, the shells' traces, the oil spots on a slick, the rooms'
   lamp glow, the clear cloud layer and the `CloudsColor` tint, the sky's `reflex_*` picture
   on the sea, the generator reader, the impact shake and blur and the storm's droplet keys
   are read. M; `opensh-app`, `opensh-render`.
2. **Tower emblems** (`notes/content/rules/boats.md` `SPECIAL2`, `notes/content/rules/flotillas.md`
   `Emblem<F>`, `notes/content/presentation/menu-assets.md` `PozEmblem`): the dockyard's
   `Specials` tab offers nothing; no emblem is chosen, saved or drawn on the tower. The
   manual ties emblem rights to patrol performance, not renown (our rule needed). M;
   `opensh-campaign`, `opensh-ui`, `opensh-render`, `opensh-save`.
3. **TDC input switch, manual mode** (`simulation/tdc.md`, "Open"): the switch's manual
   mode has no interface; the attack map has no target symbol. S–M; `opensh-ui`, `opensh-map`,
   `opensh`.
4. **Career requests at sea from the interface** (`campaign/living-world.md`, "Not modelled
   yet"): the requests reach the simulation as orders but have no buttons of their own; the
   aces list lacks the other boats' tonnage. S–M; `opensh-ui`, `opensh-campaign`.
5. **Career office and new-career chart** (`game/open-points.md`; career observation):
   the office's hotspot labels (CREW, OPTIONS, MISSION, LOGS, UBOAT, RETURN TO MENU, TRANSFER
   on the telephone) are not drawn; the bases and flotillas are not marked on the new-career
   chart (the chart's projection is not known: fit it to the observed screens). S–M;
   `opensh-ui`, `opensh-campaign`.
6. **Daylight look against the observed series** (`notes/observed/presentation/daylight.md`,
   "Open"): the 21:00 sky is pinkish where the original's is blue, 22:00 too bright, the
   04:00 hull grey where the original's is warm, the overcast 19:00 sky too dark; the night
   sea's hue and the 18:00 glitter near the camera. M (tuning); `opensh-render`.
7. **Escort pings one by one** (`game/open-points.md`): the simulation reports `Pinged` at
   most every 180 s per boat, so the ping sound plays only that often; each ping needs its own
   event (the report stays rate-limited). S; `opensh-sim`, `opensh-gamesound`.
8. **Voices per officer** (`game/open-points.md` "Sound"): the crew configs' voice index per
   officer is not read (the cast stays `VoiceCast::default`); the `_hyd` hydrophone versions
   are not used. S; `opensh-gamesound`, `opensh`.
9. **Mission keys not applied** (`simulation/missions.md`): `CfgDate` (AI fits follow the
   mission date), report intervals and random groups; land units other than sites and the
   ordnance types are skipped. M; `opensh-sim`, `opensh-campaign`.
10. **Campaign world lines and rules unused** (`campaign/living-world.md`,
    `campaign/air-patrols.md`): "Re-supply operation on going!" (4609), the harbour escort lines
    (4612–4614), the pack lines 4889 and 4891 have no rule; more aircraft for a large target
    (the air strike file's step 3.4); air patrols ignore weather other than fog. S each;
    `opensh-campaign`, `opensh-sim`.
11. **Credits and help from the data** (`game/languages.md`, `ui/placement.md`): the credits
    page is blank (`credits.crd` not decoded); F1 shows OpenSH's own controls list, not the
    sets' help files (`data/Menu/<lang>_help.txt`); the academy manual logs are not read. S–M;
    `opensh-formats`, `opensh-ui`.
12. **Land sites** (`simulation/land-defences.md`, `rendering/land-sites.md`): near misses do
    nothing; a hit site shows no damage or fire. S; `opensh-sim`, `opensh-render`.
13. **Aircraft torpedoes** (`simulation/aircraft.md`): the aircraft's own torpedo loadouts
    are not read (GWX's torpedo bomber with a homing torpedo). S; `opensh-sim`.
14. **Crew calls after a casualty** (seafloor observation: "Medic!" and "Men down on the
   deck!" about 100 s after running aground): no documented line or sound in OpenSH. S;
   `opensh-gamesound`, `opensh`.
15. **Music "Joy"** (`game/sound.md` "Music", `game/open-points.md`): the back-in-port
    situation is never chosen. S; `opensh-gamesound`.
16. **Survivors** (`simulation/hazards.md`): ships take lifeboats aboard only in passing (none
    steers for them); men in the water are never picked up (the data gives them no
    swimming); the lifeboat crew files' men are not seated, so the rowing boat is drawn empty.
    No effect on the player (the packs' documents: the boat cannot help survivors). Stock has
    no survivors, as in the original (`notes/observed/combat/hazards.md`). S–M; `opensh-sim`,
    `opensh`, `opensh-render`.
17. **ASW extras** (`simulation/escorts.md`): thermal layers (no stock data; OAE's extra
    tuning file describes them), HF/DF, escort carriers' aircraft working with the escorts.
    M–L; `opensh-sim`, `opensh-campaign`.
18. **Radar, warning receivers, decoys, partial** (`simulation/sensors.md` "Radar, warning
    receivers and decoys"): the radar page is OpenSH's own scope (the data has no layout for
    it, only the radio room's view); the enemy's reaction to the boat's radar, the report that
    he noticed it, weather clutter and decoys plotted apart work by rules of our own.
    M; `opensh-sim`, `opensh-ui`.
19. **Weather and sea, partial** (`simulation/sensors.md` "Weather", `simulation/sea.md`):
    weather changes over missions and patrols and differs by position, ships ease down in
    heavy seas by our rule; missing: a sea of its own wave lengths far away (the field's
    lengths are kept), fog patches, per-observer light, the moon's glitter path and the
    bright western sky silhouetting ships after sunset (`simulation/sensors.md`). M;
    `opensh-sim`, `opensh-ocean`, `opensh-render`.
20. **Rendering not yet drawn** (each file's "Not yet"): reflections of blended geometry,
    particles and crests, refraction (`rendering/reflections.md`, `rendering/ocean.md`); under
    water sun shafts, wakes fogged, the waterline meniscus and dark specks, the underside of
    foam (`rendering/under-water.md`); volumetric clouds, snow cover (`rendering/weather.md`);
    holes through plating, deck marks, smoke staining (`rendering/hull-marks.md`); steam where
    fire meets water, lasting wetness, the camera following a sinking ship under water, debris
    by ship type (`rendering/sinking.md`); bomb shock rings, tracer colours by nation, more than
    8 lights (`rendering/gunfire.md`); hull shapes from the model's waterline
    (`rendering/hulls-in-water.md`); foam lingering after crests (`rendering/effects/particles.md`);
    the boats' own hull bubbles (`rendering/propeller-wash.md`); light tracks, morph motion
    vectors, other boats' crews (`rendering/animation.md`); the glass sheet's middle discs
    (`rendering/state-materials.md`); physical light units, local exposure
    (`rendering/lighting.md`). S–M each; `opensh-render`, `opensh-app`.
21. **Settings:** the particles have no motion vectors of their own (TAA counts them by a
    reactive mask, motion blur does not streak them); the sea's motion vectors follow the
    water, not its crests and glints (`rendering/temporal.md`); HDR output is not yet checked on
    an HDR display. S–M; `opensh-render`.
22. **2D interface quality** (`ui/pipeline.md`, ADR 0008): MSDF fonts and procedural redraw of
    dials and needles. M; `opensh-ui`.
23. **Keys** (`game/controls.md`, "The rest of the key table"): every command of the data's
    keyboard files has a function except `keymap::UNHANDLED`: the multiplayer pages, the
    museum's camera, `Watch_view` (blocked: the data names it only),
    the observation periscope's Insert / Delete (OpenSH's own there, the observer's decision),
    `Fire_gun` and `Cam_wheel_zoom` (OpenSH's Space and wheel). The console's commands are
    OpenSH's own (the data gives its page and key only).
24. **Interiors and crew** (`game/interiors.md`, `simulation/fittings.md`): the control room,
    conning tower and radio room are the original's only walk-around rooms; the torpedo rooms,
    engines and quarters are 2D (the crew page's boxes, the weapons page). Some crew reports are
    text only (the data has no voice line); the walking clip is the deck-gun crew's (the data
    has no other); the crew on deck are not men of the crew page; the hatches change nothing in
    flooding. S each; `opensh`, `opensh-sim`.

## Partial, waiting on observation (Blocked)

- **Career between patrols** (`campaign/careers.md` "Between patrols"): the dockyard,
  barracks with its awards mode, aces, transfer and captain's log work from the data with
  guessed rules (`open-values.md`); petty officers and seamen have no faces in any set (the
  twelve officer faces only): their files show the data's large figures; the patrol history
  page has no chart in any set's layout. Not compared with the original: the barracks of the
  other observed starts (VIIB 1939, IXC 1943, XXI), the dockyard's other tabs, the awards mode
  and the personnel files; how the flotilla's grid row is picked for later patrols. M;
  `opensh-campaign`, `opensh-ui`. Blocked.
- **Campaign world** (`campaign/living-world.md`): air patrols, shore batteries and flak,
  contact reports, intercept orders (packs only), U-tanker and port resupply, other boats
  attacking, ending a patrol at a port and the career requests follow the observer's answers
  for stock, with estimates for the docking distances and the air traffic; the supply's
  duration, the air coverage formula and the AI boats' tactics are ours; the friendly aircraft
  a contact report brings only search; the packs' wolfpack rules use numbers of our own. No
  observation of the original's campaign world yet. M; `opensh-campaign`, `opensh-sim`. Blocked.
- **Navigation map** (`game/maps.md`): the patrol-area marking at a career start, warship and stale contacts, sound bearings and
  grouping thresholds not observed; moving and deleting waypoints and starting a course at the
  boat not observed (observation list item 2); the attack map's `Maps.cfg` levels are not
  used. S–M; `opensh-map`, `opensh`. Blocked (the `Maps.cfg` levels are not).
- **Ship sinking and damage** (`simulation/damage.md` "To measure", `open-values.md` A):
  hits and time to sink per class, the slow sinking of a ship hit once (list, trim, bow or
  stern first), the tonnage message; leaks after depth charges and their sealing time
  (observation list item 22, not obtained). M; `opensh-sim`. Blocked.
- **Handling and sensors values** (`open-values.md` priority A): ordered 40 m dive, heel in a
  turn, snorkel orders, crash dives at equal speed for other classes, detection ranges and
  times, escort search and hunting, aircraft patrol and attack. S each once observed;
  `opensh-sim`. Blocked.
- **HUD and interface unknowns** (`notes/observed/ui/hud.md`, `notes/observed/ui/stations.md`):
  the green silhouette strip, the P button and small readout in the time panel, the Port
  readout, how the stations panel expands, the instrument swap buttons, the T/S switch, the
  other help pages, the course request's confirm step from the compass; the damage page's
  hover and selected art rows. S each; `opensh-ui`. Blocked.
- **Sound** (`audio.md` "Open items", `game/sound.md`): how the original picks music
  situations and whether it shuffles; the voice variants (K/P/S) and what picks them; mix
  levels and attention rules. S–M; `opensh-gamesound`, `opensh-audio`. Blocked.
- **Watch view** (`keymap::UNHANDLED`): the data names a WATCH page (3725) and a camera
  dummy, nothing of what it shows. S–M; `opensh`, `opensh-ui`. Blocked.
- **Mod pages on wide screens** (`notes/formats/menu-ini/overview.md`): how a mod's 1024x768
  pages show on a 1920x1080 canvas. S; `opensh-ui`. Blocked (needs a mod install).

## Out of scope until asked for
Multiplayer, the mission editor and video playback (intro, tutorials, the start-up logo
screen), kept possible (`instructions/code-conventions.md`, `roadmap.md`).

## OAE (on top of the shared gaps)
- Career: Far East (Monsun) relies on the data only.
- Interface: the victory pennants fly only on the patrol's own kills
  (`rendering/moving-parts.md`, "Pennants").
- Interface and content: the optional mods are on the "Mod options" page like GWX's, with
  no folders in our data set; the launcher's (Commander tool) settings such as seasonal
  waves are not offered; the global tuning file's damping for fast units and its thermal
  layers are not read (`simulation/attention.md`, `simulation/escorts.md`).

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

## Questions for the observer
Gathered from the blocked items above; answers go to `notes/observed/` and then here.
- Career: the barracks at the other starts, the dockyard's other tabs, the awards mode, the
  personnel files; how a later patrol's grid is picked; how emblem rights are earned and shown.
- Campaign world: any observation of air traffic, contact reports, resupply and other boats.
- Navigation map: patrol area; warship and stale contacts;
  moving/deleting waypoints; the compass course's confirm step.
- Damage: hits and time to sink per class; a ship's slow sinking; a depth-charge leak timed;
  the same hit on the boat with "Realistic vulnerability" on and off (OpenSH: × 1.5, a
  guess); whether one room's crew repairs two damaged items together or one after the other.
- Handling and sensors: the `open-values.md` priority A list.
- HUD: the unexplained strip, buttons and readouts; the other help pages.
- Sound: music situation choice and order; the voice variants.
- The moon at night: one observation of 15 January 1941, 22:00 shows a moon from the bridge,
  another at the same time shows none (OpenSH follows the no-moon reading,
  `rendering/weather.md`).
- The WATCH view (3725): what it shows, if the original has it at all.
- A mod's 1024x768 pages on a wide screen.
