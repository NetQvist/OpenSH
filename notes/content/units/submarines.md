# Submarines: the playable boats and the other submarine units

| | |
|-|-|
| **Status** | Confirmed for files, cfg values and the 8-folder / 11-version structure; Likely for how the three extra versions are served by the existing models |
| **Provenance** | Every folder of `data/Submarine` in `assets/{stock,oae,gwx}` (cfg parsed, files hashed and listed with inline Python), `Cfg/Basic.cfg` `[SUBMARINEn]`/`[CONING_TYPEn]` (read as text), `Objects`/`Interior` folder listings, and the stock manual summary `notes/manual/uboat-types.md`. Scratch scripts only. |
| **Files** | `Submarine/`: stock 8 / OAE 22 / GWX 23 unit folders (+ names files). `Interior/`: 4 folders in each set (stock). |

Content summary of the submarine units; general unit tables are in [unit-folders.md](unit-folders.md) and [inventory.md](inventory.md), conning towers in [library.md](library.md) (Objects), formats in `notes/formats/`.

## Stock: eight folders for the manual's eleven types

The manual (`notes/manual/uboat-types.md`) lists 11 types: IIA, IID, VIIB, VIIC, VIIC/41, VIIC/42, IXB, IXC, IXC/40, IXD2, XXI. The data has **8 unit folders** (all `HumanPlayable=YES`) and `Cfg/Basic.cfg` lists exactly the **11 versions** in four families (`[SUBMARINE0]` II: IIA, IID; `[SUBMARINE1]` VII: VIIB, VIIC, VIIC/41, VIIC/42; `[SUBMARINE2]` IX: IXB, IXC, IXC/40, IXD2; `[SUBMARINE3]` XXI), each with an introduction month/year:

| Family (Basic.cfg) | Version (index) | In stock `Basic.cfg` from | Unit folder that models it |
|--------------------|-----------------|---------------------------|----------------------------|
| II | IIA (0) | 1939-07 | `NSS_Uboat2A` (`SSTypeIIA`) |
| II | IID (1) | 1939-10 | `NSS_Uboat2D` (`SSTypeIID`) |
| VII | VIIB (0) | 1939-10 | `NSS_Uboat7b` (`SSTypeVIIB`) |
| VII | VIIC (1) | 1940-04 | `NSS_Uboat7c` (`SSTypeVIIC`) |
| VII | VIIC/41 (2) | 1943-10 | none: shares VIIC (our note) |
| VII | VIIC/42 (3) | 1944-01 | none: shares VIIC (our note) |
| IX | IXB (0) | 1939-10 | `NSS_Uboat9b` (`SSTypeIXB`) |
| IX | IXC (1) | 1941-07 | `NSS_Uboat9c` (`SSTypeIXC`) |
| IX | IXC/40 (2) | 1942-10 | none: shares IXC (our note) |
| IX | IXD2 (3) | 1943-01 | `NSS_Uboat9d2` (`SSTypeIXD2`) |
| XXI | XXI (0) | 1944-04 | `NSS_Uboat21` (`SSTypeXXI`) |

Evidence that the versions without a folder reuse the nearest model: the 13 `[CONING_TYPEn]` conning-tower variants in `Basic.cfg` list for each variant the (type, version) pairs it fits, and the VIIC variants list versions 1, 2 and 3 together (`SubNb=3`: VIIC, VIIC/41, VIIC/42 all take the same tower/gun configurations), the IX variants list versions 0-3 together (`SubNb=4`), the XXI one version 0. There is no `NSS_Uboat7c41` / `9c40` / `7c42` folder in stock (a `7c41` folder exists only in the mods as an AI unit). In the data the version names have month/year only; the dimensions of the manual's variants (e.g. VIIC/42: 999 t, 18.6 kt) are not in any stock cfg. Mods keep the same 11 versions (introduction dates differ slightly: OAE IXB 1940, XXI 1945; GWX like stock).

Per-boat files (identical set in all 8; `Interior` and `.cam` are extra to the other unit categories):
`.cfg .dat .dsd .eqp .sim .sns .val .zon .cam _en.log _ge.log _shp.tga` = 12 files each (98 files in the stock folder tree = 8 x 12 + 2 names files). **All 8 are complete: no missing companions.**

## Stock cfg values (per boat)

All eight share `UnitType=200`, one common `[EngineProperties]` table (AllStop 0, AheadSlow 0.4, AheadOneThird 0.57, AheadStandard 0.8, AheadFull 0.94, AheadFlank 1.0, BackSlow -0.26, BackStandard -0.4, BackFull -0.53, BackEmergency -0.66), `CrashDepth=70` m, `MaxDepth=300` m, `StormConditions=7,0.1` (max wind m/s, max rain 0..1 by the data's own comment; the data's readme calls them the boats' storm parameters; OpenSH reads the wind as the limit for manning the guns and for deck work, `documentation/simulation/guns.md`, "Guns"; OAE 7-13, GWX 8-13 by boat). Speeds in knots, lengths in metres. Stock cfgs have no `Displacement` or `Mast`; `Draft` exists only in the XXI cfg (6.3). The manual's values are shown for comparison.

| Folder | ClassName | Speed surf/sub (cfg) | Manual | Length (cfg / manual) | Beam (cfg / manual) | Renown | Periscope / snorkel / surface depth | Torp. launch max depth | Salvo presets | Tubes (max tube index) | Interior |
|--------|-----------|---------------------:|-------:|----------------------:|--------------------:|-------:|-------------------------------------|-----------------------:|--------------:|-------------:|----------|
| `NSS_Uboat2A` | SSTypeIIA | 13.0 / 6.9 | 13.0 / 6.9 | 40.9 / 40.9 | 4.1 / 4.1 | 110 | 10.5 / 8 / 5 | 16 | 4 | 3 | `Interior/NSS_Uboat2` |
| `NSS_Uboat2D` | SSTypeIID | 12.7 / 7.9 | 13 / 7.9 | 43.9 / 44.0 | 4.9 / 5.0 | 110 | 10.5 / 8 / 5 | 16 | 4 | 3 | `Interior/NSS_Uboat2` |
| `NSS_Uboat7b` | SSTypeVIIB | 17.2 / 8.0 | 17.2 / 8.0 | 66.5 / 66.5 | 6.2 / 6.2 | 130 | 12 / 10 / 5.8 | 20 | 7 | 4 | `Interior/NSS_Uboat7` |
| `NSS_Uboat7c` | SSTypeVIIC | 17.0 / 7.6 | 17.2 / 7.6 | 67.4 / 67.1 | 5.3 / 6.2 | 130 | 12 / 10 / 5.8 | 20 | 7 | 4 | `Interior/NSS_Uboat7` |
| `NSS_Uboat9b` | SSTypeIXB | 18.2 / 7.3 | 18.2 / 7.3 | 76.9 / 76.5 | 6.0 / 6.8 | 140 | 12 / 10 / 5.8 | 20 | 8 | 6 | `Interior/NSS_Uboat9` |
| `NSS_Uboat9c` | SSTypeIXC | 18.3 / 7.3 | 18.3 / 7.3 | 76.9 / 76.8 | 6.0 / 6.8 | 140 | 12 / 10 / 5.8 | 20 | 8 | 6 | `Interior/NSS_Uboat9` |
| `NSS_Uboat9d2` | SSTypeIXD2 | 19.3 / 6.9 | 19.2 / 6.9 | 87.7 / 87.6 | 7.6 / 7.5 | 140 | 12 / 10 / 5.8 | 20 | 8 | 6 | `Interior/NSS_Uboat9` |
| `NSS_Uboat21` | SSTypeXXI | 15.6 / 17.5 | 15.6 / 17.5 | 76.7 / 76.7 | 6.6 / 6.6 | 200 | 15 / 14 / 8 | 50 | 8 | 6 | `Interior/NSS_Uboat21` |

(The XXI draft of 6.3 m equals the manual's; the other seven stock boats have no draft key.)

Observations:
- Speeds, lengths and beam of II, VIIB, IX and XXI agree with the manual to within 0.4 m / 0.2 kt; the large deviations are the **VIIC beam 5.3 vs 6.2** and the **IXB/IXC beam 6.0 vs 6.8** (unexplained). The cfg therefore looks like a game-tuned copy of historical figures, with a few deviations.
- `MaxDepth=300` m for every stock boat (the manual gives 150-350 m limits per type): the stock cfg does not differentiate boats by depth (OAE does, see below). Crash depth 70 m is also the same for all.
- Tubes: the highest tube number in `[Salvo]` is 3 (II), 4 (VII), 6 (IX, XXI). This matches the manual's bow tubes 3 / 4 / 4+2 stern / 6 bow (our note: stern tubes of VII are not in the salvo table, IX has them as tubes 5-6). `[Salvo]` entries are tube-number lists of 2-4 (up to 6 for the XXI) tubes: 4 presets for II, 7 for VII, 8 for IX/XXI.
- Renown awarded for sinking a boat: 110 (II), 130 (VII), 140 (IX), 200 (XXI).
- Families share assets: `Interior/NSS_Uboat2` (IIA+IID), `NSS_Uboat7` (VIIB+VIIC), `NSS_Uboat9` (IXB/IXC/IXD2), `NSS_Uboat21`; `_shp.tga` pictures are byte-identical within a family (IIA = IID and VIIB = VIIC at 1068 bytes; IXB = IXC = IXD2 at 2092 bytes; XXI has its own 2092-byte picture); the `.sns` file is identical for XXI, IID and VIIC (and for the other five identical to each other): all eight boats have the same sensor slots (11 slots: `O01` visual, `O02`/`O03` periscopes, `H01` hydrophone; `H02 N01 R01 R02 D01 D02 C01` are `NULL` placeholders for later refits).
- Each boat has its own `.dat` (3.5-6.8 MB; XXI 6.2 MB and listed with extension `.DAT`), `.sim`, `.zon` (7-14 KB), `.val` (10-18 KB), `.dsd` (2.1 KB each, same size in all eight), `.cam`.

### Equipment per boat (`.eqp`, dated)
Dated refits shown by node: `Z01` conning tower (an Objects model), `M01` deck gun, `A01`/`A02` flak, `S01` third flak, `SNK` snorkel (VII/IX only; mask until mid-1943, snorkel head from 1943-07 on).

| Boat | Entries | Tower (`Z01`) by date | Deck gun | Flak mounts over time |
|------|--------:|-----------------------|----------|-----------------------|
| IIA | 2 | `Turm2A_1` | none | (`A01` empty) |
| IID | 9 | `Turm2D_1` -> 1943 `Turm2D_2` | none | A01: single 20 mm (to 1940), shielded single (41-42), twin (43), shielded twin (44-45); A02 empty then twin 1943 |
| VIIB | 14 | `7b_1` -> 1942 `7b_2` | 88 mm to 1942, then none | A01 as IID, A02 from 1942 |
| VIIC | 18 | `7c_1` -> 1942 `7c_2` -> 1944 `7c_3` | 88 mm to 1942 | A01/A02 as VIIB; S01 (third mount): 37 mm 1944, quad 20 mm 1945 |
| IXB | 12 | `9c_1` -> 1944 `9c_2` | 105 mm to 1944 | A01 single 20 mm to twin, S01 37 mm 1938-43, A02 twin 1944- |
| IXC | 11 | `9c_2` | 105 mm to 1944 | shielded single / twin 20 mm on A01 and A02 |
| IXD2 | 11 | `9c_2` -> 1943 `9c_3` | 105 mm to 1944 | twin 20 mm on A01 and A02 (shielded from 1943), quad 20 mm on S01 from 1943 |
| XXI | 2 | none (towerless entry) | none | A01 and A02 `20mm21_UFlak` all period |

Equipment names resolve to `GUNS_SUB.dat` roots (stock 9 distinct names used, see `library.md`); tower paths to `Objects`.

## OAE and GWX

Submarine folders: OAE 22, GWX 23. The eight stock boats stay (same folder names, `HumanPlayable=YES`) and **remain the only playable boats** in all three sets (YES in 8/8/8 cfgs; every other submarine unit has `NO` or no key).

| Folder / class | Type | OAE | GWX | Note |
|----------------|-----:|:---:|:---:|------|
| `NSS_Uboat2B` / SSTypeIIB | 200 | yes | yes | the boat the manual mentions only in passing (Type IIB); AI; `[Loadout 1] Crew on Deck`; 254 t |
| `NSS_Uboat7c41` / SSTypeVIIC/41 | 200 | yes | yes | AI; loadouts `Uflak`, `Crew on Deck`; 761 t |
| `NSS_Uboat7f` / SSTypeVIIF | 200 | yes | yes | AI VIIF; speed 11 (OAE) / 8 (GWX) |
| `NSS_Uboat9b4` / `Resupply Uboat` | 200 | yes | yes | IX-based supply boat; loadout `Monsun`; 1051 t |
| `NSS_Uboat14` / SSTypeXIV | 200 | yes | yes | "Milch Cow" supply boat (OAE name), 1668 t; loadouts `Crew`, `No_crew` |
| `NSS_Uboat23` / SSTypeXXIII | 200 | yes | yes | coastal electro-boat, 37.4 m, 234 t, submerged 12.5 kt |
| `NSS_Gato` / SSGato | 200 | yes | yes | US fleet boat, 93.6 m, 20.25 kt surfaced, 1526 t |
| `SClass`, `TClass` | 200 | yes | yes | British S and T class (Dutch and Greek navies also file them) |
| `Scuka` | 200 | yes | yes | Soviet boat (84 hulls) |
| `600_Class` / Class600 | 200 | yes | yes | Italian boat (17 hulls) |
| `NSS_Undine` / SSUndine | 200 | - | yes | British U class (14 hulls) |
| `BARR_`, `DLF`, `HBW` | 203 | yes | yes | ship wreck / sunken barricade, dolphin, whale (environmental objects) |

New submarine classes: OAE 14 (SSTypeIIB, VIIC/41, VIIF, the IX resupply boat, XIV, XXIII, Gato, S, T, Shchuka, Class600, plus BARR, DLF, HBW); GWX 15 (the same 14 and `SSUndine`).

Differences of the eight playable boats between sets (cfg level):
- `[EngineProperties]`: OAE lowers four ahead steps (AheadSlow 0.2, OneThird 0.4, Standard 0.6, Full 0.85) on all 8; GWX keeps the stock table.
- `[Properties]`: OAE gives boat-specific depths: MaxDepth 150 (II, matching the manual's 150 m limit) and 280 (VII, IX), SurfaceDepth 8, SnorkelDepth 11-12.5, crash depth 80 for VIIC, storm 8-9 m/s wind; GWX leaves MaxDepth 300 but changes SurfaceDepth (5 -> 8 for II), snorkel/periscope depths and storm values (`8,0.4` .. `13,0.6`), and CrashDepth 80 for VII and IX.
- Speeds: OAE tunes IID 12.7 -> 13.7, VIIB 17.2 -> 17.3, IXB 18.2 -> 18.3, and XXI submerged 17.5 -> 17.2 (GWX also 17.2). 
- `[Salvo]`: OAE keeps the stock salvos; GWX rewrites them for VII (8 presets instead of 7), XXI and gives different tube groupings.
- Files: for each of the 8 boats the `.cfg .dat .eqp .sim .val .zon` and `_shp.tga` differ from stock in both mods (re-authored models and effects); only 1-4 of the 12 files per boat are byte-identical (typically `.cam`, `.dsd` and some logs; OAE also rewrites `.sns` for four boats).
- Interior: only the 8 playable boats have an `Interior` key (24 cfg values over the three sets, 8 each); the other submarines have none (AI units). Stock has four interior folders (II, VII, IX, XXI; the mod interior folders were not inspected here).
- Roster: stock files only German boats (8 classes, 6 + 16 + 24 + 570 + 14 + 87 + 30 + 118 hulls); the mods file the AI boats under German (II..XXIII, VIIC/41, VIIF, supply boats), American (Gato), British (S, T, GWX U class; also Dutch/Greek hulls), Russian, Italian. Hull counts of `SSTypeVIIC` are 570 (stock, GWX) and 567 (OAE).

## Open questions
- Which model the VIIC/41, VIIC/42 and IXC/40 versions really use in game (our note: the VIIC and IXC models plus Basic.cfg tower/gun variants; to be confirmed by observation).
- `Basic.cfg` per-version data (`Year`/`Month`, renown) vs the date windows in the `.eqp` files: how they combine for a career date.
- The `[Loadout N]` names `Uflak`, `Monsun`, `Crew`, `No_crew` (mod AI boats) and the unused `Type` field.
- Whether `MaxDepth=300` in stock is a real limit or a placeholder.
