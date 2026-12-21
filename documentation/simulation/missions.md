# Missions

## Missions

Module `mission` (`src/crates/opensh-sim/src/mission/`).

| Step | Rule |
|------|------|
| Parse | `mission::mis::parse(bytes)` on the shared INI dialect (line comments only). Keeps `[Mission]` (date, time, weather, title), `[Group N]` + `[Group N.Unit M]`, `[Unit N]`, their waypoints, `[MapZone N]`, `[Objective N]`, `[Trigger N]` and `[Event N]` (unknown kinds kept as `Other(code)`). Random groups, ordnance and map notes are only counted (`LoadReport::ignored_sections`). Never panics; a unit without class or position is dropped and counted (`malformed`). Every key it does not take is counted (`MisFile::unread_keys`, `LoadReport::unread_keys`; see "Keys"). |
| Placement | Random radii first (`mission::placement::scatter`, before anything else): a group's `RandStartRadius` moves its units' starts together (stations kept), a unit's `RandStartRadius` its own start, a waypoint's `Radius` the waypoint; evenly over the disc, radii in km (*Likely*, as the campaign reads the same keys: `opensh_campaign::campaign::RADIUS_UNIT_M`); waypoints stay where written when only the start moves. Each draw is a hash of the scenario seed and what is placed (group, unit, waypoint index): one seed, one placement (a save's rebuild places alike), another seed another. The player's boat too (GWX: 7 missions start her within 1 or 15 km). Counted in `LoadReport::scattered`. |
| Head start | After the radii (`mission::head_start::advance`): a unit (a group: its command unit) whose `EvolveFromEntryDate` is set has been under way since its `GameEntryDate` and `GameEntryTime`, whether minutes or years before the start, and starts where its route takes it in that time; without the flag it starts where the file puts it, however early it entered *(reference)*. Only a unit in play at the start (inside its entry and exit) has one. It keeps its start speed to the first waypoint, each waypoint's `Speed` from there (0 stops a ship there; an aircraft keeps its speed), takes a `Loop` that always jumps (100 %) and not a chance one, and after the last waypoint holds its course. A long head start is worked out leg by leg, whole laps of an endless loop at once, never stepped. A unit with `DeleteOnLastWaypoint` that reached its last waypoint in that time is gone at the start, a group whole with its command unit *(reference)*: spawned out of play (its unit number stays), counted in `LoadReport::out_of_service`. These minutes are run at the mission layer's knot (`MISSION_KNOT` = 0.51499933 m/s, about 0.1 % above the nautical knot, *reference*; `campaign/layers.md`, "Movement"). It starts on the course of its leg at that speed (in knots; the physics then moves it at true knots), steering for its next waypoint (`MisUnit::next_wp`, `AiState::set_route_at`, `AirState::set_route_at`). Members without waypoints keep their station (move with the command unit), members with their own route are reckoned on it. The player's boat never moves. Counted in `LoadReport::under_way`. Data: the Narvik mission's battle groups (every set) are under way; the carrier group of the Bismarck mission (stock, GWX), entered 1939 on a route it leaves at the end, is gone. Test `real_missions_narvik_starts_with_the_ships_under_way`. |
| Origin | The player's start (`Commander=1`), else the first unit, else 0 E / 0 N, at sea level. `Scenario::origin_lat_lon` is its latitude/longitude. |
| Frame | `mission_frame_position(origin, Long, Lat, Height)` = `origin.delta_to(WorldPos::from_mission(..))` (`opensh-core::coords`): map metres, wrapped across the date line, `y` = height. |
| Units | Type 0..199 ship, 200..299 submarine, 300..305 aircraft (routes in `air`, see Aircraft); land units (306, 400..499) become land sites ("Land units" below), type 406 units air bases, naval bases (407) nothing (no model, as in the campaign); ordnance types in unit sections (none in any set: minefields and nets are `[OrdnanceUnit N]`, read by `hazards`) and unknown codes are skipped (`unsupported`). Skipped as well: mission date outside `GameEntryDate`..`GameExitDate`, or on the exit date at or after `GameExitTime` (`out_of_service`). A unit (a group: its command unit) whose `GameEntryDate` is the start date with a `GameEntryTime` later than the start waits dormant until then *(ours: the entry window read to the minute; GWX 25 units)*. Units with `DelayMin > 0` are spawned **dormant** (`delayed`, not skipped): not alive and `removed` until their delay runs out or a spawn event wakes them (see `mission-script.md`); a group waits whole with its command unit (the data puts `DelayMin` only on command units, 27/27). The data's only start delay is 99 days (`mission::UNTIL_SPAWNED_MIN`, the editor's "until spawned"); it holds a unit or group only when a spawn event names it or its group, else they are in play from the start (*Likely*: the academy's convoy, gun and torpedo courses hold their convoy or large merchant so without any event, yet their briefings, primary objectives and messages need them). Before this the convoy course's whole convoy, escorts included, stayed out of play, and before the mission script only its command unit was skipped. The player's boat never waits. Classes come from `data::UnitCatalog` (built once per load; `load_mission_with` shares one, which keeps each class and each submarine fit it read, `UnitCatalog::load`, `UnitCatalog::submarine_fit`), cached per class name; a class that fails to load skips its units with one warning (`missing_classes`). The class decides ship or submarine. Submarine classes get their torpedo fit for the mission year (`weapons::load_submarine_fit`, registered before the first spawn; missing fit: warning, no tubes). |
| Spawn | Position as above, heading from `Heading` (degrees), speed from `Speed` (knots), side by its country and the date ("Sides"). The first commander submarine is the player and gets no helmsman. |
| AI | Every other unit gets a `Route`: its waypoints (map metres → frame), speeds per waypoint (knots → m/s; `Speed=0` stops the unit at that waypoint (10 of 500 stock ship waypoints), a missing `Speed` key keeps the speed; aircraft keep their speed on 0), `Loop` = 0-based waypoint index jumped to with `LoopProbability` % (stock: every `Loop` is 0, 42/42; GWX 81/98), hold course at the end, or with `DeleteOnLastWaypoint` leave the mission there (see `mission-script.md`, Leaving; aircraft fly home, see Aircraft). A group member without waypoints follows the command unit's path shifted by its start offset (keeps station). Submarines below the surface get a depth order (`-Height`). |
| Time | `Year`..`Minute` are the local clock of the origin's nautical time zone (UTC + longitude / 15° rounded, `mission::clock_zone_hours`); `load_mission` converts them to UTC (`Scenario::start_utc`) and keeps the zone in `Scenario::clock_offset_h`. Built-in scenarios and patrols give UTC (offset 0). Tuned so sunrise, sunset and the sun's bearings fall right by the game clock. |

### The player's boat

The single-missions page offers a boat list (`documentation/ui/screens/front-end.md`); the chosen row
replaces the mission's boat at load (`mission::load_mission_as` with a `PlayerBoat`; the
game's `session::load_scenario_as`). A row is a boat version of `Basic.cfg` in one of the
years its `[SUBMARINE_AMMOn]` has a row for; the unit class is the version's name up to a `/` (`VIIC/41` sails a
`SSTypeVIIC`, the career's rule, `career::class_of`).

| Part | Rule |
|------|------|
| Class | Every `Commander=1` submarine of the file takes the chosen class (`mission::choose_player_boat`); its name, place, heading, speed, depth order, dates and `CrewRating` stay the mission's. |
| Tubes and load | The version's `[SUBMARINE_AMMOn]` (by `Type`/`Version`, not by class name) in the chosen year's row (`weapons::load_submarine_fit_of`); boats of the same class in the mission carry it too (fits are per class). |
| Fit | `BoatFit::year_default(basic, boat, year)` becomes `SimState::fit` before the finish, so the sensors fit radar, warning receiver, decoys and snorkel from it; then the version's electronics names, the tower's guns (`guns::fitted::fit_player`) and an active sonar when the fit holds one (`mission::fit_chosen_boat`, as a career's boat); the game adds the fit's diesel and battery factors (`campaign::outfit::mission_boost`, the dockyard catalogue). |
| Crew | The class's layout and roster with the mission's `CrewRating` (`crew::load_player_crew`). |
| Saves | `patrol.source.mission.boat`: name, type and version, year (`saves.md`); the rebuild takes the same boat. |

Without a choice (`--mission`, academy courses, saves without the keys) the mission's own
class sails, fitted for the mission year. Tests: `opensh/tests/it/real_mission_boats.rs`
(the list and every mission's starting row per set; the XXI mission loaded with every row
of each set's list: class, place, tubes, fit; the page's list and a start with another
row), `real_saves::real_saves_chosen_boat_resumes_identically`.

**Finish** (`mission::finish_scenario(vfs, state, date, crew_rating)`, every scenario: missions,
the slice, the escort slice): the realism switches of the data's `[Normal]` preset
(`realism::RealismSettings`), `asw::equip` for the mission date (sensor sets, depth charges,
acoustic and ASW constants), and the player's crew from the commander unit's `CrewRating`
(`crew::load_player_crew`; absent key: 3, the value of 80 % of the units; the slice uses 3).
A roster that fails to load leaves the boat without a crew (warning). Real data: every single
mission of all three sets gives its player a crew (stock 20/20, OAE 7/7, GWX 153/153).

**Groups added and removed while running** (campaign traffic, `documentation/campaign/layers.md`):
`mission::spawn_group(state, vfs, catalog, &MisGroup, date) -> (Vec<UnitId>, LoadReport)`
spawns a group into a running state with the same loop as the mission loader (filters,
class cache seeded from the classes already in the state, routes and station keeping),
positions in the scenario's frame (`SimState::mission_origin`, set by the loader), escort
fits for the date (`asw::equip_units`); never a player unit; new ids follow the existing
ones. `mission::remove_units(state, &ids)` takes units out: not alive, `UnitInfo::removed`
set, no `Sunk` event; the snapshot leaves them out (`Snapshot::units` holds the units in
play, found by id with `Snapshot::unit`; the burning oil they spilled stays, as
`Snapshot::removed_oil`). Ids are never reused. A
removed unit is released for good (`SimState::release_units`, `UnitInfo::released`: the
systems free its rows, `performance.md`, "Long patrols") unless the mission script can still bring
it back: a held-back (dormant) unit whose group has not entered yet
(`MissionScript::may_return`; an instance event's delete before its spawn, never in the
data). Nothing else brings a removed unit back: groups that leave the campaign's radius
come back as new units with new ids, and a landed aircraft is done. Test
`real_missions_spawn_and_remove_groups` (all three sets: a mission's groups added again,
run, removed, run; bit-identical twice).

`Loadout`, `CargoInt` and `CargoExt` are parsed (`MisUnit::loadout`, `cargo_int`,
`cargo_ext`); the loader copies `Loadout` and `CargoInt` to `UnitInfo::loadout` / `cargo`.
`Loadout` selects aircraft stores ("Aircraft") and the `.eqp` loadout label of every unit's
gun fit (`GunLibrary::unit_guns`; e.g. the mods' `Armed`, `Flak`, `40mm Quadruple`);
`CargoInt` decides what a `Custom` cargo zone holds ("Fires"); `CargoExt` the deck cargo
("Deck cargo"). Values in the data
(`real_missions_loadouts`, single missions and campaign layers): stock 30 units, all
aircraft, 5 values (`5x250Kg Bombs` 16, `6x250Kg Bombs` 6, ...), all 30 found in their class;
OAE 1109 units (327 aircraft, 248 ships, 77 submarines, 457 land: `Big Searchlight` 352,
`4x500Kg Bombs` 70, `Crew on Deck` 45, `Armed` 33, `Minen` 33, `8xDepth Charge` 18 ...),
59 values, 318 of 327 aircraft loadouts in their class; GWX 1480 units (687 aircraft, 189
ships, 106 submarines, 498 land), 57 values, 670 of 687 in their class. The misses name a
loadout the class lacks (GWX `DBJU87Stuka` / `3x500Kg Bombs` 12, `TBAvenger` /
`2x100Kg Bombs` 4; OAE `LBJU88` / `5x250Kg Bombs` 5 ...): they carry the fallback.

Not applied: report intervals and random groups. Among the missions OpenSH offers (single
missions, academy, museum) no unit has a report interval and no file has a random group;
only GWX multiplayer files carry them (one unit's `ReportPosMin`, five files' random
groups), and multiplayer is out of scope. Both are the campaign's
(`campaign/living-world.md`; see "Keys").

### Land units

A mission's land units (`Type` 306 and 400..499) but air and naval bases are land sites
(`mission::land::site_specs`, then `land::add_sites`, `simulation/land-defences.md`): their
guns on the mission date, kind, side, heading, crew rating and `Loadout` as the campaign's
land layer gives them, placed after the random radii, in service by the same entry and
exit window as the units (counted in `LoadReport::land_sites`). They never leave. Data:
among the missions OpenSH offers, no land unit but one GWX air base. Test
`mission::land` (a battery becomes a site, an air base does not).

### Sides

A unit fights for its country: every unit of a mission, the player's boat included, is on
the side its country (`Origin`) has on the start date in `data/Roster/DefSide.cfg`
(`sides::SideTable`, one table for missions and the campaign; `UnitInfo::country`)
*(reference)*. The file's own `Side` (0 neutral, 1 Allies, 2 Axis) holds only where the table
does not know the country on that day. Land sites and mission aircraft follow the same rule
(`mission::dated::settle`, before anything is built), and a group that joins later joins on
its countries' sides (`mission::spawn_group`). When the scenario's own clock passes
midnight the sides are set again (`sides::DatedSides`, `SimState::sides`; in a career patrol
too, for the traffic in play), so a country that enters the war during a mission brings its
ships in. The player's boat of a career has no country and stays Axis; campaign air bases
keep the side they had when the patrol began. Torpedoes and shells in the way are not touched.

Before 1 September 1939 every country is neutral. A mission dated earlier whose file still
puts the boat on a side of the war is an exercise with an enemy, as the academy's courses
are ("The enemy will attack you"): all its units keep the sides their file gives them for as
long as it runs, midnight included (`mission::dated::exercise`, *ours*). In any other mission
at peace nobody attacks the boat until she hits somebody, which makes her every neutral's
enemy for 24 hours (`escorts/contacts-and-crews.md`, "Neutrals").

| Set | Missions with a unit on another side than its file's |
|-----|------------------------------------------------------|
| Stock | No single mission. The five courses of the academy (1939-06-15) keep their files' sides: the boat Axis, the convoy course's ships Allied. The multiplayer missions with British ships marked neutral (Allied) or seats marked neutral (Axis). |
| OAE | No single mission. The convoy, gun, flak and torpedo courses, dated in the war, whose boat is marked neutral (Axis; the flak course's aircraft Allied); the navigation course (1939) keeps its file's. |
| GWX | About a third of the single missions: British, American and Norwegian ships marked neutral in the war (Allied), Swedish, Greek, American, Brazilian and Panamanian ships marked Allied before their country's entry (neutral), boats marked neutral (Axis). The academy keeps its files' sides but for its flak course (1940). Two thirds of the multiplayer missions. |

Tests: `sides` (a country's side of the day, units change at midnight of the scenario's
clock), `mission::dated` (the countries' sides, an exercise's), `an_old_save_takes_its_fits_and_the_countries_sides`; real data
`real_missions_slow_sides_follow_the_countries` (every mission of every set),
`real_academy_convoy_course_units_present`.

### The world around a single mission

A single mission sails in the campaign's world of its date (*reference*;
`opensh::campaign::mission_world`): the traffic of the three campaign layers, their harbours,
shore defences, minefields and nets, the air bases' aircraft and the radio contact reports,
as on a patrol (`campaign/living-world.md`). Many files hold little more than the boat: their
targets are the campaign's (stock's harbour raid; GWX: seven missions, among them the convoy,
fjord and channel ones).

- The mission keeps its own units, script, clock, weather and sides; the campaign is asked for
  the mission's start on its own clock, and its groups come and go around the boat within
  200 km as on a patrol. A ship that joins counts for the script's goals with her class's
  tonnage and renown (`mission::script_class_figures`).
- Left to patrols (*reference*): headquarters' intercept orders and docking.
- The radio's lines go to the radio messages page and the message log, the reported contacts
  to the navigation map; "Report contacts" and the contact report work
  (`mission_world::RadioReader`; a career patrol has its board instead).
- Alone in their own file: the academy's courses, the museum, the menus' backgrounds, the
  built-in scenarios and multiplayer battles (*ours* for the last, `missing.md`).
- A save keeps the world; one made without it goes on without it (`game/saving.md`).
- By the data's own dates and speeds the convoy of one GWX mission (7 July 1942) is still
  468 km from the boat at the start.

Real data (`opensh-campaign`, `real_world_single_missions_have_their_surroundings`): every
mission whose file holds only the boat finds ships within 200 km (stock and GWX; OAE has no
such mission).

### Fit date

An AI unit is fitted for its `CfgDate` (`UnitInfo::fit_date`, `SimState::fit_date`): its
guns and searchlights (`guns::equip_units`), depth charges and hedgehogs
(`asw::equip_units`), an aircraft's radar and dated torpedo racks (`air::equip_units`), and
its drawn model. No ship goes to sea with a fit years old: a `CfgDate` more than half a year
before the start, or none, is brought up to the start less a random 0 to 180 days, never
before 1938-01-01 *(reference)*. The days are drawn from the scenario's seed and the unit's
place in the file (`mission::dated::settle`), so one seed gives one fit, in a rebuilt save
too, and every system reads the one date. `EvolveFromEntryDate` plays no part. A malformed
date (outside 1900–2099, a bad month or day, GWX's two 7-digit typos) counts as none. The
player's boat keeps the mission's date (its fit year from
the boat list, "The player's boat"). Saved (`fit_date` per unit); a save whose units have
other dates than the rebuilt scenario keeps its own, and its units are fitted for them.
Campaign traffic is fitted for the campaign date (its layers' `CfgDate` picks the
class version only, `campaign/living-world.md`); `spawn_group` stamps that date into every
new AI unit without a `CfgDate`, so a save restored into a scenario of the patrol's start date
rebuilds the same fits (guns, depth charges, aircraft racks). An AI submarine whose fit date
lies in another year than the scenario carries its class's tubes and default load of that
year (`weapons::dated::equip_units`, after the class's fit of the scenario year;
`WeaponsState::refit`; also for campaign groups and restored units). The game draws each AI
unit's model assembled for its fit date (`UnitView::fit_date`; `game/rendering.md`,
"Models"), so the guns, radar and other `.eqp` gear shown are those the simulation fits.

In the data most files date their units years before the start
(`real_missions_slow_fit_dates_and_air_groups`, every mission): stock 80 of 618 spawned AI
units keep their own `CfgDate`, OAE 20 of 179, GWX 1965 of 5436; the others are brought up to
the half year before the start.

### Air groups

A group's `Category` (0 sea, 1 air, 2 land; `MisGroup::category`, `mis::AIR_CATEGORY`): the
aircraft of an air group without waypoints of their own fly their command unit's route,
each shifted by its start offset from the leader (`fly_unit`), so a flight stays together;
in a sea or land group such an aircraft searches where it starts. Real data: every such
wingman flies (stock 20, OAE 2, GWX 175).

### Deck cargo

A ship shows the deck cargo its mission's `CargoExt` names (`opensh_sim::deck_cargo`): the index picks entry `CargoExt + 1` of
`data/Sea/CargoDef.cfg`, whose `LinkName` is the cargo model (a library root; `NULL`, -1, an
index past the table or a date outside the entry's window: none). Only a model with
deck-cargo nodes carries it (a node name containing `Cargo_Parent`: no stock model; in both
packs the C3 freighter's bow and stern and the `LLS` freighter's stern). The mission chooses,
not the seed: the same mission puts the same cargo on the same ships. The loading steps set
`UnitInfo::deck_cargo` (`finish_scenario`, groups streamed in with `spawn_group`, units a
save adds); saves keep `CargoExt` (`cargo_ext`), and the cargo is chosen again on restore.
`spawn_group` takes the table from its catalogue (`UnitCatalog::cargo_def`, read once); a
campaign patrol reads it at its start, so ships streamed in read nothing on the ticking
thread (`game/threads.md`).
The snapshot carries it (`UnitView::deck_cargo`).

The model is assembled with the cargo (`UnitOptions::deck_cargo`, `opensh_assets::cargo`):
the cargo model's root hangs on every deck-cargo node, so it moves with that node's hull
half, breaks with it and sinks with the ship. The world keeps one model per hull and cargo
(slot key `<model>#cargo=<cargo>`). The nodes lie at the model's origin in the data, inside
the hull, so where the cargo stands is *our choice* (`cargo::deck_place`): on the centre
line, halfway along the node's hull half (the fore half from its bow to its aft end, the
aft half from there to its stern), on the half's top surface there (the highest triangle
of the half's hidden hull mesh over that point: the deck or a hatch).

The cargo changes nothing else: the table gives no weight, the class's displacement and
tonnage stay. The museum and the recognition manual show classes without a mission, so
without cargo. OAE's library lacks most cargo models (25 of its 31), so most OAE cargo
shows nothing.

Checked: `real_cargo_survey` (opensh-assets: the cargo-node models and table sizes of every
set), `real_cargo_mounts` (the packs' C3 carries each cargo model its library has on both
nodes, on deck, one forward and one aft), `real_deck_cargo_missions` (opensh-sim: GWX's
Arctic convoy gives its two C3s containers and trucks with two seeds alike; no stock ship
carries any).

### Keys

`mis::UNAPPLIED` lists every key and section the loader knows but leaves to other readers or
does not apply, with the reason: the briefing (the front end's mission list), the editor's
view, group `DeleteOnLastWaypoint` / `EvolveFromEntryDate` (the units carry their own; the
command unit's count for the group), the
report keys
(`ReportPosMin`, `ReportPosProbability`, `SecondsUntilReport`: the campaign's contact
reports, `documentation/campaign/living-world.md`; among playable missions only one GWX
multiplayer unit has one; multiplayer is out of scope), `NextWP` (always 0), random groups
(the campaign's spawner with its radius and formations; among the missions only GWX
multiplayer files carry them), ordnance (read by `hazards`) and map notes (not shown yet). Anything else the parser does
not take is logged once at load (`mission: keys not read`). Real data:
`real_missions_slow_keys_explained` (below).

Real data (`tests/it/real_missions.rs`, release): every single mission loads. Stock 20 missions,
328 units spawned (aircraft included), 24 held back (dormant groups and units), 6 skipped
(out of service); OAE 7 / 137 / 0 / 3; GWX 153 / 2919 / 60 / 49 (one mission's 4-unit group, in two copies, has the 99-day delay without an event and is now in play) (40 units of 14 classes not
found, 9 out of service). The gun and air libraries load once per `UnitCatalog`
(`UnitCatalog::combat_libraries`), the other tables every load reads are held by it
(`UnitCatalog::hold_set_tables`), and gun fits load once per class per mission.

### Multiplayer seats

Module `mission::seats`. A multiplayer mission
(`data/MultiMissions/<language>/<name>/<name>.mis`) is an ordinary mission whose commander
submarines (`Commander=1`, a submarine `Type`) are the seats, in the loader's spawn order
(group units, then single units, each by index; the data puts them in `[Unit 1]`…`[Unit 8]`,
file order). Stock: 8 missions (English and German), 7 or 8 seats; GWX 63, 1 to 8 seats;
OAE none (`real_missions_multiplayer`).

| Part | Rule |
|------|------|
| Seats | `seats(text)`, `seat_count`, `seat_classes` (each seat's own `Class`, the default boat). |
| Choice | `apply_seats(text, &[SeatChoice { seat, class }])`: the chosen seats' units stay (the others and their waypoints are removed: an empty seat is not spawned), a chosen `class` replaces the seat's `Class=`; everything else is kept byte for byte. Refused: no seat, a seat out of range or chosen twice, a class name with other than letters, digits, `_`, `-`. |
| Loading | `load_mission_bytes(vfs, catalog, label, &mission_bytes(text), seed, LoadOptions { seated: true, .. })` (or `build_scenario_with(.., BuildOptions { seated: true })`): every commander submarine spawns as a player boat, each with its crew, in seat order, so `seat_units(state, seats)` maps each chosen seat to its unit (an error when a seat's class did not load). Without `seated` only the first commander submarine plays (single missions). |
| Sides | Each seat's boat is on its country's side of the start date, whatever the file says ("Sides"); every seat of the data is German and every mission in the war, so all seats are Axis. |
| Texts | Mission texts are the file decoded from cp1252 (`opensh_formats::text::decode_cp1252`); `mission_bytes` encodes one back for loading. |

Tests: `mission::seats` unit tests (seat order, removal, class swap, refusals, the seat map);
real data `real_missions_multiplayer_seats_load_and_run` (the first three missions of each
set) and `real_missions_slow_multiplayer_every_mission_seated` (every mission): each loads
with 1, 4 and 8 seats (fewer where it has fewer), every seat a crewed player boat, and runs
5 s.

### Mission script

The mission script (objectives, triggers, events, messages, the credit for kills, the
debriefing) has its own file: `mission-script.md`. Its time triggers count minutes from the script's
first tick, whatever the clock reads, so a mission starting before midnight fires a trigger
due after it on its minute the next day.

### Slice scenario
`slice_scenario(vfs, seed)`: origin 50 N 20 W, 1941-06-01 12:00 UTC; finished like a mission
(Normal realism, 1941 fits, a tier-3 crew). Player `SSTypeVIIC`
(Type VIIC, Axis) at the origin, stopped, surfaced, heading 000; with its 1941 fit (4 bow +
1 stern tube, all loaded; `real_missions_slice_player_tubes`). Merchant `KLS` (C2 cargo,
140 m, Allies) 3 km off on bearing 045, heading 270 at 8 kt towards a waypoint 60 km west,
holding course after it: it crosses about 2.1 km ahead of the boat after about 8.6 minutes.
Without a loadable class (no data) both use stand-ins with the cfg speeds and the unit
folders' models.

Stock single missions with a Type VII and merchants (no stock mission has a lone merchant):
- A 1940 convoy attack, Type VIIB, 41 units (32 merchants, tankers and transports, 8 escorts):
  `data/SingleMissions/English/Happy Times/happy times.mis` (stock, OAE and GWX).
- GWX: a 1942 Arctic convoy, Type VIIC, 21 units (16 merchants and transports, 4 escorts):
  `data/SingleMissions/English/Russian Convoy (GWX)/Russian Convoy (GWX).mis`.
- GWX: a 1943 convoy with a heavy escort, Type VIIC, 30 units:
  `data/SingleMissions/English/Tiger's Jaws (GWX)/Tiger's Jaws (GWX).mis`.
