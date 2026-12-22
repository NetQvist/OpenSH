# Detail levels (`detail`)

Which units run their full model and which a cheap one. Part of the performance work (`performance.md`); the contract is in `core.md`.

Inside the streaming bubble (`campaign/living-world.md`) every unit used to get every
system whether or not anything could perceive it. Each unit now has a level
(`detail::Detail`), decided by what can be perceived, never by the render camera
(`instructions/code-conventions.md`, "Camera state never feeds world state"):

| Level | Who | What it gets |
|-------|-----|--------------|
| `Full` | every unit in play; the player's boat, aircraft and torpedoes always; every unit when there is no player boat | every system |
| `Kinematic` | a ship or AI submarine out of play | once a simulated second (`physics::kinematic::FAR_TICKS`, spread by unit id; its helmsman steers on that tick): the helmsman's or the convoy's course and speed orders, the speed by the engines' way law of play less the way the turn costs (her own steering forces' steady turn, `HullSteer::steady_turn_loss`), the heading turned towards the ordered course at her own steady rate of a full rudder (a rudder order without a course: that rudder's steady turn, the order kept; neither: straight on), the position along the arc (`step_ship_far`: engines answering at once, no rudder movement, drift, heel, pitch or wave motion, her pitch, roll and their rates at rest so she comes back into play without old rates; a boat keeps her depth, a depth order waiting until she is in play). Coming into play, a unit below the floor or inside a hostile minefield is let out unharmed as one placed there (`detail::enter_play`; `simulation/sea-floor.md`, `simulation/hazards.md`). Far off only where it goes counts: over an hour and a half a lone ship ends within a few hundred metres (about 1 % of the way) of where full detail puts it (`tests/it/detail.rs`). No sensors as an observer (its contacts fade as out of sight) and nothing shown to any observer's eyes or ears (it is beyond every reach), no damage upkeep (it is whole: any damage brings it into play), no avoidance, ramming, escort AI or radar sweep, no guns, no floor or minefield checks, no collisions with another ship out of play |
| `Group` | the members on station of a convoy out of play | nothing of their own: the convoy's guide runs the route with its zig-zag, wheels, storm limit and, with OpenSH's `convoy_emergency_turns` (off in Faithful), emergency turns (`convoy`), and the members ride their stations at the formation's course and speed |

**In play** (checked every simulated second, `DetailConfig::check_ticks`, at the start of
the tick after the light; `detail::update`): a ship or submarine is in play when any of these holds,
each reach plus a margin:
- the player's sensors reach it, or its sensors reach the player: the visual pass's own
  culling bound for the pair (`sensors::Reach::visual_to`: the target's silhouette and
  top, the observer's eye and lookouts, the light, night and fog by place as the pass
  takes them; the player without realistic sensors sees through the weather), and the
  largest range of either's hydrophone, active sonar as heard (× `PING_HEARD_FACTOR`),
  radar (the boats', escorts' and aircraft's sets) and radar warning receiver (*data*:
  the sets' `MaxRange`);
- an own-side unit in play within the player's reach sees it (the same tests);
- a hostile unit (`asw::hostile_units`: a boat that hit a neutral is hostile to every
  neutral, `escorts/contacts-and-crews.md`, "Neutrals") and it are within either's reach of any
  target (the visual bound for the tallest hull and the largest silhouette, or the sets):
  units that could fight stay in play;
- it is engaged: damaged (any hull damage, flooding, sinking), burning, an escort hunting
  or with an alarm waiting, alerted within `alert_hold`, a gun with a target, a member of
  an alerted convoy, or within the longest run of a torpedo in the water plus
  `torpedo_margin`;
- it is under way (faster than `moving`, or ordered to be) over water shallower than
  `shallow` or within `hazard_margin` of a minefield's or net's bounds (the floor and the
  hazards need their checks), within `hazard_reach` of the player's boat: farther off
  whether it grounds or meets a mine does not count.

A unit comes into play at the reach + `enter_margin` and leaves only beyond the reach +
`leave_margin`, and only after `hold` without any reason (all *ours*,
`open-values.md`, "Detail levels"). A formation comes into play whole: when any member on
station is wanted, all are.

**Watching.** A ship or submarine at full detail other than the player's boat *watches*
(its sensors look and listen, `DetailState::observes`) only while a hostile unit
(`asw::hostile_units`: for a neutral, one that attacked neutrals) is within either's reach
of any target (the same test, reaches and margins as for play) or while it is engaged, and for `hold` after the last such check. Otherwise it stays a target for
everyone and its own contacts fade as out of sight. Nothing but a unit's own sensors reads
its contacts of units that are not hostile to it: the AI, escorts, guns, convoy reactions,
ramming, searchlights and aircraft all pick hostile targets, and the game reads only the
player's contacts and the enemy's of the player. A unit that does not watch has no hostile
within reach, so nothing changes in any fight; a harbour full of own ships in the
player's sight costs their physics, not every observer's look at every other unit. The
player's boat, aircraft and torpedoes always watch; full detail forced (below) makes every
unit watch (tests that measure a neutral observer's sensors force it).

**Convoys as a group.** A convoy runs as a group when every member on station is out of
play, it is not scattered or alerted, no escort is away hunting, and every member is within
`group_settle` of its station (a convoy that comes out of play unsettled keeps station
kinematically until it is). The members are placed on their stations and keep no orders;
the screen stops pinging. When the group or any member comes into play, every member is
handed back on its station with the formation's course and speed, its engines, telegraph
and helm set for them (`physics::settle`), and the convoy gives its orders again; a scatter
hands the group back first. Stations do not overlap, so no member is placed on another.

**Switch, saves, determinism.** `DetailState::set_force_full` (the game:
`OPENSH_FULL_DETAIL=1`) keeps every unit at full detail (tests, debugging, comparisons).
The levels, the last check each unit was in play, who watches and the last check each had
a reason to, and the grouped convoys are saved (`sim.detail`, `saves.md`; a save without
the watching table loads with every unit watching until the next check): a loaded patrol decides and moves exactly as the saved one.
Everything is decided from the state, in unit order, with no clock or camera.

**Against full detail** (`tests/it/detail.rs`, the same synthetic scenario with full detail
forced on; a 3 × 3 convoy with four escorts passing the stopped boat at 8 km, a lone
merchant turning 90° out of play):

| Measure | Tolerance | Measured |
|---------|-----------|----------|
| Convoy guide when the group comes into play (at 25.8 km, after 79 minutes of zig-zag) | 100 m | 2659 m (open, below) |
| Merchants / escorts then | 200 m / 300 m | 3656 m / 2662 m (open) |
| Lone ship after a 90° turn out of play, when it comes into play | 120 m | 51 m |
| The player's first sightings of each ship (same ships) | 15 s | 9.9 s |
| The escorts' first contact with the boat (same escorts) | 10 s | 5 s |
| Collisions (same hulls), depth-charge patterns | 10 s, equal | 5 s, equal |

The speed differs from full detail only in the engines' ramp (out of play they answer at
once) and in the turn's speed loss while the rudder and the drift build up and settle; a
group keeps exact station, where the members at full detail lag about theirs (Hard screens
weave, Faithful screens sweep out now and then).

**Open:** a convoy of 12 kn or more zig-zags, and at full detail its merchants lose about half
their speed in each 25° turn (the rudder's force and the drift, `physics.md`) and need some
five minutes to win it back; the guide waits for them and makes about 5½ m/s of the 6.2
ordered. The group out of play keeps the ordered speed, so it is ahead of where full detail
would have it, about 2.7 km after 79 minutes. `stress_detail_far_convoy_runs_as_a_group_and_matches_full_detail_in_sight`
fails on it. Slower convoys do not zig-zag.

**Cost** (release, one machine, interleaved with full detail). The check itself costs
0.7–1.9 µs per tick on average (a sweep over the units every second). A synthetic 8 × 6
convoy with 12 escorts 45 km from the boat (`stress_sim_detail_convoy`): out of play
22 µs per tick against 117 µs at full detail (sensors 8 against 84, physics 0.7 against
11); in sight the same as at full detail. One simulated day of a career patrol from Brest
(`stress_soak`, 1942, seed 1; the soak's median per simulated hour, the whole game):
stock 2.68 → 2.31 s, OAE 13.4 → 10.5 s, GWX 13.5 → 10.9 s; the tick in harbour at 2 h
OAE 0.35 → 0.26 ms (sensors 0.06 → 0.03), and at 14 h at sea OAE 0.18 → 0.10 ms, GWX
0.25 → 0.11 ms. Near Brest about half the ships stay in play: the boat sees the
roads, and harbour traffic moves over shallow water. The convoy mission with every ship
in sight (`stress_sim_tick_41_units`) keeps its contacts exactly and its cost.
Watching, in the GWX harbour at the start of a 1942 career patrol
(`stress_soak_harbour_profile`, 83 units, 46 at full detail and most of them moored):
140 → 125 µs per tick, sensors 31 → 18 µs. Then three short paths with the same outcome
(none changes the state): damage control for a boat with nothing to repair (`damage.md`,
"Damage control"; damage 20 → 6 µs), the guns' fire-at-will targets taken from the held
contacts instead of every unit (7.8 → 2.4 µs) and each hull looking up the minefields and
nets in its reach instead of each of the 525 fields querying the hulls (`hazards.md`,
"Cost"; 9.3 → 5.5 µs): 125 → 110 µs. Then the hulls' samples of the sea, 33 µs of
that tick, were thinned out by distance and sight (`sea.md`, "Cost and degradation
policy"): 19 µs, the tick 103 → 89 µs in that harbour (measured side by side under the
bench lock). A day of the patrol then reached GWX ×265 → ×275, OAE ×260 → ×270 (a mean
tick of 120 → 113 µs and 126 → 119 µs; one busier round of the machine, the two builds
one after the other), stock unchanged. The three leave a day of the patrol below exactly as before (the
state hash every simulated hour and the end save equal in all three sets); GWX then
reached ×325 asking for ×1024 (OAE ×325), 6.7 s per simulated hour, a median tick of
79 µs against 101. One simulated day of that patrol (`stress_soak`, seed 1) ends in the same state as with
every unit watching (every section of the save but the watching table, in GWX and stock);
GWX reached ×263 asking for ×1024 against ×224, 8.3 against 8.9 s per simulated hour.
