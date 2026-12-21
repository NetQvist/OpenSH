# Campaign: API, layers, movement, streaming, integration

## API

| Item | What |
|------|------|
| `Campaign::load(&Vfs)` | Reads `data/Campaigns/Campaign/Campaign_{LND,RND,SCR}.mis` and the roster (`data/Roster`; the countries' sides, `DefSide.cfg`, are `opensh_sim::sides`, shared with the missions, `Roster::sides`). A missing layer is skipped with a warning. |
| `Campaign::spawns_in(t, &Area, seed) -> Vec<SpawnGroup>` | Every group alive at `t` whose reference point lies in the area, dead-reckoned to `t`. Deterministic: the same seed gives the same groups, keys, units and positions whatever the area. |
| `Campaign::ordnance_in(t, &Area)` | Minefields and nets active at `t`. |
| `Area` | `World`, `Circle { centre: GeoPos, radius_m }` (map metres, the gameplay metric), `Box { west, east, south, north }` (degrees). |
| `CampaignTime` | Minutes since 1938-01-01 00:00 UTC; `from_codes(YYYYMMDD, HHMM)`, `parse("1941-06-01T12:00")`. |
| `SpawnGroup` | `key: GroupKey` (layer, template index, spawn attempt), name, category (sea/air/land), start time, reference position (`WorldPos`), course, speed, `MotionState`, units, remaining route (`Vec<MisWaypoint>`, placed, loop indices rebased), report settings. |
| `SpawnUnit` | Class, type code and kind, origin, side at `t` (from `DefSide.cfg`, else the file's; a unit in play changes sides with its country, `simulation/missions.md`, "Sides"), escort/docked flags, position, heading, speed, crew rating, cargo, loadout, formation station. |
| `SpawnGroup::to_mis_group()`, `to_mis_file(groups, header)` | The group(s) in the sim's mission types: the command unit carries the rest of the route, the others keep station (the mission loader's group rule). |
| `Streamer::new(radius_m, seed)`, `update(&campaign, t, centre)`, `update_with(.., in_play)` | Groups entering the radius (placed) and keys of groups leaving 1.2 x the radius or ending; with `in_play`, groups in the game judged by their units' position, a group the player holds never leaving ("Streaming"). `forget(key)` drops a group the game removed. `split_stays(centre, &in_play)` and `stragglers(&units, &rule)`: the units fallen out of their groups, streaming on their own. |
| `AirCover::load(&vfs, &campaign)`, `AirPatrols::update(&cover, t, boat, side)` | Air bases and their squadrons; the air sessions that launch patrol aircraft at the boat (`AirLaunch::to_mis_group()`). See "Air patrols". |
| `world::*` | Contact reports, intercept orders and packs, supply points and docking, land defence specs. See "The living world". |
| `layers::parse_layer`, `roster::Roster` | The typed templates and the roster index, for tools. |

Example: `cargo run --release -p opensh-campaign --example traffic -- --data ../assets/stock
--date 1941-06-01 --at 50N,20W --radius 500km [--units] [--seed N]`.

## How the layers combine

All three layers are active together (the campaign is the union of the layers;
missions run on top of it). The rules below are what OpenSH implements; each is marked with
its evidence level.

### Random layer (RND)
- Spawn attempts at `entry + k * DelayMinInterv` (minutes) for `k = 1, 2, ...` (the first roll is one interval after the group's own entry date and time; `DelayMin` has no effect on a random group; no interval: one attempt at `k = 0`)
  while inside `[GameEntry, GameExit)`; each succeeds with the group's `SpawnProbability`.
  Likely, from the key names and value ranges. Plausibility check
  only: the intervals of the convoy templates are consistent with the historical sailing
  rates (stock homeward Halifax 1939 template 5.46 days; 377 such convoys over about 2070
  days gives 5.5; outward Liverpool 1939-41 template 2.96 days, 345 convoys in about 700
  days gives 2.0).
- An instance starts at the group position, moved by a uniform random offset inside
  `RandStartRadius`, heads for waypoint 1 at the group `Speed` and follows the route
  (see "Movement" below). Each waypoint is placed once per instance
  inside its `Radius` (km, Likely). It is removed at the last waypoint
  (`DeleteOnLastWaypoint`); without it the instance takes the last waypoint's speed and
  sails straight on along its heading (at speed 0
  it stays; `PathEnd::Continue`; the sim's own route end holds course and speed the same
  way). Finite instances outlive the group's exit date (series templates hand over to the
  next year's template; OpenSH choice).
- **Endless routes stack up**: groups whose
  route never ends (a back jump of 100 %, a leg without speed, or no
  `DeleteOnLastWaypoint`; 44 stock / 8 OAE / 25 GWX templates by the first two, 0 / 5 / 14
  by the last) make a new instance at every successful roll and none goes (only
  `DeleteOnLastWaypoint=true` at the last waypoint or destruction removes one): a harbour
  patrol rolling every 3 hours at 40 % adds one about every 7 to 8 hours and keeps them all
  (*guess*: whether anything else, the game's unit limits or loading a saved patrol, thins them
  out). At a patrol start the head start places the rolls of one pass of the route before
  it: the straight run through the listed waypoints at the group's speed, then each
  waypoint's speed, back jumps not followed (`route::running_time`; three weeks,
  `HEAD_START_CAP_MIN`, only when none can be worked out: group speed 0, a waypoint before the
  last at speed 0, no waypoints); counted back from the patrol's start
  (`Campaign::with_head_start`; without one from the time asked), never before the group's
  own entry; each roll placed as if sailed since it. Every later roll adds one. (*guess*: whether a
  loaded patrol brings back its instances or replays afresh was not traced; here the
  instances follow from the seed and the time.)
- Routes that end only after chance back jumps (a `Loop` to an earlier or the same
  waypoint below 100 %: 9 stock / 79 OAE / 92 GWX templates, e.g. coastal patrols and a
  Gibraltar convoy series) repeat like finite ones, and each instance sails its rolled route
  until a roll lets it reach its last waypoint (`DeleteOnLastWaypoint`) or it is destroyed:
  no lifetime cap short of the 180-day walk bound below, so long-lived coastal patrols
  build up over a patrol. At a patrol start
  the head start places the rolls of the last `HEAD_START_CAP_MIN` = 21 days before it
  (never less than one pass of the route; *guess*, see "Head start"); every later roll adds
  one. Only the walk is bounded: an instance older than `CHANCE_LOOP_SAFETY_CAP_MIN` = 180
  days is not placed (*ours*, a bound on computation; at a back jump of 99 % about half the
  instances of a route of three-day laps are still at sea then).
- Units: every copy (`No`) of every `RndUnit` is present with its own `SpawnProbability`.
  A unit without `Class` gets a class of its `Origin` and `Type` from the roster, available
  on the spawn date (any date if none is); none was left unresolved in a world snapshot of
  any set. Names are roster hulls in service at the spawn date (classes with more than one
  hull), else `<DisplayName>#<n>`. **The leader always comes**: the `CommandEntry` unit is raised to at least one
  when all its copies fail their roll (its first copy is made present), and it leads the
  group (its lowest present copy first); only a command entry with no class in the roster
  leaves the group without its leader, and then no instance is made. The other entries may
  come out empty. Sections whose command unit has `SpawnProbability` below 100: stock 10, OAE
  337, GWX 371 (as read).
- Formation (OpenSH layout, a guess: the data gives only `ColumnsNo` and `Spacing`):
  non-escorts in `ColumnsNo` columns with `Spacing` metres between columns and between
  ships, centred on the route point, the `CommandEntry` unit first; escorts evenly round a
  screen `ESCORT_SCREEN_M` = 3 km outside the columns, the first one ahead. Groups without
  non-escorts put their escorts in the columns.
  In the mission these offsets become the members' stations: the sim's `convoy` module
  keeps the group in formation, zig-zags and wheels it (emergency turns and scatter only with
  OpenSH's `convoy_emergency_turns` / `convoy_scatter`, off in Faithful)
  (`documentation/simulation/convoys.md`, "Convoys"; real-data test `tests/it/real_convoy.rs`).
- Aircraft groups (`Category=1`, OAE 74 / GWX 116 templates; heights 100..1500 m) are
  returned like ships with `GroupCategory::Air`, and the patrol streams them in like sea
  groups: the sim flies them (`opensh_sim::mission::spawn_group`, `fly_unit`): the command
  unit its own waypoints, the members without waypoints its route shifted by their start
  offset, so the group flies together (`simulation/aircraft.md`).

### Scripted and land layers (SCR, LND)
- A group (or stand-alone unit) exists while its command unit's `[GameEntry, GameExit)`
  window contains `t` (dates with `HHMM` times; the exit is the first minute later than the exit date and time, so the window includes the exit minute, `Window::exit`); the members are not checked one by one: a member's own window plays no part, the group goes whole when its command unit's exit passes, and the same check holds for single units, groups and random groups of the layers, the entry inclusive the same way.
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
applies from that waypoint on; a missing `Speed` key keeps the current speed, a `Speed` of 0 stops the unit at that waypoint for good (in the layers as in a mission). `Loop = L` at waypoint `k` sends
the unit to waypoint `L` (0-based) with `LoopProbability` percent, else to `k + 1`; most
jumps in the random layer point forward (route alternatives), the rest back (patrol
cycles). Deterministic cycles are fast-forwarded, so years of patrol loops cost one lap.
Speeds convert with the mission layer's knot, `MISSION_KNOT` = 0.51499933 m/s
(`opensh_core::units`; *reference*), about 0.1 % above the nautical knot (1852/3600 m/s):
a group at 8 knots covers 8 x 0.51499933 x 86,400 m, about 384 m more a day than at true
knots. It is the movement convention of the campaign and mission layers (route walking
here, a mission's head start); once spawned, the sim's physics moves the units at true
knots, and air launches and every display keep true knots.

## Head start
At a patrol start (and at every later query) the sea already holds the traffic that set
out before it: `spawns_in(t, ..)` places every random instance whose attempt lies before
`t` and whose route has not ended by `t` (finite routes: back to their own route duration,
which bounds them; chance loops: every instance rolled since 21 days, at least one route
pass, before the patrol's start, each until its route ends, at most 180 days old; endless
routes: every instance rolled since one route pass before the patrol's start; without a
patrol start these count back from the time asked), and every scripted group inside its window, each
dead-reckoned to `t` directly along its rolled route (no stepping through the days),
deterministic from the seed. It is in formation about its place at `t`, turned to its
course there, with the rest of its route. When a convoy comes into play its zig-zag clock
starts at its age (`opensh_sim::convoy::set_under_way`, saved with the convoy), so the
phase follows from when it set out. Only the groups in the streaming bubble are spawned;
the rest stay abstract until they enter (see "Streaming"). No set's data has a head start or
pre-roll setting (searched: the layers' header and group keys, `data/Cfg`); a head start
of "up to about three weeks" is met by the routes'
own durations (most under three weeks) and sets the chance loops' head start.

Random sea groups at sea world-wide at a patrol start, seed 1 (`real_campaign_head_start`,
asked without a patrol start, so at the time asked as at a patrol start):
with the chance loops' repeats; in brackets those that set out a day or more before the
start, and the groups in five 200 km bubbles (off New York, off Norfolk, west of
Gibraltar, Biscay, off Batum).

| Start | stock | OAE | GWX |
|-|-:|-:|-:|
| 1939-10-01 12:00 | 990 (892); 42 | 1748 (1423); 201 | 1663 (1367); 284 |
| 1941-06-01 12:00 | 753 (672); 36 | 1728 (1392); 216 | 1652 (1323); 339 |
| 1942-09-15 12:00 | 665 (601); 53 | 1701 (1373); 227 | 1763 (1431); 369 |
| 1943-06-01 12:00 | 721 (658); 58 | 1852 (1506); 245 | 1861 (1499); 396 |

About a fifth (stock a tenth) set out within the last day, two fifths 1–7 days before, a
quarter to a third 1–3 weeks before, and 14–21 % (long voyages and endless patrols) earlier.
A 200 km bubble query takes 0.5–17 ms (release, loaded machine).

## Streaming
`Streamer` queries a circle of 1.2 x its radius each update. A group enters when its
reference point is inside the radius and leaves beyond 1.2 x (hysteresis) or when the
campaign no longer has it. Once entered, the game owns the units (the sim moves, damages
and sinks them): `update_with` takes where the game has each group (`InPlay`: the mean
position of its living units, else of its wrecks), and such a group leaves when that
position is beyond 1.2 x the radius, or, while some of its units live, when the campaign
has it nowhere within 3 x the radius (`STILL_THERE_FACTOR`, *ours*: its route ended or its
exit date passed). A group of wrecks only stays while its wrecks are near, so sunk ships do
not vanish in sight when the campaign's reckoning moves on. Groups the game has nothing of
(land groups, aircraft) go by the campaign's dead reckoning; `forget` drops a group the
game removed. Removing a group (sunk, streamed out, forgotten) never moves another:
every group's place and route step is a function of its template, the time and the seed
alone, so the next group of the same layer on the same route enters at the same update, at
the same place and with the same rest of its route as when nothing was removed (test
`stream::removing_a_group_mid_route_moves_the_next_on_its_route_not_a_step`).

**What the player holds never leaves.** A group with a living unit the player holds
(`InPlay::held`: a contact of the boat's lookouts, radar, hydrophone or sonar, or a unit
within the reach of her eyes, radar, hydrophone or sonar, `opensh_sim::sensors::sensor_ranges`;
the game's `world::held_units`) stays in play wherever its centre is and whether or not the
campaign still has it.

**Stragglers.** Before each update the game splits off the units that have fallen out of
their groups (`stragglers`, `StraggleRule`). A group's formation is its living units the
sim keeps in it (not straggling, not scattered) that have not stopped (below
`STOPPED_SPEED_MS`, 0.25 m/s, about half a knot, *ours*). While a group has a formation, a
living unit falls out when the sim took it out of the formation, when it has stopped, or
when it lies farther than `STRAGGLE_DISTANCE_M` (5 km, *ours*) from its station in the
formation (so a wide escort screen does not count, but an escort hunting away from her
station does), or, without a station, from the formation's centre (the median of its units'
positions, east and north apart, so one unit far off does not move it); every wreck falls
out where it sank. The sim itself takes a ship out of her convoy at her first damage, when
she falls behind, or when she is too far from the leader (`simulation/convoys.md`), so a
damaged or slowed ship is a straggler here too. A group with no formation (a scattered
convoy, a group lying still) splits by the distance from its living units' centre alone; a
group of wrecks only does not split; a group always keeps one living unit (the one nearest
the centre). Both values are tunables (`stream.straggle_distance`, `stream.stopped_speed`).
A unit split off streams as a group of its own by its own position, sailing on or lying
stopped as the sim has it: it stays while it lies within the leave radius or the player
holds it (`Streamer::split_stays`); once it has left, it comes back only with its campaign
group, and that group enters without the units still in play as stragglers. So a crippled
ship stopped beside the boat stays while her convoy streams out, and a straggler sunk later
is her group's ship sunk. Splitting changes only how the units stream: the sim steers a
straggler as before, a contact report of her group still counts her among its living ships
(the player's and the AI boats' shadowing reports, `world::report_units`; the mean position
too), and a boat shadowing a straggler reports her group (`world::group_of`), even when
only she is left in play. A wreck on a shelf kept so near the boat stays a steady contact
in the hydrophone (`game/sound.md`, "Hydrophone station") until she leaves play.

**Damage carried over a despawn.** A damaged unit afloat that leaves play (its group, or
itself as a straggler) keeps its damage with its campaign group (`world::CarriedDamage`, by
the group and the unit's name; `world::UnitDamage`): a ship's hull's structural damage, the
water in her compartments and her flooding state (holes, posture, the flotation zones'
wreck, hole and water, so her machinery's damage too; `opensh_sim::damage::HullDamage`),
and any unit's burn zones' damage and fires (`opensh_sim::fire::ZoneFires`). It takes them
back when it comes into play again with its group, so leaving play repairs nothing. Sunk
units stay sunk (`world::BoatAttacks::strip`). The patrol save carries the stragglers and
the kept damage (`campaign.world`).

A placement dead-reckons a group from its start, which for a route with chance loops walks
every leg since the group put to sea (no cycle to fast-forward): months into the war,
hundreds of legs a group. A patrol's streaming update asks for several areas at its time
(the bubble, the ports and tankers near a surfaced boat, the reports every ten minutes, an
order's group) and its read-ahead for the next update's time, which the next update asks
again; so `Campaign::spawns_in` keeps the placements of the last two times asked, per
entry, made when an area first touches it (`PlacementMemo`; a placement is a pure function
of the entry, the time and the seed, so a kept one is the one made again). GWX off Brest,
4.8 simulated hours: 266,000 scripted placements walked 168 million legs (5.4 s) before;
each entry is now walked once per update. The memo is shared between threads (a lock), so
the game makes the next update's placements on a worker and the update finds them kept
(`game/threads.md`, "Data on the simulation thread").

## What the sim and game must do to use it
1. At campaign start: `Campaign::load` once per data set (stock 0.3-0.7 s, OAE/GWX about
   1.4 s, release build), then `spawns_in(start, Area::around(player, r), seed)`.
2. Build the scenario: `to_mis_file(&groups, header)`, add the player's unit, then
   `opensh_sim::mission::build_scenario` (classes resolve through the unit catalogue;
   aircraft and land units are skipped by the loader as unsupported).
3. During play: a `Streamer` updated every few game minutes; for `entered` groups the sim
   needs a function that adds a `MisGroup` to a running `SimState` (today
   `build_scenario` only builds a new state; `route_from` and the spawning loop in
   `mission/mod.rs` would be shared). For `left` groups, despawn their units, keeping the
   damage of the damaged ones ("Streaming").
4. Optional: `report_pos` (contact reports by radio), `ordnance_in` (minefields and nets),
   cargo and loadout values.
