# Units: inventory of the unit folders (Sea, Air, Land, Submarine, Ordnance)

| | |
|-|-|
| **Status** | Confirmed for counts, files and cfg values (every unit folder of all three sets was parsed); Likely for the meaning of type codes beyond the roster names |
| **Provenance** | All unit folders under `data/{Sea,Air,Land,Submarine,Ordnance}` of `assets/{stock,oae,gwx}` listed and their `[Unit]` cfg parsed with inline Python (scratch only); nationality from `Roster` (`roster.md`); names from `<Type>/EnglishNames.cfg`; cross-checked with `notes/formats/{cfg,eqp,sns}.md` and `notes/manual/uboat-types.md`. |
| **Files** | Unit folders: stock 100 / OAE 304 / GWX 338 (Sea 56/200/186, Air 13/32/69, Land 21/48/58, Submarine 8/22/23, Ordnance 2/2/2). |

What the data *contains*; the file formats are in `notes/formats/`. Playable boats: [submarines.md](submarines.md).
Roster/date availability: [roster.md](roster.md). Shared components: [library.md](library.md).

## Folder layout and naming

- A unit is a folder `data/<Category>/<Folder>/` holding files named after the folder: `<Folder>.cfg` (identity and stats) plus companions. `ClassName` (key in the cfg) is the **class id** used by names files, roster files and missions; it is different from the folder name (folder `NBB_Bismark`, class `BBBismarck`). Class ids are unique inside each set (no duplicates), 100 / 304 / 338.
- Folder prefix scheme (stock): Sea `N` + letters that are mostly hull-type abbreviations (`BB`, `CA`, `CL`, `CVE`, `DD`, `DE`, `PT`, ...), Air `A` + role letters (`FB`, `LB`, `LBS`, `TB`, `TBS`, `DB` as in the class ids), Land `L` + role (`AB` air base, `CD` coastal defence, `NB` naval base, `AA`), Submarine `NSS_Uboat<type>`. Folder names carry no nationality; **nationality = the roster country folders that file the class** (table column "Roster countries").
- Case: file names inside a folder keep the folder's base name but case differs in places (`NF_Boat_shp.tga` in folder `NF_boat`); compare case-insensitively.
- Names files (`<Category>/EnglishNames.cfg`, `GermanNames.cfg`, GWX `FrenchNames.cfg`): `[Names] ClassName=<display name>`.
- A roster class file exists for every unit class (`roster.md`).

### Companion files by category (stock; baseline of a complete unit)

| Ext | Content (see) | Sea | Air | Land | Submarine | Ordnance |
|-----|---------------|:---:|:---:|:----:|:---------:|:--------:|
| `.cfg` | identity, stats (`notes/formats/cfg.md`) | all | all | all | all | all |
| `.dat` | model (`notes/formats/dat/README.md`) | all | all | all | all | - |
| `.eqp` | mounted equipment (`notes/formats/eqp.md`) | all | all | all | all | all (empty comment files) |
| `.sns` | sensors (`notes/formats/sns.md`) | all | all | all | all | - |
| `.sim`, `.zon` | behaviour, damage zones | all | all | 5 (the coastal-defence units) | all | - |
| `.dsd` | sound attachments | 49 of 56 | all | - | all | - |
| `.val` | wake/spray/damage effects | 49 of 56 | - | - | all | - |
| `_en.log`, `_ge.log` | museum text (`notes/formats/log.md`) | 49 | all | - | all | - |
| `_shp.tga` | ship picture | 49 | all | all | all | - |
| `_sil.tga` | silhouette | 49 | - | - | - | - |
| `.cam` | cameras (`notes/formats/cam.md`) | - | - | - | all (8) | - |
| `_T01.._T04.tga` | alternative textures (name pattern, Likely: skin variants) | 14 units | - | - | - | - |

Aircraft have no `.val`/`.sil`; land units have only `.cfg .dat .eqp .sns _shp.tga` (+ `.sim .zon` for the five coastal-defence units); icebergs (7) have no `.dsd .val .log .shp .sil` and look like pure props; ordnance has only `.cfg` and an empty `.eqp`.

Counts of companion files over the unit folders (the three sets; `shp` and `sil` are the `_shp.tga`/`_sil.tga` pictures; `en/ge/fr` the museum logs):

| Set | Category (folders) | dat | sim | zon | dsd | val | eqp | sns | en | ge | fr | shp | sil | cam |
|-----|--------------------|----:|----:|----:|----:|----:|----:|----:|----:|----:|----:|----:|----:|----:|
| stock | Sea (56) | 56 | 56 | 56 | 49 | 49 | 56 | 56 | 49 | 49 | - | 49 | 49 | - |
| stock | Air (13) | 13 | 13 | 13 | 13 | - | 13 | 13 | 13 | 13 | - | 13 | - | - |
| stock | Land (21) | 21 | 5 | 5 | - | - | 21 | 21 | - | - | - | 21 | - | - |
| stock | Submarine (8) | 8 | 8 | 8 | 8 | 8 | 8 | 8 | 8 | 8 | - | 8 | - | 8 |
| stock | Ordnance (2) | - | - | - | - | - | 2 | - | - | - | - | - | - | - |
| OAE | Sea (200) | 200 | 200 | 200 | 192 | 185 | 198 | 194 | 183 | - | - | 193 | 185 | 9 |
| OAE | Air (32) | 32 | 32 | 32 | 30 | - | 31 | 31 | 30 | - | - | 32 | - | - |
| OAE | Land (48) | 48 | 11 | 11 | 3 | 2 | 45 | 45 | - | - | - | 45 | - | - |
| OAE | Submarine (22) | 22 | 21 | 21 | 21 | 21 | 22 | 22 | 20 | 13 | 4 | 19 | - | 13 |
| GWX | Sea (186) | 186 | 183 | 185 | 176 | 170 | 183 | 180 | 176 | 166 | 173 | 180 | 170 | - |
| GWX | Air (69) | 69 | 69 | 69 | 67 | - | 68 | 68 | 66 | 66 | 62 | 68 | - | - |
| GWX | Land (58) | 58 | 8 | 8 | 3 | 2 | 57 | 57 | - | - | - | 58 | - | - |
| GWX | Submarine (23) | 23 | 22 | 22 | 22 | 22 | 23 | 23 | 21 | 21 | 20 | 20 | - | 8 |

Notes: the OAE mod ships no German-language logs for ships/aircraft (49 stock `_ge.log` and 2 `_en.log` of the shared units are not carried over) and keeps `.cam` for 13 submarines; GWX adds French logs (`_fr.log`, 173 ships). The zero-length `.dat` files of the mods are not in the unit folders (0 found). Stock `.sim/.zon` are missing for the 15 air bases + naval base because those units have no simulated model, only a placeholder `.dat`.

### Recognition manual: which Sea units have a silhouette

The Sea units without `<Folder>_sil.tga` are exactly the props, in every set (our check of
the folders, 2026-12-14): stock 7 of 56 (the icebergs, `UnitType` 105); OAE 15 of 200 (the
icebergs now 16, six buoys `Buoy_*` 105, the drifting mine `Min` 14, a seaplane in the Sea folder 105);
GWX 16 of 186 (icebergs 16, the same six buoys 105, three Churchill barrier parts 105). So
49 / 185 / 170 units have one. Every silhouette is named after its folder (GWX `NCAC` holds
a second, unused one). Other signals agree less well: `RenownAwarded` is missing on the
icebergs and buoys but set on the barriers, the mine and the seaplane; the roster's
"Environmental" nation also lists real ships in the packs (tug, fishing boat, supply ships).
Floating docks and harbour craft (`UnitType` 12) and the lightship (105) have silhouettes.

## Unit cfg content (key coverage)

Per `notes/formats/cfg.md`. What the unit cfgs actually carry, by category (stock):

| Category | `[Unit]` keys present | Extra sections |
|----------|-----------------------|----------------|
| Sea | `ClassName UnitType MaxSpeed Length Width Mast Draft Displacement RenownAwarded` (icebergs: only `ClassName UnitType MaxSpeed`) | `[2DCompartments]` (damage-screen layout, 4-6 compartments), `[AirGroup N]` on carriers (`NCVE_*`, `NCV_Illustrious`: Hurricane/Swordfish/Avenger squadrons per date window) |
| Air | `ClassName UnitType MaxSpeed MinSpeed MaxRadius Length Width RenownAwarded` (speed on a 120-390 scale, unit not established; radius probably km; Length/Width = fuselage length/wing span, Likely) | `[Loadout N]` (1-3 per type: bomb loads, depth charges) |
| Land | `ClassName UnitType MaxSpeed MinSpeed Length Width (RenownAwarded)`; air bases carry no renown | `[AirGroup N]` (2-4 per air base: dated squadron lists, e.g. fighter, patrol, bomber classes with counts), `[Loadout N]` on the AA platform |
| Submarine | `ClassName HumanPlayable Interior UnitType MaxSpeed MaxSpeedSubmerged Length Width RenownAwarded` (stock has **no** `Displacement` or `Mast`, and `Draft` only on the XXI) | `[Salvo]`, `[Properties]`, `[EngineProperties]` (`submarines.md`) |
| Ordnance | `ClassName UnitType MaxSpeed` | - |

Data quirks seen in the unit cfgs: one OAE ship has a decimal comma in `Length` (`277,5`); a couple of keys are mixed-case; the stock land units have placeholder `Length`/`Width` (`11.5 x 13.8` is shared by five unrelated units and by an aircraft: copy of a template) or `1 x 1` (bases).

## Unit type codes (`UnitType`)

The Roster files `English.cfg`/`German.cfg` (`[ClassNames] TypeNNN=`) give names for the codes; the table adds how many units use each code per set. Category folders and code ranges agree in all three sets: **Sea 0-16 and 100-105, Submarine 200 and 203, Air 300-306, Land 403-408, Ordnance 500-501** (mission files use the same codes, `notes/formats/mis/README.md`, which also shows a few extra Land-folder codes).

| Code | Name in Roster `English.cfg` | Units stock | OAE | GWX |
|---:|---|---:|---:|---:|
| 0 | Patrol Craft | 3 | 6 | 18 |
| 1 | Corvette | 1 | 3 | 4 |
| 2 | Frigate | 1 | 2 | 3 |
| 3 | Destroyer Escort | 4 | 7 | 9 |
| 4 | Destroyer | 12 | 16 | 22 |
| 5 | Minesweeper | - | 1 | 2 |
| 6 | Light Cruiser | 2 | 7 | 6 |
| 7 | Heavy Cruiser | 1 | 6 | 9 |
| 8 | Escort Carrier | 2 | 4 | 4 |
| 9 | Fleet Carrier | 1 | 5 | 3 |
| 10 | Battlecruiser | - | 3 | 3 |
| 11 | Battleship | 4 | 9 | 10 |
| 12 | Minelayer (GWX: Minor Warship) | - | 4 | 7 |
| 13 | Auxiliary Cruiser | 2 | 3 | - |
| 14 | Drifting Mine (mods only) | - | 1 | - |
| 15 | (blank / "-") | - | - | - |
| 16 | Iceberg (GWX), "-" (OAE) | - | 7 | 7 |
| 100 | Replenishment (GWX: Auxiliary Ship) | - | 2 | 6 |
| 101 | Tanker | 3 | 16 | 10 |
| 102 | Cargo | 6 | 50 | 17 |
| 103 | Troop Transport | 3 | 17 | 11 |
| 104 | Coastal Vessel | 4 | 23 | 25 |
| 105 | Environmental | 7 | 8 | 10 |
| 200 | Submarine | 8 | 19 | 20 |
| 201 | Replenishment Submarine | - | - | - |
| 202 | Missile Submarine | - | - | - |
| 203 | Environmental | - | 3 | 3 |
| 300 | Fighter | 3 | 7 | 9 |
| 301 | Bomber | 3 | 7 | 17 |
| 302 | Dive Bomber | 1 | 7 | 10 |
| 303 | Torpedo Bomber | 2 | 2 | 13 |
| 304 | Patrol | 4 | 6 | 17 |
| 305 | Helicopter | - | 1 | 1 |
| 306 | Environmental | - | 2 | 2 |
| 400 | Vehicle | - | - | - |
| 401 | Tank | - | - | - |
| 402 | Armored Personnel Carrier | - | - | - |
| 403 | Artillery | 4 | - | - |
| 404 | Antiaircraft | 1 | - | - |
| 405 | Missile | - | - | - |
| 406 | Airbase | 15 | 33 | 48 |
| 407 | Naval Base | 1 | 1 | 1 |
| 408 | Environmental | - | 14 | 9 |
| 500 | (none in Roster English.cfg) | 1 | 1 | 1 |
| 501 | (none in Roster English.cfg) | 1 | 1 | 1 |

Resolution of the open points from `notes/formats/cfg.md` (our notes, each with its evidence):

- **0-4 and 6-9, 11**: the roster names fit the folders (patrol craft = PT boats and armed trawlers; 3 = `DE*` destroyer escorts; 4 = `DD*`; 6 = `CL*`; 7 = `CAHipper`; 8 = `CVE*`; 9 = `CVIllustrious`; 11 = `BB*`). Confirmed.
- **5 Minesweeper, 10 Battlecruiser, 12 Minelayer**: no stock unit; mods use 5 for small Sperrbrecher/trawler sweepers, 10 for `BCHood`, `BCRepulse`, `BCGrafSpee`, `BCDeutschland`, `SchlwHolst`. Code 12 is a **catch-all for minor/harbour warships** in the mods: floating docks (`BuV_Dock1/2`), depot ships (`DS`, `SD`), landing craft, a rescue launch; GWX renames 12 to "Minor Warship". Likely.
- **13 Auxiliary Cruiser**: stock `GeAuxCruiser`, `BrAuxCruiser` (armed merchant raiders/cruisers, 155-167 m, 13 850-17 600 t). OAE keeps 13 and adds `NACP`, `AMCRawalpindi`; GWX moves the two stock classes to 100.
- **14 Drifting Mine** (OAE only): the unit `Min` (2.1 m, speed 1, displacement 1). Confirmed by the OAE roster name table.
- **15**: no unit uses it in any set; name entry blank in the mod rosters.
- **16 Iceberg**: both mods move the seven iceberg classes from stock code 105 to 16 (GWX names code 16 "Iceberg"; OAE leaves the name "-"). Confirmed.
- **100 Replenishment / Auxiliary Ship**: no stock unit; supply/ammunition ships (`AMM`, `NFAD`) in OAE; GWX adds the auxiliary cruisers, a coal freighter and a collier. 
- **101-104**: tanker, cargo, troop transport (also `LST`, liners `PPL`, troopship `TR`), coastal vessel (tug, fishing boats, trawlers); 105 = environmental props (icebergs in stock; mods add buoys, a lightship, the Churchill barriers and one seaplane).
- **200 / 203**: 200 = U-boats and other submarines; 201/202 (replenishment/missile submarine) have names but **no unit in any set** (the supply boat `Resupply Uboat` and `SSTypeXIV` use 200). 203 = environmental "submarines" in the mods only: ship wreck / sunken barricade `BARR`, dolphin `DLF`, whale `HBW` (marine-life and wreck objects; Likely).
- **300-304**: 300 fighter(-bomber), 301 bomber, 302 dive bomber, 303 torpedo bomber, 304 patrol (flying boats, long-range patrol aircraft). Stock is clean; **the mods re-assign codes** for 5 stock aircraft in OAE and 3 in GWX (Liberator, Ju-88 301 -> 302 and Sparviero 301 -> 303 in both; in OAE also Catalina 304 -> 302 and Avenger 303 -> 302) and put many ASW/patrol aircraft under 302/303. Treat the codes as loose role groups for modded aircraft.
- **305 Helicopter**: one unit in both mods (`Fa-223`, speed ~108, length 40 m: a rotor aircraft).
- **306 Environmental (Air)**: two units in the mods (`Air_Mine` aerial mine/barrage balloon, `CDAAroof` AA battery) that live in the Air folder.
- **Land**: 403 artillery (stock: the three coastal bunkers and the searchlight), 404 antiaircraft (the AA platform), 406 airbase (15 stock air bases in 5 countries x 3 sizes; mods 33 / 48), 407 naval base, 408 environmental (mods: farm houses, a village, lighthouse, island, statue, undersea terrain). **Both mods re-code the five stock coastal-defence units from 403/404 to 408**. 400-402 and 405 have names but no unit in any set.
- **500/501**: Ordnance only: minefield / anti-submarine net (class files exist; the roster name table has no entry for these two codes).

## Stock vs OAE vs GWX (summary)

| | Stock | OAE | GWX |
|-|------:|----:|----:|
| Unit folders | 100 | 304 | 338 |
| Sea / Air / Land / Sub / Ordnance | 56 / 13 / 21 / 8 / 2 | 200 / 32 / 48 / 22 / 2 | 186 / 69 / 58 / 23 / 2 |
| Stock classes kept | 100 | 87 | 99 |
| New classes | - | 217 | 239 |
| Classes in both mods (new ones) | | 117 | 117 |
| Humans may play (cfg `HumanPlayable=YES`) | 8 | 8 | 8 |
| Names file languages | en, ge | en | en, ge, fr |
| Distinct `UnitType` codes | 28 | 36 | 34 |

## Open questions
- `Length`/`Width` of aircraft: fuselage and wing span is inferred from magnitudes (`9.8 x 12` fighter vs `26 x 34.4` flying boat).
- Meaning of `[Loadout N] Type` and the `_T0n.tga` texture variants (how a variant is chosen).
- Whether the mods re-assigned `UnitType` on purpose (e.g. to change spawn/AI behaviour) or because their roster names diverge.
- How the engine picks the model for class versions that share one folder (e.g. `SSTypeVIIC` serving three manual versions; `submarines.md`).
