# Mission script

Part of [missions](missions.md): how a single mission's or academy course's script runs.

Module `mission::script` (`MissionScript` in `SimState::mission`, built by `build_scenario`;
`None` for built-in scenarios and campaign patrols). Runs every tick after the crew and before attention (`script::update`), in file
and id order, without randomness.

| Step | Rule |
|------|------|
| Names | Resolved once at load: zones (centre in the mission frame, `Radius` in km *(Likely)*, optional `MinHeight`/`MaxHeight` band), objectives and triggers by name, unit `Name`s and `GroupName`s to the ids they spawned as. A name that resolves to nothing makes its trigger never fire and its event never run; listed in `ScriptReport::unresolved` (GWX: 20, translations naming the English objective); an event naming a trigger the file does not define never runs, whatever its other triggers do (`event trigger 'X'`, one line per event naming it, made at load and never added to; data: none). Triggers no event lists still fire but nothing follows: `ScriptReport::unreferenced_triggers` (GWX: 14). Unknown kinds go to `ScriptReport::unknown_kinds` (data: none). All three lists are logged once, at load. |
| Deaths | Every ship, boat or aircraft that is not alive and not `removed` is recorded once (`KillRecord`: name, class, kind, category, side, tons, tick). Tons: the class cfg `Displacement` (as the career counts it; `class_displacement`), else the hull mass. Removed units (dormant, landed, streamed out, deleted) are not deaths. |
| Credit | A death is the player's (`by_player`) when the player's torpedo (`TorpedoFired` by the player, or its run's shooter), shell (`ShellHit` shooter: deck and anti-aircraft guns alike) or hull (`Collision`) ever hit it, or the player shot the aircraft down (`AircraftDestroyed by`); a later death from that damage (fire, flooding) counts, a death only the sea, a mine, a grounding or others caused does not. Shared kills: any hit of the player's credits the whole sinking *(ours: the data has no rule for shared kills)*. With several player boats (multiplayer seats) a hit of any boat counts and the kill is credited to the boat whose hit came last (`PlayerCredit::note_all`, `by`; `MissionScript::killer`) *(ours: the finishing blow)*. One tracker, `opensh_sim::credit::PlayerCredit`, serves the mission script and the career's kill count. |
| Dormant | Held-back units (a 99-day delay only with a spawn event, "Missions") wake when `DelayMin` minutes have passed or an instance event with `Cmd` bit 1 names them or their group: alive, not removed, `spawned` = now, where they were placed, with their route; `MissionUnitsEntered`. `Cmd` bit 2 removes them (`remove_units`; never in the data). |
| Leaving | A ship or boat with `DeleteOnLastWaypoint` and a route leaves when the route ends: in a convoy when the convoy's route ended (`ConvoyState::route_finished`), else when its helmsman finished the mission route (not a route given later, such as a merchant running from the boat): not alive, `removed` (`remove_units`), `MissionUnitsLeft`, not a loss. A route that loops for ever never ends; docked ships and units without waypoints stay. Units that can leave (group members on their command unit's path included): stock 462, OAE 147, GWX 3197 over all playable files. A unit whose `GameExitDate` / `GameExitTime` falls during play leaves then (`ExitAt`, `MissionScript::exits`, set by the loader; `LoadReport::exit_in_play`): at the first minute later than its exit date and time (it stays while the clock reads up to the exit time inclusive; with no time, `GameExitTime=0`, midnight is the time, so it is in play only during 00:00 of its exit date and gone from 00:01, at the start of the exit date; the load skips a unit already past that, `spawn::admit`, `land::in_service`); only the command unit's exit counts, a member's own earlier exit does not take it out alone; a group leaves whole on its command unit's exit (the members' own exits do not count), stopped or under way; removed, not sunk, `MissionUnitsLeft`; a held-back unit whose exit has come no longer enters; the player's boat never leaves. Single missions with such an exit: stock one (the battleship mission, 14 h in), GWX four (4.5 to 14 h in), OAE none (English files). |
| Objectives | Complete by their own goal: destroy `No` units of a class (class name case-insensitive; the class count below), the player's boat (any player boat) inside the zone, or the player's tonnage of the `TonnageType` (0 any ship, 1 merchants, 2 warships and submarines; *Likely*) reaching `Tonnage`. Events can show (`Cmd` bit 1), fail (bit 2, *Likely*) or complete (bit 4) them. `ObjType` 0 primary, 1 secondary, 2 hidden primary (counts nothing while hidden; an event that shows it makes it a primary: it counts for the mission status and is listed as one, *reference*), 3 hidden secondary or bonus (optional; an event that shows it makes it a secondary, *reference*; completing it shows it too, *Likely*). Showing works on a settled objective as on an open one. **The lock** *(reference)*: an objective is completed or failed only while it is open, by its own goal or by an event; once complete or failed it never changes again (`settle`), and an event that both completes and fails an open objective completes it (complete is applied first). Each change: `ObjectiveChanged`. |
| Class count | Class-destroyed objectives and triggers count the player's kills (`by_player`, "Credit"; with several player boats any of them, *ours*) of ships, boats and aircraft of the class, not what others, a mine or the sea sank *(reference)*, and never count a land unit (`UnitType` 306 or 400..=499) or the cfg `UnitType` codes 105 (environmental props), 203 (environmental "submarines": wrecks, marine life), 500 (mine fields) and 501 (nets) (`UNCOUNTED_UNIT_TYPES`, `counts_for_class`) *(reference)*. The type is the class's cfg `UnitType` *(data: unit cfg `[Unit] UnitType`)*; a class without one counts. Aircraft count *(A?; data: the academy's flak course, stock and GWX, completes its primary objective and fires its triggers by class-destroyed counts of fighter, torpedo-bomber and patrol-aircraft classes)*. The skipped deaths stay in `MissionScript::kills` and the debriefing. Tonnage objectives and triggers count only the player's kills (`by_player`) of ships and boats. |
| Triggers | Latch when their condition first holds *(ours)*: zone (the player's boat in the circle and band), time (fires on the first tick at least `Time` minutes after the script's first tick, *reference*; negative fires at once; the clock's time of day plays no part, so a time past midnight fires on its minute the next day, never at the first check after the start and never lost at midnight), objective (`ObjState` 0 = completed, 1 = failed *(reference)*, -1 = unset, never fires *(Likely)*: the data's one -1 names the mission's title, not an objective), unit destroyed (the player's kill of any unit of that name, *reference*), class destroyed (`No` of the class, the class count above), tonnage (the player's, by `TonnageType`). |
| Events | Run once *(ours; the data has no repeat count or interval)* when **all** their triggers have fired *(Likely, strong)*, in file order. Objectives, triggers and events repeat in the tick until nothing changes, so chains settle at once. |
| Messages | `MissionMessage` and `MissionScript::messages`; every message that reaches the player drops time compression to x1 (`attention`, `AttentionReason::MissionMessage`) *(reference)*. `RepeatedUntilReceived`: held until the boat can listen (surfaced or within 1 m of periscope depth, the career radio's rule, *ours*) with her radio aerial up (`script::can_receive`, `fittings.md`); every message held is delivered on the first tick she can listen, all together in file order; a non-repeating message that cannot be received at that moment counts as delivered (its event is done and it is never sent again) but never reaches the player *(reference)*. `Critical` is passed on. |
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
uncounted types and taking an aircraft, only the player's kills reaching the goals, time triggers counted from the script's start, a message's
drop to x1, a lost message counted as delivered); `tests/it/mission_faults.rs` (time triggers
due at midnight and after it on the next day, unknown trigger names alone and mixed with known
ones, the report not growing, three held messages received on one tick); `mission::script` unit tests
(`counts_for_class`); real data `real_missions_slow_script_kinds` (every single,
academy and multiplayer mission of the three sets loads with its script; kinds listed),
`real_missions_scripted_win_and_loss` (the stock battleship mission won by scripted torpedo
hits on the objective's ship and lost by the boat being sunk; stock, OAE, GWX),
`real_missions_spawn_event_enters_air_groups` (the stock air-cover mission's three air
groups enter at 5 minutes), `real_missions_day_crossing_time_trigger` (per set a real mission
started at 23:59 with its shortest time trigger, or one added where the set has none: the
trigger fires on its tick the next day and its event runs; no mission of the three sets has
a time trigger past midnight as written), `real_missions_slow_keys_explained` (every mission file of the three
sets but the campaign layers, stock 42 files, OAE 16, GWX 235: no key or section left
unexplained; unknown kinds 0 / 0 / 0, unresolved names 0 / 0 / 20, triggers no event waits
for 0 / 0 / 14, units placed by a radius 4 / 2 / 366),
`real_missions_random_radii_follow_the_seed` (every single mission with a radius, stock 4,
OAE 2, GWX 19: same seed same placement, another seed another).

Career patrols keep their own objectives (`opensh_campaign::career::PatrolTracker`: reach
grid, patrol the grid for hours, return): they work on grid squares and campaign time in the
campaign crate, not on a mission file, and the campaign has no mission script, so they are
not run through this evaluator (`documentation/campaign/careers/README.md`).
