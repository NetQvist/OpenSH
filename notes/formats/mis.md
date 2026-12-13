# .mis — mission and campaign-layer files (INI-like text)

| | |
|-|-|
| **Status** | Confirmed for syntax, section types and key sets (parsed in 302/302 files); Likely for most field meanings; a few fields Unknown (see Open questions). |
| **Provenance** | Bytes of every `.mis` in `assets/{stock,oae,gwx}` (45 / 19 / 238 files); cross-checked against the unit-class files under `data/Roster/` and against the shipped mission-editor manual notes (`notes/manual/mission-editor-*.md`). No community documentation used. |
| **Files** | Stock 45, OAE 19, GWX 238 (302 total). Under `data/SingleMissions/<Language>/<Mission>/`, `data/MultiMissions/<Language>/<Mission>/`, `data/NavalAcademy/<Course>/<Language>/<Mission>/`, `data/Campaigns/Campaign/` (3 layer files), `data/Menu/Patterns/` (3), `data/Museum/` (1). |
| **OpenSH parser** | `opensh-sim::mission::mis` (single missions: header, groups, units, waypoints, map zones, objectives, triggers, events; other sections counted); the script that evaluates objectives, triggers and events is `opensh-sim::mission::script` (`documentation/simulation.md`, "Mission script"). Every single, academy and multiplayer mission of all three sets loads with its script, every kind understood (`real_missions_script_kinds`; survey below, "Mission script survey"; the one `ObjState=-1` read as unset, below). Every stock/OAE/GWX single mission loads (`opensh-sim/tests/real_missions.rs`). Waypoint `Loop` is read as a 0-based waypoint index: every stock `Loop` value is 0 (42/42 ship waypoints with a loop; GWX 81/98). Campaign layers: `opensh-campaign::layers` (reuses that parser for groups and units, reads the extra keys, random groups and ordnance itself; all 3 layers of all 3 sets load, `opensh-campaign/tests/it/real_campaign.rs`). |

## Syntax (file level)

Plain text, INI-like. The shared INI dialect is documented in `cfg.md`; points that are specific
to `.mis`:

- Encoding: single-byte, Windows-1252-like (non-ASCII bytes occur in 175 files: German/French
  umlauts and accents, and 0x92 as an apostrophe). Decode as cp1252, not UTF-8. No BOM, no NUL
  bytes, no 0x1A.
- Line ends: CRLF in 302/302 files (no lone LF). Files end with CRLF (one GWX file ends with a
  blank line).
- Every file begins with a blank line then `[Mission]` (298 files); 3 begin with 3 blank lines;
  1 OAE file begins with a few `;` comment lines (a `;` line is a comment; this is the only
  place comments occur, 1/302).
- `Key=Value`, split on the first `=`. No spaces around `=` (sections and keys are
  case-exact). Values run to end of line; no quoting. Empty values occur (`Title=`, `Briefing=`).
- Section headers are `[Name N]` or dotted paths `[Group 1.Unit 2.Waypoint 3]`. Indices are
  1-based and **dense and in order** per kind: 33 479 / 33 479 numbered sections had index equal
  to their ordinal among sections of the same kind in the file (stock 4458/4458, OAE 12172/12172,
  GWX 16849/16849), so the number is also the list position.
- Booleans: `true` / `false` (lower case). Integers plain; floats written as `%f` (six decimals,
  e.g. `7.000000`). Dates `YYYYMMDD` (integer), times `HHMM` (integer, 0..2359).
- Text with line breaks (`Briefing`, `Message`): a literal `|` stands for a line break; `||` is a
  blank line (`Briefing` contains `||` in 267/302 files: 37 stock, 12 OAE, 218 GWX).
- Section order in a file: `[Mission]` first; then unit content (`Group`, `Unit`, `RndGroup`,
  `OrdnanceUnit` and their waypoints); then `MapNote*`, `MapZone*`, `Objective*`, `Trigger*`,
  `Event*`; `[EditorParams]` last (302/302 first/last, no exceptions). Within a kind the key
  order is fixed (identical in every occurrence; listed below).

## Section types

Counts are sections over all files (stock / OAE / GWX).

| Section | Count (S / O / G) | Role |
|---------|-------------------|------|
| `[Mission]` | 45 / 19 / 238 | header: title, date/time, weather, briefing, kind flags |
| `[Group N]` | 101 / 608 / 1133 | scripted group of units (with a command unit) |
| `[Group N.Unit M]` | 760 / 4831 / 10231 | unit inside a group |
| `[Group N.Unit M.Waypoint K]` | 478 / 5748 / 11952 | waypoint of a group unit |
| `[Unit N]` | 2269 / 8339 / 11509 | stand-alone unit (not in a group) |
| `[Unit N.Waypoint K]` | 11727 / 11252 / 18324 | waypoint of a stand-alone unit |
| `[RndGroup N]` | 1716 / 2651 / 2862 | random group template (spawns instances during the campaign) |
| `[RndGroup N.RndUnit M]` | 3383 / 7690 / 9061 | unit template in a random group |
| `[RndGroup N.Waypoint K]` | 31044 / 47749 / 50977 | waypoint of a random group |
| `[OrdnanceUnit N]` | 124 / 503 / 580 | minefield or net entity |
| `[OrdnanceUnit N.Waypoint K]` | 207 / 1186 / 1406 | its geometry |
| `[MapZone N]` | 16 / 9 / 40 | named circular zone |
| `[MapNote N]` | 2 / 1 / 83 | titled note placed on the map |
| `[Objective N]` | 64 / 21 / 290 | mission objective |
| `[Trigger N]` | 86 / 21 / 183 | condition |
| `[Event N]` | 80 / 19 / 169 | action fired by triggers |
| `[EditorParams]` | 45 / 19 / 238 | map view state of the editor |

Per-file kind: every file has exactly one `[Mission]`/`[EditorParams]`. Single missions use
`Unit`/`Group.Unit`; the three campaign files each use one family (see "Campaign layers").

### [Mission]

All 20 keys present in 302/302 files, always in this order.

| Key | Type / range observed | Meaning |
|-----|----------------------|---------|
| `Title` | text; empty in 17 files | mission name (shown in lists; manual: not used in play) |
| `MissionType` | 0 / 1 (231 / 71) | 0 = single player, 1 = multiplayer. Confirmed: every type-0 file has exactly 1 unit with `Commander=1` (222/222 non-layer), every type-1 file 1..8 (stock 7 or 8). Matches the manual's radio-button order. |
| `MissionDataType` | 0 / 1 (283 / 19) | 0 = playable mission, 1 = campaign layer (see below). 9 of the 19 are the 3x3 layer files; the other 10 are GWX multiplayer missions with 6 player units each (unexplained, see Open questions). |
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
`documentation/rendering.md`, "Weather and night".

### [Group N] (scripted group) and [Group N.Unit M]

`[Group N]` keys (6, fixed order): `GroupName` (text; 936 distinct), `CommandUnitName` (the `Name` of
a unit of the group; matches unit 1 of the group in 1837/1842 groups, and exists as a unit name
in 1842/1842), `Category` (0/1/2 = 1395/238/209 over the 1842 groups; `RndGroup` uses -1/0/1), `RandStartRadius` (float 0..20), `DeleteOnLastWaypoint` (bool),
`EvolveFromEntryDate` (bool).

`[Group N.Unit M]` and `[Unit N]` share the same keys, in this order:

| Key | Type / range | Meaning / evidence |
|-----|--------------|--------------------|
| `Name` | text | unit instance name. Either `<class display name>#<k>` (e.g. a display name from the roster file plus `#1`) or a proper name. Referenced by group `CommandUnitName`, `Trigger.UnitName`, `Event.Inst`. |
| `Class` | text, 237+338 distinct | unit class = file stem under `data/Roster/<Origin>/<Cat>/` (see "References"). |
| `Type` | int (see table below) | numeric unit type; equals `UnitType` in the roster file in 42 332/42 355 resolved units (stock 3839/3839). |
| `Origin` | text, 45 values | nationality = a folder name of `data/Roster/` (e.g. `British`, `German`, `Environmental`). |
| `Side` | 0 / 1 / 2 | allegiance. 0 neutral, 1 Allied, 2 Axis, from the manual (green / red / blue colouring) and the stock data: over stock non-layer files, all 450 `Side=1` units are British/American/Canadian/Free French and all 127 `Side=2` units German/Italian; the 89 `Side=0` units are British/German/American mixes (neutral or unaligned). |
| `Commander` | 0 / 1 | 1 = player-controlled. Only ever set on submarine units (Type 200/203): 720 units, all in playable missions; never in layer files. |
| `CargoExt` `CargoInt` | -1..32 / -1..2 | cargo variants (index into a cargo table; `data/Sea/CargoDef.cfg` exists); -1 = none/default. Meaning Likely, not decoded. |
| `CfgDate` | `YYYYMMDD` | class/refit date: selects which dated version of the class applies (manual: version varies by date). Equals the roster `AppearanceDate` in only 29 % of units, so it is a chosen version date, not always the first one. One file has a typo (7 digits). |
| `DeleteOnLastWaypoint` | bool | remove unit when it finishes its path |
| `DockedShip` | bool | present in most units (absent in some groups); `true` for 10 420 units, mostly harbour objects. Meaning Likely: unit is moored/docked. |
| `GameEntryDate`, `GameEntryTime`, `GameExitDate`, `GameExitTime` | date, `HHMM` | active window of the unit (manual: entry/exit dates). Dates 1936..1947; defaults `19451231` / `0` and `19380101`. |
| `EvolveFromEntryDate` | bool | Likely: whether `CfgDate` follows the entry date over time (class "evolves") |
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
  such as 0.3 and 15.0 occur).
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
OAE 285 / 218, GWX 329 / 251 (5 minefields in GWX single missions). Usable (a minefield
with density and a line or radius, a net with a line): stock 122, OAE 501, GWX 572.
`Side` is 0 on many; the field's owner then follows its `Origin` (the roster's sides, our
reading). OpenSH's reading, all *Likely* or guesses (`documentation/open-values.md`):
minefield waypoint `Radius` in km as the width of the field along the line (as other
waypoint radii); `Density` as the share in percent of the field's squares (the minefield
object's `SquareLength`, 20 m) that hold a mine: the owner, 2026-12-13, says minefields are
squares that fill with mines (`notes/observed/hazards.md`). Values over all sets: stock
mostly 75 (57 of 78) and 1 (12); OAE and GWX 3..100, with 65 and 75 the commonest; 200 in
2 stock fields (read as two mines a square). Large waypoint radii (5-20 km) go with low
densities (3-15), harbour approaches (0.2-0.5 km) with high ones. Nets run from the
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
2 warship (Likely, `notes/content/game-rules.md`).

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
`notes/content/game-rules.md`).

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

## Coordinates

`Long` and `Lat` are world coordinates in metres on a plain **equirectangular** grid of
**120 000 m per degree** on both axes, origin 0 E / 0 N, east and north positive:
`lon_deg = Long / 120000`, `lat_deg = Lat / 120000` (Confirmed; details and evidence in
`env.md`/`locations.md` and `notes/content/world.md`): a scale scan against the 209 degree
positions in `Locations.cfg` peaks sharply at 120 000 (50 locations have a mission position
within 300 m, 0–5 at neighbouring scales), stock mission positions fall on sea in the terrain
map 96.6 % of the time (Mercator 71 %), and the terrain maps use the same 120 km/degree.
An earlier reading as spherical Mercator (R = 6 378 137 m) was superseded: at the latitudes
first checked (about 36 N) the two give nearly the same northing, which hid the difference.
Observed ranges (all sets, positions only): `Long` -18.95 M .. +21.05 M (about -158 .. +175
degrees), `Lat` -8.8 M .. +10.2 M (about -73 .. +85 degrees). `Height` is metres: 0 = sea
level, negative = depth (submarines -8..-150, ordnance -13..0), aircraft up to 5000.

## Campaign layers (MissionDataType=1)

The three files in `data/Campaigns/Campaign/` are the campaign's world data, one per layer
(manual: layers Land, Random and Scripted; file suffixes LND, RND, SCR). Each is a normal
`.mis` with `MissionDataType=1`, `MissionType=0`, no player unit, empty title/briefing, and no
objectives/triggers/events/zones.

| File suffix | Contents | Stock | OAE | GWX |
|-------------|----------|-------|-----|-----|
| `_LND` | 37 / 86 / 86 groups (all `Category=2`) of land objects (`Type` 403, 404, 406, 407, 408; bases, defences) with `Side` mixed | 213 KB | 1.09 MB | 1.34 MB |
| `_RND` | only `RndGroup`s: 1716 / 2651 / 2849 (template random traffic: convoys, patrols, icebergs...) | 6.06 MB | 9.76 MB | 10.6 MB |
| `_SCR` | scripted `Group`s: 10 / 505 / 662; 1942 / 6588 / 7763 units; ships, aircraft, subs; many `DockedShip=true` | 2.72 MB | 8.37 MB | 10.9 MB |

(Stock/OAE/GWX group counts in table: stock LND 37 groups / 129 units; SCR 10 / 1942; GWX SCR has 106
groups with `Category=1`.) The parser used for playable missions works unchanged for layers;
they are just very large (up to 11 MB, 50 k+ waypoints). `RndGroup` waypoint sections dominate
(stock 31 044 for 1716 groups).

Section counts per layer (stock / OAE / GWX; survey 2026-12-12 over all 9 files):

| Layer | `Group` / `Group.Unit` / their waypoints | stand-alone `Unit` / waypoints | `RndGroup` / `RndUnit` / waypoints | `OrdnanceUnit` / waypoints |
|-------|------|------|------|------|
| LND | 37/262/36; 86/382/64; 86/382/64 | 129/23; 1702/52; 2202/52 | none | none |
| RND | none | none | 1716/3383/31 044; 2651/7690/47 749; 2849/9015/50 915 | none |
| SCR | 10/30/140; 505/4300/5591; 662/5637/9681 | 1942/11 125; 6588/10 835; 7763/14 708 | none | 124/207; 503/1186; 575/1406 |

### How the layers' keys behave (campaign semantics)

Findings from the bytes of the 9 layer files (our history notes serve only as plausibility
checks after the fact); implemented in
`opensh-campaign` (`documentation/campaign.md`). "OpenSH choice" marks rules the data cannot
settle.

- **Group `Category`**: 0 sea, 1 air, 2 land. Confirmed by the unit types: every `Category=2`
  group (37/86/86 LND) holds only types 4xx; every `Category=1` group (OAE SCR 57, GWX SCR 106,
  OAE RND 74, GWX RND 116) only types 300..304, with `Height` 100..1500 in the random ones;
  `Category=0` groups hold ships and submarines (2 OAE and 2 GWX SCR groups also an aircraft
  type). Two GWX random groups use -1 (ships; meaning Unknown).
- **Waypoint `Loop`/`LoopProbability`**: on reaching waypoint `k` (0-based), go to waypoint
  `Loop` with `LoopProbability` percent, else to `k+1` (Likely). In the random layer most jumps
  point **forward** (stock 3041 forward / 53 back, OAE 7889/195, GWX 8007/246); 2229 of the
  stock ones skip exactly one waypoint at 50 %, and the skipped point lies off the straight
  line (e.g. a convoy route's mid-ocean dog-leg), so they are route alternatives. Read 1-based,
  such a jump would point at the next waypoint and do nothing, which supports 0-based (also the
  single missions' reading). Back jumps are patrol cycles: 44 stock / 8 OAE / 24 GWX random
  templates and 1702 / 1020 / 1287 scripted unit paths end in a 100 % jump back (endless).
- **Waypoint `Radius`, `RandStartRadius`**: kilometres (Likely). Read as km, every one of the
  6277 non-zero stock random-layer radii is smaller than the shorter of its two legs (largest
  ratio 0.95); OAE 8 of 30 590 and GWX 10 of 30 884 exceed it (largest 8.8). Values 15..400
  on legs of 100+ km would be meaningless as metres. Mid-ocean convoy waypoints carry the
  largest radii (300-400), harbour approaches 0. (Minefield waypoint radii are the field width
  per the manual, not checked against this.)
- **Random group start**: an instance starts at the group's `Long`/`Lat` (never equal to
  waypoint 1: 0 of 1716 / 2651 / 2849; median 45 km before it) heading for waypoint 1; the
  group `Heading` points at waypoint 1 (median difference 0.5 degrees stock, 0.1 OAE, 1.9 GWX,
  ignoring the 295 stock groups with `Heading=0`). Group `Speed` equals waypoint 1's speed in
  1642/1716 stock (1776/2651 OAE, 1365/2849 GWX).
- **Waypoint `Speed`**: knots from that waypoint on (manual); 0 occurs (46 stock random
  waypoints) and is read as "keep speed", as for missions.
- **`DelayMin` / `DelayMinInterv` / `SpawnProbability`** (random groups): `DelayMin` is always
  60; `DelayMinInterv` 60..54 000 minutes. Reading: spawn attempts every `DelayMinInterv`
  minutes from `GameEntry` + `DelayMin`, each spawning an instance with `SpawnProbability`
  percent (Likely, from the key names and the value ranges: `DelayMinInterv` is a minute
  count from 60 to 54 000 and `SpawnProbability` a percentage). Many intervals are whole
  days plus or minus one hour (e.g. 11 460 = 8 d - 1 h, 20 220 = 14 d + 1 h). Plausibility
  check after the fact: the convoy templates' intervals are consistent with the historical
  sailing rates: stock homeward-Halifax 1939 template 5.46 d (history: 377 such convoys in
  about 2070 days, 5.5 d), outward-Liverpool 1939-41 2.96 d (345 in about 700 days, 2.0 d),
  slow Sydney-NS series 6.8-9.3 d (178 in about 1700 days, 9.5 d). Whether several
  instances of one template may coexist is not visible in the data; OpenSH lets them
  coexist (choice; a convoy's crossing of about 15-20 days is longer than its interval). Endless patrol
  templates with short intervals (a GWX harbour patrol tries every 180 min) would pile up if
  every attempt spawned, so OpenSH keeps one instance of an endless template (choice).
- **`GameEntryTime`/`GameExitTime`**: `HHMM` like the missions; random groups mostly 100 (01:00;
  stock 1348/1716) or 0. Scripted units carry minute-exact times in the mod sets (e.g. 230,
  2330, 2359).
- **`RndUnit`**: each of the `No` copies is present with the unit's `SpawnProbability` (Likely;
  the command entry has 100 % in 1706/1716 stock templates, 2314+245 at 99 % in OAE).
  `CommandEntry` is non-zero in 2 / 47 / 88 templates and then names a merchant (types
  101..103) or once a warship. `Escort=true` only on warship types 0..16 (704 / 1444 / 1726
  entries; plus one merchant-type entry in OAE and GWX).
- **`RndUnit Side`** does not follow the country: OAE writes 0 for 3043 of 3520 British random
  units (1106 of 1891 British are 1 in stock), German units carry 1 in 78 stock entries. OpenSH
  takes the country's side from `Roster/DefSide.cfg` at the date and keeps the file value
  only for countries without an entry (choice).
- **`ColumnsNo`/`Spacing`**: 1..9 columns (stock: 1 in 1661/1716, 4..6 on the convoys) and
  300..2000 m. How ships and escorts are placed from them is not visible in the data.
- **`ReportPosMin`/`ReportPosProbability`**: report interval (minutes) and chance; mod sets
  use 96 000 (GWX 922 templates, about 67 days) and 0 heavily. Meaning (contact reports to the
  player) Likely; used so by OpenSH's contact reports (`documentation/campaign.md`, "The
  living world").
- **Shadowers in convoy templates** (OAE, GWX): some Allied convoy templates of the random
  layer list German submarines among their units (Type VIIC/41 boats and the class `Resupply
  Uboat`, origin German, side 2): boats that sail with the convoy, read by OpenSH as the
  boats shadowing it (they send its contact reports). Stock has none.
- **Scripted layer**: stand-alone units dominate stock (1942 units, 1709 under way with
  waypoints; 216 `DockedShip=true` with waypoints too); the mod sets add hundreds of dated
  groups (convoys, task forces, air raids) whose units have staggered entry times within a
  group (OAE group units: 97 distinct `GameEntryTime` values). `DeleteOnLastWaypoint` is
  `false` for 1938 of 1942 stock stand-alone units and `EvolveFromEntryDate=true` appears
  only in the mod sets (554 / 3704 OAE units).
- **Land layer**: all units have `Speed=0`; 23 / 52 / 52 stand-alone units and 36 / 64 / 64
  group units carry one waypoint (bunker batteries: perhaps the field of fire; Unknown).

Other `.mis` files with `MissionDataType=0`: single missions, multiplayer missions (up to 8
player units), Naval Academy courses (with objectives/triggers/events), 3 menu "pattern"
files (1 player-type unit with a looping waypoint path, no groups) and the museum scene (3
units).

## References between sections and to other data

Verified over all files (matches / total):

- `Group.CommandUnitName` -> `Unit.Name` in the same file: 1842/1842.
- `Event.TriggerN` -> `Trigger.TrigName`: 354/354.
- `Event.Obj` -> `Objective.ObjName`: 55/70 (all 15 failures in GWX: name drift/typo).
- `Event.Inst` -> a `Unit.Name` (7) or a `GroupName` of `Group`/`RndGroup` (23): 30/30.
- `Trigger.ObjName` -> `Objective.ObjName`: 62/67 (5 GWX failures); `Trigger.UnitName` ->
  `Unit.Name`: 50/50; `Trigger.ZoneName` and `Objective.ZoneName` -> `MapZone.Name`:
  39/39 and 47/47.
- Unit class: `(Origin, Class)` -> file `data/Roster/<Origin>/<Category>/<Class>.cfg`
  (categories `Sea`, `Air`, `Land`, `Submarine`, `Ordnance`). Resolved in all stock units
  (3839/3839 incl. RndUnits that name a class); OAE and GWX miss 257 and 593 unit entries
  against their own Roster folder (class files that live only in the stock data set or are
  absent; e.g. a class name containing `/`). The class file's `UnitType` equals the mission's
  `Type` for all stock units (see unit-class notes when written).
- `Name` for a unit usually is a roster `DisplayName` plus `#k` (starts with the display name in
  83 % of stock units, 46 % over all sets; others are proper names, probably taken from the roster `[Unit n]` lists).
- Language and layout: missions come in per-language copies (stock English+German, GWX
  English+German+French, OAE English only) with different file names per language; briefing,
  objective, trigger and event texts are translated, but the structure (units, positions) is
  the same. Each mission folder also contains a `Media.cfg`.

## Stock vs OAE vs GWX

| | Stock | OAE | GWX |
|-|-------|-----|-----|
| `.mis` files | 45 | 19 | 238 |
| Total size | 9.5 MB | 19.4 MB | 26.9 MB |
| Single / multi / layer-or-menu | 20 / 8 / 17 | 7 / 0 / 12 | 153 / 63 / 22 |
| Languages (single/multi) | EN, DE | EN only | EN, DE, FR |
| `Trigger.Time` / Type 1 | 2 | 0 | 24 |
| `MapNote` | 2 | 1 | 83 |
| `Objective` / `Trigger` / `Event` | 64 / 86 / 80 | 21 / 21 / 19 | 290 / 183 / 169 |
| Campaign group/unit growth (SCR) | 10 / 1942 | 505 / 6588 | 662 / 7763 |
| Campaign RND | 1716 templates | 2651 | 2849 |

OAE: English only. It re-ships the three layers, the three menu patterns, the museum, five Naval
Academy courses (stock has five, in two languages) and seven of the ten stock single
missions (Bismarck, Malta and Scapa Flow are absent); no multiplayer missions. Its layers are
2.5 to 4 times bigger than stock. GWX adds about 190 missions (mostly single-player patrols
and multiplayer) and makes all layers bigger still. Differences are additive: the syntax and key
set are the same in all three sets (302/302 files parse with the same rules); the optional keys
`Loadout` (stock 30 units, OAE 1111, GWX 1594), `SecondsUntilReport` (stock 19, OAE 2387, GWX
3058) and `Loadout` on `RndUnit` (OAE and GWX only) are far more common in the mod sets.

## Mission script survey

Kinds over every single, academy and multiplayer mission (stock 38 files, OAE 12, GWX 231;
`real_missions_script_kinds`, 2026-12-12). Counts per set S / O / G.

| Kind | S | O | G |
|------|---|---|---|
| Trigger 0 reach zone | 12 | 5 | 22 |
| Trigger 1 time | 2 | 0 | 24 |
| Trigger 2 objective, state 0 / -1 | 18 / 0 | 10 / 0 | 38 / 1 |
| Trigger 3 unit destroyed | 20 | 0 | 30 |
| Trigger 4 class destroyed | 28 | 6 | 39 |
| Trigger 5 tonnage | 6 | 0 | 29 |
| Event 0 message | 50 | 14 | 104 |
| Event 1 objective, Cmd 1 / 4 / 5 | 0 / 12 / 10 | 0 / 0 / 5 | 2 / 11 / 30 |
| Event 2 instance, Cmd 1 | 8 | 0 | 22 |
| Objective 0 destroy class, `ObjType` 0 / 1 / 3 | 22 / 12 / 4 | 5 / 1 / 2 | 98 / 41 / 9 |
| Objective 1 reach zone, `ObjType` 0 / 1 | 12 / 0 | 8 / 0 | 25 / 2 |
| Objective 2 tonnage, `ObjType` 0 / 1 / 2 / 3 | 8 / 6 / 0 / 0 | 3 / 2 / 0 / 0 | 75 / 23 / 2 / 15 |

Held back (`DelayMin`) units and groups: 14 / 1 / 29. Nine GWX single missions have no
objective at all. No trigger, event or objective kind outside these occurs.

## Open questions

- `SeaType` (0/80/150), `CargoExt`/`CargoInt` index tables, `EvolveFromEntryDate` semantics,
  `CrewRating` scale names, unit-type codes (`Type`) -> semantic names, `Category` 0/1/2
  (and -1) in groups.
- `ObjType` 3 (read as a bonus objective shown when achieved); `TonnageType` 0..2 names;
  `Trigger.Time` unit and absolute vs relative; `Event.Cmd` Fail=2 and Delete=2 (never in the
  data); the `ObjState` value for "failed"; whether events run more than once.
- 20 GWX references to objectives that do not exist (15 events, 5 triggers): mostly the
  French and German copies naming the English objective text (e.g. a convoy mission's tanker
  events); OpenSH lists them and the event never runs.
- Units of `Radius` (waypoint, zone, `RandStartRadius`), `Spacing`, `Density`, `DelayMin*`.
- Why 10 GWX multiplayer missions carry `MissionDataType=1`.
- Which of `Group` or `RndGroup` formations (`ColumnsNo`, `Spacing`, `Escort`) are laid out
  how at spawn; how `Class` is picked for RndUnits without one.
- Campaign layers: whether instances of one random template coexist (OpenSH: yes for finite
  routes, one for endless ones); whether a template's exit date removes live instances;
  the land units' single waypoint; random group `Category=-1`; how `RndUnit Side` is used.
- The OAE and GWX units whose class is not in their own Roster folder: confirm they resolve
  through the stock Roster.
