# `.mis` campaign layers (MissionDataType=1) and their semantics

Split by topic from the .mis note; status, provenance, file counts and open questions: [overview.md](overview.md).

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
`opensh-campaign` (`documentation/campaign/README.md`). "OpenSH choice" marks rules the data cannot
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
  player) Likely; used so by OpenSH's contact reports (`documentation/campaign/README.md`, "The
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
