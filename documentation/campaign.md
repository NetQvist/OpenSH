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
| `AirCover::load(&vfs, &campaign)`, `AirPatrols::update(&cover, t, boat, side)` | Air bases and their squadrons; the air sessions that launch patrol aircraft at the boat (`AirLaunch::to_mis_group()`). See "Air patrols". |
| `world::*` | Contact reports, intercept orders and packs, supply points and docking, land defence specs. See "The living world". |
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
  Likely, from the key names and value ranges (`notes/formats/mis.md`). Plausibility check
  only: the intervals of the convoy templates are consistent with the historical sailing
  rates (stock homeward Halifax 1939 template 5.46 days; 377 such convoys over about 2070
  days gives 5.5; outward Liverpool 1939-41 template 2.96 days, 345 convoys in about 700
  days gives 2.0).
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
  In the mission these offsets become the members' stations: the sim's `convoy` module
  keeps the group in formation, zig-zags, turns and scatters it
  (`documentation/simulation.md`, "Convoys"; real-data test `tests/it/real_convoy.rs`).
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

## Air patrols

Module `air` (`AirCover`, `AirPatrols`). The campaign's aircraft come from its air bases through
the air sessions that `data/Cfg/AirStrike.cfg` describes (`notes/content/rules-sim.md`); the
layers' own air groups (RND/SCR category 1, mods only) are streamed like sea groups.

| Part | Rule |
|------|------|
| Air bases | Every layer unit of `Type` 406 (`LargeAirBaseGB` ...; land layer), with its `CrewRating` as the base rating (Poor..Elite) and its entry/exit window (*data*). Side on the date from `DefSide.cfg`. |
| Squadrons | The base class's unit cfg `[AirGroup N]` lists (`StartDate`..`EndDate`, `Squadron<k>Class`, `Squadron<k>No`; *data*). The aircraft classes give the radius of action and the anti-submarine loadout (`opensh_sim::air`). |
| Sessions | Every `Logic Steps Between Air Sessions` × 90 s (stock 15 min, OAE 150 min, GWX 30 min; *data*). Each live enemy base rolls once: chance = coverage × strike probability × night × base rating × close-to-base (*data*: the file's algorithm). Coverage = 1 − distance / radius of its best anti-submarine type that reaches the boat, close-to-base = 1 − distance / `Maximum Aircraft Range` (both *guesses*: the formulas are not in the data). Night = the sun more than 6° under the horizon at the boat (OpenSH choice). |
| Probability | `Default Air Strike Probability` (stock 10 %) plus increases on radio messages (`radio_message_sent`), on detection (`player_detected`) and for the friendly side on contact reports (`contact_report_sent`), falling back by `Atenuation Factor` per session (*data*). |
| Launch | One aircraft of a type that reaches the boat, chosen by squadron size, with a search point inside the 10 km detection area around the boat (*data*: the file's 10 km). `AirLaunch::to_mis_group()` gives a `MisGroup`: the aircraft at the base at 300 m heading for the search point (one waypoint; then the sim's expanding-square search, attack, and the flight home on fuel) and the base itself (`Type` 406: not spawned; the sim adds it to `air.bases` once, the aircraft's home). |

Not modelled: more aircraft for a large target (step 3.4 of the file), carriers' `[AirGroup]`
lists as bases, friendly strikes on reported ships, weather.

API for the game:
1. `AirCover::load(&vfs, &campaign)` once (bases, squadrons, types, settings).
2. `AirPatrols::new(seed)`; every few game minutes `update(&cover, t, boat_position,
   player_side)` returns the `AirLaunch`es of the sessions since the last call (deterministic
   for the seed).
3. For each launch `opensh_sim::mission::spawn_group(state, vfs, catalog,
   &launch.to_mis_group(), launch.at.date_code())`. The aircraft lands at its base by itself
   (`AircraftLanded`, removed by the sim); the game removes aircraft that fly beyond its
   streaming radius with `remove_units` like sea groups.
4. Call `radio_message_sent`, `player_detected`, `contact_report_sent` on those events.

Numbers (`tests/it/real_campaign.rs`, `real_campaign_air_biscay_1943`, a boat at 46 N 8 W,
1943-06-01, 24 h, seed 1):

| | stock | OAE | GWX |
|-|-:|-:|-:|
| Air bases (alive on the date / Allied) | 31 (28 / 21) | 117 (83 / 57) | 190 (126 / 95) |
| Aircraft types named by squadrons | 12 | 28 | 59 |
| Sessions | every 15 min, 10 %, night × 0.5 | every 150 min, 30 %, night × 0.3 | every 30 min, 35 %, night × 0.2 |
| Allied bases with an anti-submarine type that reaches the boat | 7 (851..1544 km; Sunderland, Liberator, Wellington, Catalina) | 3 (1243..1569 km; 2 Catalinas, 2 Wellingtons each) | several (the first launch came from 595 km) |
| Patrols launched in 24 h | 6 (2 at night) | 0 | 11 (0 at night; Wellington, Liberator, Catalina, Mosquito) |
| The layers' own air groups within 500 km in the day | 0 | 34 | 18 |
| First patrol flown in the sim | Sunderland, 851 km out: over the boat after 3.0 h, attacks, the boat is lost; lands at its base after 6.1 h | - | Wellington, 595 km out: over the boat after 2.0 h, attacks, the boat survives; lands after 4.2 h |

History (`notes/history/aircraft.md`): from 13 April 1943 about 75 long-range radar aircraft
patrolled the bay (Operation Derange), and patrols went on June to September 1943; boats
crossed submerged by day and surfaced at night in some reports
(`uboat-crew-and-patrols.md`). Six to eleven aircraft a day sent at one boat plus the mods'
own air groups is in that range. Stock has no air base nearer than 851 km (the coastal bases in Cornwall
are about 550 km away), and OAE's bases near the bay hold only two
aircraft each and its 150 min sessions with the 1500 km close-to-base term give nearly
nothing: in OAE the bay's air cover comes from its layers' own air groups.


## The living world (`world`; the game's `opensh::campaign::world`)

What happens around a patrol besides the traffic: aircraft, shore defences, other boats' and
headquarters' contact reports, orders to intercept, and resupply. The owner's account of
the original (2026-12-13, `notes/observed/campaign-world.md`) sets the frame; the data gives
the places, units and texts; the numbers marked *guess* are in `open-values.md`.

| Item | API |
|------|-----|
| Texts | `world::WorldTexts::load(vfs, lang)`: the menu string table's lines for reports, orders, packs and docking (`world::text_ids`; a line missing in a set falls back to ours). `fill(text, args)` fills its `%s`/`%d`/`%1.0f`. |
| Reports | `world::reports::ContactReports::new(seed)`, `update(&campaign, t, boat, player_side) -> ReportScan { reports, friends }`. |
| Orders | `world::orders::WorldOrders::new(seed)`, `on_report(&report, boat, &friends, &texts)`, `update(t, boat, group_at, &texts)` → `OrderEvent`s; `objectives()` for the patrol's objective list. |
| Resupply | `world::resupply::supply_points(&groups, side, origin)`, `ResupplyState` (`beside`, `tanker_check`, `take_tanker`, `take_port`), `ResupplyRules`, `dock_prompt`. |
| Land | `world::land::site_specs(&group, origin)` → `opensh_sim::land::LandSiteSpec`s (`simulation.md`, "Land defences"). |
| Game | `opensh::campaign::world::WorldRun` (one per patrol, saved under `[game campaign] world.*`): `update` every streaming step (air sessions, reports, docking), `update_orders`, `land_entered` / `group_left`; its messages go to the message log and the patrol's radio log, its open orders to the objectives. |

**Air traffic.** The air sessions of "Air patrols" now run in a patrol: each `AirLaunch`
is spawned with `mission::spawn_group`; an aircraft is dropped when it is beyond
`LEAVE_FACTOR` × the streaming radius *and* flying away (it starts at its base, often
600–1200 km off). The layers' own air groups stream like sea groups. Run: GWX, 46 N 8 W,
1943-06-01 06:00, a stopped surfaced Type VIIC: patrols from 595 km (Wellington),
916 km (Mosquito) and 1217 km (Liberator) launched in the first hours; the Wellington found
and attacked the boat after 2.6 h (`tools/local/game/world/air-gwx-biscay.jpg`, local).
Carriers as air bases are not modelled.

**Land defences.** A land group entering the streaming radius adds its batteries, flak and
searchlights to the simulation (`simulation.md`, "Land defences"); leaving removes them.
Stock run off Dover (51.115 N 1.361 E, 1941-06-01 12:00): the two Dover batteries (4 sites
each) fire on the surfaced boat; shell splashes round her, flak and periscope damaged
(`land-dover-stock.jpg`). Parked vehicles and ground units to shoot at are not modelled.

**Contact reports** (*data* + ours; `world::RadioContacts` reads `data/Cfg/Contacts.cfg`
`[ContactSettings]` and `[ContactRange] Long`). A group's `ReportPosMin` / `ReportPosProbability` (the
layer's report settings) are its radio reports: every `ReportPosMin` minutes, at the start of
each slot, a report with that probability; a group first seen waits for its next slot. Only
convoys (at least 5 units, one an escort) and task forces (2 or more warships, type codes
0–16, and nothing else; both *ours*) of a
hostile side are heard (single ships would flood the radio). The reporter: a friendly
submarine in the same group (the packs place German boats, `VIIC/41` and `Resupply Uboat`,
inside Allied convoy templates as shadowers: *data*), else the nearest friendly boat
within the long contact range (`[ContactRange] Long`, *data*: stock 20 km, packs 16 km),
else headquarters. Ranges (*data*): a boat's own report is heard within `Display Range To
Opportunity Radio Contacts` (stock 300 km, OAE 200, GWX 250); headquarters' reports, and a
boat's sighting farther off, which headquarters relays, within `Display Range To Important
Radio Contacts` (stock 1500 km, OAE 500, GWX 750). That "important" means
headquarters-relayed is our reading of the key names.
Text: the set's contact report line (stock 4195, GWX 816) prefixed by `BdU:` or the boat's
name, with the group's grid, course, speed and size. Stock has no friendly boats at sea:
every report is headquarters'.

**Orders and wolfpacks** (the owner; texts *data*; rules ours). A convoy or task force
report within 500 km (`INTERCEPT_RANGE_M`, *guess*) when no order is open gives an order
"Intercept the convoy reported in grid ...". It stands as long as the reported contact:
`Decay Time For Important Radio Contacts` (*data*: stock 48 h, OAE and GWX 8 h), counted
again from each new report of the group (our reading). It is done within the long contact
range of the group (*data*: stock 20 km, packs 16 km) and failed when it lapses or the
group is gone. The
pack: friendly boats within 400 km (`JOIN_RANGE_M`) of the convoy join, each arriving at
12 kn (`PACK_SPEED_KN`); no pack gives the data's "attack alone" line (strings 4863–4889 in
the packs: first report, homing signals, pack assembled, pack failed; picked by the seed).
"Pack has assembled" comes when the last boat arrives. AI boats do not yet attack. Run: OAE,
56 N 29 W, 1942-09-15 12:00: after 1 h "Type VIIC/41#35: Radio Report Received! Convoy (29
ships), grid AK6213 ...", the order, "Good work! Maintain contact. Homing signals every
hour. (Type VIIC/41#35, Type VIIC/41#43)", 4 min later "Pack has assembled ..."
(`wolfpack-oae.jpg`).

**Resupply** (the owner + *data*). Supply points: naval bases (`Type` 407) of the player's
side in the land layer, the player's own country's (`Base`) or another's
(`ForeignPort`: the allies' ports and the packs' Spanish secret ports, Cadiz in OAE and
GWX, Las Palmas in GWX); the packs' scripted `NavalBase` "U-<ship> Supply Ship" units
(`SupplyShip`); and U-tankers, submarine units of classes `SSTypeXIV` or `Resupply Uboat`
of the player's side (`Tanker`). The data holds no docking distance or speed (searched:
`data/Cfg`, the naval base, U-tanker and supply-ship unit files), so those are guesses.
The boat docks when surfaced, at most 3 kn
(`max_speed_kn`, *guess*) and within 3 km of a port, 1 km of a supply ship or 500 m of a
U-tanker (*guesses*) for a minute (`DOCK_MINUTES`); the prompt "Dock at: <name>" (string 151)
then offers Continue mission / Return to base (575 / 576); for now the game always
continues. A port or supply ship: a full refit (`supplies::replenish`, every empty reserve
place loaded, hull repaired). A U-tanker (the owner): 1–4 torpedoes (rolled), a quarter of
the hull damage repaired (*guess*: "some hull repair"), fuel up to 30 %, refused when the wind is above the boat's deck-work limit (*data*:
`StormConditions`, as for manning the guns; 10 m/s, *guess*, only for a boat without one;
4831), within 14 days of the last U-tanker supply (the owner; 4832), or for Type II and XXI boats (4833); the data's
"Repairs and refuelling at U-Tanker finished. N Torpedoes loaded." (4830). Stock has no
U-tankers, no supply ships and no foreign ports. Runs: OAE, the U-tanker UT-461 at 29.68 N
37.85 W on 1943-02-10 (two tubes fired first): "Dock at: UT-461 ... 1 Torpedoes loaded."
(`resupply-tanker-oae.jpg`); GWX, Cadiz bay 1942-03-01: "Refit at Cadiz: 2 torpedoes
loaded, fuel and air full, repairs done." (`resupply-cadiz-gwx.jpg`).

Numbers (`tests/it/real_world.rs`, seed 1):

| | stock | OAE | GWX |
|-|-:|-:|-:|
| Land defence sites | 267 (121 groups) | 677 | 958 |
| Home bases / foreign ports / supply ships / U-tankers (1940–44) | 22 / 0 / 0 / 0 | 100 / 22 / 8 / 7 | 161 / 27 / 8 / 8 |
| Reports in 3 places × 4 days (by boats) | 36 (0) | 8 (1) | 3 (0) |
| Orders / largest pack | 1 / 0 | 7 / 1 | 1 / 0 |

Not modelled yet: the dock prompt's choice (Return to base at a foreign port), AI boats
attacking, land sites as targets and as rendered objects, carriers' air groups, parked
vehicles, radio orders other than intercepts, the patrol grid's one-day rule (the patrol
orders keep theirs, "Careers").

## Careers (`career`, `flotilla`, `grid`, `radio`, `save`)

- `flotilla::FlotillaTable` reads `data/Cfg/Flotilla.cfg`: bases with their months,
  dated entries (start boat, renown, monthly grid pools, torpedo supply).
- **Naval Academy bonus:** a new career of a profile that passed every academy course
  (Satisfactory or better on all five exams; the certificate kept per profile in the
  settings file) starts with `[PLAYER_RENOWN] AcademyBonus` (1000 in all three sets) on top
  of the flotilla entry's renown (manual: graduating gives bonus renown at career start;
  `opensh_ui::screens::academy::career_bonus`, added when NEW CAREER's Start makes the
  office). Exam scoring: `game.md`, "Naval academy".
  `Flotilla::patrol_grid(t, patrol, seed)` draws patrol 1's grid, with a seed, among the
  placeable grids of the pool's first row (two new 1939 careers of the 1st Flotilla got AN47, in the owner's screenshots of the
  original, 2026-12-11, and AN16, observed by an agent playing the original stock game,
  2026-12-12: the row's first and last value; `notes/observed/career.md`).
  Later patrols draw among all the month's grids that `grid` can place (ours). A new
  career from the menus takes the grid the orders page showed (the menus draw it,
  `CareerStart::draw_grid`).
- `career::load_berths` reads the naval bases (`Type` 407) of the land layer
  `Campaign_LND.mis`; `CareerData::berth(base_name)` is the German one of the base's name.
  A career patrol starts there, in harbour, stopped, with the unit's heading (observed by an agent playing the original stock game (2026-12-12, `notes/observed/career.md`: the
  first patrol starts at a quay in Wilhelmshaven); without one, at the base's departure
  point. The departure point stays where the patrol leaves and ends: the end of patrol is
  measured from it (stock Wilhelmshaven: the naval base lies about 8.6 km from it).
- `grid::GridSquare` turns a naval grid name (`AN47`, `CA5432`, and the mods' named seas)
  into a latitude/longitude box (`parse`), and a position into the square that holds it
  (`at`, `name_at`, 0..4 digits). No data file gives the squares' positions. The rows
  (`grid::BANDS`) are measured from the stock printed campaign map. AN is irregular
  (`grid::IRREGULAR`): its lines and labels were observed by an agent playing the original stock game (2026-12-12, `notes/observed/navigation-map.md`) on the in-game navigation map
  (blocks not in reading order, 1.8125° cells in the north, 1.5° in the south, tenth
  places such as `AN09`); `cells_in` and `squares_in` list the cells and labels of a view
  for the map. `notes/content/naval-grid.md` has the measurement and the confidence of each
  row. A square is 8.1° of latitude tall. Its width is 8.1°, 10.8°, 13.5° or about 20.2°,
  growing to the north. The digits split a regular square 3×3 in reading order
  (`grid::part_cell`). Known gaps: the strip south of 52.8° N outside AN lies in no square.
  Rows north of 69° and the Black Sea squares are ours. About 2–4 %
  of the pool squares are coastal squares less than half at sea (test
  `real_campaign_grid_pool_sea`).
- `radio::RadioSchedule` holds the headquarters messages
  (`data/Campaigns/Campaign/messages_<lang>.txt`) by date, with a probability roll and
  repeats. Messages are received only while the boat can listen.
- `career::CareerRules` reads `Basic.cfg`: `[RENOWN]`, `[PLAYER_RENOWN]`, `[TIME]
  NbDaysInBase`, `[SUBMARINE<n>]` and `[SUBMARINE_AMMO<n>]` (the torpedo load by year).
- `career::PatrolTracker` runs the objectives: "Reach grid X", then "Patrol grid X for 24
  hours" (time inside the square), then the return to base. It also records the kills.
  It stays separate from the single missions' script (`simulation.md`, "Mission script"):
  its goals are grid squares and campaign time, not a mission file's zones and triggers, and
  the campaign has no mission script.
- Departure time: a patrol leaves at a seeded random hour:minute of the day, night
  included (`departure_minute(seed, patrol number)`, deterministic with the career seed); no
  fixed time and no other rule (the owner, 2026-12-12, from play; 03:00 departures in the
  dark are common). The first patrol's date is the entry month's first day.
- **Getting home** (the owner, 2026-12-13: ending a patrol, being sent to another flotilla
  or base, the orders' grid and whether it was reached feed renown and promotions): the
  tracker ends the patrol at the orders' base; given the flotilla's bases
  (`PatrolTracker::with_bases`, the game does), a boat at sea when its flotilla moves is
  sent to the new base (`PatrolEvent::SentHome`, a headquarters line "The flotilla has
  moved. Return to <base>."; the old base no longer ends the patrol), and the patrol record
  names the base it came home to. Transfers to another flotilla: "Between patrols".
- **Renown accounting** (the owner, 2026-12-13: sunk tonnage, warship bonuses, orders
  carried out, losses with their deductions, from the data's rules):
  `RenownAccount::of(rules, kills, objectives, lost)` gives the patrol's renown item by
  item: merchants, warships and submarines, other kills (count, tonnage, renown: the unit's
  `RenownAwarded` × the side's `[RENOWN]` factor `NEUTRAL`/`ALLIED`/`AXIS`; the data's
  warship bonus is the warships' larger `RenownAwarded`, no separate key), own-side ships
  sunk with their deduction (the `AXIS` multiple and `WrongShipSunk`, *ours*: the flat
  deduction applied per own-side ship; the data names no trigger), the orders carried out
  (`RenownReachGridObjCompleted`, `RenownPatrolGridObjCompleted`) and `CompletedPatrol`
  (not for a lost boat). The data has no deduction for crew lost or damage.
  `FirstRankRenown`/`SecondRankRenown` and `MedalSettings` stay unused (meaning unknown,
  `notes/content/rules-career.md`).
- `CareerData::finish_patrol` runs at the end of a patrol. Renown is the account's total
  (above); the captain's rank follows the renown earned, the crew's promotions and medals
  the patrol's renown and tonnage ("Between patrols"). It sets the rank by `RankLevel`. The
  next date is the return day plus `NbDaysInBase`, at a random hour and minute (below). The boat follows the
  flotilla's dated entry when that boat is newer; the torpedo load is the year's default
  load. The next orders are set. The career ends when the boat is lost, when renown falls to
  `EndCampaign`, or after 8 May 1945.

### Between patrols (`refit`, `barracks`, `awards`, `office`)

The owner's order for the career (the owner, 2026-12-13): getting home, renown accounting,
then the office; crew fatigue resets in port, the wounded return or are replaced,
qualifications are earned in port; boats are offered by date and flotilla, a new boat
restarts the fits; fits are bought for renown with the data's date windows. Rules marked
*ours* are guesses (`open-values.md`, "Career between patrols").

- **Boat fit** (`opensh_sim::fit::BoatFit`, re-exported as `refit::BoatFit`): the one
  description of the player's boat that the career buys and the simulation reads: the
  conning tower (`[CONING_TYPE]` index), the gun on each position (`M01`, `A01`, `A02`,
  `S01..S03`: `[AMMO_TYPE]` index) and the system string id in each `Basic.cfg` slot
  (`fit::Slot`: `SuperCharger`, `Snorkel`, `Batteries`, `AftBatteries`, `Hydrophone`,
  `Sonar`, `Radar`, `RadarWarningReceiver`, `Decoy_Launcher`, `SonarCoatings`,
  `RadarCoatings`). `BoatFit::year_default(basic, boat, year)` is the boat's standard fit of
  a year (`[SUBMARINE_AMMO<n>]` keys `Z01_<y>0`, `M01_<y>0`, `<Slot>_<y>0`). The sensors'
  equipment table (`opensh_sim::sensors::library::EquipmentTable`, the radar agent's) reads
  the same string ids: its `Category::slot()` names the fit slot, and the game turns the
  fit's radar, warning-receiver and decoy ids into an `ElectronicsFit` with
  `EquipmentTable::item(category, id).name_for(boat)` and applies it with
  `library::fit_unit` (`opensh/src/campaign/outfit.rs`). One API: purchases change
  `Career::fit`, the patrol puts it on `SimState::fit` and the sensors.
- **Dockyard** (`refit::Catalogue`, from `Basic.cfg`): boats (`[SUBMARINE<n>]` dates,
  `[SUBMARINE_AMMO<n>] Renown<y>` prices), towers (`[CONING_TYPE<i>]` dates, boats, gun
  positions and default guns, `Renown`), the mount choices of each gun position (`[M01]`,
  `[A01]`.., `[S01]`..; `DaysSpent`), guns (`[AMMO_TYPE<i>]`), torpedo types
  (`[TORPEDO_TYPE<i>]`, prototype dates) and systems (`[EQUIP0..6]`, `[SPECIAL0..1]`:
  `NameIdx`, `Year`/`Month`, the boats `Sub<k><j>`/`Vers<k><j>`, `Renown`, `Name`,
  `SpeedBoost`, `Energy`, `DaysSpent`). `CareerData::offers(career)` lists everything with
  its price now, whether it is fitted and why it is refused (`refit::Refusal`: not yet,
  does not fit, already fitted 1780, downgrade 1967, not enough renown 48, no room, not a
  boat of the flotilla). `CareerData::buy(career, item)` changes the fit, the load or the
  boat, takes the renown, adds the item's days in the yard to the stay (the departure moves,
  *ours*) and writes the captain's log. A new boat takes its year's standard fit, its
  default load and a full crew (the owner: a new boat restarts the fits). A conning tower
  resets the guns to its defaults. A torpedo type replaces one torpedo of the most numerous
  other type (*ours*). Boats are offered only of the types the flotilla sails by the date
  (*ours*: its dated entries).
- **Barracks** (`barracks`): the career's men (`Crewman`: name from the data's rosters
  `crew_config_<type>_<tier>.cfg`, grade, experience, patrols, qualifications 0..8, medals,
  compartment, wounded), the recruits (3 per group from the next tier's roster, *ours*) and
  the pending promotions and medals (`Tokens`). Group sizes are `[SUBMARINE<n>]
  NrMin/Max Off/PO/Seamen`; ranks and experience `[CREW_0..8]`; promotions
  `[PROMOTIONS] RenownStep0..3`; crew medals `[MEDALS_CREW]`. `Career::enlist`
  (price = the man's experience, *ours*), `dismiss`, `assign`, `qualify` (once per patrol,
  rank limits, refusals with the data's strings 1772..1776), `promote`, `award` (medal
  chains: badge before clasp; Iron Cross 2nd, 1st, German Cross, Knight's Cross).
  After a patrol (`crew_after_patrol`): every man aboard gains `5 + renown/100` experience
  and a patrol (*ours*), the patrol earns promotions and medals (`Tokens`), the wounded
  come back from hospital (`crew_returned`, from the simulation's crew health), the dead
  are struck off and replaced from the recruits. In port every man is rested
  (`opensh/src/campaign/outfit.rs` `career_crew`).
- **Awards** (`awards`): the captain's decorations by `[PLAYER_RENOWN] MedalScore0..6`
  (`Career::decorate`, logged), and the aces list (`Aces`, `data/Cfg/UboatAces.cfg`:
  `standings(date, captain, tonnage)` puts the captain among them by tonnage to the date).
- **Office** (`office`): transfers (`transfer_targets`: active flotillas; `check_transfer`:
  `[TIME] NbPatrolsInFlotilla` patrols and `NbMonthsInFlotilla` months in the flotilla,
  *ours* reading; refused with string 92), `request_transfer` and `move_to` (new orders at
  the new base), a disbanded flotilla moves the career to the first active one
  (`disbanded_to`, string 57).
- **Captain's log** (`Career::log`): dated `LogEvent`s (started, patrol ended, rank,
  decorated, bought, enlisted, dismissed, qualified, promoted, medal, lost, crew earned,
  transferred, new boat), shown on the career history page.

### Career save file (`save`, format 1)

The file format, the base version, the profile check and the end marker are in `saves.md`
(files of older development builds, without the header, are refused). It is a text file in the shared INI dialect, named `<captain>-<yyyymmdd>.career` and kept
in the careers folder next to the settings file. After the `[save]` header, `[career]`: `Captain`,
`Flotilla`, `FlotillaString`, `Started`, `Date` (ISO `YYYY-MM-DDTHH:MM`), `Boat`
(type,version), `BoatName`, `Renown`, `RenownEarned`, `RankLevel`, `Crew`
(officers,petty,seamen), `Torpedoes` (`<type>x<n>`,...), `Supply`
(`<type>:<from>-<to>`,...), `Realism` (a 0/1 string), `Seed`, `Patrols`, `Ended` (empty,
`war over`, `dismissed`, `boat lost`). `[orders]` holds the next patrol: `Number`,
`Start`, `Grid`, `BaseString`, `BaseName`, `DepartureLong`/`Lat` (mission metres),
`Heading`, `Boat`, `BoatName`, `Class`, `StationHours`. `[patrol <n>]` holds each patrol
done: `Start`, `End`, `Grid`, `Base`, `Boat`, `Objectives` (two 0/1 values), `Renown`,
`Hull` (0..1), and `Kill<k>=time|class|name|merchant/warship|side|tonnage|renown`. A
newer format, a damaged or cut-off file and a save of other data are refused.
`[career]` also holds `RefitDays`, `Arrived`, `FlotillaSince` and `Planned` (the stay in
base). `[fit]` holds `Tower`, the gun positions and the slot keys; `[barracks]` `Tier`,
`NextId`, `Promotions`, `Medals` (`<code>x<n>`); `[man <id>]` and `[recruit <id>]` each
man (`Name`, `Grade`, `Experience`, `Patrols`, `Qualifications`, `Medals`, `Compartment`,
`Wounded`, `HpBonus`, `MoraleBonus`, `FatigueBonus`, `QualifiedAt`, `Head`); `[awards]`
`Decoration<k>=index|time`; `[log]` `Entry<k>=time|kind|fields`. A save without them
(older development files) gets the year's standard fit, a crew and recruits on load
(`CareerData::complete`). A save
resumes at the start of the next patrol; mid-patrol saves exist only as save types so far
(`saves.md`, "Patrol saves").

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
From `tests/it/real_campaign.rs` (`real_campaign_monthly_north_atlantic`, `real_campaign_templates`).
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
