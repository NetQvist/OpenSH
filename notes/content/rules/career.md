# Career progression constants: renown, ranks, medals, time, Naval Academy (Basic.cfg, part 1)

| | |
|-|-|
| **Status** | Confirmed for keys/values; Likely for what each constant does (key names, the file's own `;` comments, and `notes/manual/career.md`); unknown items are listed |
| **Provenance** | First sections of `data/Cfg/Basic.cfg` (`[LINE_COLORS] [DAMAGE] [RENOWN] [PLAYER_RENOWN] [MEDALS_CREW] [PROMOTIONS] [TIME] [NAVAL_ACADEMY]`) of `assets/{stock,oae,gwx}` parsed and diffed; `medals.cfg`, `Main.cfg`, `progress.cfg` read; compared with `notes/manual/career.md`, `notes/observed/career/career-menus.md`, and the unit cfg `RenownAwarded` ranges (`notes/formats/cfg.md`); the English readme at the root of the stock and OAE sets (§3.4, §5.3, §5.4) and the packs' documents (ADR 0024: `gwx/stock-1.4-readme`, `gwx/kc-manual` §8.1 and §10, `gwx/gwx3-legacy/manual` credits), read 2026-12-14. |
| **Files** | `data/Cfg/Basic.cfg` (69 KB stock; mods differ), `medals.cfg`, `Main.cfg` (OAE/GWX data; stock only as the user-folder settings file), `progress.cfg`. Rest of Basic.cfg: `crew.md` (ranks/compartments), `boats.md` (boat types and upgrades). |

All numbers are stock unless a column says otherwise. `;` comments in the file are quoted as
"file comment".

## [LINE_COLORS] and [DAMAGE]
- `[LINE_COLORS]`: `ColorSelected=0xffffffee`, `ColorNotSelectable=0x676767ee`,
  `ColorOthers=0x989898ee` (RGBA hex): list-line colours of the UI (selected white, unavailable
  dark grey, others light grey).
- `[DAMAGE]`: `OpenComp=1`, `PartiallyOpenComp=0.5`, `EnclosedComp=0.1`. Factor by compartment
  openness (Likely: how much of an explosion/shell damage reaches the crew standing there: open deck
  positions 1.0, partly open 0.5, pressure-hull compartments 0.1). See `crew.md`. OpenSH reads
  them as the casualty exposure of the men (`crew::Exposure`): the deck gun and flak crews open,
  the bridge partly open, every room in the pressure hull enclosed (twoteam/
  behaviour_spec_two_team.md 1.5 (D, A): the key names are data, which place is which is analysis).

## [RENOWN] (rewards and penalties)

| Key | Stock | OAE | GWX | Meaning (Likely) |
|-----|------:|----:|----:|------------------|
| `RenownReachGridObjCompleted` | 500 | 0 | 0 | reward for completing a "reach grid" objective (the first patrol had such an objective: observed in the observer's screenshots of the original (2026-12-11, `notes/observed/ui/stations.md`) |
| `RenownPatrolGridObjCompleted` | 200 | 0 | 0 | reward for completing a "patrol the grid" objective |
| `CompletedPatrol` | 100 | 100 | 0 | reward for finishing a patrol |
| `NEUTRAL` | -1 | -1 | -1 | multiplier on a unit's `RenownAwarded` when sinking a neutral ship |
| `ALLIED` | 1 | 1 | 1 | multiplier when sinking an enemy-side ("allied" from the German player's view) ship |
| `AXIS` | -10 | -10 | -10 | multiplier when sinking an own-side ship (heavy penalty) |
| `WrongShipSunk` | -5000 | -100 | -5000 | flat penalty for sinking a wrong target (exact trigger Unknown) |
| `FirstRankRenown` / `SecondRankRenown` | 1000 / 3500 | 0 / 0 | 100 / 350 | Unknown; named like renown tied to the first two rank steps. GWX divides both by 10, as it divides only one other renown key, the crew's per-patrol `[MEDALS_CREW] RenownStep` (500 → 50), and leaves the career totals (`RankLevel`, `MedalScore`) and `[PROMOTIONS]` unscaled that way: so they are likely compared with one patrol's renown, as the badge step is (our reading, 2026-12-14); OAE sets them to 0. What they grant is not in the data |
| `EndCampaign` | -5000 | -50000 | -5000 | renown at or below which the career ends: the manual says a negative renown "may" end the career abruptly; data gives the threshold (-5000) |

The side multipliers use the roster `Side` codes (0 neutral, 1 allied, 2 axis) and the per-class
`RenownAwarded` of the unit cfg (Sea 0-6850, Air 0-100, Submarine 0-592, Land 0-10; `notes/formats/cfg.md`), so
the renown for a kill is `RenownAwarded x multiplier` (our note, not yet verified in play).

## [PLAYER_RENOWN]

| Key | Stock | OAE | GWX | Meaning |
|-----|------:|----:|----:|---------|
| `AcademyBonus` | 1000 | 1000 | 1000 | renown bonus at career start for graduating the Naval Academy (the manual gives no amount) |
| `RankLevel0..3` | 0 / 5000 / 15000 / 25000 | 0 / 3999 / 9999 / 17999 | 0 / 1499 / 7999 / 14999 | career renown "SCORE" for each of four player rank levels |
| `MedalSettings0..2` | 0.25 / 0.5 / 1 | same | same | Unknown (three fractions, rising, the same in all sets: no change by a pack to compare) |
| `MedalScore0..6` | 3000 / 6000 / 10000 / 15000 / 20000 / 25000 / 30000 | 8000 / 15000 / 30000 / 50000 / 80000 / 100000 / 150000 | 3000 / 7000 / 15000 / 25000 / 37000 / 50000 / 80000 | score for seven player decorations; file comments name them in ascending order: 2nd class, 1st class, knight grade, oak leaves, swords, diamonds, all (top); thresholds are the career renown score |

New careers start at renown 500 (`PlayerStartRenown` in `Flotilla.cfg`; 500.00 observed in the observer's screenshots of the original (2026-12-11, `notes/observed/career/career-menus.md`); OAE/GWX
`Main.cfg [PLAYER]` state shows 500 / 1000). The starting rank "Lieutenant Jr." (observed in the observer's screenshots of the original (2026-12-11, `notes/observed/career/career-menus.md`) is rank level 0
(our note). Four rank levels match the manual's remark that the player receives ranks and medals
from combat service without giving conditions.

## [MEDALS_CREW] (decorations the player hands to crew after a patrol)

| Key | Stock | OAE | GWX | Meaning |
|-----|------:|----:|----:|---------|
| `RenownStep` | 500 | 30 | 50 | file comment "RENOWN, u-boat badge": renown earned during a patrol per badge step |
| `SunkInPatrol` | 5000 | 5000 | 60000 | comment "TONNAGE, front clasp": tonnage sunk in one patrol |
| `RenownStep2ndClass` | 20000 | same | same | comment "TONNAGE, IC 2nd" |
| `SunkInPatrol1stClass` | 30000 | same | same | comment "TONNAGE, IC 1st" |
| `SunkInPatrolGerman` | 40000 | 50000 | 60000 | comment "TONNAGE, GC" (a cross of the highest-but-one grade) |
| `SunkInPatrolKnights` | 50000 | 70000 | 70000 | comment "TONNAGE, KC" |
| `HpStep` / `HpStep1stClass` | 5 / 10 | same | same | hit points added to the decorated crewman (our note) |
| `Experience` | 1.25 | same | same | experience multiplier (Likely) |
| `DecreaseFatigueMax` / `IncreaseMoraleMin` | 0.1 / 0.1 | same | same | effect on the man's fatigue ceiling / morale floor |
| `StepForMorale` / `StepForFatigue` | 0 / 0 | same | same | unused |

Manual (`notes/manual/career.md`): after a good patrol the player may get decorations to hand out; they upgrade
the man with beneficial effects. Data agrees in kind (hit points, morale floor, fatigue ceiling,
experience); the thresholds in the manual are not given. The UI strings "Crewman must complete at
least a patrol", "Already have the medal", "Need to award %s medal first" (en_menu ids 1763-1765)
show that medals are an ordered chain.

**Wound badge** (Likely, 2026-12-14, menu strings and layout of all three sets): no
`[MEDALS_CREW]` key and no line in any cfg names it; the awards mode's seventh medal choice is
string 338 `Wound Badge` (`Page barracks` radio `0x6700_1619`, beside the seventh medal
picture `0x6700_0618`, a cell of `Menu/Data/Deco00.tga`), and two strings give its condition:
1760 `Crewman not wounded during last patrol` (a refusal) and 1766 `Was wounded on last
patrol` (the crewman file's line, item `0x6700_0630`). So it goes only to a man wounded on the
last patrol; how many a patrol earns is not in the data. The stock readme's patch notes
list "Wound badge fixed (when drag & drop)": it is handed out by dragging, as the other
medals. GWX's manual (§7.9) says a U-tanker docking "no longer resets your tonnage/renown for
medals": the medal counts run per patrol and a docking started a new count (Likely).

`medals.cfg` (stock, and every mod set): `[AWARDED_MEDAL_N]` for N = 0..19 with `Idx` and `Cantity`
(counts 1,2,0,0,20,3,2, then 2 for the rest). Twenty medal kinds exist; the file is a state dump
shipped as data (the player's decoration inventory; counts are test values, not rules).

## [PROMOTIONS]
`RenownStep0..3` = 500 / 1000 / 1500 / 2000 (OAE/GWX same): renown cost of promoting a crewman
by step (Likely; four steps). The nine crew ranks and their experience thresholds are in
`crew.md`.

## [TIME]

| Key | Stock | OAE | GWX | Meaning |
|-----|------:|----:|----:|---------|
| `TransferFlotilla` | 1 | 5 | 1 | Unknown (flag or count; the manual: a transfer may be requested at any time, approved only for a valuable commander; not known to the observer, 2026-12-14) |
| `NbDaysInBase` | 28 | 21 | 20 | the stay in base between patrols before repairs and refits (Likely, 2026-12-14: the stock readme's minimum stay is 28 days, stock's value; the packs changed this key and not the boats' `DaysSpentInBase`, and GWX's credits list a change of "the number of days in base"; the observer thinks it likely, 2026-12-14) |
| `NbPatrolsInFlotilla` | 3 | 1 | 1 | patrols in the present flotilla after which a transfer is allowed (the observer, 2026-12-14: stock uses it; `notes/observed/career/campaign-world.md`) |
| `NbMonthsInFlotilla` | 6 | 0 | 0 | months since joining the flotilla after which a transfer is allowed, whichever of the two comes first (likewise; a month about 31 days) |

**Time between patrols** (Likely, 2026-12-14). The English readme at the root of the stock
and OAE data sets (`readme EMEA EN.txt`, §3.4.4, shipped with the data; the register's
`gwx/stock-1.4-readme` is a rewrite of it) gives the conventions: a subsystem or weapon changed
or bought costs 1 to 3 days, a new boat "up to 2 months", a new conning tower 3 weeks, each
percent of hull damage repaired after a patrol 1 day, and the stay is at least 28 days "even
without damage or changes". The data agrees: the items' `DaysSpent` are 1 to 3 for systems,
2 for guns, 21 for the tower (`[Z01]`, `boats.md`), and stock's `NbDaysInBase` is 28. The
manual's "minimum two weeks" is older and loses to both. OpenSH reads it as: the stay is
`NbDaysInBase` plus a day per percent of hull lost, and every purchase adds its days (the
readme's "costs ... days" for each change; a 1-day purchase inside a fixed stay would cost
nothing). Open: whether the extras add to the base stay or only lengthen it past it (the
readme's words fit the sum better); the new boat's days: no key names them; each
`[SUBMARINEn]` block's `DaysSpentInBase` (28 in all sets) is the boat type's key left unused
by the stay (*ours*: read as the yard time of taking that type; 28 + 28 = 56 days is about
the readme's "2 months").

The same readme (§3.4.6): a patrol counts as completed only at the flotilla's base; docking
at another friendly port repairs and resupplies the boat and allows enlisting, but gives no
upgrades, no rewards (medals, promotions, qualifications) and no completed patrol. §5.3 and
§5.4.1: every neutral sunk costs renown, a friendly ship sunk "a massive renown loss" (the
data's `NEUTRAL` −1 and `AXIS` −10 multiples, and `WrongShipSunk`; whether the flat
deduction is added to the multiple is not said).

## [NAVAL_ACADEMY]## [NAVAL_ACADEMY]
`Nb=5` (five courses, matches the five academy courses of the stock data) and 20 keys
`Nivel<course>_<level>` (4 levels per course), course order from the file comments:

| Course | Levels 0..3 |
|--------|-------------|
| 0 Navigation | 100 / 200 / 350 / 500 |
| 1 Naval Artillery | 300 / 500 / 600 / 1000 |
| 2 Flak Artillery | 160 / 200 / 300 / 600 (OAE: first value 100) |
| 3 Torpedoes | 300 / 500 / 600 / 1000 |
| 4 Convoy Attack | 200 / 550 / 700 / 1645 |

Likely: points needed to reach each of four grades per course; graduating all five gives the
`AcademyBonus`. The four grades are the menu strings 1411..1414 (Not satisfactory,
Satisfactory, Average, Excellent; the French table's third is "Bien", so the order rises).

The points are renown (Likely, strong; checked 2026-12-13 against the English course
missions, `NavalAcademy/<course>/English/<title>/<title>.mis`, and the unit cfgs'
`RenownAwarded`):

| Course | Objectives' `RenownAwarded` (cumulative) | Units' `RenownAwarded`, every unit of the course (stock / OAE / GWX) | Levels (stock) |
|--------|------------------------------------------|---------------------------------------------------------------------|----------------|
| Navigation | 100, 200, 350, 500 (four zone objectives, all sets) | 225 / 90 / 225 (own-side boats) | 100 / 200 / 350 / 500 |
| Naval Artillery | 600 total (stock, GWX); OAE 100 | 495 / 100 / 620 | 300 / 500 / 600 / 1000 |
| Flak Artillery | 500 (stock); OAE, GWX 100 | 200 / 100 / 1620 | 160 / 200 / 300 / 600 |
| Torpedoes | 600 (stock, GWX); OAE 1000 | 495 / 920 / 620 | 300 / 500 / 600 / 1000 |
| Convoy Attack | 1000 (300 primary + 700 secondary, all sets) | 645 / 7345 / 780 | 200 / 550 / 700 / 1645 |

The navigation course's objectives step exactly through its four levels, and the stock
convoy course's objectives plus every ship of the convoy (1000 + 645) equal its top level
1645. So OpenSH scores an exam as the renown of the objectives completed plus the
`RenownAwarded` of each unit the player destroyed (times the `[RENOWN]` side multiplier, as
in a career), and grades it by the levels reached (`opensh-ui`
`screens::academy::AcademyRules`).

Level 0 is the pass mark and level 3 the top grade (Likely; checked 2026-12-13 against the
course missions' event messages):

| Record | What it shows |
|--------|---------------|
| OAE `NavalAcademy/Torpedoes/English/Torpedoes/Torpedoes.mis`, `[Objective 1]` RenownAwarded=300 (= Torpedoes `Nivel3_0`), `[Event 1]` on its completion | Message "This was the minimum required to pass this exam." |
| Same file, `[Objective 2]` RenownAwarded=700 (with objective 1: 1000 = `Nivel3_3`), `[Event 2]` | Message "Excellent job, Lieutenant! You proved you are a very promising U-Boat commander." |
| Stock `NavalAcademy/Navigation/English/Navigation/Navigation.mis`, four legs summing to 500 (= `Nivel0_3`), event on the last leg | Message "...you have successfully completed the mission. Congratulations" |

So OpenSH grades: below level 0 Not satisfactory, level 0 Satisfactory, levels 1 and 2
Average, level 3 Excellent. Which of levels 1 and 2 starts Average (four levels for three
passing grades) is not shown by any record; ours.

## Main.cfg and progress.cfg
- `progress.cfg`: `[Intro] DataSize=210054515` and two mission sections (`data/SingleMissions/...`)
  with `DataSize` = bytes to load, used for the loading progress bar (state calibration, not rules).
- OAE/GWX `Main.cfg`: player state `[PLAYER]`: `Rank=10`, `Experience`, `Renown`, `NrOff=4`,
  `NrPettyOff=11`, `NrSeamen=29`, `SubmarineType=1`, `SubmarineVersion=1`, `ConingTower=6`,
  `CurrentYear=1942`, equipment slot counters `M01 A01 A02 S01` (the same gun-kit names as
  `boats.md`), plus UI/video/sound settings and an online-service section (not used).
  `[TIME COMPRESSION]` lists maximum time-compression factors by situation (`LandProximity=128`,
  `CriticalDamage=1`, `CrewEfficiency=1`, `AirEnemyDetected=1`, `SoundEffects=2`,
  `CharacterAnim=4`, `EnemyDetected=8`, `RadioReport=8`, `Particles=32`, `HunterState=32`,
  `3DRender=32`, `Maximum=1024`): the factor is capped by the lowest applicable value (Likely).
  The renown 500/1000, `Rank=10`, ... are saved-state values (a stock-style profile of a
  VIIC career in 1942).
- Stock has no `Main.cfg` in its data root, but its install carries the player's settings
  file of the same name in the user folder (`assets/stock/<user folder>/data/cfg/main.cfg`,
  read 2026-12-15). Its `[TIME COMPRESSION]` has the packs' keys with three differences:
  `LandProximity=4` (packs 128), `Particles=8` (packs 32), and the same `TimeStop=0`,
  `RealTime=1`, `PrayState=8`, `HunterState=32`, `CriticalDamage=1`, `AirEnemyDetected=1`,
  `EnemyDetected=8`, `RadioReport=8`, `3DRender=32`, `Maximum=1024` (Confirmed values;
  meanings Likely from the key names: `LandProximity` land close by, `HunterState` the boat
  hunted by an enemy, `PrayState` unknown). OpenSH reads it as stock's stand-in values
  (profile `stock.ini`; `documentation/simulation/attention.md`, "Game-side triggers").

## Stock vs OAE vs GWX summary
Same key set. Both mods reshape the economy: OAE removes grid-objective rewards (0), halves the
rank thresholds, makes medal scores 2.5-5x larger and ends the career at -50000; GWX removes the
rewards for patrol completion, lowers rank thresholds (1499 / 7999 / 14999), raises medal scores
moderately and shortens the stay in base to 20 days.

## Open questions
- Meaning of `FirstRankRenown`/`SecondRankRenown`, `WrongShipSunk`, `MedalSettings`, `TransferFlotilla`.
- Mapping of rank levels (0..3) to the player's rank names; `Rank=10` in `Main.cfg`. The menu
  strings 170..174 hold two names each, `;`-separated, the second one rank above the first
  (stock and GWX: four names in the first column, the fifth row's first empty, five in the
  second; OAE five in both). OpenSH names the levels by the first column; when the
  second is used (a start above the first rank?) is unknown.
- The days in the yard of a new boat, and whether purchases and repairs add to
  `NbDaysInBase` or only lengthen the stay past it (Time between patrols, above).
- Which 20 medals `medals.cfg` indexes and how the seven player decorations relate to them.
- How many wound badges a patrol earns, and whether a man gets it more than once.
- Naval Academy: which of levels 1 and 2 starts Average (see above); whether the realism
  percentage scales the exam's renown as it does a career's (GWX string 5018); whether a lost boat or an unfinished
  course fails the exam whatever the score (OpenSH: a lost boat fails).

## Career rules taken from the specification (provenance)

Provenance: two-team specification, twoteam/behaviour_spec_two_team.md 4.8, 4.9, 4.10, 4.13, 4.14, 4.16, 4.21, 9.4, 10.3 and twoteam/crew_reports_spec_two_team.md 2.4, 2.6, 8.3, 10.1, as corrected by the analysis team's second answers (all marks A unless named; never observed). The observer's rule: for behaviour the specification wins over observation, data files stay first, A? items are built as the best reading and marked A?. Built as A?: the group's sensor mark not renewed by later sightings (CR 2.4), the pack places measured from the player's boat and the sea-area position (4.14), the wound state for the wound badge (4.9), the academy date and the course-page check box (10.3), the GWX contact-report interval of 55 min (CR 9.2). Confidence: Likely.
