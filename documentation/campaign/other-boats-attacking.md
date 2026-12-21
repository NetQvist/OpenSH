# Campaign: other boats attacking

Part of the living world ([`living-world.md`](living-world.md)).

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
