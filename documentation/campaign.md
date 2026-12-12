# Campaign world (`opensh-campaign`)

The traffic a career patrol meets: convoys, independent merchants, patrols, task forces,
harbour ships, land defences and minefields, read from the data's three campaign layer files.
Format and data findings: `notes/formats/mis.md` ("Campaign layers"); content overview:
`notes/content/missions-and-misc.md` ("Campaigns").

Crate: `src/crates/opensh-campaign` (layer 4, beside `opensh-sim`; it reuses the sim's
mission parser and unit/route types). Depends on `opensh-core`, `opensh-formats`,
`opensh-vfs`, `opensh-sim`.

## API

| Item | What |
|------|------|
| `Campaign::load(&Vfs)` | Reads `data/Campaigns/Campaign/Campaign_{LND,RND,SCR}.mis` and the roster (`data/Roster`, `DefSide.cfg`). A missing layer is skipped with a warning. |
| `Campaign::spawns_in(t, &Area, seed) -> Vec<SpawnGroup>` | Every group alive at `t` whose reference point lies in the area, dead-reckoned to `t`. Deterministic: the same seed gives the same groups, keys, units and positions whatever the area. |
| `Campaign::ordnance_in(t, &Area)` | Minefields and nets active at `t`. |
| `Area` | `World`, `Circle { centre: GeoPos, radius_m }` (map metres, the gameplay metric of ADR 0014), `Box { west, east, south, north }` (degrees). |
| `CampaignTime` | Minutes since 1938-01-01 00:00 UTC; `from_codes(YYYYMMDD, HHMM)`, `parse("1941-06-01T12:00")`. |
| `SpawnGroup` | `key: GroupKey` (layer, template index, spawn attempt), name, category (sea/air/land), start time, reference position (`WorldPos`), course, speed, `MotionState`, units, remaining route (`Vec<MisWaypoint>`, placed, loop indices rebased), report settings. |
| `SpawnUnit` | Class, type code and kind, origin, side at `t` (from `DefSide.cfg`, else the file's), escort/docked flags, position, heading, speed, crew rating, cargo, loadout, formation station. |
| `SpawnGroup::to_mis_group()`, `to_mis_file(groups, header)` | The group(s) in the sim's mission types: the command unit carries the rest of the route, the others keep station (the mission loader's group rule). |
| `Streamer::new(radius_m, seed)`, `update(&campaign, t, centre)` | Groups entering the radius (placed) and keys of groups leaving 1.2 x the radius or ending. `forget(key)` drops a group the game removed. |
| `layers::parse_layer`, `roster::Roster` | The typed templates and the roster index, for tools. |

Example: `cargo run --release -p opensh-campaign --example traffic -- --data ../assets/stock
--date 1941-06-01 --at 50N,20W --radius 500km [--units] [--seed N]`.

## How the layers combine

All three layers are active together (the manual: the campaign is the union of the layers;
missions run on top of it). The rules below are what OpenSH implements; each is marked with
its evidence level.

### Random layer (RND)
- Spawn attempts at `entry + DelayMin + k * DelayMinInterv` (minutes) for `k = 0, 1, ...`
  while inside `[GameEntry, GameExit)`; each succeeds with the group's `SpawnProbability`.
  Likely: the intervals of the convoy templates match the historical sailing rates (stock
  homeward Halifax 1939 template 5.46 days; 377 such convoys over about 2070 days gives 5.5;
  outward Liverpool 1939-41 template 2.96 days, 345 convoys in about 700 days gives 2.0).
- An instance starts at the group position, moved by a uniform random offset inside
  `RandStartRadius`, heads for waypoint 1 at the group `Speed` and follows the route
  (see "Movement" below). Each waypoint is placed once per instance
  inside its `Radius` (km, Likely). It is removed at the last waypoint
  (`DeleteOnLastWaypoint`). Finite instances outlive the group's exit date (series
  templates hand over to the next year's template; OpenSH choice).
- Groups whose route never ends (a back jump of 100 %, 44 stock / 8 OAE / 25 GWX templates,
  or `DeleteOnLastWaypoint=false`) get **one** instance, from their first successful
  attempt to the group's exit (OpenSH choice: repeating attempts would stack up endless
  patrols, e.g. a harbour patrol template that tries every 3 hours).
- Units: every copy (`No`) of every `RndUnit` is present with its own `SpawnProbability`.
  A unit without `Class` gets a class of its `Origin` and `Type` from the roster, available
  on the spawn date (any date if none is); none was left unresolved in a world snapshot of
  any set. Names are roster hulls in service at the spawn date (classes with more than one
  hull), else `<DisplayName>#<n>`. If no unit is present the instance is empty and skipped.
- Formation (OpenSH layout, a guess: the data gives only `ColumnsNo` and `Spacing`):
  non-escorts in `ColumnsNo` columns with `Spacing` metres between columns and between
  ships, centred on the route point, the `CommandEntry` unit first; escorts evenly round a
  screen `ESCORT_SCREEN_M` = 3 km outside the columns, the first one ahead. Groups without
  non-escorts put their escorts in the columns.
- Aircraft groups (`Category=1`, OAE 74 / GWX 116 templates; heights 100..1500 m) are
  returned like ships with `GroupCategory::Air`; the sim does not fly them yet.

### Scripted and land layers (SCR, LND)
- A group (or stand-alone unit) exists while its command unit's `[GameEntry, GameExit)`
  window contains `t` (dates with `HHMM` times); each member also needs its own window.
- The command unit starts at its position at its entry time (plus `DelayMin`, always 0 in
  the layers) and follows its waypoints like a random instance (radii applied, jumps
  rolled per pass). Members without waypoints keep their start offset from it (the
  mission loader's rule); `DeleteOnLastWaypoint=false` (most scripted units) stops them at
  the end, otherwise they are removed.
- Land groups and units with no speed anywhere on their route are static at their
  position and heading.

### Determinism
Every random choice is a hash of the seed and the identity of what is rolled (layer,
template, attempt, unit entry, copy, waypoint, pass), so results do not depend on query
order, area or thread count.

## Movement
Positions are map metres (`Long`, `Lat`; 120 km per degree on both axes) and routes run on
straight lines in map space, the same space the sim moves units in. A waypoint's `Speed`
applies from that waypoint on; 0 keeps the current speed. `Loop = L` at waypoint `k` sends
the unit to waypoint `L` (0-based) with `LoopProbability` percent, else to `k + 1`; most
jumps in the random layer point forward (route alternatives), the rest back (patrol
cycles). Deterministic cycles are fast-forwarded, so years of patrol loops cost one lap.

## Streaming
`Streamer` queries a circle of 1.2 x its radius each update. A group enters when its
reference point is inside the radius and leaves beyond 1.2 x (hysteresis) or when the
campaign no longer has it. Once entered, the game owns the units (the sim moves, damages
and sinks them); `left` is based on the campaign's own dead reckoning, so the game should
use its own distance test for groups it simulates and call `forget` for removed ones.

## What the sim and game must do to use it
1. At campaign start: `Campaign::load` once per data set (stock 0.3-0.7 s, OAE/GWX about
   1.4 s, release build), then `spawns_in(start, Area::around(player, r), seed)`.
2. Build the scenario: `to_mis_file(&groups, header)`, add the player's unit, then
   `opensh_sim::mission::build_scenario` (classes resolve through the unit catalogue;
   aircraft and land units are skipped by the loader as unsupported).
3. During play: a `Streamer` updated every few game minutes; for `entered` groups the sim
   needs a function that adds a `MisGroup` to a running `SimState` (today
   `build_scenario` only builds a new state; `route_from` and the spawning loop in
   `mission/mod.rs` would be shared). For `left` groups, despawn units that are far from
   the player and unharmed.
4. Optional: `report_pos` (contact reports by radio), `ordnance_in` (minefields and nets),
   cargo and loadout values.

## Statistics (real data, North Atlantic 35..65 N, 70..5 W, 1st of each month 12:00, seed 1)
From `tests/real_campaign.rs` (`real_campaign_monthly_north_atlantic`, `real_campaign_templates`).
A "convoy" is a random sea group with at least 5 non-escort ships and at least 1 escort.

| | Stock | OAE | GWX |
|-|------:|----:|----:|
| Convoy templates (world) | 64 | 225 | 255 |
| Template size, nominal (sum of `No`): ships + escorts | 14.6 + 5.5 | 13.7 + 6.2 | 14.4 + 5.8 |
| Template size, expected (x per-unit probability) | 13.7 + 4.8 | 10.8 + 5.3 | 11.1 + 5.0 |
| Median spawn interval of convoy templates | 12.2 d | 6.0 d | 5.4 d |
| Random sea groups in the box (range over months) | 237..506 | 380..594 | 341..495 |
| Scripted sea groups in the box | 102..177 | 216..326 | 208..295 |
| Convoys in the box (range over months) | 8..29 | 2..46 | 1..38 |
| Mean escorts per convoy 1940 / 1942 / 1944 | 3.3 / 4.4 / 4.7 | 3.9 / 6.0 / 9.0 | 4.5 / 6.5 / 9.9 |
| Mean ships per convoy (all years) | 14..16 | 14..17 | 17..22 |
| World snapshot 1942-06-01: groups / units | 1413 / 2030 | 6155 / 9369 | 6892 / 10 436 |

Compared with history (`notes/history/merchant-ships.md`, `convoy-escort-practice.md`):
- Convoy size: historical Atlantic convoys held 30-70 ships (HX 229 37, SC 122 50, ONS 5
  42, SL 125 42). The layers give 14-22, about a third to half of that, in every set
  (GWX the largest). Faithful to the data, OpenSH keeps them.
- Escorts: history has 2-4 for 1940 convoys (SC 7: two sloops, two corvettes), about 6-9
  for 1943 groups (B7: two destroyers, a frigate, four corvettes), and support groups on
  top later. Stock stays at 3-5 throughout; OAE and GWX rise from 3-4 (1939-40) to 9-10
  (1944), closer to the historical growth.
- Timing: stock places convoys from August 1939 (before the war; its templates start on
  1939-08-01), and the mod sets ramp up from September-November 1939. The stock 1942
  dip (8-11 convoys in the box) follows the stock templates' gaps; the mod sets show no
  dip.

Performance (release): a 500 km circle query takes about 0.6 ms (stock); a query over
the whole North Atlantic box 46-66 ms; a full monthly sweep 1939-1945 3-5 s per set.
Loading parses each layer in pieces of about 400 sections, because the shared INI reader
searches earlier sections linearly for every new one (one parse of the 63 000-section GWX
random layer takes over 4 s; in pieces under 0.3 s).
