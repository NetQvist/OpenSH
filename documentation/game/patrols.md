# Game: campaign and career patrols, debriefing

## Campaign patrol

`--campaign` (`campaign.rs`) starts the boat (`--boat`, default the Type VIIC) stopped and
surfaced at `--at` on `--date` with the mission editor's default weather. The scenario is
built by the sim's mission loader from a mission file holding only the boat (which fixes
the mission frame at the start). A `PatrolStreamer` then runs `opensh_campaign::Streamer`
around the boat at the start and every game minute (after the tick that passes it; in the
window on the simulation thread, headless in `Session::run_observed`): groups within
`--radius-km` (default 200) enter through `mission::spawn_group` (`SpawnGroup::to_mis_group`,
routes and stations as in missions), groups beyond 1.2× the radius or gone from the
campaign leave through `mission::remove_units` (the units stay in the snapshot flagged
`removed`; drawing, effects, sound, target picks, focus cycling and the dump skip them).
Groups the sim cannot run (land units, aircraft) are kept as active without units so they
are not offered again. Deterministic for `--seed`. The HUD shows the date and time as in
missions; the maps show contacts as usual.

Stock, 1941-06-01 12:00 at 47.5N 5W, 200 km: one group at the start (a patrol boat 183 km
off), a trawler enters after 4 minutes; land units at Brest and Lorient are skipped.
Loading the campaign and building the patrol takes about 0.6 s; 10 simulated minutes
0.2 s (release). With 20 km at 49.0N 5.1W the patrol boat nearby leaves after 27 minutes.

## Career patrols

`campaign/career.rs` (`CareerRun`, attached to the `PatrolStreamer`) follows a career
patrol after every simulation tick, once per game second (`opensh_campaign::career`
`PatrolTracker`). The patrol is outbound until the boat is inside its orders' grid square
("Reach grid X" complete). It is then on station; the time inside the square counts up to
24 hours (*our choice*), and then "Patrol grid X for 24 hours" is complete and a
headquarters signal orders the boat home. Kills are dead ships and submarines that are not
the player's. Their tonnage and renown come from the unit's cfg (`Displacement`,
`RenownAwarded`), scaled by `Basic.cfg` `[RENOWN]` for the side. Headquarters radio
messages from `data/Campaigns/Campaign/messages_<lang>.txt` arrive by date while the boat
can listen (surfaced or at periscope depth). The patrol ends when the boat, having been
more than 16 km out, is surfaced within 8 km of the base's departure point (*our choice*),
or when the boat is lost. The patrol starts at the berth in harbour (8.6 km from the
departure point at Wilhelmshaven), so the boat must first leave past 16 km; the departure
point is where the patrol leaves and comes back. When the flotilla moves base while the
boat is at sea, the run's tracker (given the flotilla's bases) sends the boat to the new
base (`campaign/careers/getting-home-and-renown.md`, "Getting home").

**Between patrols** (`campaign/outfit.rs`, `campaign/desk.rs`; `campaign/careers/dockyard.md` "Between
patrols"): a career patrol's boat carries the career's outfit. `menu::load_career` builds
the scenario with `campaign::patrol_scenario_with` (a patrol without a career, `--campaign`
alone, gets the year's default fit of its class: `mission::fit_class_boat`, with
`fit::class_boat` finding the class's `[SUBMARINE<t>]` version): the career's torpedo load replaces the
year's default in the boat's torpedo fit before the boat is built (`outfit::apply_load`:
tubes first, then the internal reserves; the deck containers keep theirs), then
`outfit::equip_player` puts the fit on `SimState::fit` (a boat without a snorkel cannot
snorkel: `SimState::snorkel_fitted`) and sizes the crew's flak and casing places to it
(`guns::fitted::fit_crew_places`), sets the active sonar when the `Sonar` slot holds
one, converts the radar, warning-receiver and decoy ids through the sensors' equipment
table and applies them (`library::fit_unit`), and makes the career's men the crew
(`career_crew`: the data's rank rules and the class's layout, every man rested; the
simulation's `roster_slot` is the man's career id). Once per check the run records the
men's health; at the end, before `finish_patrol`, `Career::crew_returned` takes it (the
wounded to hospital, the dead struck off). A save loaded for a patrol is completed
(`CareerData::complete`). `desk::GameDesk` is the interface's `CareerDesk` (registered by
`FrontEnd::open`; `CareerData` loaded on first use). Test: `real_refit` (two patrols, a
system bought on the U-boat page between them, carried by the second patrol's boat).

The end writes the save: the patrol record, renown, the date after the base days, the
torpedo load, the recruits and torpedoes on sale and the next orders. The window shows the objectives on
the orders page (`BoardReader` → `OrdersModel`), and the signals on the radio page and in
the message log. When the patrol ends it goes back to the menus with the report.
`board.goal` (the grid square) is marked on the navigation map (`BoardReader::goal`).
Requests from the interface go to the simulation thread with the orders
(`BoardReader::request` → `SimControl::Patrol`, `PatrolRequest`: a new grid, abandon ship,
ending the patrol at the port docked at, a contact report); the streamer hands them to the
run or the world after the next tick (`game/threads.md`) (`campaign/careers/requests-at-sea.md`,
"Requests and outcomes at sea"; the radio man's menu and the dock prompt post them,
`game/hud.md`). Surrender is no request but a way of leaving (below, "Leaving a mission").

## Debriefing

Single missions and academy courses carry a mission script (`documentation/simulation/mission-script.md`): objectives complete or fail, messages arrive (`SimEventKind::MissionMessage`),
held-back groups enter, and the mission is accomplished, failed or ended by the boat's loss
(`MissionStatusChanged`). `opensh_sim::mission::debrief::Debriefing::of(state, end)` collects
the end data: status and end reason (boat lost, or `EndReason::Quit` passed by the game when
the player leaves), the objectives shown to the player with Incomplete / Complete / Failed,
the player's kills (name, class, tons, time), tons sunk and units lost per side, the crew at
the start and the end, the renown of the completed objectives and each kill's class
`RenownAwarded` (`kill_awards`, for the academy's exam score); `to_text()` gives a plain
report.

The page is the data's own: the menu layout's `Page final` (group 0x20), filled by
`opensh_ui::screens::debrief::Debrief` from a `DebriefModel` the game fills from the
`Debriefing` (`documentation/ui/screens/career.md`): the summary lines of string
582 ("Mission ended", Allied / Axis / Neutral tonnage sunk, units lost, starting and ending
crew) with the six numbers in the right-hand column (string 583) and the crew lines of
string 513 ("%2d healthy, %2d wounded, %2d dead", start and end) beside the crew labels
(item 0x20000020), "Primary Objectives" and
"Secondary Objectives" (577, 578) over scroll texts listing each objective with its state
(579..581), the headline in place of "MISSION RESULTS" by how the patrol ended (the loss,
560 / 561; a boat left at sea "U-Boat lost." 569 outside a career, 546 / 568 in one; the
career's normal end 547; none for an accomplished mission:), the mission title on
the line under it *(ours)*, "Continue mission" (575;
hidden once the mission has ended) and the second button relabelled "Exit To Menu" (175), in the single-mission summary. Continue sends
`ContinueMission` (on a career patrol `PatrolRequest::ContinueMission`: a U-tanker that is
the end page's base supplies the boat, `campaign/living-world.md`, "Resupply") and
`ResumeGame`; Escape only `ResumeGame`; Exit goes to the main menu with no mission running.

The game (`menu::debrief_model` turns a `Debriefing` into the page's `DebriefModel`:
accomplished when the status is, ended once there is an end reason, tons and units rounded,
crew as healthy/wounded/dead):

- The simulation thread publishes `Debriefing::of(state, None)` with every snapshot
  (`Published::mission`; `None` without a script, so career patrols keep their own report).
- Leaving: Escape opens the pause menu over a game that can be saved, whose Exit Patrol
  asks first and ends on the debriefing ("Leaving a mission" below); otherwise the main
  menu, where over a running mission with a script EXIT GAME opens the debriefing (the page
  shown on leaving a mission, with "Continue mission" and "Exit To Menu"; reaching it
  through EXIT GAME is *ours*). Continue goes back to the paused game; Exit To
  Menu ends the mission (`Action::EndMission`: the game is released and its debriefing,
  ended `Quit`, is logged) and shows the main menu. An accomplished or failed mission plays
  on until the player leaves this way.
- The boat lost: the debriefing opens by itself 8 s (wall time, *ours*) after the loss is
  published, without Continue; Exit To Menu (or Escape) ends the mission. The line under
  "MISSION RESULTS" names the loss (`debrief::LostCause`): "U-Boat destroyed."
  (560) or, when the last damage before the loss came in a tick in which the boat hit a
  hull or the sea floor, "U-Boat destroyed by collision." (561; after running
  aground; `crate::loss::LossWatch`, *our reading* of the two lines). The page lies over the
  live game (the night scene round the wreck, star shell and searchlight in view):
  the simulation runs on, the HUD is not drawn, the ship camera circles the wreck's place
  on the surface (`View::ship_surface`) a turn a minute (`loss::WRECK_ORBIT_RATE`, *ours*; the window's `Game::show_wreck`).
  Headless, `--debrief` after a loss renders the page over the scene from the ship camera
  on the wreck.
- Message log (`EventLog::mission_lines`): a mission message is the radio man's
  `RA: Radio Message Received` (string 4191) followed by `RA: <text>`
  (*ours*), and the text also goes to the radio messages page with the radio man's code; an
  objective shown is `Mission objectives: <name>` (2719), completed or failed
  `<name> - Complete|Failed` (580, 581, as the page lists it); the mission accomplished
  `Primary Objectives Completed` (4215), failed `Mission failed` (no data string). The
  log's colours are its own (newest line orange); objective and status lines have no
  officer code.
- Attention: mission messages and the mission accomplished or failed drop time compression
  to the data's `RadioReport` (8; 1 for a message marked critical, *guess*;
  `documentation/simulation/attention.md`, "Attention").
- Headless: `--debrief <image>` ends the mission after the run (`Quit`, unless the boat was
  lost; the page then as after the player left at sea, under the way out's headline,
  "Leaving a mission"), prints `to_text()` and renders the page at `--width`×`--height`, e.g.
  `cargo run --release -p opensh -- --data ../assets/stock --mission
  "data/SingleMissions/English/Barham/Barham.mis" --seconds 60 --debrief out.jpg`.
- Tests: `menu::tests::debriefing_to_page_model`, the page's screen test, and
  `tests/it/real_debrief.rs` (`python tools/test.py area debrief`: the battleship mission won
  with scripted torpedo hits fills the model and the page on the stock layout; the harbour
  mission, its warship tonnage credited to the player's record (the file holds only the
  boat), sends its message, which drops time compression and reaches the log).

## Leaving a mission

The pause menu's Exit Patrol (`Page SaveInGame`, `opensh_ui::screens::saves::PauseMenu`) asks
"Abandon mission?" (102) with a warning line as the message box's title: "You will abandon
mission." (545), or "You will surrender your U-Boat." (566) while an enemy has the boat
detected. Yes ends the mission on the debriefing (`Debrief::left`, without Continue) under
its headline: outside a
career "U-Boat lost." (569) either way, in a career "U-Boat abandoning mission." (546) or,
while detected, "U-Boat surrenders." (568) (`debrief::Leaving`; which career mark picks which
is a *guess*); its Exit To Menu ends the game (`Action::EndMission`). Nothing else follows: no scene,
no capture. A game without a mission script (a campaign or career patrol) shows the page
with the headline only; a career's page is the question form (objectives hidden, the crew
lines and "Mission Summary" 200 units higher). The packs reuse 566 for their scuttling line,
so their warning reads as their data has it.

Detected (`opensh_sim::attention::player_detected`, read-only, published with every snapshot
as `Published::player_detected` and given to the pause menu as `FrontEndData::detected` when
it opens): a live unit hostile to her (the other side, or a neutral once she has hit one) holds the boat on its sensors (sight,
radar, sonar, hydrophone), an escort hunts it (`EscortView::target`, not on patrol) or an
aircraft attacks it or holds it on radar (*ours*: the enemy
having detected the boat decides). A career patrol left at sea records nothing in the career
either way; the career effect of a surrender is open (`open-values.md`).
Tests: `saves::tests::exit_patrol_abandons_or_surrenders_as_the_enemy_has_the_boat_detected`,
`attention::tests::the_boat_is_detected_when_an_enemy_holds_it`.
