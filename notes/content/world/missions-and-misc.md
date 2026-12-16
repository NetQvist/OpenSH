# Missions, academy, museum, editor assets and other top-level folders — content catalogue

| | |
|-|-|
| **Status** | Likely (inventories and counts Confirmed from directory walks and headers; purposes inferred from names, contents and `Cfg/Localization.cfg`) |
| **Provenance** | Directory walks of every top-level folder of `data/` in `assets/{stock,oae,gwx}` not covered by the unit-folder, Cfg, Terrain/Env, Interior/Crew, Sound and Menu notes (2026-12-11); section statistics of `.mis` files; TGA headers; small `.cfg` files read directly. |
| **Files** | See the table below. |

Formats: [notes/formats/mis/README.md](../../formats/mis/README.md), [notes/formats/cfg.md](../../formats/cfg.md), [notes/formats/log.md](../../formats/log.md),
[notes/formats/txt.md](../../formats/txt.md), [notes/formats/tga.md](../../formats/tga.md), [notes/formats/dat/README.md](../../formats/dat/README.md).

| Folder | Stock files | OAE | GWX | Purpose |
|--------|------------:|----:|----:|---------|
| `Campaigns` | 5 | 4 | 6 | campaign layers + radio message tables |
| `SingleMissions` | 40 | 14 | 197 | stand-alone missions |
| `MultiMissions` | 8 | 0 | 63 | multiplayer missions |
| `NavalAcademy` | 40 | 15 | 55 | tutorial missions, videos, manuals |
| `Museum` | 2 | 2 | 2 | the 3D unit-viewer mission |
| `MissionEditor` | 120 | 122 | 123 | editor icons and harbour map pictures |
| `Misc` | 41 | 67 | 43 | generic effect textures |
| `Textures` | 269 | 439 | 685 | shared texture library ([../presentation/textures.md](../presentation/textures.md)) |
| `Ordnance` | 6 | 5 | 7 | two environmental ordnance units + name tables |
| root: `Zones.cfg`, `scene.*` | 4 | 4 | 4 | damage-zone catalogue; global sky scene |

## Campaigns (`data/Campaigns/Campaign`)
- `Campaign_LND.mis`, `Campaign_RND.mis`, `Campaign_SCR.mis` (stock 0.2 / 6.1 / 2.7 MB; OAE 1.1 / 9.8 /
  8.4 MB; GWX 1.3 / 10.6 / 10.9 MB). These are **three layers** of the campaign world in the
  mission-file syntax. Section statistics (stock):
  `LND` 489 sections: 129 `Unit` + 37 `Group` (+ units inside groups), i.e. static land-side
  objects and fixed groups (suffix guess: land);
  `RND` 36 145 sections: 1 716 `RndGroup` sections with about 53-60 waypoints each (random traffic /
  convoy routes drawn from a pool; suffix guess: random);
  `SCR` 13 580 sections: 1 942 `Unit`, 124 `OrdnanceUnit`, with waypoints (scripted/historical
  units; suffix guess: scripted). (our note; the file stems are the only evidence of the suffix meaning)
  The manual notes confirm the suffixes: random layer = all naval traffic (convoys to fishing
  boats), scripted layer = warship patrols, hunter-killer groups, task forces, minefields,
  land layer = naval and air bases, coastal defences. How the keys behave (spawn intervals,
  route jumps, radii, categories): `notes/formats/mis/campaign-layers.md`, "How the layers' keys behave";
  OpenSH's use: `documentation/campaign/README.md`.
- What the layers contain (2026-12-12 survey). Random templates by name family (stock): 363
  unnamed-prefix, about 190 British and 100 US patrol templates, regional traffic
  (Mediterranean 120, Atlantic 114, English waters 117, Indian Ocean 96, Caribbean 78, South
  Atlantic 54, Western Europe 49, North Sea 45, Norwegian waters 37 ...), 60 iceberg templates,
  hunter-killer and task-force groups, 10 liners and about 64 convoy templates named after the
  historical series (homeward Halifax, slow Sydney-NS, outward, Freetown, Gibraltar, Russian,
  US-Mediterranean, tanker convoys; often one template per series and year). GWX renames most
  templates by home port (Halifax 58, Gibraltar 69, Southend 59, Hartlepool 49, ...).
- Convoy templates (at least 5 merchants and 1 escort): stock 64, OAE 225, GWX 255;
  nominal size 14.6 / 13.7 / 14.4 merchants and 5.5 / 6.2 / 5.8 escorts, expected after the
  per-unit spawn chances 13.7 / 10.8 / 11.1 and 4.8 / 5.3 / 5.0. Historical convoys were
  30-70 ships (`notes/history/merchant-ships.md`), so the layers' convoys are a third to a
  half of historical size. Monthly snapshots and escort growth: `documentation/campaign/README.md`.
- Scripted layer: stock is mostly 1942 stand-alone dated units (warships on patrol loops,
  harbour ships with `DockedShip=true`); the mod sets add 505 / 662 dated groups (historical
  convoys and operations, air raids with `Category=1`). Land layer: coastal batteries
  (stock 37 groups of 4..10 bunkers) and stand-alone harbour objects (anti-aircraft, nets,
  buildings: types 404..408); the mod sets have 1702 / 2202 stand-alone land units.
- `messages_<lang>.txt`: the campaign radio message table (rows begin date/time, end date/time,
  type, probability, interval, text): stock en 59 rows / de 39 rows; OAE en 1 636 (306 KB); GWX
  en 2 587 / de about 1 777 / fr about 1 155 (see notes/formats/txt.md). Content is text only (no voiced lines).
- OAE has 4 files (no German), GWX 6 (adds French messages). The campaign start screen art
  (`Menu/Data/startcampain`, `high libht campagne`, `Campagne02`) is in the menu note.

## Single missions (`data/SingleMissions/<Language>/<Mission>/`)
- Each mission folder holds `<Mission>.mis` and `Media.cfg` (`[Loading] Map=<file>.tga`, the
  loading map from `Menu/Loading`; optional `Path=` and `EndZone=`). GWX also has 7 plain
  `.txt` briefings.
- Stock: 10 missions per language (20 `.mis`): Barham, Bismarck, Courageous, Gibraltar, Malta,
  Scapa Flow, the late-war U-boat mission (`U505`), the new-type boat (`XXI`), Narvik, and
  "Happy Times" (German folder name is a translated title, `Goldenen Zeit`). English and
  German versions are separate `.mis` files with different sizes (translated briefings and
  the same unit layout).
- OAE: only an `English` tree with 7 missions (14 files).
- GWX: English 58 missions, German 57, French 38, in total 197 files of which 153 are `.mis`.
  Most are marked `(GWX)` in the file name and are historical convoy missions (`Convoy SC 7`, `HX 228`, `PQ 17`, `JW 55B`,
  `TM 1`, `TS 37`, `SL 125`, `KS 502`, `PA 69`...), fleet operations, and fun/test missions.
- Language folders map from `Cfg/Localization.cfg` `[SingleMissions] 0=English, 1=German`; the
  third (French) folder is GWX-only. Mission loading uses `Menu/Loading/*.tga`.

## Multi missions (`data/MultiMissions/<Language>/`)
Stock: 4 per language (`MorningWolfpack`, `NightAttack`, `TaskForce`, `storm` with German
translated names). OAE: none. GWX: English 41, German 18, French 4 (the French four carry the same names as the
stock four). 8 / 0 / 63 files, no side files.

## Naval Academy (`data/NavalAcademy/<Course>/`)
Five courses in every full set: `Convoy Attack`, `Flak Artillery`, `Naval Artillery`,
`Navigation`, `Torpedoes`. Per course and language (`English`, `German`; GWX also `French`):
`<Language>/<Title>/<Title>.mis` + `Media.cfg` (loading map) + `<Title>.wmv` (a tutorial video
for that course), and at course level `NavalAcademyManual_<en|ge|fr>.log` (the manual pages of
the course as log entries: `[Log Entry n]` with `Type` and `EntryText`).
- Stock 40 files: 10 `.mis` + 10 `.cfg` + 10 `.log` + 10 `.wmv` (30-88 MB each, 1024x768 WMV3,
  464 MB total: the largest content of the set). The translated course folders have translated
  titles (`Geleitzugangriff`, `Flakartillerie`, `Marineartillerie`, `Torpedos`).
- OAE 15 files (English only, no videos; the `Naval Artillery` manual log is a 17-byte stub).
- GWX 55 files: 15 `.mis`/`.cfg`/`.log` (3 languages) and 10 videos (no French videos).
- Which of the languages is used is selected by `Localization.cfg` `[NavalAcademy]`,
  `[NavalAcademyManual]` (`NavalAcademyManual_en/ge/fr.log`).

## Museum (`data/Museum`)
`Museum.mis` (17 sections: 3 units with waypoints; 3.5 KB stock, 4.3 KB mods) is the scenario
for the in-game 3D unit viewer (seen in the observer's screenshots of the original, 2026-12-11, `notes/observed/ui/museum.md`), with a `Media.cfg`
(`[Loading] Map=museum.tga`). The unit descriptions the viewer lists come from the unit
folders' `.log` files (another note).

## Mission editor assets (`data/MissionEditor`)
Stock 120 `.tga`: `Icons/` 86 icons (32x32, 32-bit): unit-class symbols for mission-editor maps
named `<Class><Side>[S]` where class is `Air`, `Land`, `Ordn`(ance), `Ship`, `Sub`, `WShip`
(warship) and group variants prefixed `G` (`GAir`, `GLand`, `GOrdn`, `GShip`, `GSub`, `GWShip`,
`GRandom`, `GRandomInst`), side is `Allied`, `Enemy`, `Neutral`, and a trailing `S` = the
selected state; plus `Waypoint`, `WaypointLast` (each with `S`), `WP`, `MapNote`, `MapZone`,
`dot`, `Aircraft`. `Locations/` 33 harbour map images `HB_<Port>.tga` at 1024x1024 (ports such as
Kiel, Wilhelmshaven, Lorient, La Spezia, Alexandria, Halifax, ...), and `map_scale.tga`
(4x1). OAE 122 files (+2 Kiel canal harbour images), GWX 123 (+ Scapa Flow). The editor's own
GUI is not in the data (it is a separate tool).

## Misc textures (`data/Misc`, stock 41 `.tga`, 12 MB)
Effect and environment sprites, all (Likely) loaded by name by the renderer/effects:
`SeaFoam01..12` and `foam01..12` (128x128 foam frames; GWX renames to `Foam01..12`),
`caustics` (512x256 8-bit), `lighthalo`, `sunhalo`, `LightSpot`, `CloudsTransition`,
`Damage_metal_a`, `Expl_mask01_a` (the hulls' damage marks, `formats/val/visual-damage.md` `VisualDamage`), `siaj`, `siaj_nave`, `siaj_submarin` (wake streak
textures, 128x256/128x512), `WaterDroplets`, `Radar` (the radar screen texture used by the
RR `RadarView`), `UMark`, `Peak` (512x512), `Nori00/01` (1024x1024, the sky cloud layers named
like the `Nori` node in `scene.dat`), `Senin` (2x2). OAE 67 files (adds numbered explosion masks
`Expl_mask02..08`/`_a`, `Expl_SUB*`, `Damage_SUB`, `EXPwood`, `WaterDroplets2`); GWX 43.

### Weather textures in `data/Misc` (stock; bytes via `opensh-inspect tga`, 2026-12-12)
| File | Size, format | Content (pixels) | Reading | Confidence |
|------|--------------|------------------|---------|------------|
| `Nori00` | 1024², 32-bit | blue-white RGB, alpha 1..199 (mean ≈ 49): soft cloud shapes with clear gaps, tiles | the partial-cloud layer, density in alpha | Likely |
| `Nori01` | 1024², 32-bit, alpha opaque | grey (RGB mean ≈ 110, 122, 135), streaky full cover | the overcast/storm layer | Likely |
| `Senin` | 2×2, alpha 0 | fully transparent | a "no clouds" stand-in (clear sky) | Likely (name and content only) |
| `CloudsTransition` | 64², alpha ramp 0..245 left to right | horizontal gradient | a blend mask between cloud layers (weather change) | Likely |
| `WaterDroplets` | 32², 24-bit | a normal map (B ≈ 130 constant, R/G vary) | water drops on the lens or screen | Likely |

`Nori00` differs in OAE and GWX (same size). No snow, lightning or moon texture exists in
`Misc` (the lightning's textures are in the materials library: `../../formats/storm.md`).
OpenSH uses `Nori00` and `Nori01` as the cloud deck's map
(`documentation/rendering/weather.md`, "Weather and night"), `CloudsTransition` as the
deck's transition mask and `WaterDroplets` as the lens drops' map
(`documentation/rendering/storm.md`).

## Ordnance (`data/Ordnance`)
Two minimal environmental ordnance units, `AntiSubNet` and `Minefield` (each a tiny `.cfg`
with a `[Unit]` class name, unit type 500 (`Minefield`) or 501 (`AntiSubNet`), speed 0, plus a 56-byte `.eqp`), and
`EnglishNames.cfg` / `GermanNames.cfg` (`[Names]` mapping the class name to a display name).
GWX adds `frenchNames.cfg`.

## Other root files
- `Zones.cfg` (47 KB / 59 KB / 54 KB): the **damage-zone catalogue**. Header comment says it lists
  zones and their properties for the damage system; `[Zones List]` numbers zones (stock 192
  entries, e.g. keel, rudders, propellers, radar, antennae, engine room, fuel bunkers, ammo bunkers,
  command deck, funnels, heavy weapons, mast; OAE 231, GWX 213), followed by one
  property section per zone name (stock 194 sections).
- `scene.dat`, `scene.dsd`, `scene.sim`: one global **sky/atmosphere scene**, nodes `Sky`, `Sun`,
  `SunLight`, `SunReflection`, `Moon`, `Clouds`, `Nori`, `Rain`, `fog`, `Flash`, `Ambient`,
  `Dummy` (stock: 4 meshes, 4 textures, 19 controllers; `.dat` 378 KB, `.sim` 180 B). OAE/GWX
  enlarge `.sim` to 4.2/5.2 MB (many added controllers).
- `Sea/CargoDef.cfg`, `Sea/EnglishNames.cfg`, `Sea/GermanNames.cfg`: file-level (non-unit)
  files of the `Sea` folder. `CargoDef`: `[CargoEntry n]` with `NodeName`, `LinkName` (the model
  node that shows the cargo), `StartDate`, `EndDate` (stock all 19380101..19451231) and `CargoType`
  (0 freight, 1 ammunition, 2 oil; our note). Stock 9 entries, OAE 33, GWX 23. The name files map
  unit class names to display names (e.g. icebergs, battleships). (Unit folders themselves are
  documented in the unit catalogue note.)

## Stock vs OAE vs GWX (summary)
- Missions: stock 10 (+10 German) single and 4 multi; OAE 7 single and no multi; GWX 58/57/38
  single and 41/18/4 multi plus 7 text briefings.
- Academy videos: stock and GWX 10; OAE none. Intro movie: GWX and stock only.
- Mod packs grow the editor, effect and texture libraries (OAE `Misc` +26, GWX `Textures` x2.5).

## Open questions
- How the original merges the layers at campaign start (whether random instances that would
  already be under way are placed along their routes, as OpenSH does, or start fresh).
- Which `.mis` keys in the academy courses script the tutorial video (the videos have no stored
  link to a `.mis` besides the folder).
- How `Zones.cfg` zone names are attached to unit models (zone names equal node names?).
