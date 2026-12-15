# Game rules and tuning tables (overview and index)

| | |
|-|-|
| **Status** | Confirmed for table contents; Likely for most semantics; see each note |
| **Provenance** | All global tuning/rule cfg files of `assets/{stock,oae,gwx}/data` (`Cfg/`, `Zones.cfg`, `Env/Env.cfg`) parsed and cross-checked against each other, `Menu/en_menu.txt`, `Roster/English.cfg`, the `.mis` files, `notes/manual/` and `notes/observed/` (the observer's screenshots of the original, 2026-12-11). No outside documentation. |
| **Files** | see the index |

## Index

| Note | Covers |
|------|--------|
| `sim.md` | `Sim.cfg`, `Contacts.cfg`, `CrewAI.cfg`, `AirStrike.cfg`, effects/camera/label cfgs |
| `sensors.md` | `Sensors.cfg` (6 sensor families x 12 coefficients) |
| `realism.md` | `GameplaySettings.cfg`: 4 presets, 17 options, realism percentages |
| `career.md` | `Basic.cfg` part 1: renown, ranks, medals, time, Naval Academy; `medals.cfg`, `Main.cfg`, `progress.cfg` |
| `crew.md` | crew ranks, morale/fatigue, compartment efficiency intervals, `crew_config_*` |
| `boats.md` | boat types/versions, default loadouts, prices, torpedoes, conning towers, guns, equipment upgrades |
| `flotillas.md` | `Flotilla.cfg`: flotillas, bases, start boats, patrol grid pools, torpedo supply |
| `damage-zones.md` | `Zones.cfg` |
| `commands.md` | `Commands_*.cfg` key bindings |
| `misc.md` | voice messages, ace scoreboard, localisation, environment sea types, OAE tuning file |

## Headline findings
- Realism 29 % in the UI (observed in the observer's screenshots of the original (2026-12-11, `notes/observed/career/career-menus.md`) is exactly the "Normal" preset; weights of the 17 options sum to 100.
- `Basic.cfg` zone-id to slot-index lines tie boat equipment to `Zones.cfg`; string ids 1260-1305 are
  equipment names in `en_menu.txt`; `Category` strings equal the 2D damage-screen compartment names.
- Conning tower IIA/1, starting renown 500, departure point observed in the observer's screenshots of the original (2026-12-11, `notes/observed/career/career-menus.md`, `notes/observed/ui/loading-screens.md`) (8 deg 09' E, 53 deg 33' N, heading 66) and
  the first patrol grid AN47 are all reproduced by the data.
- The manual's flotilla x year start-boat table disagrees with the stock data in nine cells
  (`flotillas.md`); the manual's "6-9 = back slow/1/3/standard/emergency" is wrong, the data and
  overlay say slow/standard/full/emergency.
- `UnitType` names (`Roster/English.cfg`): warships 0 patrol craft, 1 corvette, 2 frigate, 3 destroyer
  escort, 4 destroyer, 5 minesweeper, 6 light cruiser, 7 heavy cruiser, 8 escort carrier, 9 fleet carrier,
  10 battlecruiser, 11 battleship, 12 minelayer, 13 auxiliary cruiser, 14 drifting mine, 16 iceberg
  (GWX only; 15 unnamed); merchants 100 replenishment, 101 tanker, 102 cargo, 103 troop transport, 104
  coastal vessel, 105 environmental; 200 submarine, 201 replenishment sub, 202 missile sub, 203 environmental;
  300 fighter .. 306 environmental; land 400 vehicle, 401 tank, 402 APC, 403 artillery, 404 anti-aircraft,
  405 missile, 406 airbase, 407 naval base, 408 environmental; 500 mine, 501 anti-sub net.

## Resolutions for open questions of `notes/formats/mis/README.md` (notes/formats/mis/README.md not edited)

| Question | Finding | Confidence |
|----------|---------|-----------|
| `SeaType` 0 / 80 / 150 | key into the colour palettes of `Env/Env.cfg` (`EnvColors`, `SkyColors`): 0 Atlantic, 80 Mediterranean, 150 Arctic. Geography agrees: all 19 type-80 missions start at lat 32-39 N, lon -5..32 E; 32 of 36 type-150 missions start north of 62 N (4 outliers near 36-38 N); type 0 is the default (238) | Confirmed (names + geography) |
| `CargoExt` | 0-based index into the entries of `Sea/CargoDef.cfg` (`[CargoEntry 1..N]`, N = 9 / 33 / 23 stock/OAE/GWX): max value seen 7 / 32 / 22, always below N; -1 = none. Read 0-based, the entry's `CargoType` agrees with the unit's `CargoInt` for 93 / 84 / 82 % of the units (1-based: 74 / 20 / 21 %); the deck cargo a ship shows ([../units/deck-cargo.md](../units/deck-cargo.md)) | Likely (range in all sets; agreement with `CargoInt`) |
| `CargoInt` | hold cargo kind equal to CargoDef `CargoType`: 0 freight, 1 ammo, 2 oil; tanker-like classes carry 2 (e.g. 2 only on tanker classes), landing-ship classes 1; zones with `CargoType=Custom` take this value | Likely |
| `ObjType` 3 | not resolved: stock 4, OAE 2, GWX 24 objectives, all kinds 0 or 2, mean renown 117 against 315 for types 0/1; appears in the stock "Happy Times"-style mission; probably another visibility/priority class | Unknown |
| `TonnageType` 0/1/2 | most likely 0 Any, 1 Merchant, 2 Warship: tonnage needed <= enemy-side merchant displacement in 64/72 type-1 objectives and 41/45 type-0, but <= warship displacement in 12/17 type-2; type 0 always satisfiable by merchants+warships | Likely (statistical) |
| `Trigger.Time` unit | values -5..150 (mostly 0-10, one 45/150); with messages at 1 and 150 it reads as minutes since mission start; no hour/day scale fits | Likely (weak) |
| `Radius` (waypoint) | metres (0..500); manual: radius 0 treated as 15 m | Likely |
| `Radius` (MapZone 0.75..80), group `RandStartRadius` 0..20 | kilometres (sub-metre radii would be meaningless; the sea scale is in 120 km per degree) | Likely |
| `Spacing` 300..2000 | metres between convoy columns (the magnitudes are only sensible in metres) | Likely |
| `Density` 0..200 | mines per unit area; unit not determined | Unknown |
| `CrewRating` 0..4 | the five `AirStrike.cfg` airbase ratings Poor, Novice, Competent, Veteran, Elite | Likely |

## Open questions
Collected in each note; the main ones: compartment index naming (`crew.md`), meaning of several
`[RENOWN]`/`[TIME]` constants (`career.md`), flotilla grid pool selection and torpedo supply
(`flotillas.md`), formulas for sensor and damage resolution.
