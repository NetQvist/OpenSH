# .mis — mission and campaign-layer files (INI-like text)

| | |
|-|-|
| **Status** | Confirmed for syntax, section types and key sets (parsed in 302/302 files); Likely for most field meanings; a few fields Unknown (see Open questions). |
| **Provenance** | Bytes of every `.mis` in `assets/{stock,oae,gwx}` (45 / 19 / 238 files); cross-checked against the unit-class files under `data/Roster/`. No community documentation used. |
| **Files** | Stock 45, OAE 19, GWX 238 (302 total). Under `data/SingleMissions/<Language>/<Mission>/`, `data/MultiMissions/<Language>/<Mission>/`, `data/NavalAcademy/<Course>/<Language>/<Mission>/`, `data/Campaigns/Campaign/` (3 layer files), `data/Menu/Patterns/` (3), `data/Museum/` (1). |
| **OpenSH parser** | `opensh-sim::mission::mis` (single missions: header, groups, units, waypoints, map zones, objectives, triggers, events; other sections counted); the script that evaluates objectives, triggers and events is `opensh-sim::mission::script` (`documentation/simulation/mission-script.md`). Every single, academy and multiplayer mission of all three sets loads with its script, every kind understood (`real_missions_slow_script_kinds`; survey below, "Mission script survey"; the one `ObjState=-1` read as unset, below). Every stock/OAE/GWX single mission loads (`opensh-sim/tests/it/real_missions.rs`). Waypoint `Loop` is read as a 0-based waypoint index: every stock `Loop` value is 0 (42/42 ship waypoints with a loop; GWX 81/98). Campaign layers: `opensh-campaign::layers` (reuses that parser for groups and units, reads the extra keys, random groups and ordnance itself; all 3 layers of all 3 sets load, `opensh-campaign/tests/it/real_campaign.rs`). |

## Syntax (file level)

Plain text, INI-like. The shared INI dialect is documented in `../cfg.md`; points that are specific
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
  order is fixed (identical in every occurrence; listed in [sections.md](sections.md)).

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
`Unit`/`Group.Unit`; the three campaign files each use one family (see "Campaign layers", [campaign-layers.md](campaign-layers.md)).

## Coordinates

`Long` and `Lat` are world coordinates in metres on a plain **equirectangular** grid of
**120 000 m per degree** on both axes, origin 0 E / 0 N, east and north positive:
`lon_deg = Long / 120000`, `lat_deg = Lat / 120000` (Confirmed; details and evidence in
`../env.md`/`../locations.md` and `notes/content/world/world.md`): a scale scan against the 209 degree
positions in `Locations.cfg` peaks sharply at 120 000 (50 locations have a mission position
within 300 m, 0–5 at neighbouring scales), stock mission positions fall on sea in the terrain
map 96.6 % of the time (Mercator 71 %), and the terrain maps use the same 120 km/degree.
An earlier reading as spherical Mercator (R = 6 378 137 m) was superseded: at the latitudes
first checked (about 36 N) the two give nearly the same northing, which hid the difference.
Ranges in the data (all sets, positions only): `Long` -18.95 M .. +21.05 M (about -158 .. +175
degrees), `Lat` -8.8 M .. +10.2 M (about -73 .. +85 degrees). `Height` is metres: 0 = sea
level, negative = depth (submarines -8..-150, ordnance -13..0), aircraft up to 5000.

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
`real_missions_slow_script_kinds`, 2026-12-12). Counts per set S / O / G.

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

Keys and names around the script (every `.mis` but the campaign layers, read from the
bytes, 2026-12-15; scratch scripts, then `real_missions_slow_keys_explained`):

- No key outside the lists in [sections.md](sections.md) occurs. None of these exist in any
  set: a repeat count or interval on events, a zone shape other than the circle (with its
  optional height band), a leave / stay-inside zone condition, a time window or random time
  on time triggers (`Time` is one value), a side on tonnage (only `TonnageType`).
- Triggers no event lists: stock 0, OAE 0, GWX 14 (13 in single missions, 1 multiplayer).
  Events naming a trigger the file does not define: none in any set.
- Random radii on playable missions' units: `RandStartRadius` > 0 on units stock 0, OAE 0,
  GWX 230 (single 139, multiplayer 91; values 0.3..15, mostly 0.5; 7 of them on the
  player's boat: 1 or 15), on groups GWX 8 (0.5..6); waypoint `Radius` > 0 stock 18, OAE 9,
  GWX 301 (1..100; the stock 50 and 100 are an aircraft's search legs).
- `DeleteOnLastWaypoint=true` on ships and boats with their own waypoints: stock 83, OAE 25,
  GWX 594 (more on units without waypoints: they have no route to end).
- `GameEntryTime` later than the start on the start date: GWX 25 units; `GameExitTime`
  before the start on the start date: none.
- `GameEntryTime` earlier than the start on the start date (AI units, not the player's
  boat): set (non-zero) stock 38, OAE 19, GWX 145 units (head starts 5..300 min, the
  Narvik mission's 25..35 min in all three sets); 0 (no time set, up to 960 min) stock 10,
  OAE 5, GWX 167. The original OAE starts Narvik with the British force 1.9 km from the
  boat and the battle already joined (the observer, 2026-12-19): the units dead-reckoned
  from their 12:00 / 11:50 entries to the 12:25 start at their start speed to the first
  waypoint put the nearest at 1965 m; left at their entry positions it is 9.8 km.
- `ReportPosMin` > 0: one GWX multiplayer unit; `[RndGroup N]`: only GWX multiplayer files
  (13); `[OrdnanceUnit N]` in playable files: GWX multiplayer 5.

## Open questions

- `SeaType` (0/80/150), `EvolveFromEntryDate` semantics, whether an entry time of 0 or
  an earlier entry date also gives a head start,
  `CrewRating` scale names, unit-type codes (`Type`) -> semantic names, `Category` 0/1/2
  (and -1) in groups.
- `TonnageType` 0..2 names; `Event.Cmd` Fail=2 and Delete=2 (never in the data); whether
  events run more than once; whether completing a hidden bonus objective (`ObjType` 3)
  shows it. Settled for OpenSH (*reference*, `documentation/simulation/mission-script.md`):
  `ObjType` 2 / 3 hidden primary / secondary, shown as one by an event; `Trigger.Time` in
  minutes after the script's first tick; `ObjState` 0 = completed, 1 = failed.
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
