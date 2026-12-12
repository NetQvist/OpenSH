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
| `.cfg` | identity, stats (`cfg.md`) | all | all | all | all | all |
| `.dat` | model (`dat.md`) | all | all | all | all | - |
| `.eqp` | mounted equipment (`eqp.md`) | all | all | all | all | all (empty comment files) |
| `.sns` | sensors (`sns.md`) | all | all | all | all | - |
| `.sim`, `.zon` | behaviour, damage zones | all | all | 5 (the coastal-defence units) | all | - |
| `.dsd` | sound attachments | 49 of 56 | all | - | all | - |
| `.val` | wake/spray/damage effects | 49 of 56 | - | - | all | - |
| `_en.log`, `_ge.log` | museum text (`log.md`) | 49 | all | - | all | - |
| `_shp.tga` | ship picture | 49 | all | all | all | - |
| `_sil.tga` | silhouette | 49 | - | - | - | - |
| `.cam` | cameras (`cam.md`) | - | - | - | all (8) | - |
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

## Unit cfg content (key coverage)

Per `cfg.md`. What the unit cfgs actually carry, by category (stock):

| Category | `[Unit]` keys present | Extra sections |
|----------|-----------------------|----------------|
| Sea | `ClassName UnitType MaxSpeed Length Width Mast Draft Displacement RenownAwarded` (icebergs: only `ClassName UnitType MaxSpeed`) | `[2DCompartments]` (damage-screen layout, 4-6 compartments), `[AirGroup N]` on carriers (`NCVE_*`, `NCV_Illustrious`: Hurricane/Swordfish/Avenger squadrons per date window) |
| Air | `ClassName UnitType MaxSpeed MinSpeed MaxRadius Length Width RenownAwarded` (speed on a 120-390 scale, unit not established; radius probably km; Length/Width = fuselage length/wing span, Likely) | `[Loadout N]` (1-3 per type: bomb loads, depth charges) |
| Land | `ClassName UnitType MaxSpeed MinSpeed Length Width (RenownAwarded)`; air bases carry no renown | `[AirGroup N]` (2-4 per air base: dated squadron lists, e.g. fighter, patrol, bomber classes with counts), `[Loadout N]` on the AA platform |
| Submarine | `ClassName HumanPlayable Interior UnitType MaxSpeed MaxSpeedSubmerged Length Width RenownAwarded` (stock has **no** `Displacement` or `Mast`, and `Draft` only on the XXI) | `[Salvo]`, `[Properties]`, `[EngineProperties]` (`submarines.md`) |
| Ordnance | `ClassName UnitType MaxSpeed` | - |

Data quirks seen in the unit cfgs: one OAE ship has a decimal comma in `Length` (`277,5`); a couple of keys are mixed-case; the stock land units have placeholder `Length`/`Width` (`11.5 x 13.8` is shared by five unrelated units and by an aircraft: copy of a template) or `1 x 1` (bases).

## Unit type codes (`UnitType`)

The Roster files `English.cfg`/`German.cfg` (`[ClassNames] TypeNNN=`) give names for the codes; the table adds how many units use each code per set. Category folders and code ranges agree in all three sets: **Sea 0-16 and 100-105, Submarine 200 and 203, Air 300-306, Land 403-408, Ordnance 500-501** (mission files use the same codes, `mis.md`, which also shows a few extra Land-folder codes).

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

Resolution of the open points from `cfg.md` (our notes, each with its evidence):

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

## Stock inventory (100 units)

Columns: speeds in knots for ships, raw cfg numbers for aircraft; `L x B` metres (ships: length x beam; aircraft: length x wing span, Likely); `Mast/Draft` metres; `Missing` = companion files absent compared with the baseline of the category above (`-` = complete). Names are the English display names of the unit.

### Sea (56)

| Folder | ClassName | English name | Type | Roster countries | Speed kt | L x B m | Mast/Draft m | Displ. t | Renown | Missing companions |
|---|---|---|---:|---|---:|---|---|---:|---:|---|
| Iceberg | Iceberg | Large Iceberg | 105 | ENV | 5 |  x  | -/- | - | - | dsd,val,en,ge,shp,sil |
| IcebergM1 | IcebergM1 | Medium Iceberg | 105 | ENV | 5 |  x  | -/- | - | - | dsd,val,en,ge,shp,sil |
| IcebergM2 | IcebergM2 | Medium Iceberg | 105 | ENV | 5 |  x  | -/- | - | - | dsd,val,en,ge,shp,sil |
| IcebergM3 | IcebergM3 | Medium Iceberg | 105 | ENV | 5 |  x  | -/- | - | - | dsd,val,en,ge,shp,sil |
| IcebergS1 | IcebergS1 | Small Iceberg | 105 | ENV | 5 |  x  | -/- | - | - | dsd,val,en,ge,shp,sil |
| IcebergS2 | IcebergS2 | Small Iceberg | 105 | ENV | 5 |  x  | -/- | - | - | dsd,val,en,ge,shp,sil |
| IcebergS3 | IcebergS3 | Small Iceberg | 105 | ENV | 5 |  x  | -/- | - | - | dsd,val,en,ge,shp,sil |
| NAMC | GeAuxCruiser | Commerce Raider | 13 | DE | 17.5 | 155 x 18.7 | 33/8.7 | 17600 | 530 | - |
| NATF | TugBoat | Tug Boat | 104 | 19 countries | 15 | 63 x 12 | 21.7/4.2 | 1100 | 30 | - |
| NAXC | BrAuxCruiser | Auxiliary Cruiser | 13 | GB | 15 | 167 x 12.3 | 37/9 | 13850 | 420 | - |
| NBB_Bismark | BBBismarck | Bismarck Battleship | 11 | DE | 30 | 270 x 37 | 57/8.5 | 42340 | 1700 | - |
| NBB_KGeorgeV | BBKingGeorgeV | King George V Battleship | 11 | GB | 27 | 244 x 36 | 54.8/8.5 | 35900 | 1500 | - |
| NBB_Nelson | BBNelson | Nelson Battleship | 11 | GB | 23 | 216 x 32.3 | 46.1/10.7 | 36000 | 1400 | - |
| NBB_Revenge | BBRevenge | Revenge Battleship | 11 | GB | 21.5 | 190 x 27 | 47/8.5 | 28000 | 1100 | - |
| NCA_Hipper | CAHipper | Hipper Heavy Cruiser | 7 | DE | 33 | 206 x 21.3 | 48/5.8 | 19000 | 760 | - |
| NCL_Dido | CLDido | Dido Light Cruiser | 6 | GB | 32 | 156 x 15.7 | 36.4/6.3 | 5600 | 225 | - |
| NCL_Fiji | CLFiji | Fiji Light Cruiser | 6 | GB | 32 | 169 x 18.9 | 44.8/5 | 10725 | 430 | - |
| NCO_Flower | COFlower | Flower Corvette | 1 | 8 countries | 16 | 60.6 x 9.7 | 20.9/3.5 | 950 | 120 | - |
| NCVE_Bogue | CVEBogue | Bogue Escort Carrier | 8 | GB,US | 18 | 152 x 26 | 33.85/8.2 | 14055 | 560 | - |
| NCVE_Casablanca | CVECasablanca | Casablanca Escort Carrier | 8 | US | 19 | 156 x 19.9 | 37.5/6.7 | 10400 | 420 | - |
| NCV_Illustrious | CVIllustrious | Illustrious Fleet Carrier | 9 | GB | 30 | 250 x 32.4 | 43.4/8.3 | 23000 | 900 | - |
| NDD_C&D | DDCClass | C Class Destroyer | 4 | CA,GB | 36 | 100 x 10 | 24/3.5 | 1375 | 130 | - |
| NDD_Clemson | DDClemson | Clemson Destroyer | 4 | CA,GB,US | 35 | 95 x 9.4 | 28.7/2.8 | 1190 | 120 | - |
| NDD_Fletcher | DDFletcher | Fletcher Destroyer | 4 | US | 35 | 115 x 14 | 27.8/4.9 | 2325 | 150 | - |
| NDD_HuntI | DDHuntI | Hunt I Destroyer | 4 | GB,GR,PL | 29 | 85.3 x 10.5 | 26/2.4 | 1000 | 120 | - |
| NDD_HuntII | DDHuntII | Hunt II Destroyer | 4 | GB | 29 | 85.5 x 10.5 | 25.7/2.4 | 1050 | 120 | - |
| NDD_HuntIII | DDHuntIII | Hunt III Destroyer | 4 | GB | 29 | 85.4 x 10.5 | 26/2.4 | 1050 | 120 | - |
| NDD_J | DDJClass | J Class Destroyer | 4 | GB | 36 | 108.5 x 12 | 27.6/4.6 | 1690 | 130 | - |
| NDD_Soldati | DDSoldati | Soldati Destroyer | 4 | IT | 37 | 106.7 x 10.2 | 26/3.4 | 1620 | 130 | - |
| NDD_Somers | DDSomers | Somers Destroyer | 4 | US | 37 | 116.3 x 11.2 | 30/4.15 | 1850 | 140 | - |
| NDD_Tribal | DDTribal | Tribal Destroyer | 4 | CA,GB | 36.5 | 115 x 11.1 | 26.2/3.9 | 1850 | 140 | - |
| NDD_Type34 | DDType34 | Type 34 Destroyer | 4 | DE | 36.5 | 119 x 11.3 | 26.2/4.23 | 2200 | 145 | - |
| NDD_V&W | DDV&W | V&W Destroyer | 4 | AU,GB,RO | 34 | 95 x 9 | 19.7/3.2 | 1188 | 120 | - |
| NDE_Buckley | DEBuckley | Buckley Destroyer Escort | 3 | US | 24 | 93.2 x 11.2 | 20.9/3.4 | 1400 | 130 | - |
| NDE_Evarts | DEEvarts | Evarts Destroyer Escort | 3 | US | 19 | 89.5 x 11.1 | 27.4/3.4 | 1192 | 120 | - |
| NDE_JCB | DEJCButler | JC Butler Destroyer Escort | 3 | US | 24 | 93.3 x 11.1 | 28.7/2.86 | 1350 | 130 | - |
| NDE_River | DERiver | River Destroyer Escort | 3 | AU,CA,FF,GB | 20 | 91.5 x 11.3 | 19.5/4 | 1350 | 130 | - |
| NF_boat | FishingBoat | Fishing Boat | 104 | 19 countries | 8 | 15 x 4.6 | 10/1.8 | 81 | 20 | - |
| NF_boat_1 | FishingBoat1 | Small Coastal Vessel | 104 | 19 countries | 9 | 25 x 5.2 | 9/2 | 110 | 20 | - |
| NF_boat_2 | FishingBoat2 | Trawler | 104 | 19 countries | 12 | 26.5 x 7.1 | 13.2/2.6 | 98 | 20 | - |
| NKC3 | C3Cargo | C3 Cargo | 102 | GB,US | 17 | 150 x 21 | 26/9 | 7900 | 240 | - |
| NKLS_ | KLS | C2 Cargo | 102 | GB,GR,JP,US | 15.5 | 140.5 x 19.5 | 23.2/7.8 | 6200 | 190 | - |
| NKSQ_ | KSQ | Coastal Merchant | 102 | 19 countries | 9 | 78.5 x 10.7 | 22.7/6.9 | 1960 | 60 | - |
| NKSs_ | KSS | Small Merchant | 102 | 19 countries | 9 | 78.3 x 10.6 | 20.1/6.8 | 2325 | 70 | - |
| NLL_ | LL | Liberty Cargo | 102 | GB,US | 13 | 147 x 18.1 | 22.5/5.8 | 7170 | 220 | - |
| NLST | LST | Landing Ship Tank | 103 | GB,US | 10.8 | 98.7 x 15 | 22/3.3 | 2100 | 220 | - |
| NOTM_T2 | OTMST2 | T2 Tanker | 101 | GB,US | 14.5 | 152.7 x 18.8 | 35/9.5 | 10448 | 320 | - |
| NOTMs_ | OTMS | T3 Tanker | 101 | GB,US | 18 | 190 x 30.3 | 27.7/10.7 | 11335 | 340 | - |
| NOTSf | OTSF | Small Tanker | 101 | GB,GR,JP,US | 15.5 | 94.8 x 14.8 | 26.6/4.8 | 4130 | 125 | - |
| NPC_Black_Swan | FFBlackSwan | Black Swan Frigate | 2 | GB,IN | 19.5 | 91.3 x 11.5 | 27/3.5 | 1250 | 125 | - |
| NPPL_ | PPL | Passenger Liner | 103 | GB,US | 31 | 199 x 28.3 | 29.8/12.6 | 24000 | 870 | - |
| NPT_Br | PTElco | Elco Torpedo Boat | 0 | GB,US | 44 | 24.7 x 6.6 | 5/1.2 | 35 | 20 | - |
| NPT_Ge | PTSchnellboot | Schnellboot | 0 | DE | 40 | 24.7 x 6.6 | 5/1.2 | 35 | 20 | - |
| NTR | TR | Troop Transport | 103 | GB,US | 16 | 150 x 20 | 29/8.5 | 7900 | 390 | - |
| NTRW_ | PCTrawler | Armed Trawler | 0 | 19 countries | 12 | 48.6 x 7.5 | 18.5/2.5 | 530 | 30 | - |
| NVV | VV | Victory Cargo | 102 | US | 17 | 139.6 x 18.5 | 29.2/7.3 | 7600 | 230 | - |

Observations: 12 destroyer classes (type 4), 4 destroyer escorts, 4 battleships, 3 patrol-class craft, 16 merchant/transport classes (3 tankers, 6 cargo, 3 transports, 4 coastal vessels) and 7 icebergs make up most of the stock sea list. The three carriers (`CVEBogue`, `CVECasablanca`, `CVIllustrious`) are the only ships with `[AirGroup N]` lists. Gaps: the 7 icebergs lack `.dsd .val .log .shp .sil` (props, not museum objects); no other sea unit lacks a companion. 14 units have 1-4 extra texture files `_T01..` (the three fishing boats, the auxiliary cruiser `NAXC` and nine merchant/tanker/liner units).

### Air (13)

| Folder | ClassName | English name | Type | Roster countries | Speed max/min | L x span m | Radius km | Renown | Loadouts | Missing |
|---|---|---|---:|---|---|---|---:|---:|---|---|
| ADB_JU87Stuka | DBJU87Stuka | JU87 Stuka Dive Bomber | 302 | DE,IT,RO | 255/70 | 11.5 x 13.8 | 750 | 50 | 2 | - |
| AFB_HurricaneMk1 | FBHurricaneMk1 | HurricaneMkII Fighter Bomber | 300 | CA,GB,RO | 330/80 | 9.8 x 12 | 750 | 20 | 1 | - |
| AFB_MesserschmittBF109 | FBMesserschmittBF109 | Bf109 Fighter Bomber | 300 | DE,IT,RO | 357/80 | 8.6 x 9.9 | 350 | 20 | 1 | - |
| AFB_p38j | FBP38 | P38 Lightning Fighter Bomber | 300 | US | 360/80 | 11.53 x 15.85 | 1200 | 20 | 1 | - |
| ALBS_PBYCatalina | LBSPBYCatalina | PBY Catalina Search Plane | 304 | CA,GB,US | 190/60 | 19.5 x 31.7 | 1700 | 70 | 3 | - |
| ALBS_SunderlandMKIII | LBSSunderlandMKIII | Short Sunderland Search Plane | 304 | GB | 217/60 | 26 x 34.4 | 2300 | 70 | 3 | - |
| ALB_B24Liberator | LBB24Liberator | B24 Liberator Bomber | 301 | CA,GB,US | 290/70 | 20.5 x 33.5 | 2100 | 100 | 2 | - |
| ALB_FW200 | LBSFW200 | FW200 Condor | 304 | DE | 224/70 | 23.8 x 32.9 | 1800 | 100 | 2 | - |
| ALB_JU88 | LBJU88 | JU88 Level Bomber | 301 | DE,IT,RO | 280/70 | 14.4 x 20 | 1300 | 100 | 2 | - |
| ALB_SM79Sparviero | LBSM79Sparviero | SM79 Sparviero Level Bomber | 301 | IT | 270/60 | 15.6 x 21.2 | 950 | 70 | 2 | - |
| ALB_Wellington | LBWell | Wellington Bomber | 304 | CA,GB | 221/60 | 19.68 x 26.26 | 1400 | 70 | 3 | - |
| ATBS_Swordfish | TBSSwordfish | Swordfish Torpedo Bomber | 303 | GB | 120/70 | 10.5 x 12.6 | 820 | 20 | 1 | - |
| ATB_Avenger | TBAvenger | Avenger Torpedo Bomber | 303 | GB,US | 276/100 | 12.2 x 16.5 | 800 | 50 | 2 | - |

Loadouts per aircraft: 1 to 3 (`1x250Kg Bomb`, `6xDepth Charge`, `8x250Kg Bombs`, ...); the air units have no `.val` or `_sil.tga`.

OpenSH reading of the air units (`opensh-sim` `air::data`): cfg `MaxSpeed`/`MinSpeed` taken
in knots like every other cfg speed (unit Unknown; the reading rests on the other cfg
speeds only. Plausibility check after the fact: consistent with historical top speeds in
knots or in mph within 10–20 %, e.g. Swordfish 120 vs 121 kn, Catalina 190 vs 170 kn), `MaxRadius` in
km = radius of action (Likely), `Length`/`Width` = length and span (Likely, from the key
names; consistent with the historical spans as a plausibility check). `[Loadout N]` `Name` labels the `.eqp` pylon links (`B01`..`B08`) whose
`Loadout` key carries the same name; their links name the library stores
(`AirDepthCharge`, `Bomb250Kg`, ...). `.sns` `R01` links are dated radar sets (`ASVMarkI`
from 1941-01-01 to 1943-06-01, `ASVMarkIII` to 1944-06-01, then `ASVMarkVII`; ranges and
`MinSurface` in `AI_Sensors.dat`). The `.zon` `Hit_Points` of the fuselage (Catalina 50)
are the aircraft's hit points on the `AmmoDamageInfo` effect scale.

### Land (21)

| Folder | ClassName | English name | Type | Roster countries | L x B | Renown | Air groups | Sections | Missing |
|---|---|---|---:|---|---|---:|---:|---|---|
| LAA_AAPlatform | CDAAPlatform | AA Defense | 404 | 11 countries | 11.5 x 13.8 | 10 | - | loadout 1,loadout 2,loadout 3,loadout 4 | - |
| LAB_LargeAirBaseCa | LargeAirBaseCa | Large Canadian Air Base | 406 | CA | 1 x 1 | - | 3 | - | - |
| LAB_LargeAirBaseGB | LargeAirBaseGB | Large British Air Base | 406 | GB | 1 x 1 | - | 4 | - | - |
| LAB_LargeAirBaseGe | LargeAirBaseGe | Large German Air Base | 406 | DE | 1 x 1 | - | 2 | - | - |
| LAB_LargeAirBaseIt | LargeAirBaseIt | Large Italian Air Base | 406 | IT | 1 x 1 | - | 3 | - | - |
| LAB_LargeAirBaseUS | LargeAirBaseUS | Large US Air Base | 406 | US | 1 x 1 | - | 3 | - | - |
| LAB_NormalAirBaseCa | NormalAirBaseCa | Normal Canadian Air Base | 406 | CA | 1 x 1 | - | 3 | - | - |
| LAB_NormalAirBaseGB | NormalAirBaseGB | Normal British Air Base | 406 | GB | 1 x 1 | - | 4 | - | - |
| LAB_NormalAirBaseGe | NormalAirBaseGe | Normal German Air Base | 406 | DE | 1 x 1 | - | 2 | - | - |
| LAB_NormalAirBaseIt | NormalAirBaseIt | Normal Italian Air Base | 406 | IT | 1 x 1 | - | 3 | - | - |
| LAB_NormalAirBaseUS | NormalAirBaseUS | Normal US Air Base | 406 | US | 1 x 1 | - | 3 | - | - |
| LAB_SmallAirBaseCa | SmallAirBaseCa | Small Canadian Air Base | 406 | CA | 1 x 1 | - | 3 | - | - |
| LAB_SmallAirBaseGB | SmallAirBaseGB | Small US Air Base | 406 | GB | 1 x 1 | - | 3 | - | - |
| LAB_SmallAirBaseGe | SmallAirBaseGe | Small Ge Air Base | 406 | DE | 1 x 1 | - | 2 | - | - |
| LAB_SmallAirBaseIt | SmallAirBaseIt | Small Italian Air Base | 406 | IT | 1 x 1 | - | 3 | - | - |
| LAB_SmallAirBaseUS | SmallAirBaseUS | Small US Air Base | 406 | US | 1 x 1 | - | 3 | - | - |
| LCD_Bunker_Large | CDBunkerLarge | Large Coastal Bunker | 403 | 11 countries | 11.5 x 13.8 | 10 | - | - | - |
| LCD_Bunker_Medium | CDBunkerMedium | Medium Coastal Bunker | 403 | 11 countries | 11.5 x 13.8 | 10 | - | - | - |
| LCD_Bunker_Small | CDBunkerSmall | Small Coastal Bunker | 403 | 11 countries | 11.5 x 13.8 | 10 | - | - | - |
| LCD_SearchLight | CDSearchLight | Coastal Search Light | 403 | 11 countries | 11.5 x 13.8 | 10 | - | - | - |
| LNB_NavalBase | NavalBase | Naval Base | 407 | 11 countries | 1 x 1 | - | - | - | - |

The 15 air bases form 5 nations x 3 sizes (Large/Normal/Small; nations: Canada, Britain, Germany, Italy, US), each with 2-4 dated `[AirGroup]` lists (107 squadron entries in the stock land units, 2-24 aircraft per squadron, up to 4 squadrons per list, classes limited to the 13 stock aircraft). The naval base, the three bunkers, the searchlight and the AA platform are the only land units with equipment.

### Ordnance (2)

| Folder | ClassName | English name | Type | Files |
|---|---|---|---:|---|
| AntiSubNet | AntiSubNet | AntiSubNet | 501 | AntiSubNet.cfg, AntiSubNet.eqp |
| Minefield | Minefield | Minefield | 500 | Minefield.cfg, Minefield.eqp |

Both are placeholder objects (no `.dat`; models come from the Library: `Col_AntiSubNet`, `NavalMine`, dummies; see `library.md`).

### Submarine (8)

Listed in [submarines.md](submarines.md).

## OAE: 304 units (stock 100)

- Folders: 304 (Sea 200, Air 32, Land 48, Submarine 22, Ordnance 2). Class ids: 87 of the 100 stock classes survive, **217 are new** (Sea 157, Air 19, Land 27, Submarine 14); 117 of the new classes are also in GWX, 100 are OAE only.
- **Removed (13 Sea units)**, all stock units: `NAMC` (class `GeAuxCruiser`), `NBB_Bismark` (`BBBismarck`), `NBB_KGeorgeV` (`BBKingGeorgeV`), `NCL_Fiji` (`CLFiji`), `NCO_Flower` (`COFlower`; the mod adds a separate `COFlowerV2`), `NCVE_Casablanca` (`CVECasablanca`), `NDE_Evarts`, `NDE_JCB`, `NDE_River` (three destroyer escorts), `NF_boat`, `NF_boat_1`, `NF_boat_2` (fishing boats; a new `NF_boat_4` exists), `NTRW_` (`PCTrawler`; `MSTrawler`/`NMSTR` is new).
- **Renamed**: none (no class id moved to another folder name).
- **Changed stock units** (87 shared classes; only 3 have an identical cfg): categories of change by frequency: air-group squadron lists on carriers and air bases (class, number, dates), `[2DCompartments]` layouts (rewritten for 26 ships), `Mast`/`Draft`/`Displacement`/`Length`/`MaxSpeed` tuned for 22-32 ships each, `RenownAwarded` for 32, `[Loadout N]` name changes (26), and the type-code re-assignments listed above. File changes on the shared units: 31 stock `.tga` removed and 22 added (texture variants), 49 `_ge.log` and 2 `_en.log` removed, 2 `.cam` added.
- **Added units by category** (type code in front; `*` = also in GWX):

**Sea** (157)

- type 0 (4): MAS*, MSTrawler*, NCHF, PTVosper
- type 1 (3): COBathurst*, COFlowerV2, HDSubCT13*
- type 2 (1): FFRiverClass*
- type 3 (6): DEBPS*, Ftboot*, TB1924*, TB1937*, TB1939*, TBTrePipe
- type 4 (4): DDBourrasque*, DDType36A*, DDType7y*, DDUClass
- type 5 (1): NMSS*
- type 6 (6): CLBrooklyn*, CLDClass, CLKclass*, CLLeander, CLSouthampton*, ItalianLC
- type 7 (5): CA_Averof*, CACumberland*, CLNOrleans*, CLSvetlana, ItalianHC
- type 8 (3): CVEArcher, CVEAttacker*, NKSS_CA2
- type 9 (4): CVArkRoyal, CVGlorious, CVGrafZeppelin*, CVUSSEssexCV9
- type 10 (3): BCHood*, BCRepulse, SchlwHolst
- type 11 (7): BBGneisenau*, BBQueenElizabeth, BBScharnhorst*, BBTirpitz*, BBUSSIowa, BBWarspite, ItalianBB
- type 12 (4): BuV_Dock1*, BuV_Dock2*, DS*, NLML
- type 13 (2): AMCRawalpindi, NACP
- type 14 (1): Min
- type 100 (2): AMM*, NFAD*
- type 101 (13): LTMS*, LTSF*, NECT*, NOCT, NOTCW*, NWP*, SJT*, T07B, T10A, T13B, T18A, T1A, T3C
- type 102 (44): C1MAV1, Delhi Type, EFC1023, GRA*, KBL*, KCA*, KGN*, KLAKE*, KLCSC2SB1, KMCSAkita, KMSSHogIsland, KMSSKinposan, KMSSKomsomol, KSCSN3SA1, KSSJ, KSSJW, L01B, LLS*, LSQ*, M04B, M05A, M17B, M22A, M33B, M35B*, M40B, MC, Melody Type, MX04B, NACA3, NACG_early, NGM, NKLMF, NKMV, NKPF, NKSEF*, NRC*, NSCT*, NTRS, NWFS, StClair, TIS, USAT, Zinbu Type
- type 103 (14): AGC32Appalachian, AJARIA, BP_Mau, CHT*, HSL*, Lorina, LPL*, NCUS, NLOL*, NPTB*, PLC3Middleton, PLKiturin, PTL*, PTR*
- type 104 (22): Aslaug, COT*, CSteamer, CV02*, DST*, EastIndia Type, Emanuel, EmpireCampden, HarbourTugBoat*, KSWSZinbu, LTgBoat*, Mathis, NCOSS, NF_boat_4*, Nimbin*, NKSCM, NPTG, NRschooner, PC_Condor, S03A, Schwan, T1MA1
- type 105 (8): AR196, Buoy_D2_FL*, Buoy_G1_FL*, Buoy_G2_FL*, Buoy_O1_FL*, Buoy_R1_FL*, Buoy_R2_FL*, LGH*

**Submarine** (14)

- type 200 (11): Class600*, Resupply Uboat*, SClass*, Scuka*, SSGato*, SSTypeIIB*, SSTypeVIIC/41*, SSTypeVIIF*, SSTypeXIV*, SSTypeXXIII*, TClass*
- type 203 (3): BARR*, DLF*, HBW*

**Air** (19)

- type 300 (4): FBKi84, FBMartlet*, FBWildcat*, LBSRufe*
- type 301 (7): FBBeaufighter*, LBB17Fortress*, LBHe111B, LBMk.3*, LBMk.VIHalifax*, LBSDB3*, LBVEE1*
- type 302 (2): DBIL2, LBGr.2Halifax
- type 304 (3): LBSArado*, LBSLoire130M, LBSWalrus*
- type 305 (1): Fa-223*
- type 306 (2): Air_Mine*, CDAAroof*

**Land** (27)

- type 406 (18): AirGapAirBaseGB*, AirShipBaseUS*, LargeAirBaseFi*, NormalAirBaseRO*, NormalAirBaseRU*, SmallAirBaseAU*, SmallAirBaseBr*, SmallAirBaseBu*, SmallAirBaseFr, SmallAirBaseJP*, SmallAirBaseRSI*, VSmallAirBaseAU*, VSmallAirBaseEg*, VSmallAirBaseGB*, VSmallAirBaseGE*, VSmallAirBaseJP*, VSmallAirBaseNZ*, VSmallAirBaseRU*
- type 408 (9): Bauernhaus, BigBauernhaus, CDAAMaunsell*, CDAAMaunsell2*, Dorf, ENVundersea, Light_House1, LNM_Laboe*, Rackall_island

- Notable themes: many merchant freighters and tankers (50 cargo + 16 tanker + 23 coastal + 17 transport vs 6+3+4+3), Italian/Japanese/Soviet/Commonwealth warships, aircraft carriers and capital ships of both sides, AI submarines (see `submarines.md`), harbour/environment objects (buoys, houses, lightship), 33 air-base variants (including 'very small' and an airship base), 14 land environment units.
- Gaps: 2 sea + 3 land + 1 air unit have no `.eqp`; 6 sea buoys + 3 land + 1 air no `.sns`; air bases lack `.sim/.zon` as in stock; `Submarine/BARR_` has no `.sim`, `Submarine/HBW` no `.zon`. All 304 have a `.dat`.

## GWX: 338 units (stock 100)

- Folders: 338 (Sea 186, Air 69, Land 58, Submarine 23, Ordnance 2). Class ids: 99 of the 100 stock classes survive, **239 are new** (Sea 131, Air 56, Land 37, Submarine 15); 117 of the new classes are shared with OAE, 122 are GWX only.
- **Removed**: stock `NDE_River` (class `DERiver`; the Commonwealth river-class frigate `FFRiverClass` replaces it in roster files). **Renamed folder**: `NPT_Br` -> `NPT_US` (class `PTElco` unchanged). GWX adds a `FrenchNames.cfg` to each category folder.
- **Changed stock units** (99 shared; 3 identical cfgs): air groups (carriers, bases), `[Loadout N]` name/type (31/28 changes), `Mast`/`Draft`/`Length`/`MaxSpeed` tuned, `[2DCompartments]` rewritten for 26 ships; type re-assignments (icebergs 105 -> 16, coastal units -> 408, the two auxiliary cruisers 13 -> 100, a few aircraft). File changes on the shared units: 33 stock `.tga` removed and 27 added, 69 `_fr.log` added (French museum texts); the folder rename `NPT_Br` -> `NPT_US` renames all files of that unit.
- **Added units by category** (`*` = also in OAE):

**Sea** (131)

- type 0 (15): ANATF, ATug, LCMAL, MAS*, MS1935, MSTrawler*, MTBVos, NHPB, NMSR, NPTV, NPTV_KFK, PBTrawler, PC461Class, PTFairmile, Smallhunter
- type 1 (3): COBathurst*, HDSubCT13*, PCKingfisher
- type 2 (2): FFCaptainI, FFRiverClass*
- type 3 (6): COGabbiano, DEBPS*, Ftboot*, TB1924*, TB1937*, TB1939*
- type 4 (10): DDA&B, DDBourrasque*, DDLClass, DDNClass, DDQClass, DDSClass, DDTown, DDType36A*, DDType7y*, NDD_SU1
- type 5 (2): MSTrawler1, NMSS*
- type 6 (4): CLAbruzzi, CLBrooklyn*, CLKclass*, CLSouthampton*
- type 7 (8): CA_Averof*, CACumberland*, CALutzow, CAPr26, CAPr26bis, CAScheer, CAZara, CLNOrleans*
- type 8 (2): CVEAttacker*, M36B
- type 9 (2): CVGrafZeppelin*, CVYorktown
- type 10 (3): BCDeutschland, BCGrafSpee, BCHood*
- type 11 (6): BBGneisenau*, BBLittorio, BBNevadaA, BBScharnhorst*, BBTexas, BBTirpitz*
- type 12 (7): BuV_Dock1*, BuV_Dock2*, DS*, LCMTL, NLCVP, RAFHSL, SD
- type 100 (4): AMM*, NFAD*, NKSEF*, PRT
- type 101 (7): LTMS*, LTSF*, NECT*, NOTCW*, NRC*, NWP*, SJT*
- type 102 (11): AC4, GRA*, KBL*, KCA*, KGN*, KLAKE*, LLS*, LSQ*, LSS, M35B*, NSCT*
- type 103 (8): CHT*, HSL*, LPL*, LUS, NLOL*, NPTB*, PTL*, PTR*
- type 104 (21): COT*, CV01, CV02*, DST*, FishBoatL, FishingBoat3, FishingBoat3L, HarbourTugBoat*, JunkM, JunkS, LTgBoat*, NCAC, NCEV, NCGF, NCYC, NF_boat_4*, NF_boat_5, Nimbin*, SCHO, Schute_M2, Sloop
- type 105 (10): Buoy_D2_FL*, Buoy_G1_FL*, Buoy_G2_FL*, Buoy_O1_FL*, Buoy_R1_FL*, Buoy_R2_FL*, ChurchillBarrGrav, ChurchillBarrier, ChurchillBarrPart, LGH*

**Submarine** (15)

- type 200 (12): Class600*, Resupply Uboat*, SClass*, Scuka*, SSGato*, SSTypeIIB*, SSTypeVIIC/41*, SSTypeVIIF*, SSTypeXIV*, SSTypeXXIII*, SSUndine, TClass*
- type 203 (3): BARR*, DLF*, HBW*

**Air** (56)

- type 300 (6): CAMHurricane, FBFulmar, FBMartlet*, FBWildcat*, FBZero, LBSRufe*
- type 301 (17): FBBeaufighter*, FBMosquito, FBMosquitoTsetse, LBAN03, LBB17LevelBomb, LBB18bBolo, LBB18Bolo, LBB18Bolo_BAF, LBB24LevelBomb, LBHeinkel111, LBMk.3*, LBMk.VIHalifax*, LBSDB3*, LBSTu2, LBVEE1*, LBVentura, LBVentura_US
- type 302 (7): FBJU88, LBB17Fortress*, LBB24Liberator_II, LBB24LiberatorUS, LBGr.2Halifax_ASW, LBJU188, LBWhitley
- type 303 (10): ATBAvenger, ATBSSwordfish, LBBeaufort, LBBlenheimMk1, LBBlenheimMkIV, LBSM79SparvieroATB, TBAvenger_UK, TBDauntlass, TBHeinkel111h4, TBIlyushin_Il-2
- type 304 (13): BV138, FSMBR2, LA_KShip, LBB25Michell, LBSArado*, LBSMariner, LBSOS-2U, LBSPB4Y2, LBSPBYCatalina_UK, LBSRO43, LBSRO44, LBSWalrus*, LBWellingtonXIV
- type 305 (1): Fa-223*
- type 306 (2): Air_Mine*, CDAAroof*

**Land** (37)

- type 406 (33): AirGapAirBaseGB*, AirShipBaseUS*, ASWcoverGB, B25_ASWUS, BiscaySqdGe, BomberAirBaseUS, CondorGe, LargeAirBaseFi*, MaltaAirBaseGB, NordicAirbaseGe, NormalAirBaseRO*, NormalAirBaseRU*, SmAB_ASWGB, SmallAirBaseAU*, SmallAirBaseBr*, SmallAirBaseBu*, SmallAirBaseJP*, SmallAirBaseRSI*, SmallAirBaseRU, SmallAirBaseSP, SmallASWAirBaseUS, SmAzoreABUS, SmNAfricaGe, VSmallAirBaseAU*, VSmallAirBaseCa, VSmallAirBaseEg*, VSmallAirBaseGB*, VSmallAirBaseGE*, VSmallAirBaseJP*, VSmallAirBaseNZ*, VSmallAirBaseRU*, VSmNAfricaGB, VSmNAfricaIT
- type 408 (4): CDAAMaunsell*, CDAAMaunsell2*, LNM_Laboe*, Statue

- Notable themes: far more aircraft (69 vs 13: Commonwealth, US, Soviet, German bombers and patrol types in many variants), 48 air-base variants (including ASW cover and fortress-island variants), landing craft and small warships (18 patrol-craft class units), battlecruisers, capital ships of several navies, harbour objects.
- Gaps: 3 sea buoys + 1 air + 1 land have no `.eqp`; 6 sea buoys + 1 air + 1 land no `.sns`; the 3 Churchill barrier units and `Submarine/BARR_` no `.sim`; one sea unit and `Submarine/HBW` no `.zon`. All 338 have a `.dat`. One sea unit has a `.dds` silhouette instead of a `.tga`; two harbour units carry `.txt` French text instead of `.log` (OAE has one English `.txt` of the same kind).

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
