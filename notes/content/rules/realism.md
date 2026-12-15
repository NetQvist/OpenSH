# Difficulty presets and realism percentage: GameplaySettings.cfg

| | |
|-|-|
| **Status** | Confirmed (preset contents, weights, and the 29 % / 100 % values observed in the observer's screenshots of the original (2026-12-11) reproduced exactly); Likely for the effect of each option |
| **Provenance** | `data/Cfg/GameplaySettings.cfg` of `assets/{stock,oae,gwx}` parsed; sums computed; compared against the observer's in-game screenshots of the original (2026-12-11) described in `notes/observed/career/career-menus.md` and `notes/observed/ui/front-end-menus.md` and the manual notes `notes/manual/game-modes-and-menus.md`, `notes/manual/torpedo-attacks.md`. |
| **Files** | `data/Cfg/GameplaySettings.cfg` (2399 bytes) in all three sets. |

## Layout

Sections: `[Easy]`, `[Normal]`, `[Hard]`, `[Realistic]` (each the same 17 boolean keys),
`[RealismPercentage]` (17 keys `<Option>RealismPercentage=<int>`), `[MiscSettings]`
(`AlwaysAutotargeting=a,b,c,d,e`, comment: "for warships, merchants, uboats, air and land
targets"; five 0/1 flags in that order). Booleans are lower-case `true`/`false`.

## The 17 options, in file order, with realism weight (stock) and preset membership

| # | Key (UI label in `notes/observed/career/career-menus.md`) | Weight % stock | Easy | Normal | Hard | Realistic | Likely effect |
|--:|--------------------------------------|---------------:|:----:|:------:|:----:|:---------:|---------------|
| 1 | `LimitedBatteries` (Limited batteries) | 5 | - | x | x | x | battery charge depletes |
| 2 | `LimitedCompressedAir` | 1 | - | - | x | x | compressed air for blowing tanks is finite (OpenSH: blowing, torpedo launches and diesel starts use HP air; `supplies.md`) |
| 3 | `LimitedO2` | 6 | - | x | x | x | crew oxygen limits submerged time (OpenSH: the air fouls submerged, stock CO2 or the packs' oxygen model) |
| 4 | `LimitedFuel` | 6 | - | - | x | x | fuel is finite (OpenSH: the diesels burn by the boat's range table) |
| 5 | `RealisticVulnerability` | 5 | - | - | x | x | damage model at full severity; string 2344 (all three sets): "Damage taken by the submarine will be more severe." (no amount in the data; OpenSH: every hit on the player's boat × 1.5, *guess*, `documentation/simulation/damage.md`) |
| 6 | `RealisticRepairTime` | 8 | - | x | x | x | repair times at historical length; the observer (2026-12-12): it halves the repair speed (OpenSH: `Tuning::realistic_repair_factor` 2) |
| 7 | `RealisticShipSinkingTime` | 2 | - | - | - | x | ships take realistic time to sink (string 2346: the sinking time "is increased"; OpenSH: ship flooding 3 times slower, *guess*, `documentation/simulation/damage.md`) |
| 8 | `ManualTargetingSystem` | 15 | - | - | x | x | the player enters every target-data value (manual: "each step manual" on the highest difficulty) |
| 9 | `NoMapUpdate` (No map contact update) | 12 | - | - | - | x | map shows no automatic contact updates |
| 10 | `RealisticSensors` | 6 | - | x | x | x | detection with weather/noise effects (`sensors.md`); OpenSH: off, the player's own sensors ignore weather, sea and own speed (`documentation/simulation/sensor-factors.md`, our reading) |
| 11 | `DudTorpedoes` | 4 | - | x | x | x | torpedoes can fail |
| 12 | `RealisticReload` | 6 | - | - | x | x | historical tube reload times (manual `notes/manual/torpedo-attacks.md`); off at 29 %, where an observed reload took about 2 min per tube, one tube at a time (`notes/observed/combat/sinking.md`); on: 6 times as long (fresh crew about 8 min per tube, a tired room about 12, badly undermanned about 24; observer, 2026-12-12, from play); each room loads one tube at a time, bow and stern rooms in parallel (observer, same date) |
| 13 | `NoEventCamera` | 3 | - | - | x | x | event camera disabled |
| 14 | `NoExternalView` | 8 | - | - | - | x | no free/external camera |
| 15 | `NoStabilizeView` | 5 | - | - | - | x | no view stabilisation |
| 16 | `NoNoiseMeter` | 2 | - | - | - | x | noise meter hidden (string 2355; OpenSH: the HUD's stealth meter hidden) |
| 17 | `NoWeaponOfficerAssist` | 6 | - | - | x | x | weapon officer does not help (string 2356: no target identification or torpedo solution by him; OpenSH: his target and solution orders refused) |

Counts: Easy 0 options (0 %), Normal 5 (29 %), Hard 12 (71 %), Realistic 17 (100 %). The 17
weights sum to exactly 100 in all three sets.

## Findings against the observations
- **Realism 29 % is the "Normal" preset.** `notes/observed/career/career-menus.md` saw the default state 5 ticks = 29 %
  (limited batteries, limited O2, realistic repair time, realistic sensors, dud torpedoes); the data
  gives exactly those five options with weights 5+6+8+6+4 = 29. Realistic = all 17 = 100 %; Easy = 0 %
  (the all-empty state with a confirmation prompt, observed in the observer's screenshots of the original (2026-12-11, `notes/observed/career/career-menus.md`). This resolves the open question of the
  weights and of the NORMAL set; **HARD** is the 12 options marked above (71 %).
- Weight per option is the percentage shown in the UI; the largest are manual targeting (15), no map
  update (12), repair time / external view (8).
- Manual (`notes/manual/game-modes-and-menus.md`): lower difficulty sends target data to the TDC automatically
  while the crosshair passes; the highest requires ticking each value. Data: `ManualTargetingSystem`
  is only in Hard and Realistic. Agrees (the manual's "Historical" naming does not appear; the data
  names the top preset Realistic).
- `AlwaysAutotargeting=0,0,0,0,0` stock: no category is auto-targeted by default.

## Stock vs OAE vs GWX
Keys identical; changes:

| Item | OAE | GWX |
|------|-----|-----|
| Preset contents | `[Realistic] NoMapUpdate=false` (16 options) | `[Hard]` gains `RealisticShipSinkingTime` (13); `[Realistic] NoMapUpdate=false`, `NoNoiseMeter=false` (15) |
| Weights (changed ones) | batteries 6, compressed air 4, O2 5, fuel 5, repair 7, sinking 3, manual targeting 10, map 10, sensors 8, dud 6, reload 5, external view 10, noise meter 0, officer assist 8 | compressed air 2, O2 5, vulnerability 6, manual targeting 10, map 5, sensors 11, dud 7, reload 7, event camera 5, external view 10, noise meter 0 |
| Resulting presets | Normal 32 %, Hard 72 %, Realistic 90 % | Normal 36 %, Hard 80 %, Realistic 95 % |
| `AlwaysAutotargeting` | `1,1,1,1,1` | unchanged |

Weights still sum to 100 in both mods; "Realistic" no longer reaches 100 % because the preset omits
an option.

## Open questions
- Exact in-game effect of each option and of `AlwaysAutotargeting` (observe).
- Whether Normal/Hard are what the UI calls the middle presets in all languages.
