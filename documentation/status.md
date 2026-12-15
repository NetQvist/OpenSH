# Status

Details live in the linked docs; this page is the overview.

## Done

### Repository and tooling
- Instructions, docs/notes structure, GPL-3.0-or-later licence, decision records 0001-0018.
- Forbidden-name checker, run by hand before commits (no hosted CI). The guard hook and git
  hooks were removed (ADR 0022); the rules stay.
- Research data (stock, OAE, GWX) and black-box observation of the original install
  (`notes/observed/`, reviewed gameplay videos: ADR 0017); history notes (`notes/history/`).

### Data formats
- Every format of stock/OAE/GWX documented from the bytes (`notes/formats/`) and parsed by
  `opensh-vfs`, `opensh-formats` (INI dialect, TGA, container, scene records, controllers
  12328/12328 strict, fonts, BFD, sound table) and `opensh-inspect`.
- `opensh-assets`: all 64 stock ship/submarine units build (meshes, materials, `.eqp`
  mounting, paint schemes), node animation clips (`rendering/animation.md`), interiors.

### World and terrain
- ADR 0014 coordinates; terrain database, coastlines, sea regions (`world.md`); astronomy
  (`astronomy.md`); wave model (`ocean.md`). Land, coasts and harbours are in the game.

### Rendering (`rendering/README.md`)
- wgpu/Vulkan HDR forward renderer with a frame graph, cascaded shadows, physical sky,
  bloom, auto-exposure; ocean surface with glint, whitecaps and foam; underwater view.
- Weather and night sky (fog, clouds, rain, wind spray); the weather changes over missions and
  patrols (bounded rates, the sea following the wind, the packs' fog and storm limits, the
  navigator's reports); budgeted scene upload.
- Effects: wakes and propeller wash, torpedo tracks, explosions, smoke, fire and burning oil,
  gunfire and air combat, debris, sinking ships and aircraft.

### Simulation (`simulation/README.md`, ADR 0016)
- 20 Hz deterministic core: physics (telegraph, steering, diving, battery, snorkel, wave
  motion, per-type stability and heel), collisions and ramming, AI helmsmen with collision
  avoidance, add/remove unit groups at run time.
- Weapons: torpedoes (gyro, depth, duds, salvos, FaT/LuT patterns, acoustic homing), TDC
  with contact lock and firing solution, boat guns, ship guns, flak.
- Damage: compartment flooding, ship flooding by head/cargo/bulkheads, loss modes, crush
  depth, fires and cargo explosions, burning oil, sinking motion; the "Realistic
  vulnerability" switch; repairs only where men are (long-lasting damage in empty places);
  the tower, deck casing and flak as damage zones of their own; gun crews start below.
- Sensors: visual, hydrophone, sonar; the boat's radar, radar warning receivers and sonar
  decoys (by data, date and fit); escorts with depth-charge patterns; aircraft
  (patrols, radar, bombs, guns, torpedoes, air groups flying together); crew (rosters, efficiency, fatigue, orders).
- Every unit class and single mission of the three data sets loads, AI units fitted for
  their mission's `CfgDate`; scripted attacks sink the merchant on real data.
- Hazards: the data's minefields (contact mines) and anti-submarine nets act on the boat in
  missions and campaign patrols, drawn from the data's models; sunk ships put out drifting
  lifeboats and men in the water in OAE and GWX (no models in stock), taken aboard by
  passing ships of their side and counted per ship; crew reports.

### Campaign (`campaign/README.md`)
- `opensh-campaign` places traffic in time and space; convoy patrols and air patrols;
  mission loadouts; the living world in a patrol: air sessions flown (sent where the
  player's radio messages came from: direction finding), shore batteries, flak
  firing (`opensh-sim` `land`), ships' and shore searchlights sweeping on a boat spotted at
  night (`searchlight`), contact reports by HQ and shadowing boats,
  intercept orders with wolfpacks, docking at U-tankers, supply ships and ports.

### UI, front end and game (`ui/README.md`, `game/README.md`)
- `opensh-ui` draws the original 2D screens from the layout file; the original HUD and
  every station page bound to game state; slide-out panels; recognition book.
- `opensh` starts in the original main menu: loading screen, in-game menu, settings file,
  naval academy with exam scoring and the certificate (bonus renown at career start),
  museum with the units' models and texts, career start; mission objectives, triggers and
  events evaluated with win, loss and the debriefing; free camera on F12; periscope, UZO, binoculars, TDC and
  maps; crew screen; playable escorts.

### Audio (`audio.md`, ADR 0018)
- Sound table, own mixer, 3D sound, underwater/inside-hull filters, music playlists with
  streaming and MP3, hull creaks; sound and music in the game.

## In progress (uncommitted work in the tree)
- Player profiles and career persistence; U-boat interior assets and station views.
- Speech and voice (a speaker module replaces the old voice code).
- Damage: equipment failures and repair; torpedo reliability; wake model; crew orders.
- TDC notepad tools and attack-map plot.
- Game wiring: interiors on F2/Shift+F2/F9, the attack plot, pattern dials and damage page in
  the HUD, the new crew reports and voice lines, star shells and hedgehogs, AI torpedo
  evasion, `--mod`/`--profile` with the data's compression limits and optics.
- The crew aboard (`rendering/animation.md` "Crew figures", `ui/hud/crew-and-damage.md`): the figures react
  to alarms, charges (submerged and surfaced), hits and misses of the boat's torpedoes and
  the player's eye on them; faces show fatigue and low morale; officers' mouths follow
  their lines, and the equipment, flooding and rough-sea reports now speak; men are dragged
  between compartments on the crew page, the dead stay marked until buried (a click on one asks "Bury dead crew?"); a double click on the bridge, deck casing or flak title mans it from the quarters,
  the title lights under the pointer and the panel shows its description; the bridge
  officer's bonus counts at the guns (officer + one man work the deck gun); officers moved
  off their posts (the radioman and sound man included) grey out their portraits and their
  extra orders are refused with each post's own line (speed, heading and depth still
  work), as are fire orders to uncrewed guns; orders check what they need (recharge and
  snorkel depth, the radio's depth, the sonar, radar and guns fitted, rounds, silent
  running's Ahead Slow and stopped reloads).
- Mod-pack behaviour (ADR 0020 documents): surveys `notes/content/mods/oae-behaviour.md` and
  `notes/content/mods/gwx-behaviour.md`; simulation tuning per data set (`opensh_sim::tuning`, profile keys in
  ADR 0019): attention caps, depth-charge disturbance (OAE from its data), equipment repair
  ×60 (OAE, GWX), OAE torpedo failure periods and wave-depth failures, storm reload stop,
  OAE deaf hydrophone on the snorkel. Larger pack features (air model, officers' range
  rounding, weather limits, keys from the command files, ...) are listed there as follow-ups.

- Patrol saves (`saves.md`): the whole simulation saved field by field per subsystem
  (`opensh_save::Persist`), restored into the rebuilt scenario and run on identically; the
  pause page (Save, Save and exit), SAVED MISSIONS, quick save/load (Shift+F5/F9), saving
  refused in danger; career patrols, the message log and the attack notepad are saved too.

## Next up
- Career between patrols (`campaign/careers.md` "Between patrols"): the U-boat page buys boats,
  towers, guns, torpedoes and systems for renown by date, boat and flotilla; the fit goes
  on the next patrol's boat (snorkel, sonar, radar, warning receiver, decoys) and the
  torpedo load into its tubes; the barracks enlist, dismiss, promote and decorate the
  career's men, who sail as the boat's crew and come back wounded or rested; awards, aces,
  transfer and the captain's log pages; all in the career save. Left: see `missing.md`.
- Open items in the docs: input switch manual mode,
  response-weighted wave sampling, vertex morphs; the crew's walking and eyes.
- Physics pass from `physics-review-*.md` (remaining ranked items).
- Observe the original for the constants in `open-values.md` (top priority first).
- Later phases (`roadmap.md`): video playback, multiplayer, mission editor.
