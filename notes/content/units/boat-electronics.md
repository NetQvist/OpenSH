# The boats' radar, radar warning receivers and sonar decoys

| | |
|-|-|
| **Status** | Confirmed for keys and values; Likely for the readings marked below |
| **Provenance** | Read from the data of `assets/{stock,oae,gwx}` with our own parsers and the real-data group `real_electronics` (2026-12-13): `data/Library/Sensors.dat` (controllers), `data/Library/AI_Sensors.dat`, `data/Library/Sensors.sim`, `data/Cfg/Basic.cfg` (`[EQUIP4..6]`, `[SUBMARINE_AMMO<n>]`), `data/Menu/en_menu.txt`, `data/Cfg/Commands_en.cfg`, the speech folder's file names. History: `../../history/uboat-equipment.md`. |
| **Files** | As above, all three sets. |

## Sets (`Sensors.dat`)

Each set is a `SensorData` controller. `SensorType`: 0 visual, 1 radar, 2 sonar, 3
hydrophone, 4 radar warning receiver (*Likely*: every set of type 4 is a receiver by name
and menu description). The set's name is the **root** node of the controller's object; the
packs put the controller on a child node (*Confirmed*: the child names are aerial parts).
Keys used: `MaxRange`, `PreciseRange`, `Surface` (reference echo, m²), `SweepPeriod` (s),
`SweepArc` (beam, degrees), `ProbInsideArc`, `Revolving`, `Bearing[]` (`BearingMin`/
`BearingMax`, relative clockwise degrees; the fixed forward array is `[0,20]` + `[340,360]`),
`MinSensorHeight`/`MaxSensorHeight`.

| Set | Stock | OAE | GWX |
|-----|-------|-----|-----|
| FuMO 29 GEMA (and the IX's copy) | 7500 m, ±20°, sweep 5 s | 12 500 m | 7500 m |
| FuMO 30 | 7500 m, all round, 15 s | 14 000 m, revolving | 8000 m, revolving |
| FuMO 61 / 64 Hohentwiel | 8000 / 8000 m | 17 000 / 18 000 m, revolving | 10 000 / 16 000 m, revolving |
| FuMO 391 | 10 000 m | 21 000 m | type 4 (a receiver), 9500 m |
| Metox | 4000 m | 10 000 m (sweep 40 s) | 15 000 m |
| Borkum | 5000 m | 14 000 m | 18 000 m |
| Naxos | 7500 m | 15 500 m | 16 000 m |
| Tunis | 10 000 m | 19 000 m | 20 000 m |

The packs add snorkel-head receivers (OAE three per boat type, 7250 / 35 000 / 15 000 m;
GWX one). The packs' purchase tables name FuMB 37 sets (from October 1944) that are not in
`Sensors.dat`; they sit in other library files of the packs (OAE a second sensor file,
GWX an AI equipment file), not as boat sets.

No set carries a band or frequency. Menu descriptions do: GEMA ±10° (string 1575; the data
window is ±20°), Borkum 3–0.75 m (1581), Naxos 9–12 cm (1582), Tunis for 3 cm (1583)
(*Confirmed* text; our band reading *Likely*).

## Enemy radars (`AI_Sensors.dat`)

Radar sets (`obj_Sensor` type 1) carry `MinSurface` in three classes in all sets: 1.5
(5 sets: the metric ship sets and ASV I/II), 0.3 (6: Type 271-class and ASV III-class), 0.03
(3: the late 3 cm sets). We read the classes as wave bands (metre, 10 cm, 3 cm): *Likely*,
the grouping matches the history. The generic AI radar has `MinSurface` 0 in stock.
No AI set is a warning receiver: no AI unit hears radar.

## Decoys (`Sensors.sim`)

Nodes `BoldType1`..`BoldType5`, identical in all sets; each holds an `amun_Bold` and a
`wpn_BoldsLauncher`.

| Type | `life_time` | `surface` | `noise` | `bolds_count` | `eject_speed` |
|------|-------------|-----------|---------|---------------|---------------|
| 1..5 | 5, 7.5, 10, 12.5, 15 | 250, 275, 300, 325, 350 | 0 | 10 | 5 |

`life_time` is in **minutes** (*Confirmed* against the menu descriptions 1584–1588: "3–5
minutes" .. "12–15 minutes"). History gives Bold an echo of about 20–25 min; the data wins.

## Fits (`Basic.cfg`)

`[EQUIP4]` radars, `[EQUIP5]` receivers, `[EQUIP6]` decoys: per item `NameIdx` (menu
string), `Year`, `Month`, `Renown`, `NbSub`, `Sub<k><j>`/`Vers<k><j>` and the set name per
boat (`Name<k><j>`, fallback `Name<k>`). `[SUBMARINE_AMMO<n>]` (by `Type`/`Version`) gives
the year's default: `Radar_<y>0`, `RadarWarningReceiver_<y>0`, `Decoy_Launcher_<y>0` (menu
string ids of the items). The boats' `.sns` radar links are empty: the fit comes from these
tables only. Stock VIIC: 1943 GEMA, Metox, Bold 1; 1945 Naxos. GWX fits the VIIC's GEMA in
1942; the packs advance receivers and decoy types with the years (the real-data test prints
the table per boat and year).

## Strings, keys, voices

`en_menu.txt`: 814 "Radar contact, sir! Bearing %03d! %s range!", 817 "Detecting radar
signals!", 4413 "Deploying decoys!", 4414 "Decoys not available!", 1852–1854 the radar
switches (on/off, sweep/focus, range), 1042/2815 "Deploy decoys", 3822–3824 the page names.
`Commands_en.cfg`: `Toggle_radar_view` R, `Deploy_decoys` Ctrl+J; `Radar_toggle_on_off`,
`Radar_toggle_sweep_focus`, `Radar_toggle_range`, `Activate_radar`, `Deactivate_radar`,
`Radar_rotate` have no key. Speech: the chief has "Deploying decoys"; the radio man only
radar damaged / destroyed / repaired; no voice for a radar contact or radar signals.

`Sensors.cfg` families: `Radar` (range 1, aspect 1, decay 150 s, crew efficiency false in
stock, true in the packs), `Radar Warning` (range 1, decay 30 s, crew efficiency true)
(`../rules/sensors.md`).
