# Career folder — the original's careers in the player's documents

| | |
|-|-|
| **Status** | Likely (one career read; most values zero) |
| **Provenance** | Byte inspection of one career folder of the original stock game, written by the observer's own play (a career started in March 1941, its first patrol saved at sea and not finished), read 2026-12-15; compared with the data's crew rosters `data/Cfg/crew_config_VII_2.cfg` and with `Flotilla.cfg` / `Basic.cfg` of `assets/stock`. No program code. |
| **Files** | The original's user-data folder in the player's documents (one per data set: the stock game's and each mod pack's have their own), `data/cfg/Careers/<captain>/`; an empty `Player` folder beside it. |
| **OpenSH parser** | `opensh_campaign::import` (`documentation/campaign/career-import.md`). |

## Layout

All text files are the shared INI dialect (`cfg.md`), CRLF, numbers as `%f` floats where
fractional (`1500.000000`), flags as `Yes`/`No` or `true`/`false`.

### `Careers_<n>.cfg` (n = 0)
- `[INIT]`: `Careers=0`, `Size=75` (meaning open).
- `[CAREER 000]`: `CareerNumber`; career totals `Patrols`, `TonnageSunk`,
  `MerchantTotalTonnage`, `WarshipsTotalTonnage`, `ShipsSunkNb`, counts by class
  (`PatrolCraftSunk` … `AuxiliaryCruiserSunk`), `PlanesDownNb`; `PlayerName`;
  `PlayerRank` (10 for a new captain: not the `[PLAYER_RENOWN]` level, meaning open);
  `StartYear/Month/Day`, `CrtYear/Month/Day` (all 0 before the first patrol ends);
  `CrtFlotilla` (-1 then), `CrtBase` (a base name string, `751` = the base `751;Brest` of
  `Flotilla.cfg`), `CrtPort`, `PortName`, `DeparturePointLong/Lat/Heading` (mission metres,
  the base's departure point in `Flotilla.cfg`); the flotilla history `NbFlot`,
  `Flotilla<k>` (an index into `Flotilla.cfg`'s flotillas: 0 = the first, string 902),
  `NbPatrolsInFlotilla<k>`, `StartYear/Month/DayInFlotilla<k>`; `E01`, `E02`; `OffDead`,
  `PODead`, `SeamenDead`; `SubType`, `SubVersion` (-1 then; elsewhere the `[SUBMARINE<n>]`
  type and version as in `Flotilla.cfg`).
- The fit, with the keys of `Basic.cfg` `[SUBMARINE_AMMO<n>]` without the year digit:
  `Z01` (a `[CONING_TYPE]` index), `M01`, `A01`, `A02`, `S01..S03` (`[AMMO_TYPE]` indices;
  `-100` = no gun), `<slot>Upg` (`BatteriesUpg=1265`, `HydrophoneUpg=1270`: the item's
  menu string as in `[SUBMARINE_AMMO]`; -1 = none), `ALB`, `TAR`.
- The torpedo load: counts `ForeTubes`, `AftTubes`, `ForeResIntern`, `ForeResExtern`,
  `ForeResExtra`, `AftResIntern`, `AftResExtern` and the places `ForeTube<i>`,
  `AftTubes<i>` (with the `s`), `ForeResIntern<i>` … (a `[TORPEDO_TYPE]` index each). A 1941
  VIIC: 4 + 1 tubes, 4 + 2 + 1 internal, 1 + 1 external = 14.
- `Renown` (1500 for a 1941 start of the 1st Flotilla: the entry's 500 plus, likely, the
  academy bonus 1000), `Finished`, `WarOver` (`false`), `Experience` (500), `Medal0..9`
  (-1 = none), and the boat's systems by name (`AttackPeriscope` … `Hydrophones_Receivers`,
  0.0: damage, likely).

### `Patrols_<n>.cfg`
- `[INIT]`: `Patrols=0` (with one patrol section), `Size=75`.
- `[PATROL 000]` per patrol, numbered from 0: `PatrolNumber`, `Start…` and `End…`
  `Year/Month/Day/Hour/Min` (End 0 while the patrol is not finished), `Real…` (the
  computer's clock when it started), `StartLocation`/`EndLocation` (base name strings),
  `SubType`, `SubVersion`, `SubName` (`U-554`), `PatrolArea` (the grid, `AM78`), tonnage and
  counts sunk by kind and class (`MerchantShipsSunkNb`, `WarShipsSunkNb`, `…SunkNb`,
  `SupplyShipNb`, …), planes downed by kind, `CompletedPatrol`,
  `PatrolGridObjCompleted`, `ReachGridObjCompleted` (`Yes`/`No`), crew lost and wounded by
  group, medals given by kind (`NbMedalsWounded` … `NbMedals2ndCross`), `PromotionsNb`,
  `AssignQual`, `Flotilla` (the flotilla's name string, 902), `NbDaysInBase` (28, the
  data's), `HullIntegrity` (percent), `DeltaRenown` (1500 on the open patrol, the current
  renown: meaning open), `NbSaves`, `ChangedRank`.

### `Crew_Career_<nn>.cfg` (nn = 00)
The crew roster form of the data (`cfg.md`, `crew_config_*`; 121 `[CREW_MEMBER_n]`
sections for a VII): byte for byte the data's tier-2 VII roster of the start except
`Experience` written as a float, `WasWounded=No` added, the `MedalsCant<k>` keys left out,
and `Prom`, `Medal0..8`, `Qual0..8` (`No`) added (pending promotion, medals and
qualifications, likely). The patrol save's copy (below) has the men's fatigue.

### The patrol save sub-folder (`0/`)
A patrol saved at sea: `crew_config_<save>.cfg` (the crew file's form), `<save>.clg`
(captain's log: `[Log Entry k]` `Type`, `EntryText` with `|` line breaks, `Date`
`yyyymmdd`, `Time` `hmm`, `Categ`), `<save>.crp` (the same form: the orders given),
`<save>.psc` (`[PLAYER_SUBMARINE]`: class, unit name, the fitted models, the date and the
patrol grid), `<save>.map` (map marks), and binary `.isf`, `.sav`, `.rsf`, `.rmr`, `.rms`
(not analysed).

## Stock vs OAE vs GWX
Only a stock career was available; the packs' user-data folders held no career.

## Open questions
- `PlayerRank`, `Experience`, `DeltaRenown`, `[INIT] Size`; whether `Crt…` is the next
  departure or the day in base; the index order of `Medal<k>` and the crew's
  `MedalsInx<k>` (all -1 here).
- The files after a finished patrol (the career's totals and `Crt…` filled).
