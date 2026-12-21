# AI

## AI

Module `ai` (`src/crates/opensh-sim/src/ai.rs`). A helmsman per AI unit (`AiState::set_route`)
steers through the normal `Order` path (`Course`, `Telegraph`, `Depth`), emitting an order only
when it changes (course by more than 0.1°). Runs first in the tick, units in id order; skips
the player and dead units.

| Item | Rule |
|------|------|
| Course | Compass bearing to the next waypoint (+ zig-zag offset). |
| Speed | The leg speed (route's initial speed, then each reached waypoint's speed) as an exact `Command::Speed` (physics shows the nearest telegraph step); 0 below 0.05 m/s. Re-ordered only when it changes. `ai::telegraph_for_speed` remains as a helper. |
| Arrival | Within `arrival_radius` (default 250 m), or abaft the beam within 4 × that (so a unit with a wide turning circle does not orbit it). |
| Coast | While the collision avoidance has her follow a coast (`AvoidState::coasting`, "Collision avoidance", coast routing) she gives up the waypoint she steers for and takes the next one (its speed holds from there, its jump is rolled; no arrival is counted) when it lies within 3 km of her (`avoid.coast_probe`, *ours*: one farther off may lie past another stretch of coast, and only the time below covers it) in water too shallow for her (`avoid::too_shallow`: the shoal rule's keel + 1 m) or when she has come no nearer it, by the route's arrival radius, for 20 minutes (`ai::COAST_PROGRESS_TIME`, tunable `ai.coast_progress_time` *(guess)*) since her last progress or since she began to follow the coast, whichever is later. A leg that orders no way, a dodge or a run, a tick she reaches a waypoint, and a helmsman another AI has suspended keep no record. A last waypoint given up ends a `Hold` route stopped on her present heading (End). So a waypoint behind a headland is reached round it, one on land or past a closed bay is given up. Saved with the helmsman. Tests `ai/tests.rs` `coast_rule_*`, `a_given_up_last_waypoint_*`, `a_held_route_whose_last_waypoint_is_on_land_ends_stopped`, `a_waypoint_reached_is_not_given_up_*`; `tests/it/avoid.rs` `coast_*`. |
| Jumps | A waypoint's `Jump { to, probability }` is taken when a roll < probability; the roll is SplitMix64 of seed, tick, unit and waypoint index (no RNG state). |
| End | `Hold` (default: keep course and speed; when the coast rule gave the last waypoint up, stop on her present heading instead, *ours*: she has come to the shore that holds her destination, and the course she held leads into the land), `Stop` (telegraph stop), `Loop` (back to waypoint 0). No waypoints = hold the spawn heading at the initial speed. |
| Zig-zag | `Route::zigzag`: legs of (course offset, seconds) cycled from the route's first tick; `ZigZag::standard()` is ±30° for 4 minutes each; `ZigZag::evasive()` ±30° for 2 minutes each or, for a hull that turns slowly, 4 × the time her own hard-over turn at top speed takes to swing the 60° from leg to leg, whichever is longer (`ZIG_SWING_SHARE`, *ours*: in the swing she loses about half her way and rate, and runs straight the rest of the leg to gather way; a slow merchant's legs come to about 5 minutes), an alerted merchant's run (below) *(guess: the data has no zig-zag, evasion or merchant crew values; the `.cfg` files of stock, OAE and GWX were searched)*. |
| Alarm | `ai::alarm`, after `damage` each tick: a live AI ship is alerted (`AiState::alerted`, `alerted_since`, `alert`) by rounds fired at it, a shell hit on it, any damage to it, or an explosion within 2000 m *(guesses)*; a torpedo launch alone alerts nobody (the 5000 m launch alarm, a guess, is gone). An armed merchant (a surface gun) is also alerted when it holds a surfaced hostile boat in sight within its guns' reach (`guns::surface_reach`: the longest surface mount's range, capped at `[AI Cannons] Max fire range`); an unarmed one only by the attacks above. An alerted merchant's helmsman orders flank speed; alerted merchants may open fire ("Guns"). Each attack also records where its threat was (`AiState::threat`: the unit that fired, an explosion unless it is the ship's own hit within 0.75 L), updated by a hostile boat the ship holds in sight. Merchant flight is OpenSH's own, with the `merchant_flight` switch (an extra, off in Faithful; `fidelity.md`): an alerted *unarmed* merchant on a helmsman's route (not a convoy member: the convoy steers those) then runs: it steers straight away from the threat to 10 km (`ai::FLEE_RANGE` *(guess)*), then its route's course, always on `ZigZag::evasive` legs (phase 37 s × unit index). Without it (Faithful) an alerted merchant keeps her route's course, at flank speed; armed merchants keep their course and fight in either. A damaged ship also leaves her formation (`convoys.md`, Leaving). Unarmed merchants are not alerted by the sight of a surfaced boat ("Ramming"). A stopped armed C2 that opens fire makes 6.9 kn 60 s later on stock, 6.7 kn on the packs, its heading unchanged (the steam plants' static thrust ratio is tuned to it, "Physics"). Tests `tests/it/shelling.rs`, `real_shelling`. |
| Torpedo evasion | Every AI ship whose lookouts see a torpedo heading for her hull dodges it (*reference*): convoy members and hunting escorts too, whatever their group's orders (any live AI ship or a boat on a helmsman's route that a helmsman, the convoy or the escort AI steers; not one docked, out of the fight or under the AI U-boats' tactics, not a ship listing more than half her deck edge's angle, `DODGE_LIST_SHARE` and `DamageState::list_share`, *ours*: the hard-over turn's outward heel could capsize her, and not while collision avoidance steers her clear of a hull or a barrier or stops or backs her off the floor, `AvoidState::steering_clear`; a ship only rounding the land under way dodges). Seeing it is `weapons::wake` (`threat`: only within 10–600 m, less often at night (the sky's own sunlight, `daylight::night_light`) and in a sea, 2.5 times as often on a ship already holding contacts (`ALERT_TIME` 0.4 of the time), only the `T_I` family, any drive; `weapons/pistols-and-sightings.md`). She puts the rudder hard over away from the nearest such torpedo (`wake::dodge_side`, the side fixed for the dodge) and orders full speed, the class telegraph's Ahead Full *(data)* (never below the speed she was given), astern if she was going astern; the dodge lasts until that torpedo has passed (no longer closing) or stopped (`wake::still_closing`), one torpedo at a time (`AiState::dodges`, saved; `AiState::dodging`). A ship on a helmsman's route is steered by her helmsman, who orders the route's course again afterwards; for a ship the convoy or the escort AI steers, `ai::dodge_orders` (in `step` after every AI system's orders, before the helm overrides and the avoidance) holds back their helm orders while the dodge lasts and gives back the course (or the spiral's rudder) and the speed they want when it ends; the convoy then orders its member anew. Collision avoidance still comes first ("Collision avoidance" below): it judges a dodging ship on her present heading rather than the course wanted before (*ours*: her turn's circle is not predicted), coast routing included, and again at once when a dodge starts or ends; once it steers her clear of a hull or a barrier, or stops or backs her, the dodge ends the next tick (the wishes are given back, and avoidance keeps them for its release). Rounding the land under way she goes on dodging: avoidance takes the helm (a course of its own) only while her heading leads onto the floor, and when it lets go during the dodge it orders no course back, so she keeps the rudder or the course she has until the dodge ends and gives the route's course back. A helm override replaces the dodge. Tests: `tests/it/weapons.rs` `ships_turn_hard_away_from_a_torpedo_they_see`; `tests/it/convoy.rs` `a_convoy_member_dodges_a_torpedo_she_sees`, `a_hunting_escort_dodges_a_torpedo_she_sees`, `an_unseen_torpedo_family_is_not_dodged`. |
| Out of the fight | A ship with water in compartments making up 80 % of her hull, however little in each, or listing more than 60°, stops and steers no more (`asw::dropped_out`; `escorts/contacts-and-crews.md`, "Out of the fight"); a convoy member leaves its station as a straggler first. |
| Kinds of unit | `ai::kinds::AiKind::of_type`: cfg `UnitType` 0–4 escort, 5–13 heavy warship (the packs' 5 and 12 docks and special ships included), 100–104 merchant, 200–203 submarine (the packs' whales, dolphins and `BARR`, 203: placed neutral, so never hunted), 300–306 aircraft, 400–408 shore, any other (14, 15, 16, 105) none; `ShipParams::is_merchant` is 100–104. Only escorts hunt, only submarines. The main-target preference between kinds (`target_preference`): escorts submarine 4, escort 3, merchant and aircraft 2, heavy warship 1; merchants 4/3/2/1 and aircraft 4; heavy warships heavy warship 4, escort 3, merchant 2, submarine 1; aircraft submarine and merchant 4, heavy warship 3, escort and aircraft 1; submarines heavy warship 4, merchant 3, submarine and escort 2. Used by the escorts' target choice and the searchlights' (`searchlights.md`). |

**Docked ships.** A ship or boat the mission marks `DockedShip` (*data*: `MisUnit::docked`,
`UnitInfo::docked`) lies stopped at its berth for good: it spawns at speed 0 whatever its
`Speed`, gets a route with no waypoints (the data gives most one waypoint a few hundred metres
off at speed 0, a heading mark: stock 422 of 432 docked units have exactly one, OAE 1220 of
1238 with any, GWX all 1306; the rest of the 9468 OAE and 10 940 GWX docked units have none),
and nothing gets it under way: an alarm gives it neither flank speed nor a run, it does not
ram, dodge a torpedo, avoid, hunt as an escort (`asw`) or fight as an AI U-boat
(`ai::boats`); its guns still fire. *Ours* from the flag's name: before, the docked harbour ships of the campaign layers fled an air
raid on the harbour at flank speed straight across the quays and sank on the floor (the soak,
`documentation/game/tests.md`: OAE 1943 seed 2 lost 8 harbour ships at Brest and Lorient
within 80 minutes, GWX 4, stock 1). Saved with the unit (`[units] N.docked`; older saves
have nothing docked). Test `mission::a_docked_ship_stays_at_its_berth`.

Escorts hunting a submarine are taken over by `asw` ("Escorts and depth charges"), members
of a convoy by `convoy` ("Convoys") and AI U-boats in action by `ai::boats` ("AI U-boats"):
the helmsman is suspended while `asw.controls(id)`, `convoy.steers(id)` or
`ai.boats.controls(id)` and resumes its route afterwards.

Tests: `tests/it/ai.rs` (stand-in kinematics for the helmsman alone, plus runs through the real
tick including the slice merchant crossing the bow) and `tests/it/mission.rs` (synthetic
`.mis`, malformed input, frame conversion, slice scenario).

### AI U-boats

Module `ai::boats` (`src/crates/opensh-sim/src/ai/boats.rs`), run at the start of the
helmsmen's update: an AI submarine on a helmsman's route fights as a boat, through the
normal orders (course, speed, depth, crash dive), so the submarine physics moves it as the
player's boat. Once a second per boat (staggered) it picks a mode (`BoatsState::mode`);
in any mode but `Patrol` the helmsman is suspended. Rules and numbers are *ours*
(`open-values.md`): the data holds no AI submarine tactics (the units' `.cfg`, `Sim.cfg`,
`AI_Sensors.dat` of the three sets searched); they follow the historical pack tactics and
the packs' own radio line "Homing signals every hour".

| Mode | Rule |
|------|------|
| Evade | A hostile aircraft it holds within 12 km (`AIR_THREAT_RANGE`) while surfaced: `CrashDive`. A hostile warship it holds within 2.5 km (`ESCORT_CLOSE_RANGE`), or within 6 km (`ESCORT_THREAT_RANGE`) hunting (`asw.controls`) or heading for it (course within 30° of the bearing, under way): dive to the class's `CrashDepth` (*data*). Course straight away from the threat, half the electric flank speed (`EVADE_SPEED_SHARE`). After 15 min (`QUIET_S`) with no threat held: the route's depth (or the surface) and the route again. |
| Shadow | By day, a boat with a torpedo in a tube that holds a hostile merchant within 25 km (`SHADOW_SEEK_RANGE`): the station lies 60° (`SHADOW_ANGLE`) off the convoy's base course (its guide point, `convoy` view; a lone merchant's own course) on the side the boat is on, at 0.8 of the visibility (`SHADOW_SHARE`, between 4 and 15 km). Surfaced, at surfaced flank speed until within 1.5 km of the station, then the convoy's course and speed. A `ShadowReport` (`BoatsState::take_reports`) on taking up the shadow and every hour (`REPORT_S`). |
| Attack | In the dark (daylight below the visual model's night light, as the land sites): surfaced, at flank on a lead course to the merchant until within 2 km (`ATTACK_RANGE`), then her course and speed abeam of her. The game's AI torpedo fire (`campaign/living-world.md`, "Other boats attacking") takes its shots within 3 km. |
| Patrol | No threat, no merchant held for 30 min (`LOST_S`): the route. |

Saved in the AI table (`sim.ai.boats`: mode, last threat and where, target, when last
seen and reported; the untaken reports are not saved). Tests (`ai/boats.rs`): the shadow
station lies ahead and abeam on the boat's side at the share of the visibility; a destroyer
4 km off heading for the boat sends it down to crash depth, away; one steaming away does
not; a merchant held by day is shadowed and reported once, at night attacked; a boat with
empty tubes does not shadow.

### Collision avoidance

Module `avoid` (`src/crates/opensh-sim/src/avoid.rs`), on the tick's orders after the
helmsmen and escorts. It remembers each AI unit's wanted course and speed; once a second per
unit (staggered) it checks that velocity against every hull within reach by the closest
point of approach (constant velocities, 240 s ahead *(guess)*; the unit itself goes on at
its present velocity for the first 20 s, `TURN_LAG` *guess*, before a candidate takes hold:
two escorts swinging for the same datum 300–400 m apart, one working up to 27 kt across the
other's bow, collided at 12 m/s in the soak while each checked the other against its new
course as if taken at once; test `avoid::escorts_turning_together_keep_clear`, closest
centres 57–248 m over five gaps). Safe distance: the two half
lengths + 2 × the larger beam + 100 m *(guess)*; a pair already closer must open the range.
If the wanted velocity is unsafe it takes the cheapest safe one from course offsets 0, ±15 …
±90, 120, 180° (starboard preferred, rule of the road; rounding land, coast routing below)
× speed 100 / 60 / 30 / 0 % (cost
`|offset|/60° + (|turn from the present heading| − |offset|)⁺/180° + 1.5·(1 − speed
share)`, the turn term *guess*: a ship already turned off the wanted course keeps to that
side rather than swing across, through a shoal or a hull, to an equally cheap course on the
other), else the least unsafe; it holds that until the
wanted velocity is safe again, then gives the wanted course and speed back. Obstacles:
ships and submarines with the keel above 15 m; a ship whose hull mass (`.sim`
`obj_Hydro.mass`, else the surfaced displacement; `ShipParams::mass`) is above 800 long tons
ignores hostile submarines (`avoid::RAM_MASS`),
lighter ones and friendly or neutral boats are avoided. The player is never steered.
Hazards: the nets and minefields that would hold or mine the unit (a field of an observer that
threatens it, `hazards::FieldOwner::threatens_ship` for ships; a net whose top the keel
reaches, a surfaced boat passes over; a minefield whose shallowest mines the keel reaches)
are fixed lines (the field's segments widened by its band). A velocity whose path over the
look-ahead comes within the half length + 150 m (`BARRIER_CLEARANCE` *(guess)*) of one is
unsafe; a unit already that close may only run along the line or open the range. So a ship
held at a net turns along it to its end or the gap and then takes its course again (test
`a_net_ahead_turns_the_ship_along_it`).
Shoals (`avoid::Shoal`): with a sea floor ("Sea floor"), a ship or a surfaced boat also
keeps off water shallower than its keel + 1 m (`SHOAL_MARGIN` *guess*), the keel as she lies
now, as the floor contact takes it: her sinkage (never less than her class's draught) and the
deepest station at her trim, so a flooded ship settled or down by the head keeps off water her
level hull could cross (test `avoid.rs` `a_flooded_ship_keeps_off_water_her_level_hull_could_cross`). A candidate's track
runs from the bow as she would steer it: an arc from her present heading onto the course at
0.8 of her own steady hard-over turn (`SHOAL_TURN_SHARE` *ours*; the turn from her steering
forces, `physics::handling::HullSteer`, at her present speed, at least 1 m/s) at her
present speed, then straight on, for the candidate speed over 180 s (`SHOAL_LOOK_AHEAD`
*guess*: twice a merchant's 90° turn at 10 kt) plus her present speed over 60 s
(`SHOAL_BRAKE` *guess*: the way she still carries; so stopping is never free), under way at
least the half circle of that turn, so a slow-turning hull sees the water her turn takes
her over; floor samples every 50 m, on the track and a quarter of her length abeam of it on
either side (*ours*: her bow and stern swing about the pivot in a turn); abeam the water may
not be shallower than she needs nor than it is abeam of her bow now less 1 m, so a ship
already close along a shore may run on along it but not close it. A track that meets such
water is unsafe; with no safe candidate the least unsafe is taken. A unit exempt from the
floor (it started in a harbour the 1 km relief makes too shallow) avoids only water shallower
than where it is. So a route, a formation station or a run that leads onto a bank turns along
it in time (test `seabed::an_ai_ship_keeps_off_a_bank_on_her_route`: a cargo ship at 10 kt for
a waypoint 60 km beyond a bank rising 2 cm a metre turns along it; the shallowest water under
her is about 20 m deep, her keel 8.5 m, and the test holds it above 9.5 m).
**Coast routing** (`avoid::Coast`, saved with the avoidance memory): while the floor blocks a
unit's wanted course she rounds the land on one side, chosen when it first blocks (or when the
wanted course turns more than 45° between two checks, *ours*): rays from the bow every 15° off
the wanted course to either side, 3 km long (`avoid::COAST_PROBE`, tunable `avoid.coast_probe`
*(guess)*); of those that stay in deep enough water all the way, the one that leaves the
shortest way on to her goal (the waypoint her helmsman steers for, else a point 3 km ahead on
the course: the ray's length + the straight line from its end) picks the side; with none on
either side, or both alike, the side with more open water along its rays, then starboard. On
that side the fan reaches the reverse course (offsets 75, 105, 120, 135, 150, 165° added), so
she keeps the blocked side at the shoal margin by taking the smallest clear offset; a course
on the other side costs 6 more, the course she holds costs 0.3 less while it stays clear (no
swinging between neighbouring courses; held faster than she now wants, she slows to the wanted
speed), and a stop costs 30 more (*ours*): any safe course under way beats it. With no safe
course ahead she backs off astern on her heading at 0.3 of the wanted speed
(`AvoidState::backing`, cost 20, *ours*) when the way she still carries ahead and the track
astern from the stern (that speed over 180 s) are clear; backing, every track ahead is a hull
length longer. She remembers where she began to back off and her heading then (the way into
the dead end, `avoid::DeadEnd`, *ours*): while she backs and afterwards she goes ahead only on
a course at least 90° off that heading, and a wanted course within 90° of it counts as blocked
(she follows the coast instead), so she does not go back in even where the way in looks clear
again from its mouth. She forgets it once she is 3 km (`avoid.coast_probe`) from that place,
once her wanted course is clear and at least 90° off it, or when a stop is all that is left to
her (so she may go ahead into it again rather than lie stopped for good). Only with astern
closed too does she stop. While avoidance stops her or backs her off, her throttle carries out
the order (`AvoidState::braking`, `physics::SpeedLaw` order law) rather than the route's fixed
share, so she takes the way off in time. The helmsman gives up a waypoint on land or one she
comes no nearer ("AI", Coast); a route that holds its course ends stopped where it gives its
last waypoint up (`coast_a_held_route_ending_on_land_ends_stopped`). Tests `tests/it/avoid.rs` on synthetic floors (a 140 m cargo ship with
an 8.5 m keel at 10 kt, a shore sloping 1 in 5): a peninsula between her and her waypoint
8 km north, rounded at its tip and the waypoint reached in 32 minutes; a waypoint on an island,
given up at once and the next reached round it; one in a lagoon closed by a ring of land, given
up after the 20 minutes and the next reached; stopped 400 m from the head of a 500 m inlet
with her waypoint out at sea astern, she backs out for about 31 minutes, then turns once and
reaches it; bound up such an inlet at 10 kt for a waypoint beyond the land, she runs in, backs
out for about 18 minutes, keeps out of it, gives that waypoint up and reaches the next one out
at sea; never aground, never stopped more than a second, at most two changes between ahead and
astern; a route holding its course whose only waypoint is on the island ends stopped about
170 m off its shore, in 23 m of water.
`avoid.rs` unit tests: the side of the nearer tip, the inlet where only astern is clear,
running on along a shore but not closing it, under way rather than stopped, a dead end she
backed out of staying closed, backing off then
turning away, holding the course along a shore. The data's routes are not planned against the floor (they are drawn on the
same relief); the check keeps our own courses (a run from a threat, an avoiding turn, a
formation station off the leader's track, an overshot waypoint in a narrow channel) off the
banks.
`state.avoid.active(id)` tells whether a unit is avoiding. Test `tests/it/avoid.rs`: 15
merchants in 5 columns (900 m × 550 m) at 9 kt with a 40° turn, 4 escorts weaving ±60°
every 5 min at 16 kt, 2 h: no collision (closest centres 240 m, 90 unit-minutes avoiding);
the same run without avoidance: 11 collisions.

### Ramming

No ship turns towards a boat in order to ram it; there is no ramming decision
. A ship above 800 long tons of `.sim` hull mass
simply does not steer clear of a hostile submarine (`avoid::RAM_MASS`, "Collision
avoidance"), so a heavy hull runs over a boat in its path by keeping on. Escorts make no
ramming run ("Escorts and depth charges", Ramming): on an attack run they steer through the
lead point at full speed, which rams a visible boat near the surface. Merchants make no runs:
they keep their course and station, and a heavy merchant merely does not swerve; attacked,
an unarmed merchant runs and zig-zags with OpenSH's `merchant_flight` ("AI", Alarm), an
armed one fights with its gun
(`tests/it/shelling.rs`). The impact is `collision`'s.
Module `ram` keeps the shared helpers (`ram::armed`, `ram::intercept_course`).

Tests `tests/it/ram.rs` (an 8 kt, 11 kt-flank 140 m cargo ship and a stopped boat): a boat
off her bow but clear of her track, abeam or farther off is passed on her course
(`merchant_never_turns_in_on_a_boat`); a boat dead ahead is run down without a swerve
(`heavy_merchant_keeps_on_over_a_boat_in_her_path`); attacked, she runs from a boat on her
beam at flank speed on zig-zag legs with `merchant_flight` (`attacked_merchant_runs_and_zigzags`;
`tests/it/ai.rs` `an_alerted_merchant_flees_only_with_the_merchant_flight_switch`: in Faithful
she keeps her route's course); an escort runs
down a boat 150 m abeam (`escort_runs_down_a_boat_close_abeam`); a neutral merchant keeps
clear (`neutral_merchants_keep_clear`).

## Helm override

A unit can be steered by hand for tests and scripted setups (`ai::manual`,
`documentation/game/script.md`, "World orders"): `AiState::set_manual` gives it a course, a
speed and optionally a keel depth. After the helmsmen, convoys, escorts and boat tactics have
given their orders (and the torpedo dodges theirs), `ai::manual::apply` (in `step`, before
avoidance) drops every helm order
(telegraph, speed, course, rudder, depth, crash dive, blow) they gave the unit and gives its
own each tick, with the fixed speed law; releasing it hands the unit back to its AI. The row is
saved with the AI table.
