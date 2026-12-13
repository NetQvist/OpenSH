# Roster: countries, unit classes and date availability

| | |
|-|-|
| **Status** | Confirmed for structure and counts (every `Roster` file parsed); Likely for how the engine uses the dates (inferred from names, ranges and the shipped manual) |
| **Provenance** | Every `.cfg` under `data/Roster` of `assets/{stock,oae,gwx}` parsed with inline Python (scratch only) and cross-checked against the unit cfgs (`Sea Air Land Submarine Ordnance`), the mission files (`notes/formats/mis/README.md`) and `notes/manual/mission-editor/*.md`. No outside documentation. |
| **Files** | `Roster`: stock 365 / OAE 2095 / GWX 1810 `.cfg` (of which 362 / 2093 / 1806 are class files and 3 / 2 / 4 are the global files `DefSide.cfg`, `English.cfg`, `German.cfg` (+ `French.cfg` in GWX)). |

Format of the files is in [notes/formats/cfg.md](../../formats/cfg.md) ("Roster"); this note catalogues what they contain.
The unit cfgs (what a class *is*) are in [unit-folders.md](unit-folders.md).

## Structure

```
data/Roster/
  DefSide.cfg                     side (neutral / allies / axis) per country and date
  English.cfg, German.cfg         [ClassNames]: localized words for the type codes (GWX also French.cfg)
  <Country>/<Category>/<ClassName>.cfg      one class file per (country, class)
```

- Countries: stock 21 folders (20 nations + `Environmental`), OAE and GWX 46 folders each (the 21 plus 25 more, listed below).
- Category folders: `Sea Submarine Air Land Ordnance`. Stock lays out all five for 20 countries (and only `Sea` for `Environmental`), so 101 folders of which **47 are empty**; OAE/GWX create only folders that hold files (172 / 174, 0 empty).
- One class file = one **(country, class)** pair. The same class appears under many countries (for example the stock fishing-boat class is filed under 19 countries), each file with its own display name, dates and hull list. A class in the unit folders has a roster file in at least one country: roster classes == unit-folder classes in all sets (100 / 304 / 338, 0 unmatched either way).
- File name == `ClassName` except for 0 files in stock, 49 in OAE and 15 in GWX (6 and 6 of them only differ in letter case, others are short aliases such as a roster file named after a nickname of the class, or a typo like a doubled letter).

### Class file keys

```
[UnitClass]
ClassName=<id>              equals the unit cfg ClassName
UnitType=<n>                same code as the unit cfg, see unit-folders.md "Unit type codes"
AppearanceDate=YYYYMMDD     class available from
DisappearanceDate=YYYYMMDD  class available until
DisplayName=<text>          label for this country (can differ per country)
[Unit 1] / [Unit 2] ...     one section per hull, numbered consecutively from 1
Name=<hull name>            a ship/boat name (not recorded here)
DOC=YYYYMMDD                date of commissioning (Likely)
DOD=YYYYMMDD                date of disposal / loss / decommissioning (Likely)
```

Verified on all files: `[Unit N]` sections carry only `Name`, `DOC`, `DOD` (stock 7832 hulls, OAE 11 499, GWX 9547; OAE has one hull without a name). Odd cases: 12 stock files use `FirstAppearanceDate` instead of `AppearanceDate` (6 of those, the South African coastal-defence land classes, also lack `DisappearanceDate` and `DisplayName`, which leaves the end open), and 3 OAE files spell `AppearanceDat`. Stock has 2 files whose hull numbering is not consecutive (one duplicated `[Unit 10]`), and 18 stock hulls have `DOC` later than `DOD` (data slips); OAE/GWX have none. A class file may hold a single "pseudo hull" (`[Unit 1]` only) for generic classes such as bunkers or fishing boats (stock: 304 of 362 files have exactly one hull); the big merchant/escort/submarine classes list hundreds (stock: one file with 2702 hulls, then 570, 545, 521, 312, 294).

### Type-code names (`English.cfg` / `German.cfg`)
`[ClassNames]` maps the generic words (`Ship Submarine Air Land Warship Merchant Ordnance`) and `TypeNNN` codes to names. Stock 49 entries (en and ge). OAE and GWX each add three keys (`Type14`, `Type15`, `Type16`) and GWX **renames** two (`Type12` Minelayer -> "Minor Warship", `Type100` Replenishment -> "Auxiliary Ship"). The full code table with evidence is in [inventory.md](inventory.md).

## How availability by date works

Evidence of four independent date layers (our note, Likely: names and ranges are clear, engine logic is not observed):

| Layer | Where | Meaning |
|-------|-------|---------|
| Side of a country | `Roster/DefSide.cfg` `[SideEntry N]` `Country`, `Side` (0 neutral, 1 allies, 2 axis per the file's own header), `StartDate`, `EndDate` | country allegiance changes over time (table below) |
| Class availability | class file `AppearanceDate` .. `DisappearanceDate` | when the class can be used (the mission editor shows only entities that exist in the displayed period, `notes/manual/mission-editor/units-ordnance.md`) |
| Hull availability | `[Unit N] DOC` .. `DOD` | when each named hull exists; selecting named hulls for a mission date is the evident purpose |
| Equipment / air groups of a class | `.eqp`/`.sns` `StartDate`/`EndDate`, cfg `[AirGroup N]` | refits and squadrons inside the unit cfgs (`unit-folders.md`) |
| Mission placement | mission `CfgDate` per unit | picks a dated version of the class (`notes/formats/mis/README.md`: equals roster `AppearanceDate` in only 29 % of units) |

Consistency checks (all files, class vs its own hull list):

| Check | Stock | OAE | GWX |
|-------|------:|----:|----:|
| class `AppearanceDate` <= earliest hull `DOC` | 357 / 362 | 2064 / 2093 | 1781 / 1806 |
| class `AppearanceDate` == earliest hull `DOC` | 349 | 1976 | 1735 |
| class `DisappearanceDate` >= latest hull `DOD` | 330 / 356 | 2048 / 2093 | 1769 / 1806 |
| class `DisappearanceDate` == latest hull `DOD` | 321 | 2004 | 1739 |

So the class window is, in the large majority, the **union of its hull windows** (our note: the class dates are derived from the hull list by the data authors, not an independent source).

Date ranges seen:

| | Appearance min / max | Disappearance min / max | classes whose disappearance is after 1945-12-31 |
|-|----------------------|-------------------------|------|
| stock | 1916-03-16 / 1944-05-02 | 1940-05-15 / 1969-01-01 | 236 of 362 files |
| OAE | 1894-01-01 / 1945-03-02 | 1940-04-09 / 1967-10-31 | 1294 of 2093 |
| GWX | 1911-09-01 / 1945-03-02 | 1939-12-17 / 1976-01-01 | 973 of 1806 |

Appearance dates before the game period (1938-01-01) are common: stock 61 files, OAE 300, GWX 191 (old hulls still in service). No class appears after 1945. The same class has different dates under different countries in 17 / 54 / 76 classes (stock/OAE/GWX): e.g. a class used by the original builder from its first hull but by another navy only from its transfer date.

### DefSide (side by country and date)

Stock: 21 countries, 54 entries. OAE and GWX: 46 countries, 127 entries each; they differ only for one country (Uruguay) and in the stock-set countries' dates by a few days. Entry lengths are 1 to 5 per country; consecutive windows share a boundary day in some cases (stock German `2` ends 1945-05-09 and the next window starts 1945-05-09; overlap of one day, parse "last/first match wins" tolerant).

Stock table (side codes 0 neutral, 1 allies, 2 axis):

| Country | Timeline (side from date) |
|---------|---------------------------|
| British | 0 from 1938-01-01; 1 from 1939-09-03; 0 from 1945-08-26 |
| American | 0; 1 from 1941-12-09; 0 from 1945-08-26 |
| German | 0; 2 from 1939-09-01; 0 from 1945-05-09 |
| Italian | 0; 2 from 1940-06-10; 0 from 1943-09-03; 1 from 1943-10-13; 0 from 1945-05-07 |
| Canadian, Australian, India, NewZealand, SouthAfrica | 0; 1 from 1939-09-11; 0 from 1945-08-26 |
| Russia | 0; 1 from 1941-06-22; 0 from 1945-08-26 |
| Poland | 0; 1 from 1939-09-02; 0 from 1945-08-26 |
| France | 0; 1 from 1939-09-03; 0 from 1940-06-26; 1 from 1944-08-26 |
| FreeFrench | 1 for the whole period |
| Netherland | 0 from 1939-09-09; 1 from 1940-05-11 |
| Norway | 0; 1 from 1940-04-11 |
| Greece | 0; 1 from 1940-11-13 |
| Brasil | 0; 1 from 1942-08-23 |
| Romania | 0; 2 from 1940-07-06; 1 from 1944-08-24 |
| Japan | 2 from 1936-10-25 to 1945-09-02 |
| Sweden, Environmental | 0 for the whole period |

OAE/GWX add the countries below (sides follow the same pattern; e.g. Finland 0, 2 from 1941-06-25, 1 from 1944-09-15, 0 from 1945-05-08; Spain neutral; RSI axis 1943-09-23..1945-04-25; RedCross neutral from 1936; Japan becomes axis on 1941-12-11 in the mod sets instead of 1936): Albania, Argentina, Belgium, Bulgaria, Colombia, Croatia, Denmark, Egypt, Estonia, Finland, Honduras, Hungary, Ireland, Latvia, Lithuania, Mexico, Panama, Portugal, RSI, RedCross, Spain, Turkey, Uruguay, Venezuela, Yugoslavia.

## Stock roster: class table (100 classes)

Dates are the class window; where one class has different windows under different countries, the range (earliest .. latest) is given. Hull entries = total `[Unit N]` sections over all countries filing the class. Country codes: US American, AU Australian, BR Brasil, GB British, CA Canadian, ENV Environmental, FR France, FF FreeFrench, DE German, GR Greece, IN India, IT Italian, JP Japan, NL Netherland, NZ NewZealand, NO Norway, PL Poland, RO Romania, RU Russia, ZA SouthAfrica, SE Sweden.

| Category | Type | ClassName | Countries | AppearanceDate (range over countries) | DisappearanceDate (range) | Hull entries |
|---|---:|---|---|---|---|---:|
| Sea | 0 | PCTrawler | 19 countries | 1938-01-01 | 1945-12-01 | 19 |
| Sea | 0 | PTElco | GB,US | 1938-01-01 | 1946-01-01 | 288 |
| Sea | 0 | PTSchnellboot | DE | 1932-06-20 | 1946-01-01 | 217 |
| Sea | 1 | COFlower | 8 countries | 1939-02-14 .. 1941-07-26 | 1945-12-01 .. 1946-01-01 | 215 |
| Sea | 2 | FFBlackSwan | GB,IN | 1939-11-03 | 1946-01-01 | 32 |
| Sea | 3 | DEBuckley | US | 1943-01-09 | 1968-06-01 | 102 |
| Sea | 3 | DEEvarts | US | 1942-07-24 | 1946-02-01 | 72 |
| Sea | 3 | DEJCButler | US | 1943-06-16 | 1968-06-01 | 87 |
| Sea | 3 | DERiver | AU,CA,FF,GB | 1942-05-19 .. 1943-11-18 | 1945-12-01 .. 1966-02-01 | 136 |
| Sea | 4 | DDCClass | CA,GB | 1938-01-01 | 1945-12-31 | 69 |
| Sea | 4 | DDClemson | CA,GB,US | 1918-01-01 .. 1940-09-24 | 1945-06-11 .. 1945-12-31 | 132 |
| Sea | 4 | DDFletcher | US | 1942-02-04 | 1967-06-01 | 175 |
| Sea | 4 | DDHuntI | GB,GR,PL | 1937-06-08 | 1946-01-01 | 25 |
| Sea | 4 | DDHuntII | GB | 1940-06-01 | 1946-01-01 | 32 |
| Sea | 4 | DDHuntIII | GB | 1941-06-01 | 1946-01-01 | 28 |
| Sea | 4 | DDJClass | GB | 1938-01-01 | 1945-12-01 | 50 |
| Sea | 4 | DDSoldati | IT | 1938-06-30 | 1949-02-21 | 17 |
| Sea | 4 | DDSomers | US | 1937-03-13 | 1947-01-01 | 12 |
| Sea | 4 | DDTribal | CA,GB | 1937-06-08 .. 1943-01-01 | 1945-12-01 .. 1969-01-01 | 30 |
| Sea | 4 | DDType34 | DE | 1935-08-18 | 1945-12-01 | 16 |
| Sea | 4 | DDV&W | AU,GB,RO | 1919-01-01 .. 1938-06-30 | 1940-05-15 .. 1949-02-21 | 60 |
| Sea | 6 | CLDido | GB | 1939-01-01 | 1946-01-01 | 11 |
| Sea | 6 | CLFiji | GB | 1939-01-01 | 1946-01-01 | 11 |
| Sea | 7 | CAHipper | DE | 1939-11-30 | 1945-12-01 | 4 |
| Sea | 8 | CVEBogue | GB,US | 1942-09-15 | 1960-01-01 | 12 |
| Sea | 8 | CVECasablanca | US | 1943-07-08 | 1947-01-01 | 50 |
| Sea | 9 | CVIllustrious | GB | 1939-01-01 | 1954-12-15 | 6 |
| Sea | 11 | BBBismarck | DE | 1940-08-24 | 1944-11-12 | 2 |
| Sea | 11 | BBKingGeorgeV | GB | 1940-12-11 | 1955-12-31 | 5 |
| Sea | 11 | BBNelson | GB | 1927-09-01 | 1947-12-01 | 2 |
| Sea | 11 | BBRevenge | GB | 1916-03-16 | 1948-03-01 | 5 |
| Sea | 13 | BrAuxCruiser | GB | 1939-01-01 | 1945-12-01 | 52 |
| Sea | 13 | GeAuxCruiser | DE | 1939-11-30 | 1942-09-27 | 9 |
| Sea | 101 | OTMS | GB,US | 1938-01-01 .. 1939-01-01 | 1946-01-01 .. 1947-01-01 | 122 |
| Sea | 101 | OTMST2 | GB,US | 1938-01-01 .. 1942-08-01 | 1945-12-01 .. 1946-01-01 | 546 |
| Sea | 101 | OTSF | GB,GR,JP,US | 1938-01-01 | 1947-01-01 | 4 |
| Sea | 102 | C3Cargo | GB,US | 1938-01-01 .. 1940-01-01 | 1947-01-01 | 295 |
| Sea | 102 | KLS | GB,GR,JP,US | 1938-01-01 | 1947-01-01 | 368 |
| Sea | 102 | KSQ | 19 countries | 1938-01-01 | 1947-01-01 | 19 |
| Sea | 102 | KSS | 19 countries | 1938-01-01 | 1947-01-01 | 19 |
| Sea | 102 | LL | GB,US | 1941-09-27 .. 1943-01-01 | 1947-01-01 | 2756 |
| Sea | 102 | VV | US | 1942-02-28 | 1947-01-01 | 521 |
| Sea | 103 | LST | GB,US | 1938-01-01 | 1947-01-01 | 2 |
| Sea | 103 | PPL | GB,US | 1938-01-01 | 1947-01-01 | 108 |
| Sea | 103 | TR | GB,US | 1938-01-01 | 1945-12-01 | 2 |
| Sea | 104 | FishingBoat | 19 countries | 1938-01-01 | 1945-12-01 | 19 |
| Sea | 104 | FishingBoat1 | 19 countries | 1938-01-01 | 1945-12-01 | 19 |
| Sea | 104 | FishingBoat2 | 19 countries | 1938-01-01 | 1945-12-01 | 19 |
| Sea | 104 | TugBoat | 19 countries | 1938-01-01 | 1945-12-01 | 19 |
| Sea | 105 | Iceberg | ENV | 1918-01-01 | 1948-01-01 | 1 |
| Sea | 105 | IcebergM1 | ENV | 1918-01-01 | 1948-01-01 | 1 |
| Sea | 105 | IcebergM2 | ENV | 1918-01-01 | 1948-01-01 | 1 |
| Sea | 105 | IcebergM3 | ENV | 1918-01-01 | 1948-01-01 | 1 |
| Sea | 105 | IcebergS1 | ENV | 1918-01-01 | 1948-01-01 | 1 |
| Sea | 105 | IcebergS2 | ENV | 1918-01-01 | 1948-01-01 | 1 |
| Sea | 105 | IcebergS3 | ENV | 1918-01-01 | 1948-01-01 | 1 |
| Submarine | 200 | SSTypeIIA | DE | 1932-06-20 | 1944-08-07 | 6 |
| Submarine | 200 | SSTypeIID | DE | 1939-11-16 | 1945-05-02 | 16 |
| Submarine | 200 | SSTypeIXB | DE | 1939-04-15 | 1944-04-11 | 14 |
| Submarine | 200 | SSTypeIXC | DE | 1941-12-01 | 1950-01-01 | 87 |
| Submarine | 200 | SSTypeIXD2 | DE | 1942-03-07 | 1946-02-12 | 30 |
| Submarine | 200 | SSTypeVIIB | DE | 1938-06-25 | 1943-03-04 | 24 |
| Submarine | 200 | SSTypeVIIC | DE | 1940-07-30 | 1945-05-08 | 570 |
| Submarine | 200 | SSTypeXXI | DE | 1944-05-02 | 1945-12-31 | 118 |
| Air | 300 | FBHurricaneMk1 | CA,GB,RO | 1937-01-01 | 1948-01-01 | 3 |
| Air | 300 | FBMesserschmittBF109 | DE,IT,RO | 1935-12-01 | 1948-01-01 | 3 |
| Air | 300 | FBP38 | US | 1941-06-01 | 1948-01-01 | 1 |
| Air | 301 | LBB24Liberator | CA,GB,US | 1940-06-01 .. 1941-09-01 | 1948-01-01 | 3 |
| Air | 301 | LBJU88 | DE,IT,RO | 1939-08-01 | 1948-01-01 | 3 |
| Air | 301 | LBSM79Sparviero | IT | 1937-01-01 | 1948-01-01 | 1 |
| Air | 302 | DBJU87Stuka | DE,IT,RO | 1937-01-01 | 1948-01-01 | 3 |
| Air | 303 | TBAvenger | GB,US | 1942-05-01 | 1948-01-01 | 2 |
| Air | 303 | TBSSwordfish | GB | 1937-01-01 | 1948-01-01 | 1 |
| Air | 304 | LBSFW200 | DE | 1940-04-01 | 1948-01-01 | 1 |
| Air | 304 | LBSPBYCatalina | CA,GB,US | 1938-01-01 .. 1940-06-01 | 1948-01-01 | 3 |
| Air | 304 | LBSSunderlandMKIII | GB | 1942-02-01 | 1948-01-01 | 1 |
| Air | 304 | LBWell | CA,GB | 1942-04-01 | 1948-01-01 | 2 |
| Land | 403 | CDBunkerLarge | 11 countries | 1938-01-01 | 1948-01-01 | 11 |
| Land | 403 | CDBunkerMedium | 11 countries | 1938-01-01 | 1948-01-01 | 11 |
| Land | 403 | CDBunkerSmall | 11 countries | 1938-01-01 | 1948-01-01 | 11 |
| Land | 403 | CDSearchLight | 11 countries | 1938-01-01 | 1948-01-01 | 11 |
| Land | 404 | CDAAPlatform | 11 countries | 1938-01-01 | 1948-01-01 | 11 |
| Land | 406 | LargeAirBaseCa | CA | 1938-01-01 | 1948-01-01 | 1 |
| Land | 406 | LargeAirBaseGB | GB | 1938-01-01 | 1948-01-01 | 1 |
| Land | 406 | LargeAirBaseGe | DE | 1938-01-01 | 1948-01-01 | 1 |
| Land | 406 | LargeAirBaseIt | IT | 1938-01-01 | 1948-01-01 | 1 |
| Land | 406 | LargeAirBaseUS | US | 1938-01-01 | 1948-01-01 | 1 |
| Land | 406 | NormalAirBaseCa | CA | 1938-01-01 | 1948-01-01 | 1 |
| Land | 406 | NormalAirBaseGB | GB | 1938-01-01 | 1948-01-01 | 1 |
| Land | 406 | NormalAirBaseGe | DE | 1938-01-01 | 1948-01-01 | 1 |
| Land | 406 | NormalAirBaseIt | IT | 1938-01-01 | 1948-01-01 | 1 |
| Land | 406 | NormalAirBaseUS | US | 1938-01-01 | 1948-01-01 | 1 |
| Land | 406 | SmallAirBaseCa | CA | 1938-01-01 | 1948-01-01 | 1 |
| Land | 406 | SmallAirBaseGB | GB | 1938-01-01 | 1948-01-01 | 1 |
| Land | 406 | SmallAirBaseGe | DE | 1938-01-01 | 1948-01-01 | 1 |
| Land | 406 | SmallAirBaseIt | IT | 1938-01-01 | 1948-01-01 | 1 |
| Land | 406 | SmallAirBaseUS | US | 1938-01-01 | 1948-01-01 | 1 |
| Land | 407 | NavalBase | 11 countries | 1938-01-01 | 1948-01-01 | 11 |
| Ordnance | 500 | Minefield | 15 countries | 1937-01-01 | 1948-01-01 | 15 |
| Ordnance | 501 | AntiSubNet | 15 countries | 1937-01-01 | 1948-01-01 | 15 |

Reading the table: 237 of 362 stock class files start exactly on `1938-01-01` (the start of the game period): generic craft (bunkers, bases, fishing boats, minefields) and many merchant classes; named combatant classes carry real in-service dates. Sea class files end mostly on `1945-12-01` (107), `1947-01-01` (58) or `1946-01-01` (21); aircraft, land units and ordnance use `1948-01-01` as a catch-all end.

## Country coverage (class files by category)

Counts are class files (not distinct classes) per country folder.

### Stock

| Country | Sea | Submarine | Air | Land | Ordnance | Class files | Hull entries |
|---|---:|---:|---:|---:|---:|---:|---:|
| American | 26 | - | 4 | 9 | 2 | 41 | 5403 |
| Australian | 10 | - | - | 6 | 2 | 18 | 29 |
| Brasil | 7 | - | - | - | 2 | 9 | 9 |
| British | 36 | - | 7 | 9 | 2 | 54 | 884 |
| Canadian | 12 | - | 4 | 9 | 2 | 27 | 176 |
| Environmental | 7 | - | - | - | - | 7 | 7 |
| France | 7 | - | - | 6 | 2 | 15 | 15 |
| FreeFrench | 2 | - | - | - | - | 2 | 2 |
| German | 12 | 8 | 4 | 9 | 2 | 35 | 1135 |
| Greece | 11 | - | - | - | 2 | 13 | 13 |
| India | 9 | - | - | - | - | 9 | 9 |
| Italian | 8 | - | 4 | 9 | 2 | 23 | 39 |
| Japan | 9 | - | - | - | 2 | 11 | 11 |
| Netherland | 7 | - | - | - | - | 7 | 7 |
| NewZealand | 7 | - | - | - | - | 7 | 7 |
| Norway | 8 | - | - | 6 | 2 | 16 | 16 |
| Poland | 8 | - | - | 6 | 2 | 16 | 16 |
| Romania | 8 | - | 4 | - | 2 | 14 | 15 |
| Russia | 7 | - | - | 6 | 2 | 15 | 15 |
| SouthAfrica | 8 | - | - | 6 | - | 14 | 14 |
| Sweden | 7 | - | - | - | 2 | 9 | 9 |

Observations (stock): only 6 countries have aircraft files (American, British, Canadian, German, Italian, Romania); only 1 country has submarines (German, all 8 playable boats); the `Environmental` folder holds the 7 iceberg classes; every other country has the generic civil craft (fishing boats, small merchant, tug, armed trawler), coastal defence land units and the mine/net ordnance. A country's navy therefore consists of what its folder lists plus the generic shared classes.

### OAE (46 countries, 2093 class files, 304 classes, 11 499 hulls)

| Country | Sea | Submarine | Air | Land | Ordnance | Class files | Hull entries |
|---|---:|---:|---:|---:|---:|---:|---:|
| Albania | 6 | - | - | 1 | 2 | 9 | 9 |
| American | 116 | 1 | 8 | 11 | 2 | 138 | 2847 |
| Argentina | 18 | - | 1 | 1 | 2 | 22 | 23 |
| Australian | 79 | - | 10 | 8 | 2 | 99 | 256 |
| Belgium | 21 | - | 1 | 1 | 2 | 25 | 26 |
| Brasil | 53 | - | 4 | 7 | 2 | 66 | 75 |
| British | 138 | 3 | 14 | 14 | 2 | 171 | 2072 |
| Bulgaria | 8 | - | 2 | 2 | 2 | 14 | 14 |
| Canadian | 90 | - | 10 | 9 | 2 | 111 | 805 |
| Colombia | 16 | - | - | 6 | 2 | 24 | 25 |
| Croatia | 12 | - | 1 | 6 | 2 | 21 | 238 |
| Denmark | 44 | - | - | 6 | 2 | 52 | 111 |
| Egypt | 6 | - | 1 | 1 | - | 8 | 8 |
| Environmental | 16 | 3 | - | 6 | - | 25 | 31 |
| Estonia | 8 | - | - | 1 | 2 | 11 | 11 |
| Finland | 39 | - | 4 | 7 | 2 | 52 | 274 |
| France | 30 | - | 1 | 7 | 2 | 40 | 107 |
| FreeFrench | 21 | - | 2 | 7 | - | 30 | 50 |
| German | 48 | 14 | 8 | 13 | 2 | 85 | 1131 |
| Greece | 61 | 1 | 1 | 6 | 2 | 71 | 143 |
| Honduras | 10 | - | - | 1 | - | 11 | 11 |
| Hungary | 11 | - | 3 | 6 | 2 | 22 | 23 |
| India | 75 | - | 4 | 6 | 2 | 87 | 113 |
| Ireland | 21 | - | 1 | 6 | 2 | 30 | 32 |
| Italian | 28 | 1 | 4 | 10 | 2 | 45 | 78 |
| Japan | 21 | - | 2 | 8 | 2 | 33 | 34 |
| Latvia | 7 | - | - | 6 | 2 | 15 | 15 |
| Lithuania | 7 | - | - | 6 | 2 | 15 | 15 |
| Mexico | 8 | - | - | 6 | 2 | 16 | 16 |
| Netherland | 76 | 2 | 3 | 6 | 2 | 89 | 675 |
| NewZealand | 25 | - | 8 | 7 | 2 | 42 | 57 |
| Norway | 78 | - | 1 | 6 | 2 | 87 | 108 |
| Panama | 36 | - | - | 6 | 2 | 44 | 54 |
| Poland | 19 | - | 2 | 6 | 2 | 29 | 33 |
| Portugal | 22 | - | 2 | 6 | 2 | 32 | 34 |
| RSI | 15 | - | 2 | 7 | 2 | 26 | 27 |
| RedCross | 1 | - | - | 6 | 2 | 9 | 9 |
| Romania | 23 | - | 5 | 7 | 2 | 37 | 256 |
| Russia | 69 | 1 | 4 | 8 | 2 | 84 | 525 |
| SouthAfrica | 71 | - | 8 | 6 | 2 | 87 | 97 |
| Spain | 27 | - | 3 | 9 | 2 | 41 | 43 |
| Sweden | 44 | - | - | 6 | 2 | 52 | 578 |
| Turkey | 20 | - | 1 | 6 | 2 | 29 | 136 |
| Uruguay | 16 | - | - | 1 | - | 17 | 17 |
| Venezuela | 16 | - | - | 1 | - | 17 | 17 |
| Yugoslavia | 12 | - | 3 | 6 | 2 | 23 | 240 |

### GWX (46 countries, 1806 class files, 338 classes, 9547 hulls)

| Country | Sea | Submarine | Air | Land | Ordnance | Class files | Hull entries |
|---|---:|---:|---:|---:|---:|---:|---:|
| Albania | 10 | - | - | 1 | 2 | 13 | 13 |
| American | 75 | 1 | 18 | 15 | 2 | 111 | 2699 |
| Argentina | 22 | - | 2 | 1 | 2 | 27 | 27 |
| Australian | 44 | - | 12 | 8 | 2 | 66 | 164 |
| Belgium | 26 | - | 1 | 1 | 2 | 30 | 30 |
| Brasil | 27 | - | 6 | 7 | 2 | 42 | 42 |
| British | 90 | 3 | 27 | 18 | 2 | 140 | 1666 |
| Bulgaria | 13 | - | 4 | 2 | 2 | 21 | 21 |
| Canadian | 54 | - | 14 | 10 | 2 | 80 | 793 |
| Colombia | 19 | - | - | 6 | 2 | 27 | 27 |
| Croatia | 15 | - | 2 | 6 | 2 | 25 | 25 |
| Denmark | 30 | - | - | 6 | 2 | 38 | 91 |
| Egypt | 12 | - | 2 | 1 | - | 15 | 15 |
| Environmental | 21 | 3 | - | 1 | - | 25 | 31 |
| Estonia | 10 | - | - | 1 | 2 | 13 | 13 |
| Finland | 25 | - | 7 | 7 | 2 | 41 | 41 |
| France | 28 | - | 1 | 6 | 2 | 37 | 101 |
| FreeFrench | 21 | - | 2 | 6 | - | 29 | 68 |
| German | 57 | 14 | 12 | 17 | 2 | 102 | 1264 |
| Greece | 35 | 1 | 2 | 6 | 2 | 46 | 123 |
| Honduras | 15 | - | - | 1 | - | 16 | 16 |
| Hungary | 14 | - | 4 | 6 | 2 | 26 | 26 |
| India | 18 | - | 4 | 6 | 2 | 30 | 38 |
| Ireland | 26 | - | 2 | 6 | 2 | 36 | 37 |
| Italian | 29 | 1 | 7 | 11 | 2 | 50 | 124 |
| Japan | 24 | - | 3 | 8 | 2 | 37 | 37 |
| Latvia | 9 | - | - | 6 | 2 | 17 | 17 |
| Lithuania | 8 | - | - | 6 | 2 | 16 | 16 |
| Mexico | 12 | - | 1 | 6 | 2 | 21 | 21 |
| Netherland | 42 | 2 | 5 | 6 | 2 | 57 | 578 |
| NewZealand | 23 | - | 10 | 7 | 2 | 42 | 51 |
| Norway | 43 | - | 2 | 6 | 2 | 53 | 67 |
| Panama | 23 | - | - | 6 | 2 | 31 | 31 |
| Poland | 25 | - | 3 | 6 | 2 | 36 | 39 |
| Portugal | 28 | - | 2 | 6 | 2 | 38 | 42 |
| RSI | 18 | - | 2 | 7 | 2 | 29 | 29 |
| RedCross | 1 | - | - | 6 | 2 | 9 | 9 |
| Romania | 29 | - | 6 | 7 | 2 | 44 | 48 |
| Russia | 34 | 1 | 6 | 9 | 2 | 52 | 201 |
| SouthAfrica | 19 | - | 10 | 6 | 2 | 37 | 37 |
| Spain | 35 | - | 5 | 10 | 2 | 52 | 53 |
| Sweden | 31 | - | - | 6 | 2 | 39 | 560 |
| Turkey | 27 | - | 3 | 6 | 2 | 38 | 144 |
| Uruguay | 22 | - | 1 | 1 | - | 24 | 24 |
| Venezuela | 21 | - | - | 1 | - | 22 | 22 |
| Yugoslavia | 15 | - | 3 | 6 | 2 | 26 | 26 |

## Stock vs OAE vs GWX
- **Scale**: 362 -> 2093 / 1806 class files; hull entries 7832 -> 11 499 / 9547; 100 -> 304 / 338 distinct classes; 21 -> 46 countries; DefSide 54 -> 127 entries.
- Mod rosters have no empty folders and many more per-country variants of the same class (the larger the navy, the more files: British 171 / 140, American 138 / 111).
- The mods add the `Type14..16` code names; GWX relabels two. Both mods re-assign `UnitType` for some stock classes (icebergs 105 -> 16, a few aircraft and the coastal-defence land units; see `inventory.md`); the roster files follow the unit cfg of their own data set (the roster `UnitType` equals the unit cfg `UnitType` in every class, 0 mismatches checked by class name).
- Roster aliases: 49 (OAE) / 15 (GWX) files whose file name differs from `ClassName`.

## Open questions
- Whether the engine filters class availability only by the class window or also by the hull `DOC`/`DOD` (the data only shows they are consistent).
- Whether a missing `DisappearanceDate` (6 stock files) means open-ended.
- How `DefSide` windows with a shared boundary day are resolved.
- How the mission-editor roster tabs map to `Roster/<Country>/<Category>`; whether the editor lists by country or by side.
- Whether `DisplayName` of different countries is used in the UI beyond the editor (mission `Name` = display name + `#k`, `notes/formats/mis/README.md`).
