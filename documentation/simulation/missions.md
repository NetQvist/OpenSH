# Missions

## Missions

Module `mission` (`src/crates/opensh-sim/src/mission/`).

| Step | Rule |
|------|------|
| Parse | `mission::mis::parse(bytes)` on the shared INI dialect (line comments only). Keeps `[Mission]` (date, time, weather, title), `[Group N]` + `[Group N.Unit M]`, `[Unit N]`, their waypoints, `[MapZone N]`, `[Objective N]`, `[Trigger N]` and `[Event N]` (unknown kinds kept as `Other(code)`). Random groups, ordnance and map notes are only counted (`LoadReport::ignored_sections`). Never panics; a unit without class or position is dropped and counted (`malformed`). Every key it does not take is counted (`MisFile::unread_keys`, `LoadReport::unread_keys`; see "Keys"). |
| Placement | Random radii first (`mission::placement::scatter`, before anything else): a group's `RandStartRadius` moves its units' starts together (stations kept), a unit's `RandStartRadius` its own start, a waypoint's `Radius` the waypoint; evenly over the disc, radii in km (*Likely*, as the campaign reads the same keys: `opensh_campaign::campaign::RADIUS_UNIT_M`); waypoints stay where written when only the start moves. Each draw is a hash of the scenario seed and what is placed (group, unit, waypoint index): one seed, one placement (a save's rebuild places alike), another seed another. The player's boat too (GWX: 7 missions start her within 1 or 15 km). Counted in `LoadReport::scattered`. |
| Head start | After the radii (`mission::head_start::advance`): a unit (a group: its command unit) whose `GameEntryDate` is the start date and whose `GameEntryTime` is set and earlier than the start has been under way since then and starts where its route takes it in those minutes (*Likely*: Narvik starts with the battle joined). It keeps its start speed to the first waypoint, each waypoint's `Speed` from there (0 stops a ship there; an aircraft keeps its speed), takes a `Loop` that always jumps (100 %) and not a chance one, and after the last waypoint holds its course. These minutes are run at the mission layer's knot (`MISSION_KNOT` = 0.51499933 m/s, about 0.1 % above the nautical knot, *reference*; `campaign/layers.md`, "Movement"). It starts on the course of its leg at that speed (in knots; the physics then moves it at true knots), steering for its next waypoint (`MisUnit::next_wp`, `AiState::set_route_at`, `AirState::set_route_at`). Members without waypoints keep their station (move with the command unit), members with their own route are reckoned on it. The player's boat never moves. An entry time of 0 (the editor's default) and an entry on an earlier day give no head start (*ours*: unobserved). Counted in `LoadReport::under_way`; real-data test `real_missions_narvik_starts_with_the_ships_under_way`. |
| Origin | The player's start (`Commander=1`), else the first unit, else 0 E / 0 N, at sea level. `Scenario::origin_lat_lon` is its latitude/longitude. |
| Frame | `mission_frame_position(origin, Long, Lat, Height)` = `origin.delta_to(WorldPos::from_mission(..))` (`opensh-core::coords`): map metres, wrapped across the date line, `y` = height. |
| Units | Type 0..199 ship, 200..299 submarine, 300..305 aircraft (routes in `air`, see Aircraft); land units (306, 400..499) become land sites ("Land units" below), type 406 units air bases, naval bases (407) nothing (no model, as in the campaign); ordnance types in unit sections (none in any set: minefields and nets are `[OrdnanceUnit N]`, read by `hazards`) and unknown codes are skipped (`unsupported`). Skipped as well: mission date outside `GameEntryDate`..`GameExitDate`, or on the exit date at or after `GameExitTime` (`out_of_service`). A unit (a group: its command unit) whose `GameEntryDate` is the start date with a `GameEntryTime` later than the start waits dormant until then *(ours: the entry window read to the minute; GWX 25 units)*. Units with `DelayMin > 0` are spawned **dormant** (`delayed`, not skipped): not alive and `removed` until their delay runs out or a spawn event wakes them (see "Mission script"); a group waits whole with its command unit (the data puts `DelayMin` only on command units, 27/27). The data's only start delay is 99 days (`mission::UNTIL_SPAWNED_MIN`, the editor's "until spawned"); it holds a unit or group only when a spawn event names it or its group, else they are in play from the start (*Likely*: the academy's convoy, gun and torpedo courses hold their convoy or large merchant so without any event, yet their briefings, primary objectives and messages need them). Before this the convoy course's whole convoy, escorts included, stayed out of play, and before the mission script only its command unit was skipped. The player's boat never waits. Classes come from `data::UnitCatalog` (built once per load; `load_mission_with` shares one, which keeps each class and each submarine fit it read, `UnitCatalog::load`, `UnitCatalog::submarine_fit`), cached per class name; a class that fails to load skips its units with one warning (`missing_classes`). The class decides ship or submarine. Submarine classes get their torpedo fit for the mission year (`weapons::load_submarine_fit`, registered before the first spawn; missing fit: warning, no tubes). |
| Spawn | Position as above, heading from `Heading` (degrees), speed from `Speed` (knots), side 0 neutral / 1 Allies / 2 Axis. The first commander submarine is the player and gets no helmsman. |
| AI | Every other unit gets a `Route`: its waypoints (map metres → frame), speeds per waypoint (knots → m/s; `Speed=0` stops the unit at that waypoint (10 of 500 stock ship waypoints), a missing `Speed` key keeps the speed; aircraft keep their speed on 0), `Loop` = 0-based waypoint index jumped to with `LoopProbability` % (stock: every `Loop` is 0, 42/42; GWX 81/98), hold course at the end, or with `DeleteOnLastWaypoint` leave the mission there (see "Mission script", Leaving; aircraft fly home, see Aircraft). A group member without waypoints follows the command unit's path shifted by its start offset (keeps station). Submarines below the surface get a depth order (`-Height`). |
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

### Fit date

An AI unit is fitted for its `CfgDate` (`MisUnit::fit_date`; `UnitInfo::fit_date`,
`SimState::fit_date`): its guns and searchlights (`guns::equip_units`), depth charges and
hedgehogs (`asw::equip_units`), an aircraft's radar and dated torpedo racks
(`air::equip_units`). A unit with `EvolveFromEntryDate=true` keeps the scenario date (it
"evolves" with the war); a malformed date (outside 1900–2099, a bad month or day, GWX's
two 7-digit typos) is none. The player's boat keeps the mission's date (its fit year from
the boat list, "The player's boat"). The group's `EvolveFromEntryDate` repeats its units'
own in every group of the three sets, so the units' keys decide. Saved (`fit_date` per
unit). Campaign traffic is fitted for the campaign date (its layers' `CfgDate` picks the
class version only, `campaign/living-world.md`); `spawn_group` stamps that date into every
new AI unit without a `CfgDate`, so a save restored into a scenario of the patrol's start date
rebuilds the same fits (guns, depth charges, aircraft racks). An AI submarine whose fit date
lies in another year than the scenario carries its class's tubes and default load of that
year (`weapons::dated::equip_units`, after the class's fit of the scenario year;
`WeaponsState::refit`; also for campaign groups and restored units). The game draws each AI
unit's model assembled for its fit date (`UnitView::fit_date`; `game/rendering.md`,
"Models"), so the guns, radar and other `.eqp` gear shown are those the simulation fits.

In the data most AI units carry an earlier date (`real_missions_slow_fit_dates_and_air_groups`,
every mission): stock 576 of 618 spawned AI units fitted for their `CfgDate` (576 earlier
than the mission), OAE 163 of 179 (155), GWX 4988 of 5436 (4776).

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
view, group `DeleteOnLastWaypoint` / `EvolveFromEntryDate` (units carry their own), the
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
| Texts | Mission texts are the file decoded from cp1252 (`opensh_formats::text::decode_cp1252`); `mission_bytes` encodes one back for loading. |

Tests: `mission::seats` unit tests (seat order, removal, class swap, refusals, the seat map);
real data `real_missions_multiplayer_seats_load_and_run` (the first three missions of each
set) and `real_missions_slow_multiplayer_every_mission_seated` (every mission): each loads
with 1, 4 and 8 seats (fewer where it has fewer), every seat a crewed player boat, and runs
5 s.

### Mission script

Module `mission::script` (`MissionScript` in `SimState::mission`, built by `build_scenario`;
`None` for built-in scenarios and campaign patrols). Runs every tick after the crew and before attention (`script::update`), in file
and id order, without randomness.

| Step | Rule |
|------|------|
| Names | Resolved once at load: zones (centre in the mission frame, `Radius` in km *(Likely)*, optional `MinHeight`/`MaxHeight` band), objectives and triggers by name, unit `Name`s and `GroupName`s to the ids they spawned as. A name that resolves to nothing makes its trigger never fire and its event never run; listed in `ScriptReport::unresolved` (GWX: 20, translations naming the English objective); an event naming a trigger the file does not define never runs (`event trigger 'X'`; data: none). Triggers no event lists still fire but nothing follows: `ScriptReport::unreferenced_triggers` (GWX: 14). Unknown kinds go to `ScriptReport::unknown_kinds` (data: none). All three lists are logged once, at load. |
| Deaths | Every ship, boat or aircraft that is not alive and not `removed` is recorded once (`KillRecord`: name, class, kind, category, side, tons, tick). Tons: the class cfg `Displacement` (as the career counts it; `class_displacement`), else the hull mass. Removed units (dormant, landed, streamed out, deleted) are not deaths. |
| Credit | A death is the player's (`by_player`) when the player's torpedo (`TorpedoFired` by the player, or its run's shooter), shell (`ShellHit` shooter: deck and anti-aircraft guns alike) or hull (`Collision`) ever hit it, or the player shot the aircraft down (`AircraftDestroyed by`); a later death from that damage (fire, flooding) counts, a death only the sea, a mine, a grounding or others caused does not. Shared kills: any hit of the player's credits the whole sinking *(ours: the data has no rule for shared kills)*. With several player boats (multiplayer seats) a hit of any boat counts and the kill is credited to the boat whose hit came last (`PlayerCredit::note_all`, `by`; `MissionScript::killer`) *(ours: the finishing blow)*. One tracker, `opensh_sim::credit::PlayerCredit`, serves the mission script and the career's kill count. |
| Dormant | Held-back units (a 99-day delay only with a spawn event, "Missions") wake when `DelayMin` minutes have passed or an instance event with `Cmd` bit 1 names them or their group: alive, not removed, `spawned` = now, where they were placed, with their route; `MissionUnitsEntered`. `Cmd` bit 2 removes them (`remove_units`; never in the data). |
| Leaving | A ship or boat with `DeleteOnLastWaypoint` and a route leaves when the route ends: in a convoy when the convoy's route ended (`ConvoyState::route_finished`), else when its helmsman finished the mission route (not a route given later, such as a merchant running from the boat): not alive, `removed` (`remove_units`), `MissionUnitsLeft`, not a loss. A route that loops for ever never ends; docked ships and units without waypoints stay. Units that can leave (group members on their command unit's path included): stock 462, OAE 147, GWX 3197 over all playable files. A unit whose `GameExitDate` / `GameExitTime` falls during play leaves then (`ExitAt`, `MissionScript::exits`, set by the loader; `LoadReport::exit_in_play`): at the first minute later than its exit date and time (it stays while the clock reads up to the exit time inclusive; with no time, `GameExitTime=0`, midnight is the time, so it is in play only during 00:00 of its exit date and gone from 00:01, at the start of the exit date; the load skips a unit already past that, `spawn::admit`, `land::in_service`); only the command unit's exit counts, a member's own earlier exit does not take it out alone; a group leaves whole on its command unit's exit (the members' own exits do not count), stopped or under way; removed, not sunk, `MissionUnitsLeft`; a held-back unit whose exit has come no longer enters; the player's boat never leaves. Single missions with such an exit: stock one (the battleship mission, 14 h in), GWX four (4.5 to 14 h in), OAE none (English files). |
| Objectives | Complete by their own goal: destroy `No` units of a class (class name case-insensitive; the class count below), the player's boat (any player boat) inside the zone, or the player's tonnage of the `TonnageType` (0 any ship, 1 merchants, 2 warships and submarines; *Likely*) reaching `Tonnage`. Events can show (`Cmd` bit 1), fail (bit 2, *Likely*) or complete (bit 4) them. `ObjType` 0 primary, 1 secondary, 2 hidden primary (counts nothing while hidden; an event that shows it makes it a primary: it counts for the mission status and is listed as one, *reference*), 3 hidden secondary or bonus (optional; an event that shows it makes it a secondary, *reference*; completing it shows it too, *Likely*). Showing works on a settled objective as on an open one. **The lock** *(reference)*: an objective is completed or failed only while it is open, by its own goal or by an event; once complete or failed it never changes again (`settle`), and an event that both completes and fails an open objective completes it (complete is applied first). Each change: `ObjectiveChanged`. |
| Class count | Class-destroyed objectives and triggers count the recorded deaths of ships, boats and aircraft of the class, whatever caused them *(A?: any cause; whether only the player's kills should count is open)*, and never count a land unit (`UnitType` 306 or 400..=499) or the cfg `UnitType` codes 105 (environmental props), 203 (environmental "submarines": wrecks, marine life), 500 (mine fields) and 501 (nets) (`UNCOUNTED_UNIT_TYPES`, `counts_for_class`) *(reference)*. The type is the class's cfg `UnitType` *(data: unit cfg `[Unit] UnitType`)*; a class without one counts. Aircraft count *(A?; data: the academy's flak course, stock and GWX, completes its primary objective and fires its triggers by class-destroyed counts of fighter, torpedo-bomber and patrol-aircraft classes)*. The skipped deaths stay in `MissionScript::kills` and the debriefing. Tonnage objectives and triggers count only the player's kills (`by_player`) of ships and boats. |
| Triggers | Latch when their condition first holds *(ours)*: zone (the player's boat in the circle and band), time (fires on the first tick at least `Time` minutes after the script's first tick, *reference*; negative fires at once), objective (`ObjState` 0 = completed, 1 = failed *(reference)*, -1 = unset, never fires *(Likely)*: the data's one -1 names the mission's title, not an objective), unit destroyed (any unit of that name), class destroyed (`No` of the class, the class count above), tonnage (the player's, by `TonnageType`). |
| Events | Run once *(ours; the data has no repeat count or interval)* when **all** their triggers have fired *(Likely, strong)*, in file order. Objectives, triggers and events repeat in the tick until nothing changes, so chains settle at once. |
| Messages | `MissionMessage` and `MissionScript::messages`; every message that reaches the player drops time compression to x1 (`attention`, `AttentionReason::MissionMessage`) *(reference)*. `RepeatedUntilReceived`: held until the boat can listen (surfaced or within 1 m of periscope depth, the career radio's rule, *ours*) with her radio aerial up (`script::can_receive`, `fittings.md`); a non-repeating message that cannot be received at that moment counts as delivered (its event is done and it is never sent again) but never reaches the player *(reference)*. `Critical` is passed on. |
| Status | `BoatLost` (the player's boat dead, with several player boats every one: the mission ends, `ended = BoatLost`, nothing more is evaluated), else `Failed` (a primary failed), else `Accomplished` (at least one primary, all complete; play may go on), else `InProgress`; changes give `MissionStatusChanged`. The player leaving: `MissionScript::end(EndReason::Quit, tick)`. |
| Renown | The sum of `RenownAwarded` of the completed objectives (`renown()`); each class's cfg `RenownAwarded` (`class_renown`, `renown_awarded(unit)`) for the debriefing's `kill_awards` (the academy's exam score, `game/front-end.md`). |

`mission::debrief::Debriefing::of(state, end)` gathers what the end page shows: status and
end reason, time played, the shown objectives (primary first) with their state, the player's
kills, tons sunk and units lost per side (every loss, whoever caused it, as the summary page
lists them), the player's crew at the start and now (healthy / wounded / dead), renown
(`documentation/game/patrols.md`, "Debriefing"). `Debriefing::of_boat(state, end, boat)` is
one seated boat's: the kills credited to it and its crew; the objectives and totals are the
pack's (`of` gives the pack's kills and the first boat's crew).

What the data does not carry, and so the script does not have: repeating events (no count
or interval key), zone shapes other than the circle with its height band, leave or stay-inside
zone conditions (a zone trigger fires on the player's boat inside it), time windows or random
times (`Time` is one value), tonnage by side (`TonnageType` only).

Tests: `tests/it/mission_script.rs` (one per trigger and action kind on synthetic missions,
end states, debriefing, determinism; key accounting, random radii by the seed, a group's
start radius, leaving at the last waypoint, entry and exit times, dangling triggers; hidden
objectives shown as primary and secondary, the lock after completion and after failure,
completion winning within one event, the class count skipping a land unit's class and the
uncounted types and taking an aircraft, time triggers counted from the script's start, a message's
drop to x1, a lost message counted as delivered); `mission::script` unit tests
(`counts_for_class`); real data `real_missions_slow_script_kinds` (every single,
academy and multiplayer mission of the three sets loads with its script; kinds listed),
`real_missions_scripted_win_and_loss` (the stock battleship mission won by scripted torpedo
hits on the objective's ship and lost by the boat being sunk; stock, OAE, GWX),
`real_missions_spawn_event_enters_air_groups` (the stock air-cover mission's three air
groups enter at 5 minutes), `real_missions_slow_keys_explained` (every mission file of the three
sets but the campaign layers, stock 42 files, OAE 16, GWX 235: no key or section left
unexplained; unknown kinds 0 / 0 / 0, unresolved names 0 / 0 / 20, triggers no event waits
for 0 / 0 / 14, units placed by a radius 4 / 2 / 366),
`real_missions_random_radii_follow_the_seed` (every single mission with a radius, stock 4,
OAE 2, GWX 19: same seed same placement, another seed another).

Career patrols keep their own objectives (`opensh_campaign::career::PatrolTracker`: reach
grid, patrol the grid for hours, return): they work on grid squares and campaign time in the
campaign crate, not on a mission file, and the campaign has no mission script, so they are
not run through this evaluator (`documentation/campaign/careers/README.md`).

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
