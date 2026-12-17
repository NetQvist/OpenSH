# Flotillas, bases, start boats, patrol-area pools and torpedo supply: Flotilla.cfg

| | |
|-|-|
| **Status** | Confirmed for the key grammar, flotilla/base/start-date tables and their string-id links; Likely for the per-month patrol grid pools and the torpedo supply ranges (consistent with one observation, semantics not tested in play) |
| **Provenance** | `data/Cfg/Flotilla.cfg` of `assets/{stock,oae,gwx}` (stock 109 KB, 7333 lines) parsed with a throw-away script; names resolved through `data/Menu/en_menu.txt`; compared with `notes/manual/career.md` (flotilla x year table), `notes/observed/career/career-menus.md` (career set-up and campaign pages) and `notes/formats/mis/README.md` (coordinates). Boat names (hull numbers) are listed only as counts. |
| **Files** | one `Flotilla.cfg` per data set. |
| **OpenSH parser** | `opensh_campaign::flotilla::FlotillaTable` (bases, dated entries, month pools, torpedo supply; line comments only, values cut at `;`); real-data check `opensh-campaign/tests/it/real_career.rs` (every flotilla-month has a base and a placeable grid on all three sets). |

## Grammar (all keys under the single section `[Flotilla]`)

Flotilla index F = 0..`NbFlotilla`-1; start-date entry D = 0..`NbDate<F>`-1; base B; month m; I.

| Key | Meaning |
|-----|---------|
| `NbFlotilla`, `NbStartingFlotilla` | stock 8 and 6; OAE/GWX 8 and 8: the first `NbStartingFlotilla` flotillas can be picked at career start |
| `Flotilla<F>` | string id (en_menu) of the flotilla name (902 = "1st Flotilla" ...) |
| `TO<F>` | string id of the theatre of operations (940 North Atlantic, 941 Central Atlantic, 942 South Atlantic, 943 Arctic Ocean, 944 Mediterranean Sea, 945 Black Sea) |
| `NbStartingDate<F>`, `NbDate<F>` | number of selectable start dates, number of dated entries |
| `Emblem<F>` | `data/Emblems/SubEmblems/Flotillas/<n>th flotilla.tga` |
| `NbBases<F>`, `Base<F>_<B>=<string id>;<name>` | base list: 750 Kiel, 751 Brest, 752 Wilhelmshaven, 753 Lorient, 754 St. Nazaire, 755 Bergen, 756 Bordeaux, 757 La Spezia, 758 Toulon, 759 Flensburg (OAE/GWX add 760 Constanza, 761 Penang, 762 Jakarta, 763 Salamis, 764 Trondheim, 765 Koenigsberg; GWX also 766 La Rochelle, 767 Sevastopol, 768 Feodosia, 769 Libau) |
| `Date<F>_<B>_0/1`, `Month<F>_<B>_0/1` | first and last month in which the flotilla uses this base (year, month) |
| `DeparturePointLong<F>_<B>`, `DeparturePointLat<F>_<B>`, `Heading<F>_<B>` | where a patrol starts: position in metres of the 120 km-per-degree grid (`value / 120000` = degrees) and heading in degrees; e.g. Wilhelmshaven 979726 / 6426436 = 8.16 deg E / 53.55 deg N heading 66 deg, **exactly the observed departure of the first patrol** (Long 8 deg 09' E, Lat 53 deg 33' N, heading 66, `notes/observed/career/career-menus.md`). The Toulon entry is written with leading zeros (`00706397`, `05173349`: 5.89 E / 43.11 N) |
| `NbUboats<F>`, `Uboat<F>_<j>` | boat types the flotilla uses: indexes into the boat type list of `boats.md` (0 type II, 1 VII, 2 IX, 3 XXI) |
| `Date<F><D>`, `Month<F><D>`, `Starting<F><D>` | start-date entry (year, month), and whether the player can start there |
| `TypeSub<F><D>; <comment>`, `VersionSub<F><D>` | boat type and version of the player's boat for that entry (comment text is a human label, sometimes inconsistent with the numbers) |
| `iNbName<F><D>`, `Name<F><D><k>` | candidate hull numbers (3 per entry) |
| `PlayerStartRenown<F><D>` | starting renown, 500 in every starting entry (500.00 observed in the observer's screenshots of the original (2026-12-11, `notes/observed/career/career-menus.md`)) |
| `<Month><F><D><Y><I>` | patrol grid pool (below) |
| `T<type>_<F><D><0|1>` | torpedo supply ranges (below) |

Month key prefixes: `Jan Febr March April May June July Aug Sept Oct Nov Dec`.

## Stock flotillas and starting entries (`Starting` = Yes unless noted)

| F | Flotilla (theatre) | Bases (months in use) | Start entries: year-month, boat |
|--:|--------------------|------------------------|---------------------------------|
| 0 | 1st (North Atlantic) | Wilhelmshaven 1939-06..1940-07, Brest 1940-08..1944-09 | 1939-09 IIA, 1940-09 VIIB, 1941-03 VIIC, 1942-04 VIIC, 1943-04 VIIC, 1944-01 VIIC (not selectable) |
| 1 | 2nd (Central Atlantic) | Wilhelmshaven 1939-08..1940-08, Lorient 1940-09..1944-09 | 1940-10 VIIB, 1941-04 IXB, 1942-04 IXC, 1943-01 IXC, 1944-01 IXC (no) |
| 2 | 7th (North Atlantic) | Kiel 1939-08..1940-08, St. Nazaire 1940-09..1944-07, Bergen 1944-08..1945-05 | 1939-09 VIIB, 1940-10 VIIB, 1941-04 VIIC, 1942-04 VIIC, 1943-04 VIIC/41, 1944-01 and 1945-01 VIIC/41 (no) |
| 3 | 10th (South Atlantic) | Lorient 1941-01..1944-09 | 1942-01 IXC, 1943-01 IXC, 1944-01 IXC (no) |
| 4 | 11th (Arctic Ocean) | Bergen 1941-01..1945-05 | 1942-05 VIIC, 1943-01 VIIC/41, 1944-01 and 1945-01 VIIC/41 (no) |
| 5 | 29th (Mediterranean Sea) | La Spezia 1941-09..1943-08, Toulon 1943-09..1944-08 | 1941-12 VIIB, 1942-03 VIIB, 1943-03 VIIC, 1944-01 VIIC (no) |
| 6 | 12th (Mediterranean Sea) | Bordeaux 1942-10..1944-08 | none selectable: 1942-10 IXB, 1943-01 IXC, 1944-01 IXC |
| 7 | 33rd (Mediterranean Sea) | Flensburg 1944-09..1945-06 | none selectable: 1944-10 and 1945-01 VIIC/41 |

(Flotillas 6 and 7 are present in the data but not selectable at career start, `NbStartingDate=0`;
`NbStartingFlotilla=6`.) The first start entry of each flotilla matches the set-up observed in the observer's screenshots of the original (2026-12-11, `notes/observed/career/career-menus.md`)
(1939, 1st Flotilla, IIA, base Wilhelmshaven, renown 500).

### Against the manual's flotilla x year table (`notes/manual/career.md`)
Stock data: 1939 offers the 1st and 7th (**agrees**: "only 1st and 7th in 1939"); 2nd starts 1940-10;
10th starts 1942; 11th 1942; 29th 1941-12. **Agrees** with the manual for the 11th (VIIC 1942, VIIC/41
1943), 29th (VIIB 1941 and 1942, VIIC 1943) and 2nd (VIIB 1940, IXB 1941, IXC 1942). **Differs**:

| Flotilla / year | Manual | Stock data |
|-----------------|--------|------------|
| 1st 1940 | IID | VIIB |
| 1st 1941 | VIIB | VIIC |
| 1st 1943 | not listed | startable, VIIC |
| 2nd 1943 | not listed | startable, IXC |
| 7th 1939 | IIA | VIIB |
| 7th 1940 | IID | VIIB |
| 7th 1941 | VIIB | VIIC |
| 7th 1943 | IXC | VIIC/41 |
| 10th 1942 | IXB | IXC |

OAE/GWX: 1st 1940 becomes IID as in the manual, but 1941 stays VIIC. So the stock data and the stock
manual disagree in several cells (cause unknown: the manual may describe an earlier build). The data
also lists non-startable entries up to 1945. The boat available at a start date can be older or newer
than the dockyard date in `Basic.cfg` (`boats.md`).

## Per-month patrol grid pools `<Month><F><D><Y><I>`

For each (flotilla F, date entry D) there are 3 (some 4) rows Y = 0..2 (3), each with 5 values
I = 0..4; each of the 12 month tables gives a **grid square name** of the navigation chart (letter
pair + two digits, e.g. a square in the North Sea) or `0` = none. A row Y = 3 is filled only for
November and December in many entries; January to May only for the 1945 entries; for the
first entry of a flotilla only the months from its start month are filled (Sept..Dec for 1939-09,
December only for 1941-12). Keys: stock 6399, OAE/GWX 7030.

Likely: the five names of a row are alternative patrol areas for that month and the row Y selects one of
the three (four) sets, so a patrol is assigned by picking from this pool. Two observations of the
first patrol of a new stock 1939 career with the 1st Flotilla: **grid AN47** (in the observer's screenshots of the original, 2026-12-11,
`Sept0000`, F0 D0 Y0 I0) and **grid AN16** (by an agent playing the original stock game, 2026-12-12, `Sept0004`, Y0 I4;
`notes/observed/career/career.md`): the first and the last value of the first row, so the grid is
drawn, at least among the first row. The rows grow outward (stock F0 D0 September: row 0 all AN
squares in the North Sea, rows 1 and 2 AM, AL, BF, BE squares west of the British Isles; F1 D1
April: row 2 in the South Atlantic). OpenSH draws every patrol among row 0
(twoteam/behaviour_spec_two_team.md 4.13 (A): one of the five grids the file lists for the
flotilla and month, evenly at random, at the career start and at each transfer too).
Where the named squares lie: `../world/naval-grid.md`.

## Torpedo supply `T<type>_<F><D><0|1>`
Keys exist only for torpedo types available at the date: `T0_000=60`, `T0_001=80` = type 0 (steam), flotilla 0
date 0, minimum 60 and maximum 80; `T2_000/001` = 15/20 for the electric type. Over all entries:
type 0: 68 keys, 1: 50, 2: 68, 3: 50, 4: 40, 5: 40, 6: 38, 7: 24, 8: 24, 9: 20 (type index as in
`TORPEDO_TYPE` of `boats.md`). The electric range is one quarter of the steam range in every early entry (60-80 vs 15-20;
100-120 vs 25-30) and new types appear with small ranges (0-5 for the first FaT/T III entry,
1-10, 5-20, ...) that grow with the date. Likely: a min/max count of torpedoes of that type
drawn into the base supply at that date (units: torpedoes). Not observed in play.

## Stock vs OAE vs GWX
- OAE and GWX: 8 selectable flotillas (all startable) and starting entries for every date, from
  1939-08 (a month earlier than stock) to 1945-01; more bases per flotilla (OAE F2: 4 bases;
  F3, F5: 3), new bases 760-769; `TO` changes for the 12th (South Atlantic, 942)
  and the 33rd flotilla (Black Sea, 945). Flotilla names: OAE "23rd/29th", "30th/33rd"; GWX also "7th/13th".
- First entry types: 1st 1939 IIA, 1940 IID, 1941-1944 VIIC; 2nd 1939 VIIB, 1940-41 IXB, 1942-44 IXC; 10th 1942
  IXC then 1943 IXD2 (both mods); 12th and 33rd start with IXD2 / IID.
- Month pools: same grammar, more distinct squares; the stock Sept 1939 pool for F0 D0 is `AN47 AN56 AN81
  AF87 AN16`, OAE `AN47 AN56 AN81 AO41 AO44` (differences only in some entries).

## Open questions
- Whether the original ever draws from rows 1 to 3 (the specification says five grids per flotilla and month; the
  first patrol's grid is a draw from row 0, observed twice: observer's screenshots 2026-12-11 and an agent's play 2026-12-12).
- Unit and consumer of the `T<type>_` ranges.
- Meaning of `Uboat<F>_<j>` when it includes types that the dates never use (e.g. the 7th flotilla
  lists type XXI).
- Why the stock data disagrees with the manual's flotilla table.
