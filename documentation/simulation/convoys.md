# Convoys

## Convoys

Module `convoy` (`src/crates/opensh-sim/src/convoy.rs` state and forming; `convoy/drive.rs`
each tick's driving in steps: the route, the guide's wheel and advance, each member's station
course; `convoy/reactions.rs` the hits counted, the lead passing on, members too far from
the leader, and OpenSH's emergency turns and scatter), state `state.convoy`. Every
mission or campaign group whose members follow the command unit (members without their
own waypoints, ships only, at least two) is formed by the mission loader
(`convoy::form(state, ids, leader, date)`): each member's station is its start offset
from the command unit in that unit's heading frame (metres to starboard and ahead). The
campaign lays the stations out from the data (`ColumnsNo`, `Spacing`; `documentation/
campaign/layers.md`, "Formation"). Stations are never laid out again: a convoy keeps its
layer's spacing for good (OAE's tuning file sets a spacing for
rearranging a convoy, 1000 m for a fixed 500 m; OpenSH has no such rearrangement, so the
key has nothing to act on). Constants `ConvoyConfig` (all *guesses* unless marked).

| Step | Rule |
|------|------|
| Guide | A point that runs the command unit's route (waypoints, speeds, jumps rolled as the helmsman's, end) at the speed of advance: the leg speed, at most the slowest ship's flank speed at forming − 1 kt *(historical: convoys made good less than nominal)*, slowed while the merchants lag (× (1 − mean lag / 3 km), ≥ 0.3; a member keeping station by the group's throttle law rides behind her station by the throttle the speed needs ÷ 0.01 per metre, about 60–80 m, which counts as no lag, *ours*, `convoy::drive::advance_guide`); in GWX's wind, cut as its ships' own orders (the smallest of their cuts, for a speed of advance of 1.5–40 m/s; `convoy::drive::storm_limit`, `simulation/sea.md` "Heavy weather"); no sea slows it otherwise. |
| Course changes | The formation axis wheels to the next leg at the rate that leaves the outermost merchant ≤ 1.5 kt extra speed. |
| Zig-zag | Convoys of 12 kt or more *(historical: useless below about 12 kt, [ASW])* zig-zag together: ±25° legs of 10 min with 5 min on the base course between *(guess)*; the formation keeps its axis and the guide moves along the leg (speed of advance × cos of the leg). The plan's clock starts at the formation's time under way (`convoy::set_under_way`: a campaign group's age when it comes into play, saved), so the phase follows from when it set out. |
| Station keeping | Every member steers the guide's velocity + its station error / 180 s (≤ 2 kt; escorts 4 kt); farther than 2.5 km (`rejoin_distance`; escorts farther than 1 km, `weave_distance`) it runs straight for the station's lead point at full speed (Hard escorts 95 %, Faithful screen escorts by the Screen row below; under Hard an escort back from a hunt runs to its station instead of creeping up on it at the 4 kt correction, *our choice*; it used to take 23 min to close 2.4 km behind the academy's convoy, now 8 min, test `real_academy_hunt_runs_listens_and_rejoins`). Speeds are planned with what the ship can make now (flank × her damage's `DamageState::speed_factor`: her screws' engine rooms and her flooding) and ordered as a share of the undamaged flank speed, as the engines take them (a ship at 0.6 makes 0.6 × the speed ordered). Inside the rejoin distance a merchant's throttle is the group's law (the station reading a *guess*, `convoy::station_throttle`): one unit per m/s of her speed below the convoy's plus 0.01 per metre her station lies ahead along the convoy's path, held to 0..1 (her steering keeps its own correction); escorts keep the order's law. Inside the rejoin distance a merchant faster than the convoy always closes, so an escort regains its station in a time bounded by its speed over the convoy's (test `stress_convoy_escort_regains_its_station_from_the_rejoin_boundary`: from 2.5 km ± 50 m astern or ahead, whole or flooded to 0.6 and 0.5 of flank, back within 300 m in 9-70 min at 7 kt; flooded by the share 0.2 and 0.25 that cuts the throttle to 0.6 and 0.5; escorts run in from 1 km at 95 % of what they can make, never slower than the 4 kt correction would close). |
| Screen | Escorts (members with launchers or a sonar) keep station by the escort doctrine's screen row (`asw::doctrine::Screen`; `convoy::drive::screen_steer`). Faithful (the default): each steers for a point ahead of her station by the formation's run in 200 s, at most 300 m *(reference)*; farther than 300 m from her station she runs for it at full speed, nearer at the formation's speed plus 0.01 of her top speed per metre her station lies ahead of her (the station law's place gain), held to 0..top *(reference)*; with the formation at rest (slower than 0.5 m/s, `SCREEN_REST_SPEED`, *ours*) she closes at no less than that 0.01 of her top speed per metre to her station, whichever side it lies, until within 25 m of it (`SCREEN_HOLD`, half the on-station distance, *ours*), so a stopped formation's escort abeam of her station does not wait there (test `at_rest_an_escort_off_her_station_closes_on_it`). Within 50 m of her station she now and then sweeps out: a seeded clock per escort with a mean of 20 minutes (a chance of 1/1200 per second, `sweep_breaks`, *reference*) sends her to a point 800 m × 0.8–1.2 *(reference)* from her station, along the way out from the formation's centre (the mean of its stations) plus 0.5 × its course (the tunable `convoy.sweep_ahead_share`, *guess*; mostly out, partly ahead), at the formation's speed + 2.575 m/s (about 5 kt, at most her top speed) *(reference)*; within 300 m of the point *(reference)*, or after 900 s whatever the distance (`SWEEP_LIMIT`, *ours*, so a slowed escort never chases it for ever), she goes back to her station. The formation's leader never sweeps. A sweeping escort is left out of the formation's pace. Hard: escorts within 1 km of their station (`weave_distance`, *guess*; farther off they steer straight for it) weave about their station course: legs of 210 s *(historical: 15-17 changes in a ~57 min plan, [ASW])* at ±θ with cos θ = wanted speed / weave speed; weave speed = wanted + 2 kt, at least 12 kt *(historical [ASW])*, at most 90 % of flank, legs never wider than 60°. In both, each escort's sonar looks at every detection round, on station or sweeping (`sensors-periscopes-acoustic.md`, Sonar); she pings only once she has a contact of the boat ("Pings" there); the screen's ASDIC mattered *(historical [CWA])*. A hunting escort is the escort AI's (`asw`), with its own speeds and no tie to the convoy's speed or its station while it hunts; back on patrol it rejoins at speed; a hunt ends her sweep. The sweeps under way are saved with the convoys (a save without them loads with none). |
| Stragglers | A merchant more than 1.5 km behind its station that has not won back a tenth of it in 10 min leaves: `ConvoyStraggler { convoy, unit }`, its helmsman takes the rest of the route shifted by its station. |
| Torpedo dodge | A member whose lookouts see a torpedo heading for her turns hard away at full speed until it has passed or stopped, merchant or escort, on station or hunting (`ai.md`, Torpedo evasion; *reference*): while she does the convoy's (or the escort AI's) helm orders for her are held back (`ai::dodge_orders`), and when the dodge ends the course and speed they want are given back and the convoy orders her anew. She keeps her station meanwhile and closes on it afterwards. |
| Leaving | Any member's first damage (a `Damaged` event, after the damage each tick: `convoy::leave_damaged`; damage is real damage, the meaning the escort AI and the lead share: water in her, a wrecked rudder, screw or engine room, `DamageState::ship_damaged`, or hit points lost; a hit her armour stopped is none), and any member keeping station more than 25 km from the leader (`LEAVE_DISTANCE`, checked once a second; not while the leader hunts, and an escort the escort AI steers is judged once back on patrol, *ours*: she hunts until satisfied and then returns), takes her out of the formation for good (`convoy::leave`, *reference*): she drops her station and sails on alone as a straggler (the event `ConvoyStraggler`, her helmsman on the rest of the route shifted by her station at the convoy's leg speed). An escort that leaves by distance keeps her own hunts (`asw`); one that leaves damaged gives them up (`escorts/contacts-and-crews.md`, Out of the fight); back on patrol her helmsman has her. |
| Leader | The ship the convoy formed on leads it (`convoy.leader(convoy)`, the escort AI's group leader). When she is sunk, damaged (`DamageState::ship_damaged`) or leaves, the lead passes to the first live undamaged member on station that is no merchant, else the first such merchant (`pass_lead`, `next_leader`, *ours*: a warship leads while one is left, and the lead never goes to a ship outside the formation); with none the lead stays. The escort AI's group leader follows the same rule (`ConvoyState::acting_leader`). The guide runs the route on its own, so the formation sails on whatever becomes of its leader: nothing scatters, stops or circles. |
| Emergency turn | OpenSH's own, with the `convoy_emergency_turns` switch (an extra, off in Faithful; `fidelity.md`): a torpedo hit on a member turns the convoy together 45° away from the side hit (starboard half → port) for 30 min: `ConvoyEmergencyTurn { convoy, offset }`; further hits extend it. Without it a convoy holds its course after a hit; the hit is counted either way (`ConvoyView::hits`, the convoy's alarm window). |
| Scatter | OpenSH's own, with the `convoy_scatter` switch (an extra, off in Faithful): a hostile surface warship held by a member within 15 km *(historical: HX 84 1940, PQ 17 1942 scattered from surface raiders)*, or no escort left and 3 hits within an hour: `ConvoyScattered { convoy }`; merchants fan out −80..+80° about the base course by column at flank speed, escorts follow the route. Without it a convoy never scatters. |

API: `convoy.steers(id)`, `convoy_of(id)`, `member_state(id)` (`OnStation`, `Straggling`,
`Scattered`, `Lost`), `station_position(id)`, `members(convoy)`, `leader(convoy)`,
`convoy::leave(state, id, events)`, `views()`/`view(convoy)` →
`ConvoyView { position, course, heading, speed, reaction (Steady / EmergencyTurn /
Scattered), zigzag, on_station (merchants, escorts), stragglers, hits }`.

A formation whose members are all released (streamed out, sunk and at rest) is freed once
a simulated second (`SimState::release_spent`): its members, route, zig-zag and hits go and
`convoy_of` gives `None` for its former members; the id stays, its view shows nobody on
station (`simulation/performance.md`, "Long patrols").

Tests `tests/it/convoy.rs`: a 9-ship convoy in 3 columns (900 m, rows 450 m) at 8 kt with 4
escorts wheels 90° to the east over 2.5 h without a collision, worst merchant station
error 184 m (escorts near their stations, sweeps out included, < 1.5 km); a 13 kt convoy zig-zags ±25°; with
`convoy_emergency_turns` a hit on the starboard column turns the convoy to about 315° and
back after 30 min, and in Faithful the convoy holds its course north after the same hit; a
merchant whose speed falls to 4 kt straggles; a surface raider at 9 km leaves a Faithful
convoy in formation and with `convoy_scatter` scatters it (headings fan over more than
100°); a member and a hunting escort each dodge a `T_I` family torpedo fired from 1 km
(rudder hard over to one side and full speed ordered on every tick of the dodge, the course
ordered again once it has passed or stopped; `a_convoy_member_dodges_a_torpedo_she_sees`,
`a_hunting_escort_dodges_a_torpedo_she_sees`), a `T_II` is never dodged; a member's first
damage takes her out of the formation and a damaged leader hands the lead to the escort
(`a_member_leaves_the_formation_at_her_first_damage`); a member 26 km from the leader leaves,
one 20 km off stays; the leading escort breaks off to hunt and is sunk, the lead passes to
the other escort and the convoy sails on in formation, on its route and speed, without a
collision or a scatter (`the_convoy_sails_on_when_its_leading_escort_is_sunk`); a 1940 screen escort finds a boat ahead, hunts it, gives up when the
boat goes deep and silent and is back on station; a 1943 escort calls a partner; a
hedgehog salvo on a boat 30 m deep explodes only on its hull (2 of 24); star shells at night;
the Faithful screen sits on station and sweeps out (7 sweeps of two escorts in 90 min, points
646-936 m out, no collision; Hard escorts never sweep); a screen escort with only a sonar
gains a boat at periscope depth creeping by at 3 kt 600 m off before any ping. Unit tests
(`convoy::drive`): the sweep clock's mean over 400 escorts, the station steering and speed
trim, a sweep's point, speed and end; (`convoy`) the lead passing to a warship on station
first.
`stress_convoy_40_ships` (`--ignored`, release): 32 merchants + 8 escorts, 1 h: 235 µs per
tick (≈ 210 × real time) for the whole simulation, all on station, no collision.

Real data (`opensh-campaign/tests/it/real_convoy.rs`, group `real_convoy`, `--ignored`,
release, `OPENSH_CONVOY_SEEDS`, default 6): the largest North Atlantic campaign convoy of
September 1940 (21 merchants, 4 escorts, 7 kt) and of May 1943 (21 + 7, 8.5 kt) with
their dated fits, crew rating 3, against a Type VIIC waiting at periscope depth 5-9 km
ahead and 0.6-2.4 km off the track; it fires a four-torpedo fan inside 1200 m, then goes
to 120 m, silent, abeam; 3 h. Four seeds each: 1940 detected 25 %, attacked 0 %, sunk 0 %,
escaped 100 %, 2.5 hits per run; 1943 detected 50 %, attacked 25 %, sunk 25 %, escaped
75 %, 2.0 hits. No escort is left more than 40 km off its station. History: in 1940 boats
attacking convoys were rarely caught (few escorts, no radar, short hunts); by spring 1943
escorts held contacts for hours and losses per attack rose sharply ([BOA]). The model
shows the direction; the escape rate against a deep, silent boat is high in both years
because the stock sonar rarely regains a 120 m boat after it goes quiet.
