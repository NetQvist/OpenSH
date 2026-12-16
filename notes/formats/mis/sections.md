# `.mis` section keys: mission, groups, waypoints, ordnance, zones, objectives, triggers, events

Split by topic from the .mis note; status, provenance, file counts and open questions: [overview.md](overview.md).

### [Mission]

All 20 keys present in 302/302 files, always in this order.

| Key | Type / range observed | Meaning |
|-----|----------------------|---------|
| `Title` | text; empty in 17 files | mission name (shown in lists; manual: not used in play) |
| `MissionType` | 0 / 1 (231 / 71) | 0 = single player, 1 = multiplayer. Confirmed: every type-0 file has exactly 1 unit with `Commander=1` (222/222 non-layer), every type-1 file 1..8 (stock 7 or 8). Matches the manual's radio-button order. |
| `MissionDataType` | 0 / 1 (283 / 19) | 0 = playable mission, 1 = campaign layer (see [campaign-layers.md](campaign-layers.md)). 9 of the 19 are the 3x3 layer files; the other 10 are GWX multiplayer missions with 6 player units each (unexplained, see Open questions). |
| `Year` `Month` `Day` | 1939..1945; 1..12; 1..30 | start date |
| `Hour` `Minute` | 0..23; 0..57 | start time (manual: Mission Start `YYYY:MM:DD HH:MM`) |
| `Fog` | 0..3 (222/68/8/4) | starting fog level |
| `FogRand` `CloudsRand` `PrecipRand` `WindRand` | 0..2 | variation level of the matching weather item (manual: "Variation": e.g. Small Changes; `MisHeader::weather_rand`) |
| `Clouds` | 0..2 | starting cloud cover |
| `Precip` | 0..2 | starting precipitation |
| `WindHeading` | 0..320 (integer degrees) | wind direction (0 in 206 files) |
| `WindSpeed` | float 0..15 | m/s; manual says max 15 (observed max = 15) |
| `WeatherRndInterval` | 0..96 (5 in 195) | hours between weather changes; manual says min 2, max 96 (observed min 0 and 1, so not enforced in data; OpenSH clamps to 2..96, `MisHeader::weather_interval_h`) |
| `SeaType` | 0 / 80 / 150 (247/19/36) | not in the manual; meaning Unknown (sea-state or region preset?) |
| `Briefing` | text, `|` = newline | briefing, including the author's headings (manual: free text) |

Weather level names (data: the menu string table `en_menu.txt`, strings 4100–4103 "None,
Light, Medium, Heavy" for fog, 4110–4112 "Clear, Partial, Overcast" for clouds, 4120–4122
"None, Medium, Heavy" for precipitation, 4128 a weather summary format; the random-mission
screen, 3223–3225, says "Precipitations", "rain", "heavy rain"). The level counts match
`Fog` 0..3, `Clouds` 0..2, `Precip` 0..2, so Likely the level order. No string names snow,
lightning or the moon. OpenSH's mapping to visibility, cover and rain:
`documentation/rendering/weather.md`, "Weather and night".

### [Group N] (scripted group) and [Group N.Unit M]

`[Group N]` keys (6, fixed order): `GroupName` (text; 936 distinct), `CommandUnitName` (the `Name` of
a unit of the group; matches unit 1 of the group in 1837/1842 groups, and exists as a unit name
in 1842/1842), `Category` (0/1/2 = 1395/238/209 over the 1842 groups; `RndGroup` uses -1/0/1), `RandStartRadius` (float 0..20), `DeleteOnLastWaypoint` (bool),
`EvolveFromEntryDate` (bool).

Group key surveys (OpenSH's parser over every `.mis` of `assets/{stock,oae,gwx}`, campaign
layers included, 2026-12-15): a group's `EvolveFromEntryDate` equals each of its units' own
in every group of the three sets (false/true groups: stock 434/34, OAE 137/12, GWX
3152/425). `Category` 1 groups hold the aircraft: of their aircraft, stock 20 of 30 have
no waypoints of their own (the command unit has them), OAE 2 of 4, GWX 149 of 204; GWX puts
3 aircraft in `Category` 0 groups. Reading (Likely): 0 sea, 1 air, 2 land; an air group
flies as one formation behind its command unit.

`[Group N.Unit M]` and `[Unit N]` share the same keys, in this order:

| Key | Type / range | Meaning / evidence |
|-----|--------------|--------------------|
| `Name` | text | unit instance name. Either `<class display name>#<k>` (e.g. a display name from the roster file plus `#1`) or a proper name. Referenced by group `CommandUnitName`, `Trigger.UnitName`, `Event.Inst`. |
| `Class` | text, 237+338 distinct | unit class = file stem under `data/Roster/<Origin>/<Cat>/` (see "References"). |
| `Type` | int (see table below) | numeric unit type; equals `UnitType` in the roster file in 42 332/42 355 resolved units (stock 3839/3839). |
| `Origin` | text, 45 values | nationality = a folder name of `data/Roster/` (e.g. `British`, `German`, `Environmental`). |
| `Side` | 0 / 1 / 2 | allegiance. 0 neutral, 1 Allied, 2 Axis, from the manual (green / red / blue colouring) and the stock data: over stock non-layer files, all 450 `Side=1` units are British/American/Canadian/Free French and all 127 `Side=2` units German/Italian; the 89 `Side=0` units are British/German/American mixes (neutral or unaligned). |
| `Commander` | 0 / 1 | 1 = player-controlled. Only ever set on submarine units (Type 200/203): 720 units, all in playable missions; never in layer files. |
| `CargoExt` `CargoInt` | -1..32 / -1..2 | `CargoExt`: 0-based index into `data/Sea/CargoDef.cfg`, the deck cargo (`notes/content/units/deck-cargo.md`); `CargoInt`: the holds' cargo kind (`notes/content/rules/overview.md`); -1 = none. Likely. |
| `CfgDate` | `YYYYMMDD` | class/refit date: selects which dated version of the class applies (manual: version varies by date). Equals the roster `AppearanceDate` in only 29 % of units, so it is a chosen version date, not always the first one. One file has a typo (7 digits). Against the mission's own date (units of playable and layer files, 2026-12-15): mostly earlier (stock 666 earlier; OAE 190 earlier, 8 later; GWX 4805 earlier, 226 the same day; 2 GWX values not a date). |
| `DeleteOnLastWaypoint` | bool | remove unit when it finishes its path |
| `DockedShip` | bool | present in most units (absent in some groups); `true` for 10 420 units, mostly harbour objects. Meaning Likely: unit is moored/docked. Docked units by set (all `.mis`, 2026-12-14): stock 432 (422 with exactly one waypoint, 10 with five; 402 first waypoints at speed 0, 20 at 5 kn), OAE 9468 (1238 with waypoints, 1220 of them one, 1142 first waypoints at speed 0; 38 units with a `Speed` > 0), GWX 10 940 (1306 with one waypoint, 1300 at speed 0); the first waypoint lies a median 360–465 m off (a heading mark, Likely). OpenSH: `MisUnit::docked` (`documentation/simulation/ai.md`, "Docked ships"). |
| `GameEntryDate`, `GameEntryTime`, `GameExitDate`, `GameExitTime` | date, `HHMM` | active window of the unit (manual: entry/exit dates). Dates 1936..1947; defaults `19451231` / `0` and `19380101`. |
| `EvolveFromEntryDate` | bool | Likely: whether `CfgDate` follows the entry date over time (class "evolves"). Over every `.mis` (2026-12-15) mostly false; see the group survey above. |
| `Long`, `Lat`, `Height` | float | start position (see coordinates) |
| `Heading` | float 0..360 | degrees |
| `Speed` | float 0..370 | likely knots (merchants 8..10, destroyers ~15..20, aircraft 300+) |
| `CrewRating` | 0..4 | crew quality (3 in 80 % of units); Likely |
| `DelayMin` | int minutes | start delay; 0 except 44 units with 142 560 (= 99 days, i.e. "effectively never until triggered"; used with spawn events). In a group only the command unit carries it (27/27 delayed groups: stock 8, OAE 1, GWX 18), so the whole group waits with it (Likely); 17 stand-alone units carry it (stock 6, GWX 11). Not every one has an event to spawn it: stock 3 courses (×2 languages: the convoy course's convoy group, the gun and torpedo courses' large merchant), OAE 1 (a 4-unit group in its torpedo course), GWX the same courses and 1 group of 4 in one single mission. The courses need those units from the start (the gun course's primary objective is to sink the large merchant, an event praises its sinking; the convoy course's briefing puts the convoy in front of the boat and its objectives are tonnage sunk), so a 99-day delay that no spawn event names does not hold a unit back (Likely; OpenSH: `mission::UNTIL_SPAWNED_MIN`). |
| `ReportPosMin` | int, -1..14800 | Likely: interval in minutes at which the unit's position is reported; -1 = never |
| `ReportPosProbability` | 0..100 | percent |
| `RandStartRadius` | float 0..15 | random placement radius at start |
| `NextWP` | 0 | only on the first unit of a group and on every `[Unit N]`; always 0 |
| `SecondsUntilReport` | -60.0 or 3600.0 | optional, after `NextWP`; absent from stock group units |
| `Loadout` | text | optional; free-text name of an equipment variant (40-57 distinct, e.g. bomb loads, searchlight, crew on deck, depth charges). Optional keys `DockedShip`, `SecondsUntilReport`, `Loadout` appear in that relative order. Aircraft values equal a cfg `[Loadout N] Name` of the unit's class in stock 30/30, OAE 318/327, GWX 670/687 units (case-insensitive; `real_missions_loadouts`); ship, submarine and land values (`Armed`, `Crew on Deck`, `Big Searchlight` ...) are `.eqp` `Loadout` labels (Likely). OpenSH parser: `MisUnit::loadout`. |

Unit-type codes seen (`Type`), grouped by the roster category folder where the class file lives
(counts of units over all sets; the roster category is a verified link, the semantic names are
inferred and not asserted): Sea 0..16 and 100..105 (4 and 102 most common), Submarine 200 and
203, Air 300..305, Land 306 and 403..408, Ordnance 500 and 501 (the latter only on
`OrdnanceUnit`: 500 minefield class, 501 anti-submarine net class).

### Waypoints (all kinds)

All waypoint sections have the same 7 keys: `Speed` (float), `Radius` (float, 0..500),
`Loop` (int, -1 or a waypoint index), `LoopProbability` (0..100), `Long`, `Lat`, `Height`.

- `Loop=-1` in 164 324 of 192 050 waypoints; otherwise it is an index <= the number of waypoints of
  that path (27 726 cases, 0 violations), so it names the waypoint to jump back to (Likely),
  taken with `LoopProbability` percent.
- `Radius` = random placement radius of the waypoint (manual: "random placement radius"). For
  minefields it is the field width (manual); units of radius are not established (small values
  such as 0.3 and 15.0 occur). OpenSH reads a minefield's as half the width in km (the
  observer's reading, 2026-12-14; `[OrdnanceUnit N]` below).
- Ordnance waypoints always have `Speed=0`, `Loop=-1`, `LoopProbability=100`.
- A group's waypoints belong to the group's units: almost only unit 1 (the command unit)
  of a group carries waypoints (18 128 of 18 178 group-unit waypoints; stock layer: 478 for 101 groups).

### [RndGroup N] and [RndGroup N.RndUnit M]

`RndGroup` keys (23, fixed order): `GroupName`, `Category` (-1/0/1), `CommandEntry` (0..40, index
into the group's `RndUnit` list: always < number of RndUnits, 6229/6229), `Long`, `Lat`,
`Height`, `DelayMin` (always 60), `DelayMinInterv` (60..54 000; minutes between spawns, Likely),
`SpawnProbability` (1..100), `RandStartRadius`, `ReportPosMin`, `ReportPosProbability`,
`Heading`, `Speed`, `ColumnsNo` (1..9 formation columns), `Spacing` (300..2000, metres, Likely),
`DeleteOnLastWaypoint`, `CurrentInstanceID` (always 0), `GameEntryDate/Time`,
`GameExitDate/Time`, `NextWP` (0).

`RndUnit` keys: `Type`, `Origin`, `Side`, `CargoExt`, `CargoInt`, `CfgDate`, `No` (count of
this unit: 1..12; the sum of `No` over a group is its ship count), `Escort` (bool),
`SpawnProbability` (5..100), `CrewRating`, then optionally `Class` (present in 4082 of
20 134 RndUnits; if absent the class is chosen at spawn from `Type` + `Origin` + `CfgDate`,
Likely) and `Loadout` (OAE/GWX only). RndUnits have no `Name`.

Examples of group names show naming conventions (convoy series, patrols, icebergs); instances
spawned from them are not named in the file.

### [OrdnanceUnit N]

Keys: `Name`, `Class` (`Minefield` 692 / `AntiSubNet` 515, over all sets), `Type` (500/501),
`Origin`, `Side`, `GameEntryDate/Time`, `GameExitDate/Time`, `Long`, `Lat`, `Height` (<= 0,
-13..0), `Heading`, `RandStartRadius`, `Density` (0..200; mines per area, Likely; 0 for nets),
`HeightIntervalMin` (-75..-1) and `HeightIntervalMax` (-25..0) (depth band of the field), `NextWP`.
Geometry is entirely in the waypoints (manual: minefields defined by waypoints, nets start at
the entity).

Counts over all `.mis` incl. the campaign layers (2026-12-13, `opensh_sim::hazards`):
stock 78 minefields / 46 nets (all in the campaign layers; stock single missions have none),
OAE 285 / 218, GWX 329 / 251 (5 minefields in two GWX multiplayer missions, 2026-12-15). Usable (a minefield
with density and a line or radius, a net with a line): stock 122, OAE 501, GWX 572.
`Side` is 0 on many; the field's owner then follows its `Origin` (the roster's sides, our
reading). OpenSH's reading, all *Likely* or guesses (`documentation/open-values.md`):
minefield waypoint `Radius` in km as half the width of the field (the circle swept along
the line; circles that overlap at a waypoint do not double the density); `Density` as mines
per km², drawn square by square of the minefield object's `SquareLength` (20 m): the
observer's reading, 2026-12-14 (`notes/observed/combat/hazards.md`, "Crossing a wide field";
before, read as the percent of squares holding a mine, 25× as dense). Values over all sets:
stock mostly 75 (57 of 78) and 1 (12); OAE and GWX 3..100, with 65 and 75 the commonest; 200
in 2 stock fields. Large waypoint radii (5-20 km) go with low
densities (3-15), harbour approaches (0.2-0.5 km) with high ones. Example (OAE scripted
layer, read 2026-12-14): `Minefield#23` (1942-01-01 on) and `#26` (1943-05-01 on), `Side=1`,
`Origin=British`, four waypoints of `Radius` 5.0 in an arc about 100 km west of Brest from
49.05N 4.95W to 47.17N 4.97W, `Density` 10 / 15, `HeightInterval` −15..−4; Brest's own
approach has `GE Minefield#1`/`#2` (`Side=2`, 0.3 km, 50, −8..−4) from July 1940 and Allied
`Minefield#36`/`#37`/`#40` (1 km, 5, −3..−1) from October 1942. Nets run from the
entity's `Long`/`Lat` through the waypoints, `Height` (-13..0) the depth of the net's top.

### [MapZone N] and [MapNote N]

- `MapZone`: `Name`, `Radius` (float 0.75..80), `MaxHeight` / `MinHeight` (optional pair: -10..1000
  / -1000..-22 = vertical extent in metres), `Long`, `Lat`, `Height` (always 0). Circle zones
  referenced by name from triggers and objectives. Unit of `Radius` not established.
- `MapNote`: `Title`, `Text` (free text), `Long`, `Lat`, `Height` (always 0). Note text is
  author-written; not copied here. 83 of the 86 notes are in GWX.

### [Objective N]

Keys: `ObjName` (text, the identifier other sections use), `Obj` (kind), `ObjType`
(importance), `RenownAwarded` (0..7000; 0 in 208/375), then kind-specific keys.

| `Obj` | Kind (per manual fields) | Extra keys | Count |
|-------|---------------------------|------------|-------|
| 0 | destroy N of a class | `ClassName`, `No` (1..50) | 194 (3 GWX use the key `Class` instead of `ClassName`) |
| 1 | reach a map zone | `ZoneName` | 47 |
| 2 | sink tonnage | `Tonnage` (30..52000), `TonnageType` (0..2) | 134 |

`ObjType`: 0 (256) primary, 1 (87) secondary, 2 (2) hidden, 3 (30) unknown, per the manual's
three importance types in the order listed. Evidence for 2: the only `Show` event (Cmd=1 on an
objective) targets a type-2 objective. 3: 25 of 31 events with `Cmd=5` (show and complete)
target type-3 objectives; in the stock convoy mission both type-3 objectives (a troop
transport, two tankers) are completed only by such events, three alternative events for the
tankers (two of one tanker class, two of the other, one of each). Reading: an optional bonus
objective that appears when achieved (Likely; OpenSH shows it when completed). The manual's
`TonnageType` (Merchant ... Any) option order is not shown; statistically 0 any, 1 merchant,
2 warship (Likely, `notes/content/rules/overview.md`).

`RenownAwarded` (0..7000) is the objective's reward (manual: "Renown Awarded"); OpenSH sums it
over the completed objectives in the debriefing.

The objective's goal is self-contained (class and count, zone, tonnage), and events can also
complete an objective: the stock battleship mission completes its "sink a battleship of class A"
objective when a ship of class B is destroyed (an event), and the flak course's "shoot down 5
planes" objective names a class count (20) the mission cannot reach, completed by four events
whose triggers add up to five planes of two classes (5+0, 4+1, 3+2, 2+3). So OpenSH completes an
objective either way (Likely).

### [Trigger N]

Keys: `TrigName` (identifier, referenced by events), `Type` (0..5), then:

| `Type` | Manual name | Extra keys | Count |
|--------|-------------|------------|-------|
| 0 | Reach Zone | `ZoneName` | 39 |
| 1 | Time | `Time` (int, -5..150) | 26 |
| 2 | Objective | `ObjName`, `ObjState` (0, once -1) | 67 |
| 3 | Unit destroyed | `UnitName` | 50 |
| 4 | Class destroyed | `ClassName`, `No` (1..5) | 73 |
| 5 | Tonnage | `Tonnage`, `TonnageType` | 35 |

Type codes follow the manual's list order (Reach Zone, Time, Unit destroyed, Class destroyed,
Objective, Tonnage) only partly: the key sets prove the mapping 0 zone, 2 objective, 3 unit, 4
class, 5 tonnage; 1 is Time by elimination. `Time` reads as minutes since the start (Likely,
weak: values -5..150, mostly 1..12; the stock air-cover mission launches its air groups at 5;
`notes/content/rules/overview.md`).

`ObjState`: 0 in 66 of 67 triggers. Every event waiting on such a trigger congratulates the
player or moves the course on (academy courses: "this was the minimum to pass" after the 8000 t
objective, the next leg's instructions after a zone objective), so 0 = completed (Likely). The
one -1 is a GWX multiplayer trigger whose `ObjName` is the mission's title, not an objective,
and whose event only says a greeting: an editor default left unset (Likely; OpenSH:
`OBJ_STATE_UNSET`, never fires).

### [Event N]

Keys: `EventName`, `Type` (0..2), `TriggersNo` (1..4), `Trigger1`..`TriggerN` (trigger names;
count equals `TriggersNo` in 268/268 events), then:

| `Type` | Meaning | Extra keys | Count |
|--------|---------|------------|-------|
| 0 | message | `Message` (text, `|` newlines), `RepeatedUntilReceived` (bool), `Critical` (bool) | 168 |
| 1 | objective update | `Obj` (objective name), `Cmd` (1, 4 or 5) | 70 |
| 2 | instance update | `Inst` (unit or group name), `Cmd` (always 1) | 30 |

`Cmd` is likely a bit mask matching the manual's check boxes (Show, Fail, Complete): 1 = Show,
4 = Complete (Cmd=4 events use triggers such as "objective done"), 5 = Show+Complete, 2 would
be Fail (never seen). For type 2, 1 = Spawn (manual: Spawn, Delete; Delete = 2 presumably).

Several triggers: **all** must have fired (Likely, strong). The flak course's four "5 planes"
events list class triggers whose counts add up to five (5 of A; 4 of A and 1 of B; 3 and 2;
2 and 3), and the convoy mission's third tanker event pairs "one tanker of class A" with "one
of class B" beside the events for two of either: as alternatives these only make sense as
AND. The navigation course chains messages on "zone reached" plus every earlier objective
completed. Whether an event can run twice is not visible (OpenSH: once).

`Inst` targets (single missions, all sets): 7 stand-alone units, all held back by `DelayMin`;
23 groups, 19 of them with a held-back command unit and 4 (GWX) with none (the spawn then has
nothing to do).

### [EditorParams]

`InitLongOff`, `InitLatOff` (floats), `ZoomIndex` (0..7, 0 in 238). Editor view state only
(manual: map position and zoom). 262 of the 604 offset values are far outside the world range
(|v| > 3e7, up to 1.1e10): uninitialised-looking, ignore them.
