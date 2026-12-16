# Status

Where the project stands. Details live in the linked docs; this page is the overview.
The ranked work list is `missing.md`; our own constants waiting for observation are
`open-values.md`; the phases are `roadmap.md`.

## Where we are

The game is feature complete in breadth: everything the original does except video playback
and the mission editor, which stay out of scope until asked for and are kept possible
(`roadmap.md`). Multiplayer is built: co-operative battles over direct TCP connections,
host-led lockstep on orders (`game/multiplayer.md`; its gaps in `missing.md`). Every unit class, single mission and campaign layer of the three
data sets (stock, OAE, GWX) loads and runs. Work now fills the gaps in `missing.md`, tunes
the look and the feel against the observations, and keeps the simulation fast
(`simulation/performance.md` "Performance").

Decision records: `decisions/README.md` (0001 onwards).

## What exists

### Repository and tooling
- Instructions, docs/notes structure, GPL-3.0-or-later licence, decision records.
- Forbidden-name checker run by hand before commits (no hosted CI, no hooks: ADR 0022);
  `tools/doc_check.py` for the documentation's own consistency; `tools/test.py` for the test
  tiers (`building.md`).
- Research data (stock, OAE, GWX), black-box observation of the original install
  (`notes/observed/`), history notes (`notes/history/`).

### Data formats
- Every format of the three sets documented from the bytes (`notes/formats/`) and parsed by
  `opensh-vfs`, `opensh-formats` and `opensh-inspect`.
- `opensh-assets`: all stock ship and submarine units build (meshes, materials, `.eqp`
  mounting, paint schemes), node animation clips, interiors, crew figures, surfaces.

### World and terrain
- Coordinates (ADR 0014), terrain database, coastlines, sea regions, harbours (`world.md`);
  astronomy (`astronomy.md`); wave model (`ocean.md`).

### Rendering (`rendering/README.md`)
- wgpu/Vulkan HDR forward renderer with a frame graph, cascaded shadows, physical sky, bloom,
  auto-exposure, temporal anti-aliasing; ocean with glint, whitecaps and foam; the underwater
  view; the data's clouds, fog, rain and wind spray; the weather changing over a patrol.
- Effects from the data: wakes and propeller wash, torpedo tracks and bubbles, explosions,
  smoke, fire and burning oil, gunfire and air combat, debris, sinking ships and aircraft,
  hull damage marks.

### Simulation (`simulation/README.md`, ADR 0016)
- 20 Hz deterministic core: physics, collisions and ramming, AI helmsmen, units added and
  removed at run time, detail levels so that far and idle units cost next to nothing.
- Weapons (torpedoes with all firing modes, TDC, boat and ship guns, flak), damage (flooding,
  fires, loss modes, crush depth, repairs where men are), sensors (visual, hydrophone, sonar,
  radar, warning receivers, decoys), escorts, aircraft, crew (rosters, fatigue, orders),
  hazards (mines, nets, survivors), supplies (oxygen, fuel, food, torpedoes).
- Per-data-set tuning from the mod packs' data and patch settings (ADR 0019, 0020, 0024):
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
- `opensh-ui` draws the original 2D screens from the layout file; the original HUD and every
  station page are bound to game state; recognition book; help pages from the data.
- `opensh` starts in the original main menu: loading screen, in-game menu, settings, naval
  academy with exam scoring, museum, career start, mission objectives, triggers and events
  with the debriefing, free camera, periscope, UZO, binoculars, TDC, navigation and attack
  maps, crew screen and walk-around rooms, playable escorts, the console.
- Saves (`saves.md`): patrol saves restore the whole simulation field by field; quick save and
  load; career saves.

### Audio (`audio.md`, ADR 0018, 0023)
- Sound table, own mixer, 3D sound, underwater and inside-hull filters, music playlists with
  streaming and MP3, hull creaks, the crew's speech.

## Not done

- The ranked work list, with sizes and the crates each item touches: `missing.md`
  (actionable items first, then items blocked on an observation of the original, with the
  open questions at the end).
- Constants that only an observation can settle: `open-values.md`, priority A first.
- Later phases, designed for but not built: video playback, mission editor (`roadmap.md`).
- Mod-pack behaviour not yet followed: the surveys `notes/content/mods/oae-behaviour.md` and
  `notes/content/mods/gwx-behaviour.md` list the follow-ups.
- OAE and GWX gaps (their launcher's other settings, optional mod folders): `missing.md`.
