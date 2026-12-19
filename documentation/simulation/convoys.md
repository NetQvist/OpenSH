# Convoys

## Convoys

Module `convoy` (`src/crates/opensh-sim/src/convoy.rs` state and forming; `convoy/drive.rs`
each tick's driving in steps: the route, the guide's wheel and advance, each member's station
course; `convoy/reactions.rs` emergency turns and scatter), state `state.convoy`. Every
mission or campaign group whose members follow the command unit (members without their
own waypoints, ships only, at least two) is formed by the mission loader
(`convoy::form(state, ids, leader, date)`): each member's station is its start offset
from the command unit in that unit's heading frame (metres to starboard and ahead). The
campaign lays the stations out from the data (`ColumnsNo`, `Spacing`; `documentation/
campaign/layers.md`, "Formation"). Stations are never laid out again: a convoy keeps its
layer's spacing for good (OAE's tuning file sets the spacing the original uses when it
rearranges a convoy, 1000 m for its fixed 500 m; OpenSH has no such rearrangement, so the
key has nothing to act on). Constants `ConvoyConfig` (all *guesses* unless marked).

| Step | Rule |
|------|------|
| Guide | A point that runs the command unit's route (waypoints, speeds, jumps rolled as the helmsman's, end) at the speed of advance: the leg speed, at most the slowest ship's flank speed at forming − 1 kt *(historical: convoys made good less than nominal)*, slowed while the merchants lag (× (1 − mean lag / 3 km), ≥ 0.3; a member keeping station by the group's throttle law rides behind her station by the throttle the speed needs ÷ 0.01 per metre, about 60–80 m, which counts as no lag, *ours*, `convoy::drive::advance_guide`); in GWX's wind, cut as its ships' own orders (the smallest of their cuts, for a speed of advance of 1.5–40 m/s; `convoy::drive::storm_limit`, `simulation/sea.md` "Heavy weather"); no sea slows it otherwise. |
| Course changes | The formation axis wheels to the next leg at the rate that leaves the outermost merchant ≤ 1.5 kt extra speed. |
| Zig-zag | Convoys of 12 kt or more *(historical: useless below about 12 kt, [ASW])* zig-zag together: ±25° legs of 10 min with 5 min on the base course between *(guess)*; the formation keeps its axis and the guide moves along the leg (speed of advance × cos of the leg). The plan's clock starts at the formation's time under way (`convoy::set_under_way`: a campaign group's age when it comes into play, saved), so the phase follows from when it set out. |
| Station keeping | Every member steers the guide's velocity + its station error / 180 s (≤ 2 kt; escorts 4 kt); farther than 2.5 km (`rejoin_distance`; escorts farther than 1 km, `weave_distance`) it runs straight for the station's lead point at full speed (escorts 95 %: an escort back from a hunt runs to its station instead of creeping up on it at the 4 kt correction, *our choice*; it used to take 23 min to close 2.4 km behind the academy's convoy, now 8 min, test `real_academy_hunt_runs_listens_and_rejoins`). Speeds are planned with what the ship can make now (flank × the flooding's `DamageState::speed_factor`) and ordered as a share of the undamaged flank speed, as the engines take them (a ship at 0.6 makes 0.6 × the speed ordered). Inside the rejoin distance a merchant's throttle is the group's law (twoteam/answers_round9_boat.md confB B 1.13 (A; A? for the station reading), `convoy::station_throttle`): one unit per m/s of her speed below the convoy's plus 0.01 per metre her station lies ahead along the convoy's path, held to 0..1 (her steering keeps its own correction); escorts keep the order's law. Inside the rejoin distance a merchant faster than the convoy always closes, so an escort regains its station in a time bounded by its speed over the convoy's (test `escort_regains_its_station_from_the_rejoin_boundary`: from 2.5 km ± 50 m astern or ahead, whole or flooded to 0.6 and 0.5 of flank, back within 300 m in 9-70 min at 7 kt; flooded by the share 0.2 and 0.25 that cuts the throttle to 0.6 and 0.5, twoteam/behaviour_spec_two_team.md 1.13 (A), round 9; escorts run in from 1 km at 95 % of what they can make, never slower than the 4 kt correction would close). |
| Screen | Escorts (members with launchers or a sonar) within 1 km of their station (`weave_distance`, *guess*; farther off they steer straight for it) weave about their station course: legs of 210 s *(historical: 15-17 changes in a ~57 min plan, [ASW])* at ±θ with cos θ = wanted speed / weave speed; weave speed = wanted + 2 kt, at least 12 kt *(historical [ASW])*, at most 90 % of flank, legs never wider than 60°. Their sonar sweeps on station once the convoy is alerted (an escort hunting, a torpedo hit within the lost-contact time; *our choice*, observed: escorts do not ping the boat at a mission's start; `escorts.md`, "Screen alert"); the screen's ASDIC mattered *(historical [CWA])*. A hunting escort is the escort AI's (`asw`), with its own speeds and no tie to the convoy's speed or its station while it hunts; back on patrol it rejoins at speed. |
| Stragglers | A merchant more than 1.5 km behind its station that has not won back a tenth of it in 10 min leaves: `ConvoyStraggler { convoy, unit }`, its helmsman takes the rest of the route shifted by its station. |
| Emergency turn | A torpedo hit on a member turns the convoy together 45° away from the side hit (starboard half → port) for 30 min: `ConvoyEmergencyTurn { convoy, offset }`; further hits extend it. |
| Scatter | A hostile surface warship held by a member within 15 km *(historical: HX 84 1940, PQ 17 1942 scattered from surface raiders)*, or no escort left and 3 hits within an hour: `ConvoyScattered { convoy }`; merchants fan out −80..+80° about the base course by column at flank speed, escorts follow the route. |

API: `convoy.steers(id)`, `convoy_of(id)`, `member_state(id)` (`OnStation`, `Straggling`,
`Scattered`, `Lost`), `station_position(id)`, `members(convoy)`, `views()`/`view(convoy)` →
`ConvoyView { position, course, heading, speed, reaction (Steady / EmergencyTurn /
Scattered), zigzag, on_station (merchants, escorts), stragglers, hits }`.

A formation whose members are all released (streamed out, sunk and at rest) is freed once
a simulated second (`SimState::release_spent`): its members, route, zig-zag and hits go and
`convoy_of` gives `None` for its former members; the id stays, its view shows nobody on
station (`simulation/performance.md`, "Long patrols").

Tests `tests/it/convoy.rs`: a 9-ship convoy in 3 columns (900 m, rows 450 m) at 8 kt with 4
escorts wheels 90° to the east over 2.5 h without a collision, worst merchant station
error 184 m (escorts within their weave, < 500 m); a 13 kt convoy zig-zags ±25°; a hit on
the starboard column turns the convoy to about 315° and back after 30 min; a merchant whose
speed falls to 4 kt straggles; a surface raider at 9 km scatters the convoy (headings fan
over more than 100°); a 1940 screen escort finds a boat ahead, hunts it, gives up when the
boat goes deep and silent and is back on station; a 1943 escort calls a partner; a
hedgehog salvo on a boat 30 m deep explodes only on its hull (2 of 24); star shells at night.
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
