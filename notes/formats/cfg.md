# .cfg — INI-style text configuration (and the shared OpenSH INI dialect)

| | |
|-|-|
| **Status** | Confirmed for the dialect and the unit/roster/names/terrain/env/sound structure (every file parsed); Likely for the meaning of many gameplay keys (inferred from names, ranges and the stock manuals) |
| **Provenance** | All `*.cfg`, `*.eqp`, `*.sns`, `*.ini`, `*.log` files of `assets/{stock,oae,gwx}/data` read as bytes and parsed with inline Python (no saved scripts on protected paths); key/section catalogues are statistics over every file. Cross-checks against paired files (same base name) and against `notes/manual/` and `notes/observed/` where cited. No outside documentation, no binary analysis. |
| **Files** | `.cfg`: stock 575 / OAE 2487 / GWX 2287 (5349 files). Folders: root 1 (`Zones.cfg`), `Air`, `Cfg`, `Env`, `Land`, `Menu`, `Museum`, `NavalAcademy`, `Ordnance`, `Roster`, `Sea`, `SingleMissions`, `Sound`, `Submarine`, `Terrain`. Per-folder counts in the table under "Where the files are". |
| **OpenSH parser** | `opensh-formats::ini` — lenient, records strict-grammar deviations as warnings; finds exactly the 47 non-strict files of the table below (stock 15, OAE 15, GWX 17; test `real_ini_all_files`) |

Companion notes: `eqp.md`, `sns.md`, `log.md`, `ini.md`, `txt.md`. UI layout/strings are documented in
`menu-ini/README.md` (another agent's note).

## The shared INI dialect (applies to .cfg, .eqp, .sns, .ini, .log, and the `[STRINGS]` .txt files)

Verified over every file of the six extensions in all three data sets (cfg 5349, eqp 731,
sns 718, ini 7, log 1195 files = 8000).

| Aspect | Rule observed | Evidence |
|--------|---------------|----------|
| Encoding | Single-byte text (cp1252/Latin-1 compatible). ASCII in cfg 5314/5349, eqp 729/731, sns 718/718, ini 6/7; the rest carry bytes >= 0x80 (accented letters, a few 0x80-0x9F typographic characters), so **do not decode as UTF-8**. Two OAE/GWX mod-edited cfg files (`Menu/cfg/Dials.cfg`, `Cfg/Commands_de.cfg`) contain a few genuine UTF-8 multi-byte sequences inside comments/quoted strings; a lenient decoder must tolerate this. No BOM, no NUL byte, no Ctrl-Z in any file. | byte scan, all files |
| Line endings | CRLF. cfg 5349/5349, eqp 727 CRLF (+4 single-line files without any newline), sns 718/718, ini 7/7. `.log` is mixed: 833 CRLF, 362 LF-only (all in OAE/GWX). A lone CR never occurs. Final newline is usually present but not required (cfg 4791/5349). | byte scan |
| Blank lines | Allowed anywhere, ignored. | |
| Comments | A line whose first non-blank character is `;`. Also **inline** comments: `Key=value ;text` (cfg 4282 lines, ini 16881, eqp 48), with or without a space before `;`, e.g. `Resolution=4320,2160,10000; map width...`. `#` is *not* a comment in these formats (it is one only in the free-text `.txt` files). A comment may also follow a section header: `[CREW_0] ;SEAMAN` (cfg 3095 lines, ini 38, eqp 22). | line classification |
| Sections | `[Name]` on its own line (optionally followed by an inline comment, or - rarely - by stray text). Names contain letters, digits, spaces, `_`, and occasionally `/` and `.` (e.g. a section named after a mission path in `Cfg/progress.cfg`). Name matching is **case-insensitive in practice** (`[Unit]`/`[unit]` never clash; see "Case"). Numbered families: `[Equipment N]`, `[Sensor N]`, `[Unit N]`, `[Loadout N]`, `[Msg N]`, `[CREW_MEMBER_N]`, `[ITEMn]`, `[Location N]`, `[Map N]`, `[G12 I34]`. Numbering is by convention; order of appearance is what matters. | |
| Keys | `Key=value`. The key is everything up to the first `=` (trimmed). Keys may contain **spaces** (`Visual range factor`, `Armor Level`, `IDX 6`, `Mat 0`, `Crop0 1`) and digits. Keys may start with a digit (`0=Keel` in `Zones.cfg`; numeric string ids in `.txt`). Trailing/leading whitespace around key and value is insignificant (tabs are used as column padding before inline comments: 2283 cfg values contain a tab). | |
| Value types | No type tags; the consumer decides. Seen: integer, float (with or without a decimal point, `1.000000`, `.5`, `1e` forms not seen), hexadecimal `0x...` (colours `0xRRGGBBAA`, ids, flags), booleans, comma-separated number lists (2 to 15 items, no brackets), space-separated lists (`Path=170,675 300,675 431,675`), strings (file paths with `/` or `\`, names, free text, sometimes containing `\|` or `^` as in-text line separators), empty values (`EndZone=`), and lists with quoted items (`Key0=0x70,,"F1(EN)"`). Dates are `YYYYMMDD` ints in unit-related files, `MMDD` in `Env/Env.cfg` and `Terrain/Terrain.cfg`. | |
| Booleans | `Yes`/`No` (cfg 2561/3785 lower-folded), `true`/`false` (2112/877), `YES`/`NO`, `True`/`False`, and the digit forms `0`/`1` in places (`Switch ...=1.0`). **Compare case-insensitively**; both word pairs occur even within one file family. `on`/`off` never occur. | |
| Duplicates | Duplicate keys inside a section occur in 29 cfg files (+2 ini) - always a data-entry slip (same key repeated with the same or a different value, e.g. a unit's `Displacement` twice, an `AirGroup` `StartDate` twice). Duplicate section names: 4 cfg files (e.g. a duplicated `[Unit 10]` in one roster file, `[RADAR]` in a menu file). Recommended behaviour: **last value wins** for keys; for repeated sections merge into the same section (last key wins) and log a warning. | strict-parse run |
| Case | Keys, section names, and enumerated values are matched case-insensitively. Examples of mixed casing across files: `UnitType` vs `Unittype`; `Armor Level` vs `armor level` is not seen but `Destructible=Yes/YES`. File names are case-insensitive too (`SIM.CFG` vs `Sim.cfg`, `Airstrike.cfg` vs `AirStrike.cfg` in different data sets). | |
| Global keys | A key before any section header occurs in exactly one file (an OAE-only tuning file in `Cfg`, ~115 keys, key names are English sentences). Treat as section `""`. | |
| Malformed lines | See table below. 10 cfg lines, 2 ini lines, 5 log lines in total. | |

### Strict-parser result
A strict parser (blank, `;` comment, `[section] ;comment`, `key = value` with the key not
starting with `=`/`[`/`]`/`;`; reject duplicate keys, duplicate sections, keys before a
section, any other line) over all `.cfg .eqp .sns .ini .log` files of the three sets:

| Ext | Files | Strict OK | Fail | Reasons |
|-----|------:|----------:|-----:|---------|
| cfg | 5349 | 5310 | 39 | 29 duplicate key, 4 duplicate section, 1 global keys (no section), 10 bad lines (some files have several reasons) |
| eqp | 731 | 731 | 0 | |
| sns | 718 | 718 | 0 | |
| ini | 7 | 4 | 3 | duplicate keys (2), bad line (2) |
| log | 1195 | 1190 | 5 | 5 museum texts broken over two physical lines (see `log.md`) |

Total 8000 files, 7953 strict OK (99.4 %). A **lenient** parser (last key wins, ignore
unparseable lines, allow keys before the first section) accepts 100 %.

Malformed-line catalogue (all are harmless slips; counts are lines):

| Kind | Example (generic) | Where |
|------|-------------------|-------|
| Header-less text where a comment `;` was forgotten | a prose line inside a zone file (`Effects items`) and an author credit line | `Zones.cfg` (stock, OAE) |
| Section header with trailing key text | `[ICON5] Mini9BowTor` (header and a name on one line) | menu `damage_2.cfg` (stock, OAE) |
| Header with a trailing `=` | `[FLOT906]=` | GWX `Menu/cfg/menu/flotillas.cfg` |
| Bare word line, no `=` | a crew/ship name on its own line; `FileName` without `=` | OAE/GWX roster file, GWX `Terrain/Locations.cfg` |
| Typo `;` in place of `=` | `MatFlags;0x1`, `MatFlags0x1` | OAE/GWX `menu_1024_768.ini` |

Parser guidance: split on the first `=`; strip inline `;` comments **only for non-string
formats** (`.cfg/.eqp/.sns/.ini`); in `.log`, `.txt` and any `Text=`/`EntryText=` value a `;` is
data (in `.log` Text values `;` is not used as comment, see `log.md`). Quoted strings in
`Commands_*.cfg` keep their quotes and may contain `,`.

## Where the files are

| Folder | cfg stock / OAE / GWX | What it holds |
|--------|----------------------:|---------------|
| root | 1 / 1 / 1 | `Zones.cfg`: damage-zone properties |
| `Sea`, `Air`, `Land`, `Submarine`, `Ordnance` | 59+15+23+10+4 / 202+33+49+23+3 / 190+72+61+26+5 | one **unit cfg** per unit folder (`<Dir>/<Base>/<Base>.cfg`), plus per-folder `EnglishNames.cfg` / `GermanNames.cfg` (GWX also `FrenchNames.cfg`), and `Sea/CargoDef.cfg` |
| `Roster` | 365 / 2095 / 1810 | per-country class rosters: `Roster/<Country>/<Type>/<ClassName>.cfg`, plus `DefSide.cfg`, `English.cfg`, `German.cfg` (GWX `French.cfg`) |
| `Cfg` | 36 / 37 / 38 | game-wide tuning, messages, crew, flotillas, commands |
| `Menu` | 26 / 26 / 26 | UI layout fragments (damage screen, equipment, dials, maps, flotillas, cursor) |
| `Terrain` | 3 / 3 / 3 | `Locations.cfg`, `TerMaps.cfg`, `Terrain.cfg` |
| `Env`, `Sound`, `Museum` | 1 each | `Env/Env.cfg`, `Sound/Music/music.cfg`, `Museum/Media.cfg` |
| `NavalAcademy`, `SingleMissions` | 10+20 / 5+7 / 15+37 | `Media.cfg` per lesson / mission language folder (loading screen map) |

### Unit identity: how cfg ties to the other files
A **unit** is a folder `data/<Type>/<Base>/` (Type in `Sea Air Land Submarine`; `Ordnance` units
have no model) holding files that share the base name:

`<Base>.cfg` (identity/stats) + `.eqp` (mounted equipment) + `.sns` (sensors) + `.dat` (model,
other agent) + `.sim .zon .dsd .val` (other agents) + `<Base>_en.log` / `_ge.log` / `_fr.log`
(museum text, `log.md`) + `_shp.tga`/`_sil.tga` (silhouette images).

Verified for 97 / 300 / 335 unit folders (stock/OAE/GWX): cfg present by definition; `.eqp` in 96/293/329,
`.sns` in 96/289/326, `.dat` in 95/298/332. The cfg `[Unit] ClassName` is a *different* key from
the folder/base name (example: folder `NBB_Bismark` has ClassName `BBBismarck`); the folder
prefix is a nationality-like letter plus a type code, but ClassName must be read from the cfg.
Links outward from the class name:

| From | To | Evidence |
|------|----|----------|
| `[Unit] ClassName` | key in `<Type>/EnglishNames.cfg` `[Names]` (and German/French) -> display name | stock 100/100 classes have a name entry in all 5 folders; OAE 290/304; GWX 100% (a few name keys exist without a unit: OAE 2, GWX 2) |
| `[Unit] ClassName` | `Roster/<Country>/<Type>/<ClassName>.cfg` `[UnitClass] ClassName` (file name equals ClassName) | stock 362/362 roster files have file name == ClassName, and the 100 stock classes == the 100 roster classes (0 unmatched either way); OAE 304 == 304 (2050/2093 file names equal ClassName); GWX 337 of 338 |
| `[Unit] ClassName` | mission files (`.mis`, other agent) refer to units by class name | `DDFletcher`-style names occur in campaign `.mis` files |
| `[Loadout N] Name` (air/land/sub cfg) | `Loadout=` values in the same base's `.eqp` | stock 29/31 distinct loadout names found, OAE 132/135, GWX 194/194 (see `eqp.md`) |
| `[AirGroup N] SquadronXClass` (ships, land bases) | `ClassName` of an Air unit | strings like `TBAvenger`, `FBHurricaneMk1` are Air class names |
| `.eqp`/`.sns` `NodeName` | node tags `cfg#<Node>_<name>` inside the unit's `.dat` | see `eqp.md`/`sns.md` |

## Unit cfg (Sea, Air, Land, Submarine, Ordnance)

Sections: `[Unit]` (always, 442 Sea + 114 Air + 127 Land + 53 Sub + 2 Ordnance files across
sets), `[2DCompartments]` (Sea, Submarine in GWX), `[Loadout N]`, `[AirGroup N]`, `[Salvo]`,
`[Properties]`, `[EngineProperties]` (Submarine). Ranges below are over all three sets.

### [Unit]
| Key | Type | Range / values | Count | Meaning |
|-----|------|----------------|------:|---------|
| `ClassName` | string | unique class id (e.g. `SSTypeXXI`, `DDFletcher`, `FBHurricaneMk1`) | all | the class id used by names/roster/missions |
| `UnitType` | int | Sea 0-16 and 100-105; Submarine 200, 203; Air 300-306; Land 403-408; Ordnance 500 (mine field), 501 (anti-submarine net) | all | unit category. Roster `German.cfg`/`English.cfg` give names: Sea 0 patrol boat, 1 corvette, 2 frigate, 3 escort destroyer, 4 destroyer, 5 minesweeper, 6 light cruiser, 7 heavy cruiser, 8 escort carrier, ...; Air 300 fighter, 301 bomber, 302 dive bomber, 303 torpedo bomber, 304 patrol, 305 helicopter, 306 environment; Land 400-408 incl. 406 air base, 407 naval base, 408 environment (see "Roster" below) |
| `MaxSpeed` | float | Sea 0-44, Air 0-390, Sub 0-20.25, Land 0 | all | knots (comparable with the manual's speeds; Likely) |
| `MinSpeed` | float | Air 0-100, Land 0 | Air, Land | stall/minimum speed |
| `MaxSpeedSubmerged` | float | 4-17.5 | 42 sub files | knots |
| `Length` `Width` `Mast` `Draft` | float | metres: ship length 2.1-310, beam 2.1-40, mast 0-59.7, draft 0.2-13.6 | most Sea/Sub | hull dimensions (the museum text echoes them, `log.md`) |
| `Beam` | float | 13.3 | 1 GWX file | alias of `Width` in one file |
| `Displacement` | int | 1-81237 (ships), 234-100000 (subs) | 409 Sea, 24 Sub | tonnes |
| `DisplacementVariation` | int | 5 | 1 OAE file | unknown, percent? |
| `RenownAwarded` | int | Sea 0-6850, Air 0-100, Sub 0-592, Land 0-10 | most | renown for sinking/destroying (Likely; see `notes/manual/career.md`) |
| `MaxRadius` | int | 100-2300 | 110 Air | operating radius, km (Likely; AirStrike settings use km) |
| `HumanPlayable` | YES/NO | | 41 Sub | whether the player may select this boat |
| `Interior` | path | `data/Interior/<Dir>/<Prefix>` | 24 Sub | interior model directory (Interior assets belong to other notes) |

### [2DCompartments] (Sea, GWX Submarine)
| Key | Type | Meaning |
|-----|------|---------|
| `UnitPos` | `x,y,w,h` ints | rectangle of the unit silhouette on the 2D damage screen |
| `NbOfComp` | int 1-6 | number of compartments |
| `Name1..NbOfComp` | string | compartment names (`Propulsion`, `Keel`, `Engines Room`, `Fore/Aft Ammo Bunker`, `Fuel Bunkers`, ...) |
| `Area1..N` | `x,y,w,h` ints | rectangle of each compartment (12 of 968 values are malformed lists) |

### [Loadout N] / [AirGroup N] / Submarine blocks
| Section.Key | Type | Meaning |
|-------------|------|---------|
| `[Loadout N] Name` | string | loadout label (`3x500Kg Bombs`, `8xDepth Charge`, `20mm Twin`, `Crew on Deck`, `Empty`, `Merchant`). Air stock 25 entries / 13 files. |
| `[Loadout N] Type` | int | Air 1-5, Sea 0-2, Land 1, Sub 1; meaning unknown (not the number of bombs: 3x500 has Type 3, 5x250 has Type 2) |
| `[AirGroup N] SquadronKClass` / `SquadronKNo` | string / int 1-50 | aircraft class id and count per squadron slot K (ships: carriers; land: air bases, 580 squadron entries in 96 files) |
| `[AirGroup N] StartDate` / `EndDate` | YYYYMMDD | validity window of the group |
| `[Properties]` | `PeriscopeDepth 10.5-15`, `SnorkelDepth 8-15`, `CrashDepth 70-80`, `MaxDepth 150-300`, `SurfaceDepth 5-10`, `TorpLaunchMaxDepth 16-50`, `StormConditions n,f` | metres; storm pair (7,0.1) etc. (Submarine, 24 files = 8 per set) |
| `[EngineProperties]` | `AllStop`=0, `AheadSlow` 0.2-0.4, `AheadOneThird` 0.4-0.57, `AheadStandard` 0.6-0.8, `AheadFull` 0.85-0.94, `AheadFlank` 1, `BackSlow` -0.26, `BackStandard` -0.4, `BackFull` -0.53, `BackEmergency` -0.66 | engine-order speed fractions |
| `[Salvo]` | keys `1..N` (164 entries, 24 files): 2-6 comma numbers | torpedo salvo presets: each a list of 1-based tube numbers; row n is position n of the TDC's salvo knob (`Dials.cfg` type 32, 8 positions), whose face shows the list as written ("I, III, II, IV"; observed, `observed/ui/stations.md`); whether the list order is also the firing order is Unknown |

Ordnance cfgs hold only `[Unit] ClassName`, `UnitType` (500/501), `MaxSpeed=0`.

## Names files (`<Type>/EnglishNames.cfg`, `GermanNames.cfg`, `FrenchNames.cfg`)
One `[Names]` section; keys are class ids (exactly the `[Unit] ClassName` values of that
folder), values are display names. Stock: Sea 56, Air 13, Land 21, Sub 8, Ordnance 2 keys, one
file per language (en, ge) per folder. OAE: English only (Sea 194, Air 32, Land 42, Sub 22);
GWX: en/ge/fr (Sea 186, Air 69, Land 58, Sub 24, Ordnance 2). Key lookup is case-insensitive;
a key may be duplicated once (GWX Air: one class twice).

## Sea/CargoDef.cfg
`[CargoEntry N]`: `NodeName` (cargo name), `LinkName` (a model name from the Library),
`StartDate`/`EndDate` (YYYYMMDD; EndDate may be absent), `CargoType` 0 = freight, 1 = ammo, 2 = oil
(Likely). Same NodeName/LinkName/StartDate/EndDate pattern as `.eqp`.

## Roster (`Roster/<Country>/<Type>/<ClassName>.cfg`)
Country folders in stock: American, Australian, Brasil, British, Canadian, Environmental, France,
FreeFrench, German, Greece, India, Italian, Japan, Netherland, NewZealand, Norway, Poland,
Romania, Russia, SouthAfrica, Sweden (OAE/GWX add more). Type folders: `Air Land Ordnance Sea Submarine`.
Stock 362 class files (Sea 216, Land 81, Ordnance 30, Air 27, Sub 8) for 100 classes: one file per
(country, class). OAE 2093 files / 304 classes, GWX 1806 / 338.

| Section.Key | Type | Meaning |
|-------------|------|---------|
| `[UnitClass] ClassName` | string | equals the unit cfg ClassName and the file name |
| `UnitType` | int | same code as the unit cfg (0-501) |
| `AppearanceDate` `DisappearanceDate` | YYYYMMDD | when the class is available (also `FirstAppearanceDate` 12x in stock, typo `AppearanceDat` 3x in OAE) |
| `DisplayName` | string | label used in editors/menus |
| `[Unit N] Name` | string | an individual hull name (a person/ship name - not recorded here); 28 878 entries total |
| `[Unit N] DOC` `DOD` | YYYYMMDD | date of commissioning / of disposal (Likely) |

`Roster/DefSide.cfg`: `[SideEntry N]` with `Country`, `Side` (0 neutral, 1 allies, 2 axis - per its own
header comment), `StartDate`, `EndDate`: a country changes side over time (e.g. a country is
neutral until 1939-09-02, allied from 1939-09-03; 54 entries stock, 127 OAE/GWX).
`Roster/English.cfg|German.cfg` (`French.cfg` in GWX): `[ClassNames]` mapping the generic words
(`Ship Submarine Air Land Warship Merchant Ordnance`) and `TypeNNN` codes (`Type0`..`Type501`) to
localized type names: the authoritative UnitType name table.

## Game-wide cfg (`Cfg/`)

| File | Sections / key pattern | Role |
|------|------------------------|------|
| `Basic.cfg` (69 KB stock) | see "Basic.cfg" below | career progression: renown, ranks, medals, crew stats, boat/equipment upgrade schedule |
| `AirStrike.cfg` | `[AirStrikeSettings]`: keys with spaces and a `;[>0] comment` unit hint, e.g. `Maximum Aircraft Range=2500` (km), `Poor/Novice/Competent/Veteran/Elite Airbase Modifier` 0.2 / 0.35 / 0.5 / 0.7 / 1, `Night Modifier=0.5`, `Default Air Strike Probability=10`, `Logic Steps Between Air Sessions=10` | air strike generation (header comment documents the algorithm) |
| `Contacts.cfg` | `[ContactSettings]` display ranges (km), decay times (s), group size thresholds; `[ContactRange] Short/Medium/Long` 1000/3000/20000 m; `[ContactSpeeds] Merchant/Warship/Air/Convoy=a,b,c,d` knots thresholds | contact classification |
| `CrewAI.cfg` | `[CrewAI]` `Cannon range 1..3`, `AA guns range 1..3`, selection ranges (m) | crew gun AI |
| `Sensors.cfg` | `[SensorParameters]`: per sensor family (Visual, Radar, Hydrophone, Sonar, ...) the same 12 keys: `<S> range/fog/light/waves/speed/noise/sensor height factor`, `<S> aspect`, `<S> enemy speed`, `<S> already tracking modifier`, `<S> decay time`, `<S> uses crew efficiency` | detection model coefficients |
| `Sim.cfg` | `[Mech]`, `[AI Cannons]`, `[AI AA guns]`, `[AI detection]`, `[Visual]`, `[Radar]`, `[Hydrophone]`, `[Sonar]` with time/sensitivity/factor keys | simulation constants (OAE/GWX ship a second copy `SIM.CFG`) |
| `GameplaySettings.cfg` | `[Easy] [Normal] [Hard] [Realistic]`, each the same 17 booleans (`LimitedBatteries`, `LimitedO2`, `RealisticSensors`, `DudTorpedoes`, `NoExternalView`, ...) | difficulty presets; matches the difficulty options in `notes/manual/game-modes-and-menus.md` (Likely) |
| `Effects.cfg`, `EventCamera.cfg` | `[WaterDroplets]`, `[BlurEffect]`, `[Glare]`; `[TorpedoImpact]` shake/blur floats | rendering/camera effect tuning |
| `Label.cfg` | header comment documents the format: `[<Label>] AddNo=n Add0..` / `CheckNo=n Check0..`, `[-SETTINGS-] Check=Yes` | per runtime-category (Ship, Submarine, Airplane, Gun) lists of controllers/user-data to attach |
| `Localization.cfg` | `[Speech] [LipsSync] [SingleMissions] [MultiMissions] [NavalAcademy] [NavalAcademyManual]` with `0=<path>`, `1=<path>` per language index, `[NbLang] Nb` | language -> folder table (path with `\` separators; trailing `; English` comment) |
| `Message_CH/NA/RA/SO/WA/WE.cfg` | `[MsgN] MsgId, Priority, Timeout, ParamK=<count>, MsgOggKJ=<sound-name>`, with commented-out `;..._P_Name.ogg` lines | crew voice message tables (per officer: CH chief engineer, NA navigator, RA radioman, SO sonar operator, WA watch officer, WE weapons officer; Likely from the 2-letter codes and phrases). Each `ParamK` says how many alternative sound names follow in slot K; a message is spoken as a sequence of slots (e.g. "Contact" + type + range). The names have no extension; `.ogg` is implied (the comment shows the real name). |
| `Commands_en/de(/fr).cfg` | `[Contexts]` (`ContextsNb`, `Context0..`), `[Commands]` (`CommandsNb=500`, `MaxKeyCommandsNb=170`), `[CmdN]`: `Name`, `Ctxt=` (list of context indices), `MnID`, `Str` (string id in the `*_menu.txt` file), `KeyK=<keycode>,<flags>,"<help text>"` (`C`,`R`,`c`... flags per the header comment), `Page=<page>,<title>`, `GoBack` | command table and default key bindings; cross-reference `notes/manual/controls.md` |
| `medals.cfg` | `[AWARDED_MEDAL_N] Idx, Cantity` | player's medal counts (a save-game-like state file shipped as data) |
| `submarine.cfg` | `[EQUIPMENT_N] Idx, Idx_Version, Cantity` | player's current equipment (state file) |
| `progress.cfg` | `[Intro]`, `[data/SingleMissions/.../X.mis]` with `DataSize=<bytes>` | loading progress calibration: bytes to load per mission (section name is a data path) |
| `Flotilla.cfg` (109 KB) | `[Flotilla]`: `NbFlotilla`, `NbStartingFlotilla`; per flotilla K: `FlotillaK` (string id), `TOK`, `NbStartingDateK`, `NbDateK`, `EmblemK` (tga path), `NbBasesK`, `BaseK_J=<id>;<port>`, `DateK_J_I`/`MonthK_J_I`, `DeparturePointLong/LatK_J` (metres, projected), `HeadingK_J`, `NbUboatsK`, `UboatK_J`; boat tables: `NameN` (U-boat names), `TypeSubN`, `VersionSubN`, `iNbNameN`, `PlayerStartRenownN`; per-month availability tables `<Month><NNNN>` (Jan0000... 500-560 entries per month) and `TN_NNN` (422 entries) | flotilla and boat schedule by date |
| `UboatAces.cfg` | `[INIT] Nb`, `[ITEMn] Name, NbVal, DateK/MonthK/DayK/TonnageK` | historical ace scoreboard (991 dated tonnage entries, 32 aces; names are person names, not recorded) |
| `crew_config_<II/IX/VII/XXI>_<1..3>.cfg` | `[CREW_MEMBER_N]`: `Name`, `Index`, `NrComp`, `Type`, `Grad`, `Renown`, `Patrols`, `Morale`, `Fatigue`, `HealthStatus`, `HitPoints`, `Experience`, `Rank`, `NrQual`, `QualificationK`, `SpecialAbility`, `MedalsInxK` (9 slots, -1 empty), `HeadIdx`, `HeadTgaIdx`, `BodyIdx`, `BodyTgaIdx`, `HasHelmet`, `HelmetIdx`, `HelmetTgaIdx`, `VoiceIdx` | initial crew roster per boat type (II, VII, IX, XXI) and 3 versions; 121 members in a VII file |

### Basic.cfg
Sections (stock, 27 families): `[LINE_COLORS]` (`0xRRGGBBAA` hex colours), `[DAMAGE]` (`OpenComp 1`, `PartiallyOpenComp 0.5`,
`EnclosedComp 0.1`), `[RENOWN]` (rewards/penalties, e.g. `WrongShipSunk=-5000`), `[PLAYER_RENOWN]`
(`RankLevel0..3`, `MedalScore0..6`, `MedalSettings0..2`), `[MEDALS_CREW]`, `[PROMOTIONS]`
(`RenownStep0..3`), `[TIME]` (`NbDaysInBase=28`, `NbPatrolsInFlotilla`, ...), `[NAVAL_ACADEMY]`
(`Nb=5`, `Nivel<course>_<level>` 20 thresholds), `[CREW_0..8]` (rank tables: Morale/Fatigue min/max/step,
Coef*, `QualEffect`, `Hp`, `Wounded`, `Dead`, `Experience`), `[FATIGUE_COEF]`, `[COMPARTMENT]`
(`IntervalN_M`, `NumberOfCrewN`), `[SUBMARINEn]` (compartment/equipment index table of each boat type: `SubsN`, `TimeRecoveryN`, `Comp N`,
`Nb N`, ~50 named equipment slots mapping to indices, e.g. `Snorkel=25`, `DeckGun=24`),
`[SUBMARINE_AMMOn]` (loadout tables by year: `ForeTubeN`, `ForeResInternN`, `AftTubesN`, `RenownN`, `YearN`, `Supercharger_N`,
`Batteries_N`, `Hydrophone_N`, `Radar_N`, ... with ids 1260-1305 that look like string ids), `[SUBMARINE_AMMOLIMITSn]` (`MaxAmmoPerSlot`),
`[AMMO_TYPEn]` (`Idx, Year, Month, AP, HE, AA, SS, Renown`), `[TORPEDO_TYPEn]` (`Idx, Year, Month, Renown, PrototypeYear/Month`),
`[CONING_TYPEn]` (conning-tower variants: `Idx, Year, Month, SubNb, Renown, SubtypeN, SubversionN`, `AN`, `MN`, `SN` gun slots),
`[EQUIPn]`/`[SPECIALn]` (upgrade items: `Name`, `NameIdx` string id, `Year`, `Month`, `NbSub`, `Renown`, `DaysSpent`, `Sub<K>`), `[A n] [M n] [S n] [Z n]`
(gun-mount upgrade kits: `Idx`, `Dummy<K>` = mount/model name, `DaysSpent`, `NbGuns`; `Dummy` values equal the `LinkName`/`dummy` names used in submarine `.eqp` files and the conning-tower object names such as `data/objects/Turm..._hd`),
`[COLOR_n]` (RGB ints). Eight keys repeat inside a section in stock (copy slips).
`Basic.cfg` is the schedule of what the dockyard offers per date and renown; semantics are
Likely (from names and `notes/manual/career.md`).

## Terrain, Env, Sound, Museum, Media
| File | Content |
|------|---------|
| `Terrain/Terrain.cfg` | `[Terrain]` (type-image size `2160x1080`, `TerrTypesNo=11`, `TexTilesPerKM=3`, `DetailTextureTileFactor`, `MaxHeightForTex01`, gradient/transparency floats), `[IdxConversion]` (`IDX n=<terrain type 0-9>` with the source class as a trailing comment; keys contain a space), `[TerrainTypeDefN]` (`TerrainType`, `StartDate`/`EndDate` as `MMDD` (seasonal), `Tex1..`, `ForestName`) - seasons select textures (62 defs over all sets) |
| `Terrain/TerMaps.cfg` | `[TerrainMaps] MapsNo=3, InitialZoom=40000`, `[MapN] Format (raw|data), Resolution=w,h,density, ZoomLevels=list, Tiles=a,b, File=` (backslash path, relative to the install `data` parent) |
| `Terrain/Locations.cfg` | `[Config]` (`MinBuildingTerrainHeight`, `MaxBuildingSlope`), `[Location N]`: `Long`, `Lat` (degrees), `Heading` (0-360), `OnLand` (true/false), `FileName` (model/city object name), `ShowOnMap`, `LocationName`. Counts: stock 209, OAE 740, GWX 747 locations; one `Lat` in each OAE/GWX file is out of range/garbage (3.7e7) |
| `Env/Env.cfg` | `[Environment]` sea-type image size 4320x2160, `LandIDX=255`, `SeaTypesNo`; `[SeaInfo01]` (`StartDate`/`EndDate` `MMDD`, `SeaInfName=SeaInf.raw`, `Compressed=NO`), `[EnvColors]`, `[SkyColors]` (`SeaType<NN>=<file>.dat`, NN = 00/80/150 = Atlantic/Mediterranean/Arctic by file name) |
| `Sound/Music/music.cfg` | `[GENERAL]` (`CertainityTime`, `MinDuration`, `FadeTime`), `[STATES]` (`States=8`, `State1..8` names BEGIN NORMAL BATTLE TENSION HIGH TENSION VICTORY DEFEAT JOY), one section per state with `Tracks=n`, `Track1..n=<file>.ogg` (OAE/GWX trim to few tracks) |
| `Museum/Media.cfg`, `NavalAcademy/**/Media.cfg`, `SingleMissions/<lang>/<Mission>/Media.cfg` | `[Loading]`: `Map=<tga>` (loading screen map image: `museum.tga`, `map.tga`, `SingleMissions.tga`), optional `Path=x,y x,y ...` (route markers, usually commented out) and `EndZone=` | loading screen description (see `notes/observed/ui/loading-screens.md`) |

Loading pictures (`data/Menu/Loading/`, stock, from the bytes): `SingleMissions.tga` and
`museum.tga` are 1024x1024 16-bit (1 alpha bit, clear in every pixel sampled), `Intro.tga`
and `Map.tga` 1024x1024 24-bit; the image occupies the top 1024x768 (the 4:3 screen; rows
below 764 are black). Every picture carries the empty progress-bar frame (thin light
outline round a dark rectangle) but its place differs per data set (from the pixels,
1024x768 canvas, inside rectangle x, y, w, h; the 1440x1440 GWX pictures are the same layout
scaled by 1440/1024):

| Data set | Pictures | Frame inside |
|----------|----------|--------------|
| stock | `SingleMissions`, `museum`, `Map` | 59, 690, 555, 14 (outline x 57-615, y 688-705; black inside) |
| stock | `Intro` (start-up logo) | 303, 679, 410, 14 |
| OAE | `SingleMissions`, `Museum`, `Map` | 59, 378, 532, 36 (middle left; white outline, dark grey inside, luma about 29) |
| OAE | `Intro` | tick marks inside the bar; not found by the detector |
| GWX | `SingleMissions`, `Map` | 57, 686, 535, 21 (faint outline, luma about 45, black inside) |
| GWX | `museum` | 210, 688, 581, 20 (translucent over the picture, inside luma 28-32) |
| GWX | `intro` | 302, 676, 412, 20 |

The frame matches the bar observed in the observer's screenshots of the original (2026-12-11, `notes/observed/ui/loading-screens.md`). Likely: the engine draws the
picture opaque and fills the inside of that frame (the fill length may be capped by the
frame; GWX's is shorter than stock's). OpenSH finds the frame per picture
(`detect_frame`) and fills its inside; `crates/opensh/src/loading.rs`, real-data test
`tests/it/real_loading.rs`.

## Menu cfg (UI fragments, `Menu/cfg/...`, `Menu/MouseCurs/Mouse.cfg`)
Each file is a set of UI element definitions with rectangles and texture crops:
`Pos=x,y,w,h` (pixels at 1024x768), `Pos<K>`/`PosFlot<K>`/`PosBase<K>` variants, `Materials=n`, `Mat <J>=<tga path>` and `Crop <J>=l,t,w,h` (UV
fractions) as paired indexed keys (key text includes a space and 1-2 indices: `Mat 0`, `Crop0 1`, `Mat3 3`), `NameIdx<K>` (string
ids), `Nb`/`GunIdx`. Sections: `[A<n>] [M<n>] [S<n>] [Z<n>]` gun icons per boat, `[CT]` conning tower,
`[ICON<n>] [ID<n>] [SUBS<n>]` damage icons, `[Radar] [Sonar] [Hydrophone] [Snorkel]` equipment overlays, `[FL<n>] [CLK_DAM<n>]` flooding/clock
gadgets, `[Dial<n>]` (`Name`, `Type`, `Dial`/`CrtVal`/`NewVal` hex ids, `DialVal`/`RealVal` min,max pairs, `Circular`, `Cmd`, `SndList`),
`[Map<n>]` (`MapId`, `Position`, `Resolution`, `MajorSqrs`, `ZoomLevels`, ... ), `[Pattern<n>]` (`Name`, `Command`, `File`), `[Cursor N]`
(`Name`, `XO`, `YO` hot spot). Duplicated keys occur in 8 stock menu files (copy slips). Layout semantics belong to
`menu-ini/README.md`.

## Stock vs OAE vs GWX
- **Sizes**: cfg 575 / 2487 / 2287. The large growth is `Roster` (365 / 2095 / 1810 files: per-country,
  per-class rosters with up to hundreds of `[Unit N]` hulls) and `Sea` unit cfgs (59 / 202 / 190).
- **Same files, changed content** (path-matched, line-ending-normalised): stock vs OAE 70 cfg identical, 370 differ, 135 only in
  stock (98 are Roster files, 40 Sea, 13 SingleMissions); 2047 only in OAE. Stock vs GWX: 89 identical, 455 differ,
  31 only stock (27 Roster), 1743 only GWX. OAE vs GWX: 1231 identical, 408 differ.
  Value changes dominate (stock->OAE: 13 006 changed values, 1 677 keys added, 1 095 keys removed; stock->GWX: 10 228 changed, 2 071 added, 561 removed).
  Most changed values are roster names/dates (`Unit N` Name/DOC/DOD), crew roster entries (`Name`, `HeadIdx`,
  `BodyTgaIdx`, `HasHelmet`), flotilla availability tables, ace tonnage entries, `Locations` coordinates,
  and `DisplayName`.
- **New sections/keys**: no new *syntax*. New unit cfg content in the mods: `[Names]` appears as a section inside a unit-folder cfg in GWX Sea/Air/Land
  (one extra cfg per folder holding the French names, i.e. `FrenchNames.cfg`); `[Loadout N]` and
  `[2DCompartments]` for Submarine in OAE/GWX (stock has none); `Mast`, `Draft`, `Displacement`
  for subs; `Beam` and `DisplacementVariation` (1 file each). `Zones.cfg` gains many zone sections
  (192 -> 231 -> 213 zone-list entries; sections 195 -> 232 -> 215) and the keys `Crash Depth`, `Effect<N>` on more zones.
- **New files in `Cfg`**: OAE and GWX add `Main.cfg` (player settings: `[SETTINGS]`, `[TIME COMPRESSION]`, `[VIDEO]`, `[SOUND]`,
  `[PLAYER]` current-state keys such as boat type/name/year and equipment counters `M01`/`A01`..., plus an online-service section with URL/port - not used by OpenSH),
  GWX `Commands_fr.cfg`, and OAE a large global-key tuning file (no section header; ~115 settings with prose key names such as moon-light multipliers, thermal-layer and sensor-impact
  switches; a mod-specific extension) whose file name contains the original game's abbreviation plus a number.
  Case-variant duplicates `SIM.CFG` / `Airstrike.cfg` in OAE/GWX.
- OAE/GWX `Locations.cfg` have 740 / 747 locations vs 209 (stock), many with `ShowOnMap`/`LocationName`.

## Open questions
- Exact semantics of `[Loadout N] Type`, whether the order within a `[Salvo]` list is the firing order, `UnitType` codes 9-16 and 100-105 beyond class-name hints, `CargoType`.
- Whether the engine matches section/key names case-insensitively (assumed; data never conflicts).
- `Zones.cfg` zone names are not found as plain strings in the unit binaries; how zones attach to units (by `.zon`/`.val` index?) is for the zon/val notes.
- Meaning of the `Basic.cfg` id ranges 1260-1305 (look like string-table ids in `*_menu.txt`: to verify against `txt.md`).
- `Flotilla.cfg` monthly tables (`Jan0000`, `TN_NNN`): row/column meaning.
- ~~Whether `Message_*.cfg` sound names resolve to files under `Sound/`~~: they do, as
  `Sound/Speech*/<set>/<Role>_<Mood>_<name>.ogg` (`notes/content/presentation/sound-and-voice.md`; parser
  `opensh_audio::speech::MessageTable`).
