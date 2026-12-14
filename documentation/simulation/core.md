# Simulation core: slice, contract, performance, who moves what

## Vertical slice (current goal)

One player Type VIIC and one merchant from a stock single mission (or a built-in test
scenario): steer, change speed, dive and surface, see the merchant, fire a torpedo, and the
merchant sinks or not. Played through the `opensh` executable (`crates/opensh`).

## Core contract

| Item | Rule |
|------|------|
| Time | `Tick` (u64), 20 ticks per second (`DT` = 0.05 s). Time compression = more ticks per wall second. |
| Frame | `f64` metres, mission-local tangent frame, engine axes: +X east, +Y up (0 = sea level), −Z north. Origin as lat/long in `Scenario`; world conversion via `opensh-core::coords`. |
| Headings | Compass radians: 0 = north, π/2 = east; positive turn rate and rudder = to starboard. |
| State | `SimState`: unit registry, `bodies` (kinematics), one table per system, dense by `UnitId`. Units are never removed (`alive = false`). |
| Inputs | `Order { unit, command }`, applied at the start of the tick; AI emits the same orders. |
| Tick order | orders → AI (helmsmen, then escorts, which append their own orders) → collision avoidance → ramming → orders applied → physics → sea floor (`seabed`) → collisions → hazards (mines, nets, survivors: `hazards`) → aircraft (`air`) → weapons → guns → land defences (`land`) → ASW (depth charges, aircraft stores in the water) → damage → the fittings' reactions to hits and collisions (`fittings::react_to_events`) → sensors → TDC → crew → mission script (`mission::script`), then attention (`step.rs`; attention only reads the tick's events). |
| Outputs | `SimEvent`s per tick; `Snapshot::capture` for render, UI and audio. |
| Realism | `SimState::realism` (`realism::Realism`, the 17 switches of `GameplaySettings.cfg`; default and mission default = the data's `[Normal]` preset: limited batteries, limited O2, realistic repair time, realistic sensors, dud torpedoes; stock 29 %, OAE 32 %, GWX 36 %). Set with `SimState::set_realism`: the TDC takes manual targeting, physics limited batteries (off: no drain); the rest (map contact updates, cameras, noise meter, officer assist) is for the game, shown as `PlayerView::realism`. `RealismSettings::load` gives the four presets and the percentage weights. |
| Snapshot for the screens | `UnitView`: `launcher` (a torpedo's boat), `category` (`ShipCategory` merchant / warship / submarine / other from the class and cfg `UnitType`), hull `length` and `beam`, `shaft_rpm` (`snapshot::shaft_rpm`: signed shaft revolutions, engine throttle × the driving plant's rated `eng_rpm`, or flank knots × 28 / 8 without one, *our choice*; for the propellers), `shaft_share` (`snapshot::shaft_share`: the throttle's magnitude, the share of the rated revolutions the screws turn at, 0 to 1; for the propeller wash). `PlayerView`: `salvo_pending`, `reserves` (bow, stern), `realism`, `answered_telegraph` (`PhysicsState::answered`: the answering needle) and `ordered_rudder` (`PhysicsState::ordered_rudder`); per tube (`TubeView`) `guidance` (`GuidanceKind` straight / FaT / LuT / acoustic), `pattern_legs` (FaT data legs), `torpedo_speed` at the TDC speed setting, `solution` (the tube's own gyro angle, run time, distance, `solution_valid()` = gyro and range within limits; from its own mouth and facing, without the salvo fan), `reload_stopped`. |
| Randomness | Only from `SimState::seed`, mixed with tick and unit id (no global RNG, no call-order dependence). |
| Units | SI inside the simulation (m, s, kg, rad, m/s). Knots, feet, degrees only at the data and UI edges. |

## Performance

Measured with `stress_sim_tick_41_units` (`opensh-sim/tests/it/stress_sim.rs`, release, ignored;
the stock convoy single mission, 41 units, 30 simulated minutes without orders): µs per
tick for the whole step and per system (`step_probed` with a timing `StepProbe`; the
simulation itself reads no clock). Budget: 400 µs per tick. Before and after the work below,
same machine, same snapshot, run alternately (the machine was shared, so absolute values
vary by ±20 %):

| Set | Tick before → after | Physics | Sensors |
|-----|---------------------|---------|---------|
| stock | 550–560 → 200–230 | 285 → 77–83 | 210–220 → 80–92 |
| OAE | 465–670 → 220–233 | 240–340 → 78–83 | 180–270 → 98–101 |
| GWX | 490–610 → 165–195 | 235–305 → 63–73 | 205–245 → 62–75 |

Contacts gained and lost over the run are unchanged in every set (stock 1837/288, OAE
1265/79, GWX 1238/10).

In the game (the same convoy at night in a storm, all three sets, the window's
performance log; `rendering/frame-cost.md`) the simulation thread's tick is 0.27 ms at 20
ticks a second and a snapshot 0.10 ms, off the render thread.

- **Hull waves** (Physics → "Sea"): the three stations of a hull are evaluated in one pass
  over the components, one SIMD lane per point (`SurfaceAt::height_slope4`, only height and
  slope), bit-identical to three full samples; the per-tick rotation of the components runs
  four at a time (`sincos_turns4`) without the library remainder call. Same sampling rate,
  same components.
- **Visual sensors:** what a target shows (silhouette, top, crest masking, its light) and
  the observer's eye terms are computed once per tick instead of once per pair; a pair
  beyond a conservative bound of the effective range (squared distance first) skips the
  exact rule. Both are exact. A held contact in sight is re-evaluated every 5 ticks
  (`HELD_RECHECK_TICKS`, staggered by observer and target) and kept in sight in between:
  its loss is noticed at most 0.2 s late against the 60 s it is kept anyway. Contacts being
  gained are evaluated every tick (detection times unchanged). In a convoy by day nearly
  every pair is in sight, so the re-check carries most of the gain.
- **Acoustic sensors:** pairs beyond the set's own maximum range skip the exact geometry;
  no set is cloned per tick; target velocities and disturbed water once per tick. Exact.
- **Spatial broad phase** (`broad`): no pairwise query loops over every pair. A
  `SweepIndex` (points sorted along x, rebuilt each tick into a scratch buffer) returns a
  superset of the units within a radius; the caller keeps its exact test and gathers ids in
  an `IdSet` iterated in id order (or sorts the pairs), so contacts, events and random draws
  come in the same order. Visual sensors query the widest range any target shown could have
  against the observer (the culling bound below, from the largest terms over the targets);
  hydrophone and sonar the set's maximum range; collisions the pairs within twice the
  largest half-diagonal; avoidance the neighbour range with the fastest hull's look-ahead.
  A sensor pass also visits every target whose track is not idle (`sensors::TrackTable`
  keeps the set per observer; an idle track out of reach would not change), so contacts
  being lost and progress fading are handled as before. The visual culling bound includes
  the fog term (the range is at most the visibility blend of the bound), which cuts most
  pairs in fog. `SimState::set_brute_force_pairs` runs every pair: tests `broad` (270
  synthetic units, dusk and night, fog, units jumping out of reach, collisions) and
  `real_broad` (the convoy mission alone for 5 min and with three copies of its ships for
  1 min) compare the events of every tick and the final state; the save text and every
  event over 10 min of the convoy (and 2 min of 161 units) are identical to the build
  before the change.
- **Visual passes on the worker pool:** from 128 units the observers' passes go in blocks
  of 16 observers to the shared worker pool (`opensh_core::parallel::for_each`: threads
  started once; the tick's own thread takes blocks at once and the pool's threads join as
  they wake, so no block waits for a thread to start); each block writes only its
  observers' rows and its own events, joined in block order (observer order), so the
  results do not depend on the thread count (`broad`, `real_broad` compare with the serial
  pass over every pair). Before, threads were started every tick from 256 units: on a
  loaded machine a started thread that waited for a core stalled the tick. Measured with
  `sim_scale_n` (sensors' median per tick, µs, before → after, three alternating runs on a
  machine shared with other builds): 161 units 352–362 → 168–316; 321 units 480 on the
  quietest run, 3106–3777 under load → 376–613; the 321-unit tick 1173 → 1019 µs quiet.

Scaling, `sim_scale_n` (local harness: copies of the convoy's ships 4 km apart, stock,
median tick of 2000, mean µs per system; contended machine, before and after alternately):

| Units | Tick before → after (µs) | × real time | Sensors | Collision |
|---|---|---|---|---|
| 41 | 152–154 → 95–151 | 330 → 340–530 | 59–63 → 41–69 | 4–5 → 2–3 |
| 81 | 309–448 → 322–388 | 110–160 → 130–155 | 209–252 → 163–230 | 10–13 → 5–7 |
| 161 | 1726–1832 → 970–990 | 27–29 → 51–52 | 1099–1582 → 426–474 | 44–51 → 11–12 |
| 321 | 5994–6138 → 1364–1415 | 8 → 35–37 | 5811–7141 → 616–851 | 207–250 → 21–23 |

At 321 units one thread gives 1718–1772 µs (sensors 1179–1245). Physics is now the
largest system from 161 units on (≈ 1.9 µs per unit, linear). `stress_sim_tick_41_units`
(stock): 249–273 → 212–263 µs per tick, sensors 72–80 → 47–54 µs; contacts gained and
lost unchanged (1289/96).
- **The mod packs' campaign patrols** (the career soak, `documentation/game/tests.md`,
  "Soak"): leaving Brest, OAE and GWX run some 80 units against stock's 10, and a tick
  took 0.65–0.72 ms on a loaded machine (stock 0.04–0.13), mostly hazards and physics.
  *Hazards*: every hull was tested against every one of the 450–540 campaign minefields
  and nets, each test taking the field's bounds anew (some 80 × 500 bounds a tick); now
  the bounds are taken once a tick (one per field) and the broad phase pairs fields with
  the hulls in reach (`hazards.md`, "Cost"). *Physics*: about 13 hulls within 3 km of the
  boat in the harbour ride the detailed sea (2048 components, three passes per sample);
  the hulls due a sample now go through the components together, eight stations to a pass
  instead of three stations in four lanes each (`sea.md`): the same samples and
  arithmetic, a pass per hull 125 → 79 µs in a microbenchmark on a loaded machine. On the
  worker pool these samples were slower on a loaded machine (0.65 against 0.23 ms in the
  same run), so they stay on the tick's thread. Soak 1942 seed 2, four simulated hours,
  before and after interleaved one run at a time under the bench lock (two rounds): the
  hazards' share of a tick at 2 h 0.11–0.22 → below 0.02 ms in every pair; the whole tick
  OAE 0.43 (one disturbed run 2.63) → 0.31–0.46 ms, GWX 0.38–0.60 → 0.26–0.30 ms; wall
  seconds per simulated hour (median) OAE 33.3 (62.3) → 27.0–35.7, GWX 37.7–48.3 →
  21.8–30.7. Runs of one build differ by up to 1.8× even so: the physics gain lies within
  that spread, the hazards gain does not. (Earlier side by side on a loaded machine:
  OAE 49.7–53.4 → 33.8–36.9, GWX 38.9–51.4 → 22.3–33.5.) The traces of the pilot (every
  10 s), the round trips and the summaries are identical to the build before, a patrol
  lost to mines included.
- **Per-tick allocations:** the systems' per-unit lists (visual and acoustic terms, the
  tick's orders, the warning receivers' emitters, a torpedo's targets, the shells landing,
  a convoy's members on station, the AI's evasions and runners, the alarm's ships and
  alerts, avoidance's hulls and neighbours, collision shapes and last tick's contacts, the
  tick's explosions and hits, the escorts' fixes, alarms, pattern launches, charges going
  off and radar echoes, the aircraft's radar echoes, the radar intercepts, the men
  collapsing from foul air) live in
  reusable buffers on the state (`SimState::scratch`, not saved) instead of new `Vec`s
  each tick; gun target choice filters lazily (no lists, no boxed closures); a torpedo
  borrows its class parameters; radar sets are shared (`Arc`; a `RadarSet`'s name is an
  `Arc<str>`, so cloning a set or an aircraft view allocates nothing), warning receivers'
  bands and snorkel use are resolved when the set is fitted; an escort keeps only its
  sonar's lowest elevation, not a copy of the set; supplies copy the few class values they
  need (`supplies::Plant`) instead of cloning the boat's parameters; a ship looking for torpedo wakes takes
  the nearest threat without building the list; the player's boat is cached
  (`SimState::player`: kept by `spawn`, refreshed at each tick's start and after a
  restore); the convoys' reactions and the AI alarm read only the tick's own events
  (`events[first..]`). Damage and the escorts' alarms read every event of the tick in the
  list, also those a caller queued before the step (tests queue torpedo hits that way).
  Results are bit-identical (same events, same save text, same snapshot over 30 minutes).
  Counted with a counting allocator with the boat surfaced, firing torpedoes and guns:
  the stock convoy single mission (51 units) 50.5 → 15.3 allocations per tick, the academy
  convoy attack (18 units) 27.2 → 13.5, the night attack multiplayer mission (33 units,
  escort-heavy) 106.6 → 80.2. What remains is in damage upkeep and flooding, crew,
  fire, physics and the convoy guide.

## Who moves what
- `physics`: ships and submarines (engines, rudder, speed, turning, depth, diving, pitch/roll).
- `air`: aircraft (flight, patrols, attack runs) and the stores they drop until they reach
  the water.
- `guns`: gun mounts and the shells in flight.
- `weapons`: torpedoes (run, depth keeping, range, hit tests against hulls).
- `damage`: reacts to hit events; hull integrity, flooding, sinking (it may drive the
  sinking motion of a wreck through `bodies`).
- `sensors`: contacts (visual first).
- `ai`: orders for AI units (waypoints).
- `attention`: when the game should slow time compression (reads events only).
