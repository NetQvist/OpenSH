# Status

Where the project stands. Details live in the linked docs; this page is the overview.
The ranked work list is `missing.md`; our own constants waiting for a playtest are
`open-values.md`; the phases are `roadmap.md`.

## Where we are

The game is feature complete in breadth: everything except video playback
and the mission editor, which stay out of scope until asked for and are kept possible
(`roadmap.md`). Multiplayer is built: co-operative battles over direct TCP connections,
host-led lockstep on orders (`game/multiplayer.md`). Every unit class, single mission and campaign layer of the three
data sets (stock, OAE, GWX) loads and runs. Work now fills the gaps in `missing.md`, tunes
the look and the feel in playtests, and keeps the simulation fast
(`simulation/performance.md` "Performance").

## What exists

### Repository and tooling
- Instructions, docs/notes structure, GPL-3.0-or-later licence.
- Forbidden-name checker run by hand before commits (no hosted CI, no hooks);
  `tools/doc_check.py` for the documentation's own consistency; `tools/test.py` for the test
  tiers (`building.md`).
- The data checker for every set and for mods (`opensh-inspect check`,
  `game/data-checker.md`).
- Every fault OpenSH fixes, with the test that holds it (`game/fixes.md`).
- Long-patrol soaks in every set and start year against a bound on the heap's growth (1 MB
  a simulated day, `simulation/performance-long-patrols.md`): 16-day open-sea runs hold it
  (stock +0.44, OAE +0.36 MB a day); career runs of 2 to 5 days show the heap following the
  traffic; the 60-day runs have not run yet.
- Research data (stock, OAE, GWX).

### Data formats
- Every format of the three sets parsed by
  `opensh-vfs`, `opensh-formats` and `opensh-inspect`.
- `opensh-assets`: all stock ship and submarine units build (meshes, materials, `.eqp`
  mounting, paint schemes), node animation clips, interiors, crew figures, surfaces.

### World and terrain
- Coordinates, terrain database, coastlines, sea regions, harbours (`world.md`);
  astronomy (`astronomy.md`); wave model (`ocean.md`).

### Rendering (`rendering/README.md`)
- wgpu/Vulkan HDR forward renderer with a frame graph, cascaded shadows, physical sky, bloom,
  auto-exposure, temporal anti-aliasing; ocean with glint, whitecaps and foam; the underwater
  view; the data's clouds, fog, rain and wind spray; the weather changing over a patrol.
- Effects from the data: wakes and propeller wash, torpedo tracks and bubbles, explosions,
  smoke, fire and burning oil, gunfire and air combat, debris, sinking ships and aircraft,
  hull damage marks.

### Simulation (`simulation/README.md`)
- 20 Hz deterministic core: physics, collisions and ramming, AI helmsmen, units added and
  removed at run time, detail levels so that far and idle units cost next to nothing.
- Weapons (torpedoes with all firing modes, TDC, boat and ship guns, flak), damage (flooding,
  fires, loss modes, crush depth, repairs where men are), sensors (visual, hydrophone, sonar,
  radar, warning receivers, decoys), escorts, aircraft, crew (rosters, fatigue, orders),
  hazards (mines, nets, survivors), supplies (oxygen, fuel, food, torpedoes).
- Outcomes independent of time compression and frame rate (`game/threads.md`); OpenSH's own
  extras beside the packs' options (`simulation/fidelity.md`), among them a mission's weather
  as written, transit compression above the data's maximum, convoys rerouting after attacks,
  air cover growing after sightings and escort groups sharing contacts.
- Per-data-set tuning from the mod packs' data and patch settings:
  repair speed, collision damage, diesel overload, periscope blur and auto-lower, snorkel
  wind limits, night visibility and the moon's light by phase (`simulation/sensor-factors.md`),
  torpedo failure periods, storm reload depth, compression caps and attention rules
  (`simulation/attention.md`), fatigue by decorations and the idle engine room as rest
  (`simulation/crew.md`), the oxygen model (`simulation/supplies.md`), the packs' own keys
  (`game/controls.md`), officer ranges and the visibility report (`game/event-log.md`,
  `ui/hud/strip.md`).

### Campaign (`campaign/README.md`)
- Traffic placed in time and space, convoy and air patrols, loadouts, the living world in a
  patrol (air sessions, shore batteries, flak, searchlights, contact reports, intercept
  orders, resupply and docking), the career between patrols (U-boat page, barracks, awards,
  aces, transfer, captain's log).

### UI, front end and game (`ui/README.md`, `game/README.md`)
- `opensh-ui` draws the 2D screens from the layout file; the HUD and every
  station page are bound to game state; recognition book; help pages from the data.
- `opensh` starts in the main menu: loading screen, in-game menu, settings, naval
  academy with exam scoring, museum, career start, mission objectives, triggers and events
  with the debriefing, free camera, periscope, UZO, binoculars, TDC, navigation and attack
  maps, crew screen and walk-around rooms, playable escorts, the console.
- Options: interface scale (HUD, menus, the message log's text, `game/accessibility.md`); the
  Mod options page (layer order, conflicts, named mod sets) and the Advanced realism page
  (`game/front-end.md`).
- Saves (`saves.md`, `game/saving.md`): patrol saves restore the whole simulation field by
  field (never refused; a fingerprint of every data layer); career saves; rotating autosaves,
  quick save and quick load (no key until the player binds one) and ironman careers.
- Replays (`game/replays.md`): seek, "take command here" and the after-action map.
- Hot reload of changed data files while paused (debug mode, `game/debug.md`).

### Audio (`audio/README.md`)
- Sound table, own mixer, 3D sound, underwater and inside-hull filters, music playlists with
  streaming and MP3, hull creaks, the crew's speech.

## Not done

- The ranked work list, with sizes and the crates each item touches: `missing.md`
  (actionable items first, then the open items, with the
  open questions at the end).
- Constants that only a playtest can settle: `open-values.md`, priority A first.
- Later phases, designed for but not built: video playback, mission editor (`roadmap.md`).
- Not planned for now (`roadmap.md`): co-op crew stations and a co-op career, map aids (with
  the plotting assistant), more input and visual accessibility, the academy's teaching
  overlays.
- Mod-pack behaviour not yet followed: the OAE and GWX sections of `missing.md` list the follow-ups.
- OAE and GWX gaps (their launcher's other settings, optional mod folders): `missing.md`.
