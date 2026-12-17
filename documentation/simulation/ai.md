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
| Jumps | A waypoint's `Jump { to, probability }` is taken when a roll < probability; the roll is SplitMix64 of seed, tick, unit and waypoint index (no RNG state). |
| End | `Hold` (default: keep course and speed), `Stop` (telegraph stop), `Loop` (back to waypoint 0). No waypoints = hold the spawn heading at the initial speed. |
| Zig-zag | `Route::zigzag`: legs of (course offset, seconds) cycled from the route's first tick; `ZigZag::standard()` is ±30° for 4 minutes each; `ZigZag::evasive()` ±30° for 2 minutes each, an alerted merchant's run (below) *(guess: the data has no zig-zag, evasion or merchant crew values; the `.cfg` files of stock, OAE and GWX were searched)*. |
| Alarm | `ai::alarm`, after `damage` each tick: a live AI ship is alerted (`AiState::alerted`, `alerted_since`, `alert`) by rounds fired at it, a shell hit on it, any damage to it, or an explosion within 2000 m *(guesses)*; a torpedo launch alone alerts nobody (observed in the original stock game: a C2 steaming at 6-7 kn still made 7 kn 32 s after a torpedo was fired at it from 500 m and was hit amidships; the 5000 m launch alarm, a guess, is gone). An armed merchant (a surface gun) is also alerted when it holds a surfaced hostile boat in sight within its guns' reach (`guns::surface_reach`: the longest surface mount's range, capped at `[AI Cannons] Max fire range`); an unarmed one only by the attacks above. Observed in the original stock game: in four test missions a stopped armed C2 900 m from the surfaced boat reported "Enemy ship engaging us" at the mission start, before any shot, fired within seconds and got under way at once (stern-on, 1099 m about 85 s after the shot; OpenSH runs about 200 m in the 85 s after the alarm). An alerted merchant's helmsman orders flank speed; alerted merchants may open fire ("Guns"). Each attack also records where its threat was (`AiState::threat`: the unit that fired, an explosion unless it is the ship's own hit within 0.75 L), updated by a hostile boat the ship holds in sight. An alerted *unarmed* merchant on a helmsman's route (not a convoy member: the convoy steers those) runs: it steers straight away from the threat to 10 km (`ai::FLEE_RANGE` *(guess)*), then its route's course, always on `ZigZag::evasive` legs (phase 37 s × unit index), the observed rule of thumb (from play: unarmed merchants almost always turn away, run and zig-zag); armed merchants keep their course and fight (observed below). Unarmed merchants are still not alerted by the sight of a surfaced boat (observed, "Ramming" and `notes/observed/combat/sinking.md`: a C2 kept 7 kn and its heading with the boat surfaced 500 m off). Observed in the original stock game: a stopped C2 opened fire as the boat fired a torpedo at 900 m and made 7 kn 60 s later, its heading unchanged; OpenSH's ship physics reaches 6.9 kn on stock, 6.7 kn on the packs (the steam plants' static thrust ratio is fitted to it, "Physics"; 3.5 kn before). Tests `tests/it/shelling.rs`, `real_shelling`. |
| Torpedo evasion | While any torpedo runs, a helmsman whose ship's lookouts see a torpedo heading for its hull (`weapons::wake::sighted_torpedoes`, `threat`: only within 10–600 m, less often at night, in a sea or on a ship busy with contacts, any drive; twoteam/ai_escorts_spec_two_team.md 6.2 (A), `weapons.md`; the helmsman asks `wake::nearest_threat`, the same nearest threat without building the list) puts the rudder hard over away from the nearest one (`wake::dodge_side`) and orders full speed, the class telegraph's Ahead Full *(data)*, astern if it was going astern (6.3 (A)); the route's course is ordered again once no wake threatens. Units steered by `asw` or `convoy` keep their own steering. Test: `tests/it/weapons.rs` `ships_turn_hard_away_from_a_torpedo_they_see`. |
| Out of the fight | A ship down to 20 % hull integrity or flooded to half its reserve buoyancy stops and steers no more (`asw::dropped_out`, twoteam/ai_escorts_spec_two_team.md 8.2 (A)); a convoy member leaves its station as a straggler first. |

**Docked ships.** A ship or boat the mission marks `DockedShip` (*data*: `MisUnit::docked`,
`UnitInfo::docked`) lies stopped at its berth for good: it spawns at speed 0 whatever its
`Speed`, gets a route with no waypoints (the data gives most one waypoint a few hundred metres
off at speed 0, a heading mark: stock 422 of 432 docked units have exactly one, OAE 1220 of
1238 with any, GWX all 1306; the rest of the 9468 OAE and 10 940 GWX docked units have none),
and nothing gets it under way: an alarm gives it neither flank speed nor a run, it does not
ram, dodge a torpedo, avoid, hunt as an escort (`asw`) or fight as an AI U-boat
(`ai::boats`); its guns still fire. *Ours* from the flag's name (no observation of a docked
ship getting under way): before, the docked harbour ships of the campaign layers fled an air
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

Saved in the AI table (`[sim ai] boats.*`: mode, last threat and where, target, when last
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
±90, 120, 180° (starboard preferred, rule of the road) × speed 100 / 60 / 30 / 0 % (cost
`|offset|/60° + (|turn from the present heading| − |offset|)⁺/180° + 1.5·(1 − speed
share)`, the turn term *guess*: a ship already turned off the wanted course keeps to that
side rather than swing across, through a shoal or a hull, to an equally cheap course on the
other), else the least unsafe; it holds that until the
wanted velocity is safe again, then gives the wanted course and speed back. Obstacles:
ships and submarines with the keel above 15 m; escorts that are hunting (not on patrol)
ignore hostile submarines, so they still ram. The player is never steered.
Hazards: the nets and minefields that would hold or mine the unit (a field of an observer that
threatens it, `hazards::FieldOwner::threatens_ship` for ships; a net whose top the keel
reaches, a surfaced boat passes over; a minefield whose shallowest mines the keel reaches)
are fixed lines (the field's segments widened by its band). A velocity whose path over the
look-ahead comes within the half length + 150 m (`BARRIER_CLEARANCE` *(guess)*) of one is
unsafe; a unit already that close may only run along the line or open the range. So a ship
held at a net turns along it to its end or the gap and then takes its course again (test
`a_net_ahead_turns_the_ship_along_it`).
Shoals (`avoid::Shoal`): with a sea floor ("Sea floor"), a ship or a surfaced boat also
keeps off water shallower than its keel + 1 m (`SHOAL_MARGIN` *guess*). A candidate's track
runs from the bow as she would steer it: an arc from her present heading onto the course at
1°/s (`SHOAL_TURN_RATE` *guess*: a surfaced boat in the soak turned about that) at her
present speed, then straight on, for the candidate speed over 180 s (`SHOAL_LOOK_AHEAD`
*guess*: twice a merchant's 90° turn at 10 kt) plus her present speed over 60 s
(`SHOAL_BRAKE` *guess*: the way she still carries; so stopping is never free), floor samples
every 50 m. A track that meets such water is unsafe; with no safe candidate the least unsafe
(usually the slowest) is taken. A unit exempt from the floor (it started in a harbour the
1 km relief makes too shallow) avoids only water shallower than where it is. So a route, a
formation station or a run that leads onto a bank turns along it in time (test
`seabed::an_ai_ship_keeps_off_a_bank_on_her_route`: a cargo ship at 10 kt for a waypoint
60 km beyond a bank rising 2 cm a metre turns along it, never less than 9.6 m of water under
her 8.5 m keel). The data's routes are not planned against the floor (they are drawn on the
same relief); the check keeps our own courses (a run from a threat, an avoiding turn, a
formation station off the leader's track, an overshot waypoint in a narrow channel) off the
banks.
`state.avoid.active(id)` tells whether a unit is avoiding. Test `tests/it/avoid.rs`: 15
merchants in 5 columns (900 m × 550 m) at 9 kt with a 40° turn, 4 escorts weaving ±60°
every 5 min at 16 kt, 2 h: no collision (closest centres 240 m, 90 unit-minutes avoiding);
the same run without avoidance: 11 collisions.

### Ramming

Module `ram` (`src/crates/opensh-sim/src/ram.rs`), on the tick's orders after `avoid`.
the observed rule of thumb (observed in play): unarmed merchants almost
always turn away, run and zig-zag rather than come at the boat; a merchant rams rarely,
mostly when the boat sits a few hundred metres off her bow; escorts are the ones that come
at it. So:

- *Merchants* (cfg `UnitType` 100–105, no surface gun, on a helmsman's route) ram only
  opportunistically: a hostile (not neutral) surfaced submarine they hold
  (`sensors.holds`, visual) within 400 m (`ram::OPPORTUNITY_RANGE`) and within 25° of the
  bow (`BOW_ARC`, on her course) *(guesses within the rule of thumb)*. She runs at flank
  speed for the intercept point and keeps the target while it stays surfaced, held, within
  800 m and 60° of the bow (`MERCHANT_GIVE_UP`, `GIVE_UP_ARC` *(guesses)*), re-evaluated
  once a second (staggered); then the route's course and speed come back
  (`AvoidState::wanted`). Ramming overrides avoidance. Armed merchants fight with their gun
  instead (observed in the original stock game: an armed C2
  shelled a stopped boat at 900 m for ten minutes and never closed; `tests/it/shelling.rs`).
  Attacked, an unarmed merchant runs and zig-zags ("AI", Alarm).
- *Escorts* ram through the escort AI ("Escorts and depth charges", Ramming) with the same
  steering, `ram::steer`.

Steering (`ram::steer`): aim at the intercept point (`intercept_course`: lead on the boat's
present velocity; straight at it if it cannot be caught). A pure pursuit of a heavy hull
overshoots (its turn goes on for the yaw time after the rudder eases) and passes the boat,
or circles it when the boat lies inside its turning circle, so the rammer steers the tangent
from its turning circle to the point (`turn_in_course`, `φ = θ_c ± asin(R/d_c)`, the circle
of the hard-over diameter `2L/(K′·δ_max)` set 0.5 × speed × yaw time ahead for the lag
*(guess)*); a point within 15° of the bow it runs at directly; a point inside the circle
makes it open out, straight away from the boat, to 1.75 turning diameters (`ram::OPEN_OUT`
*(guess)*), then turn back in on the tangent and a straight run; nearly astern (beyond 150°)
it always turns to starboard. Queries `state.ram.target(id)`, `state.ram.opening(id)`,
`UnitView::ramming`; the impact is `collision`'s.

Tests `tests/it/ram.rs` (an 8 kt, 11 kt-flank 140 m cargo ship and a stopped boat): a boat
300–400 m off her bow is rammed within 2 min (`merchant_rams_a_boat_close_off_her_bow`); a
boat abeam, astern, on the bow at 900 m or 1.3–1.6 km off is never taken, and one 1.4 km
dead ahead only once it is within the opportunity range
(`merchant_does_not_turn_in_from_afar_or_abeam`); attacked, she runs from a boat on her beam
at flank speed on zig-zag legs and never turns in (`attacked_merchant_runs_and_zigzags`);
an escort rams a boat 150 m abeam, inside its circle (`escort_rams_a_boat_close_abeam`); a
neutral merchant leaves the boat alone, and when the boat dives the merchant gives up and
comes back to her course.
