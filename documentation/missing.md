# Missing features (backlog)

Everything still missing, partial or known to differ from the original, ranked by value.
`status.md` tracks what is done; this file tracks what is not. Remove a line when it lands.
Pack items are behaviour from the packs' data, the patch settings file and their audited
documentation (ADR 0020), never from how the packs patch the original program.

Each item: what is missing, where it is recorded, size (**S** a day or less, **M** a few days,
**L** more), the crates it touches, and **Blocked** when only an observation of the original
can settle it (the questions are gathered in "Open questions" at the end).
Constants that observation could confirm, by priority: `open-values.md`.

## Actionable (not blocked), most value first

1. **Data presentation not read** (main rule): the volumetric clouds drawing the data's
   cloud layer (they keep the deck's map; `rendering/weather.md`, "Clouds from the data"),
   the packs' aircraft that link a crash effect other than the first model's
   (`rendering/effects/particles.md`, "Aircraft"). The boats' hull bubbles, the flak bursts, the
   aircraft's damage trails, splinter bursts and crash, the charges', shells' and guns'
   effect links, the shells' traces, the oil spots on a slick, the rooms'
   lamp glow, the data's cloud layer (each weather type's texture, its colour, the dome's
   mapping, `CloudsReflection`, the clouds' fog ends) and the `CloudsColor` tint, the sky scene's cloud banks
   (GWX, `rendering/sky-banks.md`; their reflection and `SphereRadius` not yet), the sky's
   `reflex_*` picture on the sea, the generator reader, the impact shake and blur and the storm's droplet keys
   are read. M; `opensh-app`, `opensh-render`.
6. **Daylight look against the observed series** (`notes/observed/presentation/daylight.md`,
   "Open"): the sky is the data's picture as stored at every hour; the sea is not yet: at
   twilight brighter and bluer than the original's, by day darker near the horizon away
   from the sun and its glitter into the sun weaker; the night sea's hue; the towers' lit
   sides darker than the original's by day; the overcast hulls darker; the stock sunset
   sea is a teal body with a narrow glitter where the original's is a wide warm silvery
   sheen, and the halo shows a faint edge; GWX's storm sky is bluer than the original's
   grey and OAE's storm sky darker (`notes/observed/presentation/clouds.md`). M (tuning);
   `opensh-render`.
11. **Credits page** (`game/languages.md`): the page rolls only OpenSH's own credits; the
    data's `credits.crd` is not readable (`notes/formats/crd.md`), **Blocked** (see the
    questions).
18. **Radar, warning receivers, decoys, partial** (`simulation/sensors-radar.md` "Radar, warning
    receivers and decoys"): the radar page is OpenSH's own scope (the data has no layout for
    it, only the radio room's view). (Weather clutter, the enemy's
    reaction to the boat's radar and decoys plotted apart read what the data has; no set's
    data has more, see the questions.) M; `opensh-sim`, `opensh-ui`.
20. **Rendering not yet drawn** (each file's "Not yet"): reflections of blended geometry,
    particles and crests, refraction (`rendering/reflections.md`, `rendering/ocean.md`); under
    water sun shafts, wakes fogged, the waterline meniscus and dark specks, the underside of
    foam (`rendering/under-water.md`); volumetric clouds in the reflection and secondary view,
    the clouds setting on the graphics page (`rendering/clouds.md`), snow cover
    (`rendering/weather.md`);
    holes through plating, deck marks, smoke staining (`rendering/hull-marks.md`); steam where
    fire meets water, lasting wetness, the camera following a sinking ship under water, debris
    by ship type (`rendering/sinking.md`); bomb shock rings, tracer colours by nation, more than
    8 lights (`rendering/gunfire.md`); hull shapes from the model's waterline
    (`rendering/hulls-in-water.md`); foam lingering after crests (`rendering/effects/particles.md`);
    light tracks, morph motion
    vectors, other boats' crews (`rendering/animation.md`); the glass sheet's middle discs
    (`rendering/state-materials.md`); physical light units, local exposure
    (`rendering/lighting.md`). S–M each; `opensh-render`, `opensh-app`.
21. **Settings:** the particles have no motion vectors of their own (TAA counts them by a
    reactive mask, motion blur does not streak them); the sea's motion vectors follow the
    water, not its crests and glints (`rendering/temporal.md`); HDR output is not yet checked on
    an HDR display. S–M; `opensh-render`.
22. **2D interface quality** (`ui/pipeline.md`, "Shape fields"; ADR 0008): glyphs and needles drawn
    soft in the data (shadows, fading tails, faint strokes) keep their bitmaps; fields on the
    CPU raster. S–M; `opensh-ui`.
23. **Keys** (`game/controls.md`, "The rest of the key table"): every command of the data's
    keyboard files has a function except `keymap::UNHANDLED`: the
    museum's camera, `Watch_view` (blocked: the data names it only),
    the observation periscope's Insert / Delete (OpenSH's own there),
    `Fire_gun` and `Cam_wheel_zoom` (OpenSH's Space and wheel). The console's commands are
    OpenSH's own (the data gives its page and key only).
24. **Interiors and crew** (`game/interiors.md`, `simulation/fittings.md`): the control room,
    conning tower and radio room are the original's only walk-around rooms; the torpedo rooms,
    engines and quarters are 2D (the crew page's boxes, the weapons page). Some crew reports are
    text only (the data has no voice line); the walking clip is the deck-gun crew's (the data
    has no other). S each; `opensh`, `opensh-sim`.

## Open checks and known failures
- **Career soak** (`opensh::stress_soak stress_soak_career_patrol`, real data): a combat loss is a valid outcome (`ended=lost_in_combat`); only engine faults fail. Stock 1940/1942/1943 and OAE 1943 (seed 1) pass. Not finished (cut at 90 min on a loaded machine, no fault seen): OAE and GWX 1940 and 1942; GWX 1943 never ran; run them one or two at a time. Heap growth +2.4 MB per simulated day; open: spent torpedoes and sunk ships still in a group keep their rows; removed ships' searchlights and survivors' lifeboats not checked (`simulation/performance.md`, "Long patrols").
- **Pumps run with a flat battery** (side finding of the soak).
- **`real_combat_game_deck_gun_action` fails on OAE** (its armed merchant fires first and wrecks the deck); the test is meant for stock.
- **Stock land sites:** the no-reads patrol test meets land sites only on OAE and GWX; a stock route past coast batteries is not covered.
- **Dockyard picture placement:** `section_picture` still flips y-up positions with the stock 768; check its page's canvas on the packs.
- **Interface round, open:** does double-clicking a gun's name send the bridge watch below; the crew's flooding work rate (0.03 m3/s, ours) needs one observed Flooding Recovery time for a room of known size.
- **Replays** are opt-in (`[Replays] Record=1`, a Graphics options row; `--record`/`--replay` always work).
- `GameHud` (the HUD's GPU layer: texture upload, the image under the pages, the optic mask, the event camera's window) stays in the game crate until the event camera's layout half is split out.
- Functions still over about 120 lines (single flows sharing many locals), to split when next touched: the game crate's `Game::new` (`window/lifecycle.rs`, slightly over); in `opensh-render` `record_scene_passes`, `Renderer::new`, `build_into`, `encode_frame`, `pack` (`ui2d.rs`, `effects/wake/pack.rs`), `particle`, `prepare_particles`, `water_column`, `compose::prepare`; in `opensh-gamesound` `equipment_phrase`, `update_units`, `event_cues`; in `opensh-viewer` the `screenshot` builder (`main.rs`); in `opensh-campaign` `parse_layer`.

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
  attacking, ending a patrol at a port and the career requests follow the *observed* answers
  for stock, with estimates for the docking distances and the air traffic; the supply's
  duration, the air coverage formula and the AI boats' tactics are ours; the friendly aircraft
  a contact report brings only search; the packs' wolfpack rules use numbers of our own. No
  observation of the original's campaign world yet. M; `opensh-campaign`, `opensh-sim`. Blocked.
- **Navigation map** (`game/maps.md`): the patrol-area marking at a career start, warship and stale contacts, sound bearings and
  grouping thresholds not observed; whether finishing a plot with a point other than the
  boat selected starts following; the attack map's `Maps.cfg` levels are not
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
  the small dark-red button by the gyro angle; the time readout while paused. S each;
  `opensh-ui`. Blocked.
- **Sound** (`audio.md` "Open items", `game/sound.md`): how the original picks music
  situations and whether it shuffles; the voice variants (K/P/S) and what picks them; mix
  levels and attention rules. S–M; `opensh-gamesound`, `opensh-audio`. Blocked.
- **Watch view** (`keymap::UNHANDLED`): the data names a WATCH page (3725) and a camera
  dummy, nothing of what it shows. S–M; `opensh`, `opensh-ui`. Blocked.
- **Mod pages on wide screens** (`notes/formats/menu-ini/overview.md`): how a mod's 1024x768
  pages show on a 1920x1080 canvas. S; `opensh-ui`. Blocked (needs a mod install).

## Multiplayer (`game/multiplayer.md`)
- **Unlimited torpedoes**: the session setting has no simulation rule (no realism option
  carries it). S; `opensh-sim`, then `net_game::battle`.
- **Generating / Changing Files notices before the battle's load**: the loading screen
  shows them (default Synchronizing), but the session builds the battle on the window's
  thread and does not yet emit `Out::Notice(Generating | ChangingFiles)` before
  `Out::Load` (`net_game::controller`). S; `opensh`.
- **The window's flow** is built and wired but not yet driven by a test (the lockstep is
  tested headless). S; `opensh`.

## Out of scope until asked for
The mission editor and video playback (intro, tutorials, the start-up logo
screen), kept possible (`instructions/code-conventions.md`, `roadmap.md`).

## OAE (on top of the shared gaps)
- Career: Far East (Monsun) relies on the data only.
- Interface: the victory pennants fly only on the patrol's own kills
  (`rendering/moving-parts.md`, "Pennants").
- Interface and content: the optional mods are on the "Mod options" page like GWX's, with
  no folders in our data set; the launcher's (Commander tool) settings such as seasonal
  waves are not offered.

## GWX (on top of the shared gaps)
- Partial: the push of near depth charges has a guessed size (no number in the pack's data
  or documents).
- Interface and content: the optional mods have OpenSH's "Mod options" page
  (`game/front-end.md`) but no data of their own in our data set (no mod folders, no
  selector data): the catalogue comes from the documents, the folders from the player's
  install; the launcher's other settings (Commander tool) are not offered; some naval-grid
  squares guessed.

## Open questions
Gathered from the blocked items above; answers go to `notes/observed/` and then here.
- Career: the barracks at the other starts, the dockyard's other tabs, the awards mode, the
  personnel files; how a later patrol's grid is picked; how emblem rights are earned and shown.
- Campaign world: any observation of air traffic, contact reports, resupply and other boats.
- Navigation map: patrol area; warship and stale contacts; whether finishing a plot with a
  point other than the boat selected starts following.
- Damage: hits and time to sink per class; a ship's slow sinking; a depth-charge leak timed;
  the same hit on the boat with "Realistic vulnerability" on and off (OpenSH: × 1.5, a
  guess); whether one room's crew repairs two damaged items together or one after the other.
- Handling and sensors: the `open-values.md` priority A list.
- Air attacks: how many passes an aircraft's stick of depth charges needs to sink a stopped,
  surfaced boat in stock (OpenSH: often one; the data's air charge, 10 m ± 5, against the
  shock damage fitted to the escorts' charges, `simulation/aircraft.md`).
- Radar and decoys: whether escorts and aircraft home on the boat's radar, from how far and
  after how long; whether any message tells the player; how long an escort follows a Bold
  before it sees through it (no set's data has an AI warning receiver or a decoy rule).
- HUD: the dark-red button by the gyro angle (a close crop); the help page: how a run
  of TABs in a help line is spaced; whether keys work behind it (expected, not tested).
- Credits: what the list holds (the data's `credits.crd` cannot be read).
- Sound: music situation choice and order; the voice variants.
- The moon at night: one observation of 15 January 1941, 22:00 shows a moon from the bridge,
  another at the same time shows none (OpenSH follows the no-moon reading,
  `rendering/weather.md`).
- The WATCH view (3725): what it shows, if the original has it at all.
- A mod's 1024x768 pages on a wide screen.
- Weather (`open-values.md`, all ours): whether the original's fog lies in banks or is even;
  whether a ship is sighted farther against the afterglow after sunset or in the moon's path
  on the sea than on the dark side; whether air patrols still come in a storm, in heavy rain
  or under a low deck; when the radar screen fills with sea or rain clutter and whether a
  periscope or snorkel is lost in it.
