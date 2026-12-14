# Game: open points

## Open points

- Enemy pings: the sim emits `Pinged` at most every 180 s per boat (a report, not each
  ping), so the ping sound plays only that often; each ping needs a per-ping event (sim).
- Offline mixes with music are not sample-exact (stream pumps run on threads); a
  synchronous pump for the offline backend would fix it (audio).
- Music: Joy (back in port) and how the original picks situations.
- Front end: the boat's configuration year is not applied (the simulation fits the boat
  for the mission year); vertical sync, particle density, event camera and texture
  quality are stored but not applied; no resolution choice (the window size); the voice
  and keyboard languages are stored only; texts already on screen change language when
  their page is entered again; the in-game menu is the main menu, whose OPTIONS opens the
  layout's `Page Ingame Options` dialog while a mission runs, as the original does ("Reset default action" wired, the multiplayer group hidden). OpenSH
  adds one button the layout lacks there, "Options" (string 1928, a copy of the reset
  button placed to its right, item id 0x3D010002), opening the full settings; opened
  mid-mission they grey out (disabled, still shown) what cannot change before a restart
  or a renderer reset: the text language (the HUD's texts load at the mission's start),
  Synchronized and Texture Quality High; voice and keyboard language, sound, event
  camera, full screen and particle density stay live; no start-up
  logo screen (`Intro.tga`) and no intro video; multiplayer and saved missions are
  stubs; the museum's scene has no smoke, wakes or crew; career: the barracks' compartment pictures and awards mode, the personnel files'
  layout (`missing.md`); the
  base/flotilla markers on the new-career chart hidden (the chart's projection is not
  known); the departure hour is ours (08:00); the office's hotspot labels (tooltips) are
  not drawn; a new career is saved only when its first patrol starts; saves
  hold only the start of a patrol (no mid-patrol save); academy: no tutorial video, the
  which middle level starts Average is ours; loading pictures of the mod packs are drawn by the stock
  frame position.
- Interiors: no crew figures, the hydrophone's turning buttons do nothing (no hydrophone the player turns), the 3D objects' tooltips show in the HUD's strip (*ours*), no free cameras inside, no
  flicker on damage; the planes' angles read 0 (fuel, air and the CO2 dial show the simulation's
  supplies, the air dial full at the larger end of its own `RealVal` range); the telegraph step order (stop 5, ahead 6-10, astern
  2-4) and the shaft rpm (470 at flank) are guesses; the conning tower is only the fall
  back of Shift+F2.
- Campaign: no air traffic or land units; streaming leaves are judged by the campaign's
  dead reckoning, not by where the sim moved the group; sunk groups' wrecks are removed
  when the group leaves.
- Models load on the main thread (at start one per loading-screen frame; a model that
  first appears in play stalls a frame); move to a loader thread when missions have many
  classes.
- Sea: `set_ocean` re-uploads the grids every frame (≈ 1.9 ms on the render thread) even
  when only the origin moved; an origin-only update or GPU mips would remove most of it.
  No hull masking, no roll from the waves, no underwater view; the weather does
  not change during a mission.
- Propellers turn at the simulation's shaft rpm (throttle × the data's `eng_rpm`); rpm
  per knot of flank speed (28 boats, 8 ships) only where the data has no `eng_rpm`, and
  one rate for all of a unit's shafts. Smoke does not follow the engine state, only speed.
- Sonar ping is sent without knowing whether the boat has active sonar (no field in
  `PlayerView`); the simulation decides.
- Sound: no sound station, so the `_hyd` hydrophone versions are not used; the escort's
  pings are heard only when the simulation reports "pinging us" (every 180 s), not each
  ping; no periscope/bridge up-down sounds (the table has none outside the 2D menu
  sounds); the crew configs' voice index per officer is not read (the cast stays
  `VoiceCast::default`); the original's mood
  selection, mix levels and attention rules for sound are not known; sound positions use
  the unit's reference point, not the `SoundSource` node; the `.dsd` reader lives in the game crate (move to `opensh-assets`
  when a second crate needs it).
- `world::HullShape` (model bounds, funnels, eye mounts) overlaps the viewer's `hull.rs`;
  candidate for a shared helper in `opensh-app`.
- Combat effects: the gun sprites (`EffectSprite::Spray`, `Glow`) are not set by the game
  (their loader is in the viewer's `gunfire.rs`; move it to `opensh-app` and call it once
  like the sinking sprites), so the renderer's procedural sprites show. Shell calibres
  come from gun names; the store sizes, the sinking hull's freeboard (6 % of the length)
  and the aircraft propeller speed are guesses.
- The `air` scenario's aircraft reports "engaging us" before the watch has sighted it
  (the simulation's attack decision comes from its radar); one pass sinks the stopped
  boat in stock.
