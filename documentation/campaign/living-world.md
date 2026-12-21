# Campaign: the living world

## The living world (`world`; the game's `opensh::campaign::world`)

What happens around a patrol besides the traffic: aircraft, shore defences, other boats' and
headquarters' contact reports, orders to intercept, and resupply. The data gives
the places, units and texts; the numbers marked *guess* are in `open-values.md`.

| Item | API |
|------|-----|
| Switches | `world::WorldRules`: the profile's per-set switches (below). |
| Texts | `world::WorldTexts::load(vfs, lang)`: the menu string table's lines for reports, orders, packs and docking (`world::text_ids`; a line missing in a set falls back to ours). `fill(text, args)` fills its `%s`/`%d`/`%1.0f`. |
| Reports | `world::reports::ContactReports::new(seed)`, `update(&campaign, t, boat, player_side) -> ReportScan { reports, friends }`; `scan(&groups, t, boat, player_side, sunk)` over placed groups with the units sunk left out (`living`). |
| Orders | `world::orders::WorldOrders::new(seed)`, `on_report(&report, boat, &texts)`, `on_player_report(&report, boat, &texts)` (the pack episode, `pack_episode`), `update(t, boat, group_at, &texts)` → `OrderEvent`s (due pack lines first); `rules: PackRules`, `sea: OpenSea`; `objectives()` for the patrol's objective list. |
| Resupply | `world::resupply::supply_points(&groups, side, origin)`, `ResupplyState` (`beside`, `start_operation`, `operation_step`, `ask_beside`, `tanker_check`, `take_tanker`, `take_port`), `ResupplyRules` (`pack()`), `dock_prompt`. |
| Orders | `world::orders::WorldOrders::new(seed)`, `on_report(&report, boat, &texts)`, `on_player_report(&report, boat, &friends, &texts)` (the pack episode, `pack_episode`), `update(t, boat, group_at, &texts)` → `OrderEvent`s (due pack lines first); `rules: PackRules`, `sea: OpenSea`; `objectives()` for the patrol's objective list. |
| Resupply | `world::resupply::supply_points(&groups, side, origin)`, `end_page_base`, `DockKind` (`tanker`, `docks`, `refits`, `ends_patrol`), `ResupplyState` (`end_page_tanker` → `TankerOutcome`, `tanker_check`, `take_tanker`; the extra's refit: `beside`, `start_operation`, `operation_step`, `ask_beside`, `take_port`), `ResupplyRules` (`pack()`; the profile's `[RESUPPLY]` values), `TankerSupply` (`fuel_after`), `dock_prompt`. |
| Land | `world::land::site_specs(&group, origin)` → `opensh_sim::land::LandSiteSpec`s with the layer's heading (`simulation/land-defences.md`, "Land defences"). |
| Other boats | `world::attacks::BoatAttacks::new(seed)`, `scan(&groups, t, &friends, &pack, in_bubble, side, tonnage) -> Vec<BoatAttack>`, `strip(&group)`, `mark_gone`, `record`, `tally()`; `pack_at(&orders, t)`. |
| Game | `opensh::campaign::world::WorldRun` (one per patrol, saved under the patrol save's `campaign.world`): `update` every streaming step (air sessions, reports, the other boats' attacks, docking), `update_orders`, `land_entered` / `group_left`, `track_torpedoes` every tick (`ai_torpedoes`, `struck_by`), `ship_sunk`, `spawn_pack`, `player_report`, `port`; the groups in play unit by unit (`world::stragglers`: `held_units`, `in_play`, `split_stragglers`, `stream_stragglers`, `carry_out`, `entering`, `carry_in`; `campaign/layers.md`, "Streaming"), its stragglers, the damage of the units out of play and the AI torpedoes running and the ships they struck saved with it; its messages go to the message log and the patrol's radio log, its open orders to the objectives. |

**Air traffic.** The air sessions of "Air patrols" run in a patrol: before each update
`WorldRun` sets the sessions' targets besides the boat (`air_targets`: the live ships and
submarines of either side within 10 km of her that stand alone or lead their group), the
light at the boat (`opensh_sim::sensors::daylight::night_light`) and the weather level there,
from 2 on which the session clock stands still; each `AirLaunch` is spawned
with `mission::spawn_group`, its aircraft appearing 41 km from the target on the line
towards their base and flying in at 100 m; an aircraft is dropped when it is beyond `LEAVE_FACTOR` × the
streaming radius *and* flying away. The layers' own air groups stream like sea groups.
Carriers in the bubble are air bases too (`campaign/air-patrols.md`, "Carriers"): each
streaming step `WorldRun` lists the afloat ships whose class has squadrons
(`AirCover::is_carrier`), the sessions score them as the land bases
(`AirPatrols::update_with_carriers`), and their aircraft come home to them
(`AirState::set_carrier`).

**Land defences.** A land group entering the streaming radius adds its batteries, flak and
searchlights, and its land units without guns as structures, to the simulation
(`simulation/land-defences.md`, "Land defences"), each turned to its layer `Heading`
(*data*); leaving removes them.
Stock run off Dover (51.115 N 1.361 E, 1941-06-01 12:00): the two Dover batteries (4 sites
each) fire on the surfaced boat; shell splashes round her, flak and periscope damaged
(`land-dover-stock.jpg`). The sites are drawn with their models and the deck gun can
destroy them (`simulation/land-defences.md`, "Shooting at sites"), the structures too when
ordered (the packs' farm houses, village, lighthouses, memorial, island and undersea
scenery, and platforms and bunkers without guns on the date). No set's layers hold
vehicles or parked aircraft (the land layers' classes, searched: bunkers, AA platforms,
searchlights, bases and those structures).

**Per-set switches** (the profile's `[CAMPAIGN WORLD]`, `[REPORTS] ContactReportInterval`,
`[RESUPPLY]` `PackTanker` and the U-tanker's values: `world::WorldRules`, read when the data is opened
(`opensh::profile::SetRules::world`) and given to the patrol's `WorldRun`). Stock has no intercept orders, no wolfpack
gathering, assembly or attack messages, no reports of other boats' sinkings and no
grid-change request (the grid change is off where the set lacks its
strings 2919–2925). The packs keep: intercept orders and the wolfpack (`InterceptOrders`,
`Wolfpacks`, `PackReports=2,12`), the contact-report interval, the U-tanker rules, and in
GWX the fog grounding of air bases (`GroundingFogLevel=2`, which the air sessions' own stop
from weather level 2 already covers, `campaign/air-patrols.md`) and the CAM ships' one
flight per mission (`CamOneFlight=true`, `campaign/air-patrols.md`); no set radios the
other boats' sinkings (`BoatKillReports=false`: no data line).

**Contact reports** (*data* + ours; `world::RadioContacts` reads `data/Cfg/Contacts.cfg`
`[ContactSettings]` and `[ContactRange] Long`), and for the navigation map's remembered sensor contacts `Decay Time For Precise` / `Imprecise Sensor Contacts` (`RadioContacts::precise_decay_s`, `imprecise_decay_s`; `game/maps.md`). A group's `ReportPosMin` / `ReportPosProbability` (the
layer's report settings) are its radio reports: every `ReportPosMin` minutes, at the start of
each slot, a report with that probability; a group first seen waits for its next slot.
Groups of a hostile side of at least the data's `Single Contact Min Size` (1 in every set)
are heard: single ships are reported too. Sunk ships are never reported: a group's size and
kind count its living ships only (the ships the player and the other boats sank,
`BoatAttacks::is_gone`), a group with every ship sunk is not reported, and a sunk friendly
boat reports nothing. The data's sizes name
them (`world::ContactSizes`): a single contact `Ship` (4255), warships only (type codes
0–16) a `Task Force` (4261), else `Small Convoy` / `Convoy` / `Large Convoy` (4256–4258)
from the small, medium and large sizes. The reporter: a friendly
submarine in the same group (the packs place German boats, `VIIC/41` and `Resupply Uboat`,
inside Allied convoy templates as shadowers: *data*), else the nearest friendly boat
within the long contact range (`[ContactRange] Long`, *data*), else headquarters. Ranges
(*data* keys, the rule by target kind):
ordinary ships and convoys are reported within `Display Range To Opportunity Radio
Contacts`, warships (a single warship, a task force) within `Display Range To Important
Radio Contacts` (`RadioContacts::range_m`, `ContactReport::warship`); a boat's own report is
heard within the opportunity range, a sighting farther off comes relayed by headquarters.
How long a report stands still goes by the reporter (the important decay for headquarters,
the opportunity decay for a boat). Values per set: `open-values.md`.
Text: headquarters' convoy and task-force reports in the data's "Convoy sighted.|Estimated
speed %d knots.|Estimated course %d degrees." (4202) / "Task Force sighted. ..." (4203)
with "%s. Position %s" (4201, the size word with the ship count and the grid); single
ships and a boat's own report in "Radio Report Received! %s %s, %s, Course %s, Speed %d
KTS!" (816, all sets); every headquarters message is from BdU (string 4193), laid out by 4192 (`From|To|text`, the boat's
name as receiver) and headed on the radio messages page by 4194 for a radio contact report and 4190
for any other, with 4191 as the message log's line for those (`WorldTexts::hq_line`,
`hq_contact_line`, `RadioFormat`); the weather reply is a plain
entry. Radio news of an entry whose sensor mark (sight, radar, hydrophone, sonar; game time) is under
90 s old is ignored: not logged, not heard, no order. A ship's mark follows its sensors; a group's
stays from the sighting that made its entry (*guess*; `HeldGroups`). A radio report cuts the time compression only when it creates a new entry of the radio plot
. The plot (one entry per group, its latest standing report: `world::radio_plot`) is
drawn on the navigation map in a career patrol (`game/maps.md`, "Radio contacts"). Stock has no friendly boats at
sea: every report is headquarters'.

**Orders and wolfpacks** (the packs only: `InterceptOrders`, `Wolfpacks`; texts
*data*; the rest ours). A
convoy or task force report within 500 km (`INTERCEPT_RANGE_M`, *guess*) when no order is
open gives an order "Intercept the convoy reported in grid ...". It stands as long as the
reported contact: `Decay Time For Important Radio Contacts` (*data*), counted again from
each new report of the group (our reading). It is done within the long contact range of the
group (*data*) and failed when it lapses or the group is gone. The order comes with any
report of the group; the **pack** is the player's own shadowing episode
(`world::pack_episode`, `world::pack_gate`; the
numbers are *guess*es, `open-values/audio-ui-campaign/campaign.md`; the data
carries none). It forms whole or fails whole: there is no roll per boat
and no boat lost on the way.
- *Never* (the report starts nothing, no answer of the packs, no wait): the convoy speed the
  player's report carries (the estimate sent, whole knots) above 13 kt; less than three days
  since an episode ended, a failed opening roll included (`WorldOrders::episode_end`).
  `pack_gate::refused`. The wind refuses no report; it only raises the call-off chance.
- *Opening roll* (a report with no episode running, or more than a day after the previous
  report): 80 % in 42 to 67° N and 40 % in 27 to 42° N, both 12 to 50° W, none elsewhere
  (`zone_chance`, the player boat's position, *guess*), times the window's: none before 20 August
  1940 or from 30 September 1943, half from 20 August 1940 to 14 July 1942 and from 30 April
  1943, full between (steps, not a fade); the open-sea rule (no land within 150 km of the
  contact, `OpenSea`, *guess*) stays. A failed roll is answered with the data's "attack
  alone" line (4863–4866) and starts the three-day wait.
- *The waiting boats*: not boats near the contact
  but the reserve units the data parks at one fixed spot off the map (`WorldOrders::reserve`,
  `RESERVE_SPOT_M`; the layers' `Wolf1`.. units, side of the player: GWX 12, OAE 36, stock none).
  Up to twelve sitting exactly there are listed when the patrol's world is built
  (`WorldOrders::set_reserve`), at every start and every load; the list is not saved
  (the list is made once per run of the game), and a load leaves out the boats a saved pack
  already took (`WorldOrders::drop_placed_from_reserve`; whether they should be put back on
  the spot is *guess*). Each pack moves up to four, last listed first, so with twelve listed three
  packs form before none is left. Two reports are rare: the report count is drawn evenly
  from 2 to 12 in the packs (1 in 11, the usual wait about seven reports; 2 to 24 where the
  profile sets no range: 1 in 23), and the placement waits for the night.
  The pack's line comes with headquarters' ordinary reply to the report (below, "The player's
  contact report"), at least 10 game minutes later; a pack that forms within a few minutes fits
  only as real time at a raised time compression (*guess*).
- *The episode*: a success draws the number of reports it takes, evenly, the opening one
  counted as the first (`PackRules::reports`: the profile's `[CAMPAIGN WORLD] PackReports`,
  2,12 in OAE and GWX, the packs' fewer-contact-reports option, *reference*; without the key
  2 to 24, *reference*) and whether the pack will fail at the end (5 % before 15 January
  1943, 40 % to 15 June 1943, 80 % after; `Episode`, saved with the orders). The opening
  answer is a "keep shadowing" line (4867–4870), each later report one of 4871–4878. At
  every report, the opening one included, the pack may be called off: 2 % plus 1 point for
  each wind value above 9, 12 and 14 m/s plus 20 for each gap since the episode's previous
  report longer than 3, 5, 8 and 12 h (`call_off_chance`). The opening report has no
  previous report in its episode, so it takes the wind's points only, however long ago the
  last episode's last report was. A call-off is answered with one of 4885–4888 ("low on
  fuel", "local fog", ...) and the episode ends. The player's reports go out at most every
  55 minutes in the packs (`[REPORTS] ContactReportInterval`, below).
- *The end*: at the last report a pack marked to fail ends with one of 4889–4892 ("enemy
  reinforcements will join convoy tomorrow", "pack has disbanded", "strong enemy activity",
  "contact to pack lost") and places nothing. Otherwise, at night at the player's boat (the
  sun more than 6° below the horizon, `air::is_night`, *ours*) and below the heaviest fog (weather level
  3 of the weather at the boat as it is now, `weather::fog_level_at`, the level the pack's
  eyes read too; `pack_gate::may_place`), the waiting boats
  (the reserve list, below: up to 4, the last listed first, whatever their distance from the
  contact) are set straight to their places 25 km from the player's boat on the course the player
  entered (rounded; no error) plus and minus 12° and 37° (`pack_gate::places`,
  `PackBoat::place`; *guess*) with no travel and no later arrival (`PackBoat::arrives` is the
  report's time; only the position changes, afterwards the boat follows its own unit
  entry's orders, *guess*), headquarters says "Pack has assembled" (4881–4884) and the boats
  attack ("Other boats attacking"). By day or in the heaviest fog the episode goes on,
  report by report, with the call-off roll each time, until a report may place the pack; the
  fiftieth report of an episode places it whatever the light and the fog
  (`FORCED_LAUNCH_REPORTS`, *reference*), so endless daylight or a lasting heavy fog cannot
  hold an episode open for ever. With no waiting boat left the opening roll answers "attack
  alone" (a failed roll). Every end starts the three-day wait. The pack is attached to the open order of the reported group.
  The wind, the boat's place and the weather level are set by the game each update
  (`WorldOrders::conditions`, not saved). The `Wolfpacks` switch is off in stock.

**The packs' other wolfpack rules** (`world::PackRules`: the report range above and the open
sea; the open-sea numbers are ours, `open-values.md`; deterministic from the seed,
`Purpose::PackEpisode` / `PackCallOff`, and saved with the orders):
- *Open sea*: see above (`open_sea_m`, read from the set's `Map1` relief,
  `world::OpenSea`, loaded only where the profile switches packs on).
- *Reports arrive*: the player's contact reports are never lost, and headquarters' pack
  lines are not late or lost of their own: the pack's decision is taken when the report is
  sent (the boats placed at once) and its line (`OrderEvent::Reply`) is held for
  headquarters' reply to the report.
  `WorldOrders::pending` only delivers lines a save of an earlier version queued.
- Dropped: the per-boat loss roll
  (5 / 25 / 40 %), the pack losing the convoy after 3 h, the 48 h wait, the half-lost
  "strong enemy activity" and the "tomorrow" reinforcements triggers, and no pack boats in
  1939 (the window starts on 20 August 1940). The contact lapsing while a pack is placed does not disband it.
- The data's lines speak of no meeting grid, so the pack stands at its places, not at a
  grid.

**The player's contact report** (`PatrolRequest::ContactReport`, the radio room's "Send
contact report", 2906; all sets): it names every enemy group in play of the small size or
more (size class 1 and up by the data's `Contacts.cfg` sizes: a convoy or a task force; a
lone ship never) whose plot entry the boat's own sensors (lookouts, radar, hydrophone,
sonar; `world::HeldGroups`) fixed in the last 300 s of game time (*reference*;
`world::player_reports`, `PatrolStreamer::contact_report`), nearest first. It goes out as
one log entry in the data's words (`world::player_report_entry`): "Contact report" (4200);
the date (as the captain's log writes it), the boat and her grid ("%s. Position %s",
4201); then one line per contact, a task force (warships only) "Task Force sighted.
Estimated speed %d knots. Estimated course %d degrees." (4203), anything else "Convoy
sighted. ..." (4202), speed and course cut off to whole numbers. "Contact Reported. ..."
(4195) is not used: never the player's, and headquarters' relayed sightings take 4202 / 4203
(as observed in play). Then "Report sent!"
(4811). The report always arrives. In the packs the order and pack rules follow for the
nearest contact (with the contact holder's replies above); headquarters answers once for all reports sent since its last answer, counted from the latest
(`hq::contact_reply_delay`):
checked every 91 s of game time at every time compression, the first possible answer at 11
whole minutes after the report (the eighth check, 728 s), with 3 in 100 per check (median
about 45 minutes after the report, mean about 61), forced at the first check after six
hours. In the packs the answer is the pack line chosen at the latest report; otherwise
(stock, a report that starts nothing) and always when forced it is "Contact
report received. Good work!" (4196; the packs' own wording of 4196). It goes out only surfaced (open: to check in play) and not sooner than the profile's `[REPORTS] ContactReportInterval`
after the last (profiles: stock 12 h, OAE and GWX 55 min); else, or with no contact to
name, "Could not send report!" (4812). Run: OAE,
56 N 29 W, 1942-09-15 12:00: after 1 h "Type VIIC/41#35: Radio Report Received! Convoy (29
ships), grid AK6213 ...", the order, "Good work! Maintain contact. Homing signals every
hour. (Type VIIC/41#35, Type VIIC/41#43)", 4 min later "Pack has assembled ..."
(a pack can assemble 4 min after the second message; the episode's two to 12 reports, the call-off and the night placement do not reproduce this for every run, as two reports are a rare draw, about 1 in 11; open).

**Radio and the air sessions** (*data*: `AirStrike.cfg`). Every message the player sends
raises the enemy's strike probability by `Enemy Air Strike Probability Increase on Radio
Messages Sent` (a status or weather report sent, a grid request taken at a depth-gauge
reading of 10 m or less: `CareerRun::request` says which went out,
`campaign/careers/requests-at-sea.md`; a contact report); a
contact report also raises the player's side's by `Friendly ... on Contact Report Sent`, which
scores that side's sessions against the enemy's units near the boat; the enemy detecting the
boat (`opensh_sim::attention::player_detected` turning true) raises it by `... on Player
Detection`, once per detection; each session takes `Atenuation Factor` off again
(`campaign/air-patrols.md`). The aircraft a session sends search around the boat where she
is, whatever she has sent. OpenSH's opt-in switches (`AirSessionOptions`, all off by default;
`campaign/air-patrols.md`, "Options") add direction finding (the sessions search where the
last message was sent while its raise lasts), strikes at the reported ships far from the
boat, a take-off delay and a softer weather term.

**Resupply** (*data* + ours). Supply points: naval bases (`Type` 407) of the player's
side in the land layer open on the date, the player's own country's (`Base`) or another's
(`ForeignPort`: the allies' ports and the packs' Spanish secret ports, Cadiz in OAE and
GWX, Las Palmas in GWX); the packs' scripted `NavalBase` units of `Type` 407, the supply
units at sea and in the secret ports (`SupplyShip`); and U-tankers, submarine units of
classes `SSTypeXIV` or `Resupply Uboat` of the player's side (`Tanker`).

**The patrol's end** (`WorldRun::offer_end`): the
surfaced boat within `END_REACH_M` = 25 km of a naval base of the player's side (a land base,
home or foreign port, the home base included, at once; in the packs also a scripted supply
unit of class `NavalBase` or a U-tanker submarine) is the end page's base whatever its speed:
no approach, no speed limit, no wait (a land base is offered "Dock at", a U-tanker supplies
the boat, below). With several in reach it names the first of the world's
list, not the nearest (`world::end_page_base`): stand-alone units of every layer before the
units in groups, then the layers random, scripted, land, then record order (the patrol's own
file, last in the list, holds no base; the U-tanker submarines of the simulation come last);
so a pack's scripted supply unit in reach comes before any land base. The end page opens only
from the pause page's Exit Patrol (`WorldRun::reach` is the base it names, `CareerRun::reach`;
`PatrolRequest::LeaveAtSea` ends the patrol there, completed). "Dock at" names the first base
in reach that is no U-tanker: a patrol never ends at a U-tanker (*ours*); a U-tanker that is
the end page's base supplies the boat instead (below). Docked at a port (the dock
prompt below, `WorldRun::port`), `PatrolRequest::EndAtPort` ends it there too (the record
names the port; the career's base rules give the next orders from the flotilla's base and a
grid of its pool, "Careers"). With no base in reach, leaving the patrol is the pause page's
Exit Patrol ("Careers", "Requests and outcomes at sea").

**U-tankers** (`DockKind::tanker`, `ResupplyState::end_page_tanker`,
`WorldRun::continue_mission`, `WorldRun::end_page_tanker`). A U-tanker is known by its class and type alone, never by the
dock line's text (which reads differently in every language): a scripted supply unit
(`SupplyShip`) or a U-tanker submarine (`Tanker`). In OAE the class rule finds 16 scripted
supply units of the player's side over the war, every one a "U-…" supply point but one, a naval
base unit of 1945 in the South Atlantic; in GWX 14, all of them "U-…" supply points (the
neutral side's one in each set is never a base of the end page). When the end page's base is
a U-tanker and the player picks the end page's "Continue mission" (`Action::ContinueMission`,
`PatrolRequest::ContinueMission`, carried out with the next tick), it supplies the surfaced
boat at once: no approach, speed limit, wait or transfer time; once in each reach. A boat
that only passes within reach is not supplied. It
refuses, the checks in this order (*reference*): a boat other than a type VII or IX (the
data's roster type, `opensh_sim::supplies::boat_type`; 4833); within `TankerMinDays` = 14
calendar days of the last U-tanker supply (4832; the time is kept with the patrol's resupply
state and with the career, `Career::last_tanker`, `ResupplyState::carry_last_tanker`, so the
days run across patrols; older career saves: none); the heaviest fog (weather level 3,
`opensh_sim::attention::HEAVIEST_FOG_LEVEL`, of the weather as it is now,
`weather::fog_level_at`) or a wind above `TankerMaxWind` = 10 m/s rounded
to whole m/s (4831). A refusal is said at each Continue; the checks run again then, so a
clearing sky brings the supply. By the packs' rules (`[RESUPPLY] PackTanker=true`; `supplies::top_up`;
*reference*, the profile's keys): `TankerFuelShare` = 30 % of the tanks added, capped at full
(never lowered; no HP air or oxygen); the hull + `TankerHull` = 5 to 20 whole percent of its
hit points, drawn evenly, capped (`DamageState::restore_hit_points`: no equipment, flooding or
crew made good); 1 to `TankerMaxTorpedoes` = 4 torpedoes, drawn evenly, into the empty places
among the first four of the bow room's internal store only (`WeaponsState::restock_tanker`),
of the U-tanker's own torpedo type (the kind most loaded in its tubes) or, as with every set's
U-tanker classes, which carry no torpedo loadout, the boat's most common kind (logged); no
ammunition. The data's "Repairs and refuelling at U-Tanker finished. N Torpedoes loaded."
(4830). By stock's rule (any set without `PackTanker`; `supplies::tanker_refill`): fuel full,
the reserve back to the loadout (the same types), deck and flak ammunition; no repairs, no
crew, in any weather. Stock has no U-tankers, no supply ships and no foreign ports. Run: OAE,
the U-tanker UT-461 at 29.68 N 37.85 W on 1943-02-10 (two tubes fired first): "... 1
Torpedoes loaded." (`resupply-tanker-oae.jpg`).

**Docking at a port.** No data holds a docking distance or speed (searched: `data/Cfg`, the
naval base, U-tanker and supply-ship unit files; the naval base unit is a 1 × 1 m point that
sits on the flotilla's departure point in every set), so they are the estimates from play:
surfaced, at most 2 kn (`ResupplyRules::max_speed_kn`), inside the harbour (well within 3 km:
ours 1.5 km about the base point), for a minute (`DOCK_MINUTES`); a home port offers nothing
before the boat has been 5 km from where the patrol started. The prompt "Dock at: <name>"
(string 151; the end page in its career form, headline "U-Boat returning to base." 547)
offers Continue mission (575) and "Dock at: <name>" (string 151, on the layout's "Dock at"
button): "Dock at" ends the patrol at the port; Continue mission goes on with no refit
(`DockKind::docks`, `DockKind::refits`).

**The mid-patrol refit** (OpenSH's own extra `mid_patrol_refit`, off in Faithful, on in
OpenSH+; `simulation/fidelity.md`). With it a port, and a scripted supply unit lain beside
within about 300 m at 2 kn or less, refit the boat and the patrol goes on. Near a supply unit
at sea (2 km, ours) but not alongside, the crew says "We should move beside to supply boat!"
(4607). After the prompt (at a supply unit its line alone) come "We're docking, sir!" (4615) and
"Transferring supplies!" (4608), and the refit takes 30 minutes (`SUPPLY_MINUTES`, ours).
Moving off, diving or the enemy detecting the boat breaks it off: "Re-supply operation
interrupted!" (4610), nothing handed over, a new prompt once she lies beside again; else
"Re-supply operation completed!" (4611) and a full refit (`supplies::refit`: `replenish`,
every empty reserve place loaded, hull repaired) with the guns stocked as at a patrol's start
(`supplies::rearm_guns`). Two groups of lines stay unused, for want of a rule in any set's
data: "Re-supply operation on going!" (4609) would repeat a state the crew already announces
(4608 at the start, 4610/4611 at the end) with no cue for when; the harbour escort lines
(4612–4614) answer the "Escort to base" request (2913), which no set's layout gives a button
(the radio man's "Request" button, 2901, is hidden by the data in every set). Supply ships and
U-tankers cannot end a patrol through the dock prompt. Run (the extra on): GWX, Cadiz bay
1942-03-01: "Refit at Cadiz: 2 torpedoes loaded, fuel and air full, repairs done."
(`resupply-cadiz-gwx.jpg`).

Numbers (`tests/it/real_world.rs`, seed 1):

| | stock | OAE | GWX |
|-|-:|-:|-:|
| Land sites: defences + structures | 267 + 12 (121 groups) | 677 + 514 | 958 + 332 |
| Home bases / foreign ports / supply ships / U-tankers (1940–44) | 22 / 0 / 0 / 0 | 100 / 22 / 8 / 7 | 161 / 27 / 8 / 8 |
| Reports in 4 places × 4 days (single contacts; by boats; 1939, 1941, 1942, 1943) | 226 (181; 0) | 10 (2; 1) | 12 (8; 0) |
| Orders / largest pack | 0 / 0 (none in stock) | 7 / 1 | 1 / 0 |
| A U-tanker into an empty VIIC bow store (1942 fit, the `G7a` kind named) | 4 G7a in places 1–4 | same | same |

## Other boats attacking (`world::attacks`; the game's `WorldRun`)

AI boats sometimes join an attack. The rules are ours (`open-values.md`), but
for the packs' rule that the pack attacks at night.

**Away from the player** (abstract, at each report scan): a friendly boat of the layers meets
a hostile convoy when it sails in the convoy's own group (the packs' shadowers, *data*) or is
within the long contact range of it (`Contacts.cfg`, *data*); the boats of an open
intercept order's pack meet its convoy once headquarters has ordered the attack ("Pack has
assembled", in the dark without fog) and attack only while it is dark at the convoy.
A convoy is a group the data's sizes call one (`ContactSizes`). A boat meeting a convoy attacks with 50 % once per
12 h (one attack a night), at most 3 times a patrol, and sinks 1–2 of the convoy's merchants
(rolled from the seed, `Purpose::BoatAttack`); the tonnage is the unit cfg's `Displacement`.
No set radios these sinkings (the profile's `BoatKillReports=false`
for stock; no data line for the packs); with it on, the log gets "<boat>:
Convoy attacked in grid <grid>. N ships sunk, T tons." (ours). The ships sunk stay gone: a convoy that streams
into the bubble later comes without them (`BoatAttacks::strip`); ships the player sinks are
recorded the same way, so a group that leaves and comes back no longer brings them back; its
damaged ships come back with their damage, and those still in play as stragglers stay where
they are (`campaign/layers.md`, "Streaming").
`BoatAttacks::tally` is the patrol's table of the other boats' ships and tonnage. Groups in
the bubble are left to the simulation, which runs the ships nobody can perceive at a lower
detail: kinematically, and convoys as one group along their route
(`simulation/detail-levels.md`, "Detail levels").

**In the bubble** (the simulation): the AI U-boats on routes dive from escorts and
aircraft, shadow a convoy by day and close in at night (`simulation/ai.md`, "AI U-boats");
a shadowing boat's reports (`BoatsState::take_reports`, each streaming step) become radio
reports of its group in the boat's name (`WorldRun::boat_report`: the log, the reports
heard, and headquarters' order and pack as for any report). Every streaming step an AI
U-boat of the player's side
(not a U-tanker) fires one torpedo every 10 minutes at the nearest enemy merchant within 3 km,
from a loaded tube whose gyro can bear, aimed with lead for the target's course and speed, at
3 m (`opensh_sim::weapons::fire`; the sim has no AI torpedo attack of its own, so the game
aims). A tube's door starts shut: the shot waits for it to open (5 s) and counts as the
boat's shot from the order on; its torpedo is followed from its launch (the tick's
`TorpedoFired`), and a waiting shot the simulation drops is forgotten. Each AI torpedo is
followed every tick; one that ends within 120 m of a ship struck it:
that ship is the boat's kill when it sinks (radioed as "<boat>: <ship> sunk, T tons." only
with `BoatKillReports`) and is the player's only if the player also hit it (`opensh_sim::credit`; careers/flotilla-and-grids.md, "Kills"). The pack boats of an order whose attack is ordered and whose convoy is
in the bubble come into play 6 km from it, heading for it (`WorldRun::spawn_pack`, class from
the last report scan). The AI torpedoes running, the shots waiting for their door, the ships they
struck and each boat's last shot are saved with the world (`saves.md`, "Patrol saves"), so a hit or a
sinking after a load is still the boat's kill, never the player's.

The requests reach the interface through the data's own buttons (`game/hud.md`, "Requests
from the radio room"; `careers/requests-at-sea.md`, "Requests and outcomes at sea"): the radio man's report
menu sends contact (2906) and patrol (2908) reports in every set; its 2905 button reads
"Report contacts" in stock (the nearest contact heard) and "Abandon" in the packs; GWX's `&Request_New_grid` and both packs' fixed Shift+M (the profile's `[KEYS]
Fixed`) ask for a new grid; the dock prompt ends a patrol at a port. The requests 2910–2913
(air reconnaissance, air strike, supply, escort to base) have no item in any set and OpenSH
adds none. The other boats' kills stay in the world; they are not on the aces list (the 15 are the data's aces).
