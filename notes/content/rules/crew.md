# Crew rules: ranks, morale/fatigue, compartments, crew rosters (Basic.cfg part 2, crew_config_*.cfg)

| | |
|-|-|
| **Status** | Confirmed for keys/values and for the rank/experience/hit-point ladder cross-check (three independent files agree); compartment ids Confirmed (menu strings, GWX comments) and the roster/qualification mapping Likely; `[COMPARTMENT]` keyed by slot count Likely; Likely for the meaning of morale/fatigue coefficients; Type VII slot counts from the crew-page layout Confirmed (template = Type VII Likely), other types Unknown |
| **Provenance** | `[CREW_0..8] [COMPARTMENT] [FATIGUE_COEF] [SUBMARINE0..3]` of `data/Cfg/Basic.cfg`, the twelve `data/Cfg/crew_config_<II|VII|IX|XXI>_<1..3>.cfg` (36 files, all checked), menu strings of `data/Menu/en_menu.txt`, of `assets/{stock,oae,gwx}`; compared with `notes/manual/crew-and-damage.md`, `notes/observed/career/career-menus.md` (Barracks) and `notes/observed/ui/stations.md`. Person names in the rosters are not recorded. |
| **Files** | `Basic.cfg`; 12 `crew_config_*.cfg` per set (about 54 KB each, 121 `[CREW_MEMBER_N]` slots each). |

## Crew rank table: `[CREW_0]` .. `[CREW_8]` (stock)

File comments name the ranks: SEAMAN, ABLESEAMAN, LEADINGSEAMAN, PETTYOFFICER, CHIEFPETTYOFFICER,
CHIEFBOATSWAIN, SUBLIEUTENANT, LIEUTENANTJR, LIEUTENANTSR (three groups of three: sailors,
petty/warrant officers, officers; the manual groups them as sailors / warrant officers / officers
with ranks "Warrant Officer, Senior WO, Chief WO" and "Senior Midshipman, Lieutenant Jr.,
Lieutenant Sr.", so the middle names differ between data and manual text).

| Idx | Rank | Morale min/max/step | Fatigue min/max/step | CoefMorale / CoefFatigue | QualEffect | Hp | Experience |
|----:|------|---------------------|----------------------|--------------------------|-----------:|---:|-----------:|
| 0 | seaman | .30/.60/.05 | 0/.5/.2 | .4 / .2 | 1 | 10 | 0 |
| 1 | able seaman | same | same | same | 1 | 11 | 20 |
| 2 | leading seaman | same | same | same | 1 | 12 | 50 |
| 3 | petty officer | .40/.70/.05 | 0/.5/.1 | .3 / .3 | 2 | 12 | 100 |
| 4 | chief petty officer | same | same | same | 3 | 13 | 150 |
| 5 | chief boatswain | same | same | same | 4 | 14 | 200 |
| 6 | sub-lieutenant | .50/.80/.10 | 0/.6/.05 | .2 / .4 | 1.5 | 14 | 300 |
| 7 | lieutenant jr | same | same | same | 2 | 15 | 400 |
| 8 | lieutenant sr | same | same | same | 3 | 15 | 500 |

All nine share: `Wounded=-0.02`, `Dead=-0.05`, `SunkShips=0.1`, `TorpedoHit=0.05`.

Meaning (Likely, from names): morale lives in [min,max] and moves in multiples of `MoraleStep`;
a crewman wounded or killed nearby changes morale by -0.02 / -0.05, a sunk ship by +0.1, a torpedo
hit by +0.05; fatigue rises toward `FatigueMax` with the rates in `[FATIGUE_COEF]`; `QualEffect` is
the man's weight when summing crew effect on a compartment (an officer or chief counts more than a
seaman); `Hp` is hit points; `Experience` is the experience at which a man holds that rank (the
promotion threshold). Experience value is what `Experience=` in a roster means.

## Crew rosters: `crew_config_<Type>_<Tier>.cfg`

Per file 121 `[CREW_MEMBER_N]` slots; 29-68 carry a name (empty slots have `Name=`, `NrComp=-1`).
Key set: `Name`, `Index`, `NrComp`, `Type` (0 sailor, 1 petty/warrant officer, 2 officer: confirmed
by the matching `Hp`/`Experience` below), `Grad` (rank index into `[CREW_n]`), `Renown`, `Patrols`,
`Morale`, `Fatigue`, `HealthStatus`, `HitPoints`, `Experience`, `Rank`, `NrQual` and
`Qualification0..2` (0..8, nine areas as in the manual), `SpecialAbility` (-1 or absent),
`MedalsInx0..8` (-1 = empty), appearance indices (`HeadIdx`, `HeadTgaIdx`, `BodyIdx`, `BodyTgaIdx`,
`HasHelmet`, `HelmetIdx`, `HelmetTgaIdx`) and `VoiceIdx`.

Tier = crew experience level, confirmed by identical `Grad`/`Experience`/`HitPoints` against the
rank table (type VII file counts):

| Tier file | Sailors | Petty officers | Officers | Start renown of men |
|-----------|---------|----------------|----------|---------------------|
| `_1` | grad 0, exp 0, Hp 10, morale .6 (30 men) | grad 3, exp 100, Hp 12, morale .7 (12) | grad 6, exp 300, Hp 14, morale .8 (4) | 0 (type II file: petty officers 21) |
| `_2` | grad 1, exp 20, Hp 11 (31) | grad 4, exp 150, Hp 13 (16) | grad 7, exp 400, Hp 15 (5) | 11 / 101 / 1001 (sailor / petty / officer) |
| `_3` | grad 2, exp 50, Hp 12 (30) | grad 5, exp 200, Hp 14 (17) | grad 8, exp 500, Hp 15 (5) | 11 / 101 / 1001 |

Morale of each man equals the `MoraleMax` of the rank (a fresh crew starts at its ceiling).
The `Renown` field of tier 2/3 men (11 for every sailor, 101 for every petty officer, 1001 for every officer, verified on the type II files)
looks like their recruit price scale; the barracks recruit values 400 (lieutenant jr.) and 500
(lieutenant sr.) beside tier-1 and tier-3 crews (observed by an agent playing the original stock
game, 2026-12-12, `notes/observed/crew/crew-screen.md`, "Men per compartment at career start") equal
the rank's `Experience`, not these (`Renown` Unknown). The three tiers are three stock crews of
increasing quality for the same boat type. Career starts observed: the 1939 IIA, VIIB and XXI crews
are their tier-1 rosters, the 1943 IXC's the tier-3 roster, man for man (same source); the rule
behind it (year, flotilla, renown) is not observed (OpenSH: by start year, *ours*).

Qualifications (manual: only warrant officers and officers; warrant officers at most one; officers
up to three, number "depending on rank", mapping not given): data fills the mapping in. Over the
tier-2/3 type-VII rosters, petty officers carry 0 or 1 (indices 0..7), sub-lieutenants 1, lieutenants
jr 1-2, lieutenants sr 2-3 (three only in tier 3). **Agrees** with the manual and **adds** the
per-rank count (Likely: sub-lt 1, lt jr 2, lt sr 3).

Boat complement (`NrMin*/NrMax*` of `[SUBMARINEn]`, `boats.md`) versus the barracks
bars (observed in the observer's screenshots of the original (2026-12-11, `notes/observed/career/career-menus.md`): IIA officers 2..4, petty officers 5..9, seamen 10..14. The screenshot's
"4/4, 6/9, 13/14" are current/maximum, matching the stock maxima 4 / 9 / 14 (total 27); the
type-II tier-1 roster has 4 officers, 8 petty and 17 sailors (29 named, 27 aboard, 2 not aboard),
so the file offers a few more sailors than the maximum 14 (surplus men are a pool, our note).

## `[COMPARTMENT]` table (13 entries, index 0..12)

`NumberOfCrew<n>` and `Interval1_<n> Interval2_<n> Interval3_<n>` (stock):

| n | NumberOfCrew | Interval 1 / 2 / 3 |
|--:|-------------:|-------------------|
| 0 | 15 | 7.1 / 9.6 / 19.7 |
| 1 | 6 | 3.0 / 4.1 / 8.5 |
| 2 | 9 | 4.6 / 6 / 12.1 |
| 3 | 12 | 6.1 / 7.8 / 16 |
| 4 | 8 | 4.1 / 5.3 / 11 |
| 5 | 10 | 5.1 / 6.5 / 13.7 |
| 6 | 7 | 3.7 / 4.7 / 9.7 |
| 7 | 5 | 2.7 / 3.5 / 7.3 |
| 8 | 3 | 1.6 / 2.3 / 4.65 |
| 9 | 4 | 2.2 / 2.9 / 6.1 |
| 10 | 14 | 6.5 / 8.2 / 14.3 |
| 11 | 2 | 1.1 / 1.7 / 4.1 |
| 12 | 1 | 0.5 / 0.7 / 1.1 |

Interval 1/2/3 are about 0.5 N, 0.65-0.7 N and 1.1-1.5 N. They fit the manual's four efficiency
states (None / Minimal / Normal / High; "High = extra crew or very well qualified crew"): below
Interval 1 none, to Interval 2 minimal, to Interval 3 normal, beyond high (Likely: the compared
quantity is the sum of `QualEffect` of the men present; a compartment of N unit-weight men is
exactly "normal"). **New** versus the manual (which gives no thresholds).

**Resolved (2026-12-12): the table is keyed by slot count, not by compartment.** The 13
`NumberOfCrew` values are 13 *distinct* numbers (1-10, 12, 14, 15), and sorted by them
`Interval1` and `Interval2` rise strictly (13/13), `Interval3` too except 14 (14.3 < 16 of 12). A
table indexed by compartment would have no reason for distinct, monotonic keys; a lookup "for a
compartment with N slots use these thresholds" has exactly this shape. Read as compartment ids
it fails: the bridge (id 0, 5 roster men) would need 15, the flak (id 10, 2-4 men) 14, and a
tier-1 watch would start at None. Confidence: Likely (strong). The file order of the rows carries
no meaning. Per-type slot counts are not in the config files; the crew page of the menu layout
gives one template (next section); the per-type counts come from the crew screens observed in the observer's screenshots of the
original (2026-12-12, `notes/observed/crew/crew-screen.md`; "observed" in this note's crew-screen
items below means these screenshots; `documentation/simulation/crew.md`, "Crew").

### Crew places on the crew page (menu layout, 2026-12-12)
From `Menu/menu_1024_768.ini` (stock), page `Page barracks` (0x67), read from the bytes: each
compartment has a check box whose text id names it (245 bridge … 256 damage control team, the
same strings as the compartment ids above) and a box image; crew places are small markers
(`crew_sign.tga`, 6×20 px) placed inside each box, in the ItemID series
`0x67000210..0x6700027B`. Counted per box:

| Compartment | Markers | Note |
|---|---|---|
| bridge | 4 | |
| radio/sonar | 2 | the SONAR and RADIO operators (labels observed on screen) |
| command room | 3 | the three officers' posts, CE / NO / WP (labels observed on screen) |
| diesel engines | 10 | |
| electric engines | 10 | plus a second set of 8 at shifted positions (an alternative arrangement) |
| bow torpedo | 14 | the manual says 15 for the Type VII |
| bow quarters | 16 | |
| stern quarters | 16 | |
| stern torpedo | – | none placed (its box is hidden in the template) |
| deck casing | 3 | |
| flak | 6 | |
| damage control team | – | none placed |

The second series `0x67000110..0x6700011C` (13 items of the same kind) sits offset beside the
rows, one per box and three in the command room: these are the **leader seats** (the large
portrait seat of each compartment and the CE/NO/WP officer posts, observed on the crew screen in the observer's
screenshots of the original, 2026-12-12, `notes/observed/crew/crew-screen.md`); three sit unplaced at `32,-10`, 14 ordinary markers at
`0,0,0,0` (spares). The page is one template holding the **largest arrangement** (diesel and
electric 10, stern quarters 16 = the Type XXI; stern torpedo hidden); the game (Likely, from the observed crew screens) hides and moves
places per boat type, which the layout does not record. Per-type counts are therefore taken
from the observed crew screens. Confidence: counts Confirmed from the bytes; the template
reading Likely (agrees with the four observed boats). What is compared with the intervals stays inferred
(OpenSH: `QualEffect` for a man holding the compartment's qualification, else 1).

### The crew page's figure sheet (2026-12-13)
`Menu/Data/PetSea01.tga` (stock; 256 × 64, read as an image with `opensh-inspect tga`): 13
cells of 16 × 40 px in a row, the rest transparent. Cells 0–3: a man in a light jacket with
a peaked cap, the same with a light outline, a man in grey with a side cap, the same
outlined; 4–7 the same four with a red outline; 8–11 the same four all red; 12 a dark
silhouette. Our reading (Likely): 0 officer, 2 sailor, +1 the man under the pointer, +4
wounded, +8 dead, 12 the empty place (the observed crew screens show empty places as dark
silhouettes, `notes/observed/crew/crew-screen.md`). The bitmap arrays' `Value` picks the cell.
Strings for the page's orders (`en_menu.txt`, Confirmed as text): 400 "Bury dead crew?",
405 "Cannot bury crew while submerged!", 407 "Move crew to rest?", 409 / 410 the repair team
refusing dead / wounded men, 1952 "Drag it over a free slot, or double click on it."
(career pages). The layout has no button for burial: what asks the question is not in the
data.

The crew page's boxes the engine sizes (layout file, read 2026-12-13, the same in the three
sets): the flak (string 255) and deck casing (254) frames are `bb00` items 0 px wide and 52
high at their icons' left edge, their bars parked at `-100` with zero size; the stern
torpedo room's (253) frame is 0 px wide and 103 high below the page, its title, icon and bar
at the page's bottom; two 32x40 portrait seats (`off_sh`) are parked off the page (one is
the radio room's, which has no leader). The layout's lower row (electric 133 px, diesel 133,
stern quarters 184, command room from x 514) is the arrangement without a stern torpedo
room. The frames are 2x2 black texels at alpha 0x7F with `Display=0`, shown as dark boxes
(observed).

**Compartment numbering (one numbering for rosters, `[SUBMARINEn]` and `[FATIGUE_COEF]`).**
Ids: 0 bridge (tower watch), 1 radio/sonar, 2 command room, 3 diesel engines, 4 electric engines,
5 bow torpedo room, 6 bow quarters, 7 stern quarters, 8 stern torpedo room, 9 deck gun, 10 flak,
11 damage-control team. Evidence:
- `data/Menu/en_menu.txt` lists compartment names in this order (strings 245-256: bridge, sonar
  radio, command room, diesel engines, electric engines, bow torpedo, bow quarters, stern
  quarters, stern torpedo, deck casing, flak, damage control team) and the descriptions in the
  same order (180-191), the twelfth being the damage-control team. Confirmed.
- GWX's `[FATIGUE_COEF]` comments name blocks 0..11 the same way (tower, sonar/radio, command
  room, diesel, electric, bow torp, bow rest, stern rest, stern torp, deckgun, flak, repair
  station). Confirmed for that table.
- Roster `NrComp` against qualifications (all 36 rosters): petty officers in id 1 hold
  qualification 3 (34/34 with one), id 2 officers 4, id 3 qualification 5, ids 5 and 8
  qualification 6, id 9 qualification 1, id 10 qualification 2; id 1 always holds the two men of
  the observed SONAR / RADIO slots; id 2 the three officers of the observed command-room
  portraits plus three seamen. Likely.
- Qualification ids, from the menu strings 365-373 in order: 0 watchman, 1 gunner, 2 flak
  gunner, 3 radioman, 4 helmsman, 5 machinist, 6 torpedoman, 7 medic, 8 repair. **Differs** from
  the manual's list order (torpedoes first); the data order fits the rosters (the bridge officer
  holds watch + gunner + flak, the diesel-room officer machinist + repair). Confirmed (names),
  Likely (order = ids).
- Rank names (strings 160-168) and health states (360-362: normal, wounded, dead =
  `HealthStatus` 0/1/2) likewise.

Roster placement facts (all 36 rosters): `NrComp = -1` men are not aboard (2-19 per file);
ids used are 0-6 and 8-10 (never 7 or 11). Tier-1 files put the bow-torpedo crew (the same roster
slots 53-66 that tier 2/3 put in id 5, their petty officers torpedomen) in id 4, the electric room;
no roster in the three sets files anyone else under 4. Type II and XXI rosters put
3-6 men in id 8 although those types have no stern torpedo room in `[SUBMARINEn]` (their
`Comp8` is the flak, id 10); XXI rosters keep the deck-gun slots empty (no deck gun).

**Roster placement at career start** (observed by an agent playing the original stock game,
2026-12-12: four barracks pages counted man by man, `notes/observed/crew/crew-screen.md`, "Men
per compartment at career start"; every room of the four boats agrees with this reading):
- id 4 men sit in the **bow torpedo room**, the electric room stays empty (IIA, VIIB, XXI tier 1).
- Gun crews (ids 9, 10) sit in the **bow quarters** in port (IXC tier 3; XXI tier 1, which has
  no flak places). At sea too: at the start of a mission a surfaced stock VIIC's damage page
  showed the deck casing and the flak empty (observed by an agent playing the original stock
  game, 2026-12-12, `notes/observed/crew/repair.md`, "Who was where"; Confirmed for that
  boat; submerged starts and the packs not observed).
- id 8 on a boat without a stern torpedo room: the XXI's three (slots 83-85, the quarters pool)
  sit in the **stern quarters**; the IIA's four (slots 99-102, the stern torpedo pool) are **not
  aboard** (the header counts 6/9 and 13/14 leave them out). Our reading: the quarters pool
  67-98 splits 67-82 bow, 83-98 stern (16 + 16, the layout template's two quarters).
- Everything else as `NrComp` (the IIA's slot-20 man, filed under 0, stands on the bridge).

**Gun places from the fit** (a guess that fits the eight stock boats' crew screens, the
observer, 2026-12-15, `notes/observed/crew/crew-screen.md`): the flak box has one place per
`A01`/`A02` gun position of the boat's fit and two per `S0<k>` position; the deck casing
keeps its `[SUBMARINEn]` places only with a deck gun (`M01`). A compartment listed in
`Comp<k>` with no places shows its title alone (the Type II's flak).
OpenSH: `RosterEntry::start_compartment` (the sim's crew loading and the career's start crew;
gun crews in the bow quarters, the stern quarters when the bow quarters are full: OAE's slice
VIIC roster holds more men for them than the bow quarters seat, *ours*). The `[CREW_MEMBER_n]` slot number is a fixed pool
position (0-12 officers, 13-16 bridge, 17-19 deck gun, 20-23 flak, 28-29 radio, 30-32 command, 33-52
diesel, 53-66 bow torpedo/electric, 67-98 quarters, 99-120 stern torpedo; Likely), not a
compartment. `Index` is non-zero only for officers: 5 (bridge), 3, 13, 8 (command room), 4
(one file): Likely the officer's post (watch officer, and the three command-room posts).
OpenSH reads 3 / 13 / 8 as CE / NO / WP in that (file) order (guess). The observer's
screenshots (2026-12-13, `notes/observed/crew/crew-screen.md`) show what a post means: an officer
moved away greys out his bottom-bar portrait and his orders are refused (strings 4970-4975:
"No officer at helms station!", "No officer at charts!", "No weapon officer at station!",
"No radioman at station!", "No crew at sound station!", "No watch officer on bridge!").

The bridge officer's bonus at the guns (the observer, 2026-12-13): fitted to the observed bars
against the `[COMPARTMENT]` rows, the deck stations gain 0.84 of the officer's effect there
(flak 0.84 of 1.1, casing 1.67 of 4.65, bridge 2.0 of 7.3); nothing in `Basic.cfg` or the
crew files names such a factor (searched: no officer, leader or bonus key besides
`AcademyBonus`), so the 0.84 stays a fit.

Game messages bearing on crew rules (menu strings, Confirmed as text): nobody on the bridge or
guns when submerged; bridge and guns cannot be manned together; guns cannot be manned in rough
water; the dead are buried (not when submerged); the quarters and compartments can be full;
"Not enough crew in %s compartment".

## `[FATIGUE_COEF]` (12 compartment blocks `comp 0..11`)
Keys `RegularFactor<c><k>`, `SpecificFactor<c><k>` (k = 0 or 1, two per-compartment values) and
`BadWeather<c>`. Stock: regular 0.01 everywhere (compartments 6 and 7 none); specific 0.01-0.05 (the
largest 0.05 for compartment 9, 0.04 for 0, 3, 4, 5, 8, 10); compartments 6 and 7 have only
`SpecificFactor = -0.1` (fatigue falls): these are the two quarters ids (bow and stern quarters,
manual: quarters are where crew rest and recover). `BadWeather<c> = 0.02` for every compartment
except the quarters. Likely: regular = per-time fatigue, specific = extra when the compartment is
actively working (diesel running, tubes loading, guns firing), bad weather = additional rate in
rough sea.

`k` = 0 surfaced, 1 submerged (Likely): stock diesel room specific 0.04 / 0.01 and electric room
0.01 / 0.04 (the busy engine is the high one); GWX the same pattern (0.01 / 0.00075 and
0.00075 / 0.01); bridge, deck gun and flak (outside, surfaced only) have `k = 0` only. Block 11
is the damage-control team (GWX comment "repair station"). The unit of time is not in the data
(the observer, 2026-12-12: per 10 minutes, consistent with the values: a hard station 0.05 wears a man out in 100 min, a quiet one 0.01 in 8.3 h; resting recovers one `FatigueStep` per 10 min: seaman ~30 min, petty officer ~50 min, officer ~2 h).

## Stock vs OAE vs GWX
- Rank table: both mods raise `FatigueMax` to 0.80 for all ranks, replace `FatigueStep` with small
  per-rank values (0.031 to 0.042) and slightly raise `CoefFatigue` (0.21-0.42); morale rows
  unchanged.
- `[FATIGUE_COEF]`: both cut the rates strongly (OAE regular 0.0025, specific 0.005, bad weather 0.01,
  quarters 0; GWX regular 0.001, bad weather 0.001, mixed specific 0.00075-0.05, quarters -3e-7), i.e.
  tiredness is much slower than stock.
- Boat complement ranges (`NrMin/NrMax`) differ (see `boats.md`). Rosters: same 12 files with
  few edits (a handful of named members and a few more or fewer men in tier 2/3 files).
- `[COMPARTMENT]` identical.

## Open questions
- The damage-control team's slots and the per-date flak places; type variants (VIIC, IXB,
  IID) not observed; what exactly is summed and compared with `Interval1..3` (slot totals such
  as 17 are above the largest `NumberOfCrew` key, 15).
- Selection rule for crew tier 1/2/3: by the year, not the mission's `CrewRating`
  (twoteam/crew_spec_two_team.md 1.4, 9.1 (A), 2026-12-17; careers: tier 1 in 1939, tier 3 in
  1943 observed). Still open: the meaning of `Rank=11/12` in rosters and `Renown` 11/101/1001.
- The petty officers' and sailors' recruits (their tabs were not opened); where the recruits'
  names come from (the observed names are not all in the rosters).
- ~~Meaning of `MoraleStep`~~: morale regained per 10 min in the quarters; `CoefFatigue` /
  `CoefMorale` are the shares a man keeps at full fatigue / no morale (twoteam/crew_spec_two_team.md
  3.1, 5.2 (A), 2026-12-17). The observer's memory of a worn-out seaman at about 60 % and a petty
  officer at 65 % agrees with that reading (our earlier key-name reading gave 0.9 and 0.85).
- Units of `Experience` gain per patrol (not in these files).
