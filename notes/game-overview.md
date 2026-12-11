# Game overview (product and gameplay level)

| | |
|-|-|
| **Status** | Likely (secondary sources; to be confirmed by black-box observation) |
| **Provenance** | Read 2026-12-11 under ADR 0007: the game's general encyclopedia article (Wikipedia), its Steam store page and the original publisher's product page. Only gameplay and product facts were taken; the sources were not used for formats, internals or modding. |

## Product
- Windows PC submarine simulator, released March 2005 (North America 15 March, PAL regions
  18 March). Developed and published by the original publisher.
- Interface languages listed on Steam: English and German.
- Era target hardware (store page): Windows 2000/XP, DirectX 9.0, Pentium III / Athlon
  1.4 GHz minimum (2.0 GHz recommended), 512 MB RAM, 64 MB GPU minimum (128 MB recommended):
  GeForce 3/4/FX-class (explicitly *not* GeForce 4 MX) or Radeon 8500/9000-class,
  DirectX 9 sound card, 1.5 GB disk.
  - Implication for OpenSH (inference): the GeForce 4 MX exclusion suggests the renderer
    needs programmable shaders (the MX had none); content is sized for 2005-era memory, so
    performance on modern hardware is not a concern for a first pass.

## Setting
- The player commands a German U-boat in the Battle of the Atlantic, World War II
  (campaign start dates 1939–1943 per the encyclopedia article).
- Playable boat classes (store page): Type II, VII, IX and XXI.

## Modes
- Single player: a **dynamic, non-scripted career/campaign**, and standalone
  **historically inspired single missions**.
- **Naval academy** tutorial.
- **Multiplayer**: co-op for up to eight players over LAN (store page).
- Stock data also contains a mission editor and a museum (see `data-layout.md`).

## Campaign
- Player starts as a junior lieutenant and picks a starting base and date.
- Each patrol assigns a grid square; the game generates appropriate traffic around the
  player (convoys, escorts, task forces).
- Coastal ports/harbours are modelled and can be entered (to dock or attack moored ships).
  Traffic and ports are not generated in some far regions (South America, Pacific), though
  they remain navigable.

## Crew
- Visible, interactive crew in a fully 3D control room and other interior rooms.
- Crew members have rank, experience, morale and decorations; these persist between
  patrols and evolve with patrol results.

## Simulation
- Day/night cycle, changing weather, 3D water.
- Adjustable realism settings (e.g. limited fuel, navigation/weapons assistance, allowing
  or forbidding the external camera).
- Torpedo attack: at full realism the player identifies the target (class, nationality),
  estimates speed, angle on the bow and gyro angle, and sets torpedo depth and spread.
  With manual targeting off, a weapons officer computes the solution; approach geometry
  still matters.

## Open questions for black-box observation
Sensors (sonar/radar/hydrophone) behaviour, damage model, exact list of view stations,
menu/screen resolutions, patch level of our install.
