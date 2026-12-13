# Campaign: the living world

## The living world (`world`; the game's `opensh::campaign::world`)

What happens around a patrol besides the traffic: aircraft, shore defences, other boats' and
headquarters' contact reports, orders to intercept, and resupply. The observed account of
the original (`notes/observed/career/campaign-world.md`) sets the frame; the data gives
the places, units and texts; the numbers marked *guess* are in `open-values.md`.

| Item | API |
|------|-----|
| Texts | `world::WorldTexts::load(vfs, lang)`: the menu string table's lines for reports, orders, packs and docking (`world::text_ids`; a line missing in a set falls back to ours). `fill(text, args)` fills its `%s`/`%d`/`%1.0f`. |
| Reports | `world::reports::ContactReports::new(seed)`, `update(&campaign, t, boat, player_side) -> ReportScan { reports, friends }`. |
| Orders | `world::orders::WorldOrders::new(seed)`, `on_report(&report, boat, &friends, &texts)`, `update(t, boat, group_at, &texts)` → `OrderEvent`s; `objectives()` for the patrol's objective list. |
| Resupply | `world::resupply::supply_points(&groups, side, origin)`, `ResupplyState` (`beside`, `tanker_check`, `take_tanker`, `take_port`), `ResupplyRules`, `dock_prompt`. |
| Land | `world::land::site_specs(&group, origin)` → `opensh_sim::land::LandSiteSpec`s with the layer's heading (`simulation/land-defences.md`, "Land defences"). |
| Other boats | `world::attacks::BoatAttacks::new(seed)`, `scan(&groups, t, &friends, &pack, in_bubble, side, tonnage) -> Vec<BoatAttack>`, `strip(&group)`, `mark_gone`, `record`, `tally()`; `pack_at(&orders, t)`. |
| Game | `opensh::campaign::world::WorldRun` (one per patrol, saved under `[game campaign] world.*`): `update` every streaming step (air sessions, reports, the other boats' attacks, docking), `update_orders`, `land_entered` / `group_left`, `track_torpedoes` every tick, `ship_sunk`, `spawn_pack`, `player_report`, `port`; its messages go to the message log and the patrol's radio log, its open orders to the objectives. |

**Air traffic.** The air sessions of "Air patrols" now run in a patrol: each `AirLaunch`
is spawned with `mission::spawn_group`; an aircraft is dropped when it is beyond
`LEAVE_FACTOR` × the streaming radius *and* flying away (it starts at its base, often
600–1200 km off). The layers' own air groups stream like sea groups. Run: GWX, 46 N 8 W,
1943-06-01 06:00, a stopped surfaced Type VIIC: patrols from 595 km (Wellington),
916 km (Mosquito) and 1217 km (Liberator) launched in the first hours; the Wellington found
and attacked the boat after 2.6 h (`tools/local/game/world/air-gwx-biscay.jpg`, local).
Carriers in the bubble are air bases too (`campaign/air-patrols.md`, "Carriers"): each
streaming step `WorldRun` lists the afloat ships whose class has squadrons
(`AirCover::is_carrier`), the sessions roll for them as for the land bases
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

**Orders and wolfpacks** (observed; texts *data*; rules ours). A convoy or task force
report within 500 km (`INTERCEPT_RANGE_M`, *guess*) when no order is open gives an order
"Intercept the convoy reported in grid ...". It stands as long as the reported contact:
`Decay Time For Important Radio Contacts` (*data*: stock 48 h, OAE and GWX 8 h), counted
again from each new report of the group (our reading). It is done within the long contact
range of the group (*data*: stock 20 km, packs 16 km) and failed when it lapses or the
group is gone. The
pack: friendly boats within 400 km (`JOIN_RANGE_M`) of the convoy join, each arriving at
12 kn (`PACK_SPEED_KN`); no pack gives the data's "attack alone" line (strings 4863–4889 in
the packs: first report, homing signals, pack assembled, pack failed; picked by the seed).
"Pack has assembled" comes when the last boat arrives; the boats then attack ("Other boats
attacking"). The player's own contact report (`PatrolRequest::ContactReport`, the radio room's
"Send contact report", 2906): the group in play nearest the boat within the long contact
range is reported as the boat's sighting ("Report sent!", 4811; nothing in reach: "Could not
send report!", 4812) and goes through the same order and pack rules. Run: OAE,
56 N 29 W, 1942-09-15 12:00: after 1 h "Type VIIC/41#35: Radio Report Received! Convoy (29
ships), grid AK6213 ...", the order, "Good work! Maintain contact. Homing signals every
hour. (Type VIIC/41#35, Type VIIC/41#43)", 4 min later "Pack has assembled ..."
(`wolfpack-oae.jpg`).

**Resupply** (observed + *data*). Supply points: naval bases (`Type` 407) of the player's
side in the land layer, the player's own country's (`Base`) or another's
(`ForeignPort`: the allies' ports and the packs' Spanish secret ports, Cadiz in OAE and
GWX, Las Palmas in GWX); the packs' scripted `NavalBase` "U-<ship> Supply Ship" units
(`SupplyShip`); and U-tankers, submarine units of classes `SSTypeXIV` or `Resupply Uboat`
of the player's side (`Tanker`). The data holds no docking distance or speed (searched:
`data/Cfg`, the naval base, U-tanker and supply-ship unit files), so those are guesses.
The boat docks when surfaced, at most 3 kn
(`max_speed_kn`, *guess*) and within 3 km of a port, 1 km of a supply ship or 500 m of a
U-tanker (*guesses*) for a minute (`DOCK_MINUTES`); the prompt "Dock at: <name>" (string 151)
then offers Continue mission / Return to base (575 / 576). The refit is given at once; the
patrol continues unless, while still docked at a home base or a foreign port
(`DockKind::ends_patrol`, the land layer's naval bases of the player's side: `Base`,
`ForeignPort`; `WorldRun::port`, the board's `port`), the interface posts
`PatrolRequest::EndAtPort`: the patrol then ends there as at home (the record names the port;
the career's base rules give the next orders from the flotilla's base, "Careers"). Supply
ships and U-tankers cannot end a patrol ("refit and continue, or end it there" is
said of ports). A port or supply ship: a full refit (`supplies::refit`: `replenish`, every
empty reserve place loaded, hull repaired). A U-tanker (`supplies::top_up`): 1–4 torpedoes
(rolled) into the empty reserve places, a quarter of the hull damage repaired (*guess*:
"some hull repair"), fuel up to 30 % (never lowered; no HP air or oxygen), refused when the wind is above the boat's deck-work limit (*data*:
`StormConditions`, as for manning the guns; 10 m/s, *guess*, only for a boat without one;
4831), within 14 days of the last U-tanker supply (4832), or for Type II and XXI boats (4833); the data's
"Repairs and refuelling at U-Tanker finished. N Torpedoes loaded." (4830). Stock has no
U-tankers, no supply ships and no foreign ports. Runs: OAE, the U-tanker UT-461 at 29.68 N
37.85 W on 1943-02-10 (two tubes fired first): "Dock at: UT-461 ... 1 Torpedoes loaded."
(`resupply-tanker-oae.jpg`); GWX, Cadiz bay 1942-03-01: "Refit at Cadiz: 2 torpedoes
loaded, fuel and air full, repairs done." (`resupply-cadiz-gwx.jpg`).

Numbers (`tests/it/real_world.rs`, seed 1):

| | stock | OAE | GWX |
|-|-:|-:|-:|
| Land sites: defences + structures | 267 + 12 (121 groups) | 677 + 514 | 958 + 332 |
| Home bases / foreign ports / supply ships / U-tankers (1940–44) | 22 / 0 / 0 / 0 | 100 / 22 / 8 / 7 | 161 / 27 / 8 / 8 |
| Reports in 3 places × 4 days (by boats) | 36 (0) | 8 (1) | 3 (0) |
| Orders / largest pack | 1 / 0 | 7 / 1 | 1 / 0 |

## Other boats attacking (`world::attacks`; the game's `WorldRun`)

Observed: "AI boats sometimes join an attack". The rules are ours (`open-values.md`).

**Away from the player** (abstract, at each report scan): a friendly boat of the layers meets
a hostile convoy when it sails in the convoy's own group (the packs' shadowers, *data*) or is
within the long contact range of it (`Contacts.cfg`, *data*); the arrived boats of an open
intercept order's pack meet its convoy. A boat meeting a convoy attacks with 50 % once per
12 h (one attack a night), at most 3 times a patrol, and sinks 1–2 of the convoy's merchants
(rolled from the seed, `Purpose::BoatAttack`). The radio log gets "<boat>: Convoy attacked in
grid <grid>. N ships sunk, T tons." (ours: the data has no line for another boat's success);
the tonnage is the unit cfg's `Displacement`. The ships sunk stay gone: a convoy that streams
into the bubble later comes without them (`BoatAttacks::strip`); ships the player sinks are
recorded the same way, so a group that leaves and comes back no longer brings them back.
`BoatAttacks::tally` is the patrol's table of the other boats' ships and tonnage. Groups in
the bubble are left to the simulation.

**In the bubble** (the simulation): the AI U-boats on routes dive from escorts and
aircraft, shadow a convoy by day and close in at night (`simulation/ai.md`, "AI U-boats");
a shadowing boat's reports (`BoatsState::take_reports`, each streaming step) become radio
reports of its group in the boat's name (`WorldRun::boat_report`: the log, the reports
heard, and headquarters' order and pack as for any report). Every streaming step an AI
U-boat of the player's side
(not a U-tanker) fires one torpedo every 10 minutes at the nearest enemy merchant within 3 km,
from a loaded tube whose gyro can bear, aimed with lead for the target's course and speed, at
3 m (`opensh_sim::weapons::fire`; the sim has no AI torpedo attack of its own, so the game
aims). Each AI torpedo is followed every tick; one that ends within 120 m of a ship struck it:
that ship is the boat's kill when it sinks ("<boat>: <ship> sunk, T tons.") and is never
counted for the player (`CareerRun::not_ours`). Arrived pack boats of an order whose convoy is
in the bubble come into play 6 km from it, heading for it (`WorldRun::spawn_pack`, class from
the last report scan). The AI torpedoes running and the ships they struck are not saved.

Not modelled yet: the interface's buttons for the requests (the board takes them:
`careers.md`, "Requests and outcomes at sea"); the other boats' tonnage on the aces list.
