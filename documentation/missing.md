# Missing features (backlog)

Everything still missing, partial or open, ranked by value.
`status.md` tracks what is done; this file tracks what is not. Remove a line when it lands.
Pack items are behaviour from the packs' data, the patch settings file and the profiles,
never from how the packs patch the game program.

Each item: what is missing, where it is recorded, size (**S** a day or less, **M** a few days,
**L** more), the crates it touches, and **Open** when only a check in play can settle it
(the questions are gathered in "Open questions" at the end).
Constants that a playtest could confirm, by priority: `open-values.md`.

## Actionable (not blocked), most value first

1. **Data presentation not applied** (main rule): the GWX sky banks' `WaterReflection`
   `ClipHeight` (0, below every puff) is not read by the banks' loader
   (`rendering/sky-banks.md`, "Not yet"); everything else the data carries for the look is
   read. S; `opensh-app`, `opensh-render`.
6. **Daylight look**: the sky is the data's picture as stored at every hour; the sea is not
   yet: at twilight brighter and bluer than intended, by day darker near the horizon away
   from the sun and its glitter into the sun weaker; the night sea's hue; the towers' lit
   sides darker than intended by day; the overcast hulls darker; the stock sunset
   sea is a teal body with a narrow glitter where the aim is a wide warm silvery
   sheen, and the halo shows a faint edge; GWX's storm sky is bluer than the intended
   grey and OAE's storm sky darker. M (tuning);
   `opensh-render`.
11. **Credits page** (`game/languages.md`): the page rolls only OpenSH's own credits; the
    data's `credits.crd` is not readable, **Open** (see the
    questions).
18. **Radar, warning receivers, decoys, partial** (`simulation/sensors-radar.md` "Radar, warning
    receivers and decoys"): the radar page is OpenSH's own scope (the data has no layout for
    it, only the radio room's view). The enemy's radar and radio intercept
    (`Tuning::enemy_radar_intercept`) and the weather clutter (`Tuning::radar_clutter`) are
    off by default; decoys last their `life_time`. M; `opensh-sim`, `opensh-ui`.
20. **Rendering not yet drawn** (each file's "Not yet"): reflections of blended geometry,
    particles and crests, refraction (`rendering/reflections.md`, `rendering/ocean/README.md`); under
    water the waterline meniscus and dark specks (`rendering/under-water/shafts-and-checks.md`); with clouds Off the halo is still dimmed by the deck's mean sun transmittance; the volumetric clouds' far light from their shadow map and shadows under a very low sun
    (`rendering/clouds.md`), snow cover
    (`rendering/weather.md`);
    hull marks fading or washing off (`rendering/hull-marks.md`); steam where
    fire meets water, lasting wetness, the camera following a sinking ship under water, debris
    by ship type (`rendering/sinking.md`); hulls in the water: a crest climbing the casing of a bow driven under
    at speed, the waves' own rise and the hull's own water in the cut, ships' decks from the
    profile; the simulation's flank surfacing levels the boat before the deck breaks, so no
    bow-high break sheet (`rendering/hulls-in-water.md`, "Not yet");
    light tracks, other boats' crews (`rendering/animation.md`); the glass sheet's middle discs
    (`rendering/state-materials.md`); exposure fusion, a debug histogram view
    (`rendering/lighting.md`, "Not yet"); forests: a graphics-menu setting, a cross-fade or impostors
    far away, the cost not measured (`rendering/forests.md`, "Not yet"). S–M each; `opensh-render`, `opensh-app`.
21. **Settings:** particles other than the bursts (smoke and fire emitters, the
    data's effects, hull spray, the combat's and the sinkings' particles) carry no velocity yet
    and count only by the reactive mask (`rendering/temporal.md`, "Motion vectors", 6); HDR
    output is not yet checked on an HDR display. S–M; `opensh-render`.
22. **2D interface quality** (`ui/pipeline.md`, "Shape fields"): soft art gets an
    outline and soft layers on the GPU and the CPU raster. Left, small gain: a fading tail's
    part below one half keeps soft sides; soft art over 256² texels (the mods' dial discs, the
    map's target mark) and the glyphs the check turns down keep their bitmaps; the CPU raster
    magnifies with Catmull-Rom only. S; `opensh-ui`.
23. **Keys** (`game/controls.md`, "The rest of the key table"): every command of the data's
    keyboard files has a function except `keymap::UNHANDLED`: `Fire_gun` and
    `Cam_wheel_zoom` (OpenSH's Space and wheel stand in). The console's commands are
    OpenSH's own (the data gives its page and key only).
24. **Interiors and crew** (`game/interiors.md`, `simulation/fittings.md`): the control room,
    conning tower and radio room are the only walk-around rooms; the torpedo rooms,
    engines and quarters are 2D (the crew page's boxes, the weapons page). Some crew reports are
    text only (the data has no voice line); the walking clip is the deck-gun crew's (the data
    has no other). S each; `opensh`, `opensh-sim`.

## Open checks and known failures
- **Long-patrol soaks** (`opensh::stress_soak stress_soak_career_patrol`, `opensh::real_memory real_memory_slow_open_sea_soak_heap_slope`, real data; `simulation/performance-long-patrols.md`, "Patrols of any length"): the goal, a patrol of 60 or more simulated days in each set and start year with the heap's slope under 1 MB a day, has not run yet (run one or two at a time). Measured so far: the 16-day open-sea runs hold the bound (stock +0.44, OAE +0.36 MB a day); the career runs (stock 1940 4.8 days, OAE 1943 lost in combat at 46.7 h) show the heap following the traffic. Open: the stock 1940 boat foundered at her berth as the patrol ended (114.7 h, flooding forward, no enemy action); its cause is not yet known.
- **`real_combat_game_deck_gun_action` fails on OAE** (its armed merchant fires first and wrecks the deck); the test is meant for stock.
- **Dockyard picture placement on the packs:** the tower, gun and emblem pictures flip with the dockyard page's canvas (stock 768, OAE and GWX 1080); open: whether the packs' tower files are y-up on the 1080 canvas.
- **Interface round, open:** the crew's flooding work rate (0.03 m3/s, ours) is to be checked in play with one Flooding Recovery time for a room of known size.
- The one function over about 120 lines is `role` in `opensh-gamesound` (`speech/classify.rs`, 123 lines), kept whole on purpose: one exhaustive match, so the compiler checks that every report is covered.

## Fixes without a test
Rows of `game/fixes.md` whose rule holds in the code but no test names it yet. S each.
- Career and crew lists of any length: more flotillas, aces, ships sunk or longer names than
  any set ships (`opensh-campaign`).

## Partial, open points

- **Career between patrols** (`campaign/careers/dockyard.md` "Between patrols"): the dockyard,
  barracks with its awards mode, aces, transfer and captain's log work from the data with
  guessed rules (`open-values.md`); petty officers and seamen have no faces in any set (the
  twelve officer faces only): their files show the data's large figures; the patrol history
  page has no chart in any set's layout. To check in play: the barracks of the
  other starts (VIIB 1939, IXC 1943, XXI), the dockyard's other tabs, the awards mode
  and the personnel files. M;
  `opensh-campaign`, `opensh-ui`. Open.
- **Campaign world** (`campaign/living-world.md`): air patrols, shore batteries and flak,
  contact reports, intercept orders (packs only), U-tanker and port resupply, other boats
  attacking, ending a patrol at a port and the career requests follow stock's rules,
  with estimates for the docking distances and the air traffic; the supply's
  duration and the AI boats' tactics are ours; the air sessions' launches per day are to be
  measured again under their scoring rule; the packs' wolfpack rules use numbers of our own. All
  to check in play. M; `opensh-campaign`, `opensh-sim`. Open.
- **Single missions in the campaign's world** (`simulation/missions.md`, "The world around a
  single mission"): the missions whose targets are the campaign's to be played through in each
  set; multiplayer battles still keep to their own file. S; `opensh`. Open.
- **Boat's surface mark**: the data's flat picture on the sea above the submerged boat in the
  outside view (`UnitMark` of the boats' camera files; stock shows it) is not drawn. S;
  `opensh-render`, `opensh`.
- **Navigation map** (`game/maps.md`): the patrol-area marking at a career start, warship and stale contacts, sound bearings and
  grouping thresholds are open; whether finishing a plot with a point other than the
  boat selected starts following. S–M; `opensh-map`, `opensh`. Open.
- **Ship sinking and damage** (`simulation/damage-control.md`, `open-values.md` A):
  hits and time to sink per class, the slow sinking of a ship hit once (list, trim, bow or
  stern first), the tonnage message; leaks after depth charges and their sealing time.
  Ships with zone data now flood by their
  flotation zones and die when their hull record's hit points run out
  (`simulation/damage-ships.md`); still open there: the hit and sinking tables measured again
  with the records' hit points; aircraft torpedoes use the torpedo record's reach; small
  coastal steamers capsize quickly; no weapon aims at a zone yet. M; `opensh-sim`. Open.
- **Handling and sensors values** (`open-values.md` priority A): ordered 40 m dive, heel in a
  turn, snorkel orders, crash dives at equal speed for other classes, detection ranges and
  times, escort search and hunting, aircraft patrol and attack. S each once checked;
  `opensh-sim`. Open.
- **Sound** (`audio/open-items.md` "Open items", `game/sound.md`): how the game picks music
  situations and whether it shuffles; the voice variants (K/P/S) and what picks them; mix
  levels and attention rules. S–M; `opensh-gamesound`, `opensh-audio`. Open.
- **Interface scale** (`game/accessibility.md`): only the message log takes the text size
  (no captions yet); pieces that hold pop-ups outside their box (the orders menu, GWX's
  officers group) barely grow. S; `opensh-ui`.
- **Data checker** (`game/data-checker.md`): map symbol and menu item references are not
  checked, nor crew animations against the figure models. S–M; `opensh-inspect`.
- **Mod options page** (`game/front-end.md`, "Mod options"): each inspection reads the base
  data roots again (0.1–0.2 s on stock in a debug build); a base VFS kept while the page is
  open would make it instant. S; `opensh`, `opensh-app`.
- **Watch view**: `Watch_view` shows the bridge (its page id is the conning deck's); the
  WATCH title (3725) and camera dummy are not read. S; `opensh-present`, `opensh`. Open.

## Out of scope until asked for
The mission editor and video playback (intro, tutorials, the start-up logo
screen), kept possible (`instructions/code-conventions.md`, `roadmap.md`).
Not planned for now (`roadmap.md`): co-op crew stations and a co-op career, map aids (map
notes, a bearing log, a plotting assistant), input and visual accessibility beyond the
interface scale (hold or toggle, per-view sensitivity, colour-safe contacts), the academy's
teaching overlays.

## OAE (on top of the shared gaps)
- Career: Far East (Monsun) relies on the data only.
- Interface: the victory pennants fly only on the patrol's own kills
  (`rendering/moving-parts.md`, "Pennants").
- Interface and content: the optional mods are on the "Mod options" page like GWX's, with
  no folders in our data set; the launcher's (Commander tool) settings such as seasonal
  waves are not offered.

## GWX (on top of the shared gaps)
- Partial: the push of near depth charges has a guessed size (no number in the pack's
  data).
- Interface and content: the optional mods have OpenSH's "Mod options" page
  (`game/front-end.md`) but no data of their own in our data set (no mod folders, no
  selector data): the catalogue comes from the profile, the folders from the player's
  install; the launcher's other settings (Commander tool) are not offered.

## Open questions
Gathered from the open items above; to be checked in play, then settled here.
- Career: the barracks at the other starts, the dockyard's other tabs, the awards mode, the
  personnel files; how emblems show.
- Campaign world: air traffic, contact reports, resupply and other boats in play.
- Navigation map: (the patrol area is intentionally not drawn); warship and stale contacts; whether finishing a plot with a
  point other than the boat selected starts following.
- Damage: hits and time to sink per class; a ship's slow sinking; a depth-charge leak timed;
  the same hit on the boat with "Realistic vulnerability" on and off (OpenSH: × 1.5 only with
  the extra `realistic_damage_factors`, a guess; in Faithful the switch changes no damage);
  whether one room's crew repairs two damaged items together or one after the other.
- Handling and sensors: the `open-values.md` priority A list.
- Air attacks: how many passes an aircraft's stick of depth charges needs to sink a stopped,
  surfaced boat in stock (OpenSH: often one; the data's air charge, 10 m ± 5, against the
  shock damage fitted to the escorts' charges, `simulation/aircraft.md`).
- Radar and decoys: whether escorts and aircraft home on the boat's radar, from how far and
  after how long; whether any message tells the player; how long an escort follows a Bold
  before it sees through it (no set's data has an AI warning receiver or a decoy rule).
- HUD: the help page: how a run of TABs in a help line is spaced; whether keys work behind
  it (expected, not tested).
- Credits: what the list holds (the data's `credits.crd` cannot be read).
- Sound: music situation choice and order; the voice variants.
- The moon at night: the moon is a picture that lights nothing in stock and GWX and fades in
  once the sun is more than about 10° below the horizon (the picture is drawn from the data's phase atlas, `rendering/sky.md`); the
  run at 15 January 1941, 22:00 shows no moonlit scene, which agrees; whether the
  moon picture itself shows at that hour from the bridge is open (to check in play).
  OAE's own moonlight: how it looks is open.
- The WATCH view (3725): whether its own title and camera dummy change what the bridge view shows.
- Weather (`open-values.md`, all ours): the fog is uniform and follows the sky, and there are no fronts or patches
  (to check in play); whether a ship is sighted farther against the afterglow after sunset or in the moon's path
  on the sea than on the dark side; whether air patrols still come in a storm, in heavy rain
  or under a low deck; when the radar screen fills with sea or rain clutter and whether a
  periscope or snorkel is lost in it.
