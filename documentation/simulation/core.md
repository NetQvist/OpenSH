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
| Inputs | `Order { unit, command }`, applied at the start of the tick; AI emits the same orders. Game rules that change the simulation come as orders too (`Command::HoldFatigue` for a data set's compression rule): the simulation never reads time compression or wall time, so replaying the same orders gives the same state. |
| Tick order | weather → daylight → detail levels (`detail`, "Detail levels" below) → orders → AI (helmsmen, then escorts, which append their own orders) → collision avoidance → ramming → orders applied → physics → sea floor (`seabed`) → collisions → hazards (mines, nets, survivors: `hazards`) → aircraft (`air`) → weapons → guns → land defences (`land`) → ASW (depth charges, aircraft stores in the water) → damage → the fittings' reactions to hits and collisions (`fittings::react_to_events`) → sensors → TDC → crew → mission script (`mission::script`), then attention (`step.rs`; attention only reads the tick's events). |
| Outputs | `SimEvent`s per tick; `Snapshot::capture` for render, UI and audio. |
| Realism | `SimState::realism` (`realism::Realism`, the 17 switches of `GameplaySettings.cfg`; default and mission default = the data's `[Normal]` preset: limited batteries, limited O2, realistic repair time, realistic sensors, dud torpedoes; stock 29 %, OAE 32 %, GWX 36 %). Set with `SimState::set_realism`: the TDC takes manual targeting, physics limited batteries (off: no drain); the rest (map contact updates, cameras, noise meter, officer assist) is for the game, shown as `PlayerView::realism`. `RealismSettings::load` gives the four presets and the percentage weights. |
| Snapshot for the screens | `UnitView`: `launcher` (a torpedo's boat), `category` (`ShipCategory` merchant / warship / submarine / other from the class and cfg `UnitType`), hull `length` and `beam`, `shaft_rpm` (`snapshot::shaft_rpm`: signed shaft revolutions, engine throttle × the driving plant's rated `eng_rpm`, or flank knots × 28 / 8 without one, *our choice*; for the propellers), `shaft_share` (`snapshot::shaft_share`: the throttle's magnitude, the share of the rated revolutions the screws turn at, 0 to 1; for the propeller wash). `PlayerView`: `salvo_pending`, `reserves` (bow, stern), `realism`, `answered_telegraph` (`PhysicsState::answered`: the answering needle) and `ordered_rudder` (`PhysicsState::ordered_rudder`); per tube (`TubeView`) `guidance` (`GuidanceKind` straight / FaT / LuT / acoustic), `pattern_legs` (FaT data legs), `torpedo_speed` at the TDC speed setting, `solution` (the tube's own gyro angle, run time, distance, `solution_valid()` = gyro and range within limits; from its own mouth and facing, without the salvo fan), `reload_stopped`. |
| Randomness | Only from `SimState::seed`, mixed with tick and unit id (no global RNG, no call-order dependence). |
| Platforms | Deterministic on one build and platform. `f64` `sin`, `cos`, `atan2`, `exp`, `powf` and the like come from the platform's maths library, whose last bits differ between platforms (Windows, Linux, macOS, other CPUs); `+ − × ÷` and `sqrt` are exact (IEEE 754). Saves hold the state, not a replay, so a save loads anywhere; a cross-platform lockstep or replay (multiplayer) would need its own portable maths (a pure-Rust `libm` or fixed point) for those functions. |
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
  hydrophone and sonar the set's maximum range; collisions the hulls within twice the
  largest half-diagonal of each hull in play; avoidance the neighbour range with the
  fastest hull's look-ahead, and the minefields and nets near a hull from the hazards'
  index of fields (`hazards::near_fields`). Searchlights gather the ships and surfaced
  boats once a tick, not once per light. The weather's visibility at each unit works out
  the conditions "here" once a tick (`weather::visibility_field`). The detail check finds
  hostiles within reach from an index of the units and lists the running torpedoes once,
  and works out the sight terms between the player and a unit only within either's reach
  of any target. The sensors' and acoustics' per-unit values are worked out for the units
  in play only (every other row gets what a unit out of play gets), and a unit's contact
  class and kind once, when its row is added.
  A ship at rest is not stepped: when a step left her row and body unchanged to the bit,
  and nothing it reads has changed since, the next would too
  (`physics::step_ship_unless_at_rest`; the brute-force comparison steps every ship).
  A sensor pass also visits every target whose track is not idle (`sensors::TrackTable`
  keeps the set per observer beside its sparse row of tracks, `broad::SparseRow`; an idle
  track out of reach would not change), so contacts
  being lost and progress fading are handled as before. The visual culling bound includes
  the fog term (the range is at most the visibility blend of the bound), which cuts most
  pairs in fog. `SimState::set_brute_force_pairs` runs every pair: tests `broad` (270
  synthetic units, dusk and night, fog, units jumping out of reach, collisions) and
  `real_broad` (the convoy mission alone for 5 min and with three copies of its ships for
  1 min) compare the events of every tick and the final state; the save text and every
  event over 10 min of the convoy (and 2 min of 161 units) are identical to the build
  before the change.
- **Visual passes on the worker pool:** from 128 observers that look (alive and in play,
  not every row of the state: see "Long patrols" below) the observers' passes go in blocks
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
  the bounds are kept with the fields and each hull looks up the fields in its reach
  (`hazards.md`, "Cost"). *Physics*: about 13 hulls within 3 km of the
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
- **Long patrols** (the career soak with every tick timed, `documentation/game/tests.md`,
  "Soak"; GWX 1942 seed 1, four simulated days out of Brest towards the Caribbean, and
  stock 1942 seed 1, a whole patrol): units are never removed from the state, so a patrol
  keeps a row for every unit it ever streamed in (GWX: 230 after four days, 291 after ten,
  with 5–40 in play), and three costs grew with those rows or with the war's age instead
  of with the units in play:
  - *Sensor tracks*: every row of the visual, hydrophone and sonar tables was grown to the
    number of units each tick, the dead and removed observers' too: memory grew with the
    square of the units ever streamed in (the heap per unit in play doubled over ten GWX
    days). Rows were then kept short for observers that did not look; the rows of those
    that look stayed as wide as every unit ever streamed in (see "Removed units' rows"
    below for the sparse rows that replaced them). The save writes each row's logical
    width (`TrackTable::widen`), so the save text is unchanged.
  - *Visual passes on the pool*: the pool was taken from 128 rows, so from about a day and
    a half into a GWX patrol every tick handed the visual pass to the worker pool with a
    handful of units in play (sensors 0.07–0.08 ms a tick with 1–3 units in play, and the
    pool's stalls on a loaded machine in the 99th percentile). The threshold counts the
    observers that look (alive, in play).
  - *Campaign placements*: each streaming update asked the campaign for four or five areas,
    each dead-reckoning every group touching it from its start along its route; patrol
    routes with chance loops walk every leg since they put to sea (GWX, 4.8 hours: 168
    million legs, 5.4 s, about 20 ms an update). `Campaign::spawns_in` keeps the
    placements of the last two times asked (`campaign/layers.md`, "Streaming").

  - *Removed units' rows* (OAE 1943 seed 1, a career patrol of 3.9 days: the soak reported
    `MEMORY`, +5.5 MB a simulated day in the second half): the simulation's share of the
    growth was about two thirds (sensors the most). A unit taken out of the scenario kept
    its three sensor track rows (visual, hydrophone, sonar: a row as wide as the units there
    were when it last looked, some 100 bytes a track), its entries in the sound-report and
    ping maps and, for an aircraft, its stores, route and radar tracks.
    `SimState::release_unit` (called by `mission::remove_units` and when an aircraft lands)
    frees them (now every system's rows, "Every system's rows" below); the rows and ids
    stay, and so does a row's saved width. After: no `MEMORY` problem, the heap follows the units in play
    (hour 24: 72.8 → 69.4 MB, hour 42 with 9 units in play 67.9 MB), +4.0 MB a day in the
    second half (the patrol ended in a loss in a busy last day), heap per unit in play 0.69
    → 1.04 MB first to last quarter (the limit is 1.5×). The presentation's trackers
    (effects, ships, marks, combat), the event log and the world's log were measured and
    stay flat.
  - *Sparse track rows* (the same run): the visual, hydrophone and sonar rows of the
    observers that look were as wide as every unit ever streamed in. Each row is now a
    `broad::SparseRow` (sorted target ids and their tracks): it holds only the tracks that
    are not at their default, so a target the observer never saw or heard takes no room. A
    pass walks the row with a cursor in target order (`SparseRow::seek`, inserting a fresh
    track only if the visit touched it); lookups outside the passes are binary searches.
    The save text is the dense table's (each row's logical width and its touched tracks),
    so saves load both ways. The two builds side by side, two rounds: the hourly state
    hashes (93) and the end state's save text identical; 4 of 4 save round trips; the
    sensor tables at the end (389 units ever, 19 in play) 2.2 → 0.55 MB (the state's
    clone), heap at the end 75.8 → 73.0 MB, second half +4.0 → +2.7 MB a day.
    `stress_sim_tick_41_units` (two rounds, quiet machine): sensors 31.4–34.6 →
    32.6–36.4 µs a tick (the visual pass +1.5–2 µs, the acoustic passes −0.3 µs), the tick
    93.6–98.6 → 94.8–100.6 µs; contacts gained and lost unchanged in every set.
  - *Every system's rows* (the same run): each system kept a row per unit ever streamed
    in, its lists and fits included (dropping each part of the state at day 1 and at the
    end, 221 → 389 units ever: +4.0 MB, guns +1.4, damage +0.5, sensors +0.4, AI +0.26,
    escorts, aircraft, collisions, physics, weapons and fires +0.13–0.19 each; about 22 KB
    a unit). A unit removed for good is now *released* (`SimState::release_units`,
    `UnitInfo::released`): every system frees its row down to the inline values (guns:
    the mounts; damage: compartments, equipment, zones, the ship flooding model, keel
    strain; sensors: tracks, hydrophone and sonar sets, radar, warning receiver, decoy
    type; AI: helmsman and route; escorts: launchers, radar, tracks, a held salvo;
    weapons: tubes and stores; fire: zones and fires; aircraft: stores, route, radar), the
    other observers drop their idle visual, hydrophone and sonar tracks of released
    targets, and a listener out of play keeps no room for radar intercepts. Every system
    acts on live units only, so nothing that runs reads these rows again; a sinking wreck
    keeps its sinking motion and hull damage, and a gun's mounts wait for its last round
    in flight to land (the round takes its calibre from the mount). Not released: a unit
    the mission script can still bring back (held back, its group not yet entered,
    `MissionScript::may_return`; a delete event before the spawn, never in the data).
    Nothing else brings a removed unit back: campaign groups that leave come back as new
    units with new ids, and a landed aircraft is done. Collisions keep per class, not per
    unit, and physics, sea floor, avoidance, ramming, TDC, supplies, fittings and detail
    rows have no lists: those stay, and so do the freed rows' inline values (damage
    1.15 KB, an escort's 0.64 KB, …; about 6 KB a unit, the tables' widths). At the end
    of the run (389 units ever, 331 released, 19 in play) the systems' tables (their
    clones, MB): damage 0.66, sensors 0.55, escorts 0.30, weapons 0.23, physics 0.22,
    aircraft 0.18, AI 0.15, hazards 0.14, guns 0.12, fire 0.10, the rest below 0.06 each;
    about 3 MB in all, 7.6 KB a unit ever with the live units' lists.

    Before → after, the same run (two runs, one each): heap at the end 73.1 → 69.8 MB,
    second half +3.0 → +2.4 MB a day, heap per unit in play first → last quarter 0.68 →
    1.03 against 0.67 → 0.99 MB. What still grows in the second half is the traffic: the
    heap is flat while the patrol is quiet (hours 42 to 72, 266 → 270 units ever,
    3–9 in play: 67.4 → 67.8 MB before, 65.2 → 65.6 after) and rises with the units in
    play off Brest at the end (9 → 23). The state's save text every simulated hour (93
    hours, `OPENSH_SOAK_DUMP` with the texts) differs only in the released units' own rows
    and `released=1` lines and in other observers' visual tracks of released targets; every
    live unit's rows, every body (the released units' too), the campaign streaming and the
    end are identical (the same patrol, lost to the same destroyer at 93.2 h); 4 of 4 save
    round trips. `stress_sim_tick_41_units` (two rounds under the bench lock): 98.0–98.2 →
    97.3–98.2 µs a tick, contacts gained and lost unchanged (1284/91).

  Before → after, the two builds run side by side under the bench lock on a machine
  shared with other agents' work (four soaks at once), two rounds; tick = the step and the
  streaming (µs); reached = the compression the game reaches asking for ×1024 (the drops
  and the tick cost, `tests.md`); heap at the end and its growth over the second half. The
  state's hash every simulated hour and the end state's save text are identical between
  the builds in every run (`OPENSH_SOAK_DUMP`).

  | Run | Tick median | Tick 99th | Tick mean | Sensors (ms/tick) | Streaming (ms/tick) | Reached | s per sim. hour | Heap at the end; growth |
  |---|---|---|---|---|---|---|---|---|
  | GWX, 4 days | 135 / 116 → 106 / 91 | 555 / 456 → 503 / 456 | 204 / 161 → 177 / 137 | 0.070 / 0.055 → 0.041 / 0.033 | 0.014 / 0.011 → 0.008 / 0.006 | ×227 / ×282 → ×259 / ×326 | 11.7 / 9.9 → 9.0 / 7.4 | 88.1 MB, +5.1 MB/day → 71.5 MB, +1.3 MB/day |
  | stock, a patrol (2.9 days) | 22 / 21 → 23 / 21 | 190 / 149 → 199 / 156 | 69 / 44 → 69 / 44 | 0.012 / 0.007 → 0.012 / 0.008 | 0.005 / 0.003 → 0.004 / 0.003 | ×551 / ×710 → ×551 / ×709 | 4.7 / 3.2 → 4.8 / 3.1 | 43.8 MB, +2.5 MB/day → 42.9 MB, +1.3 MB/day |

  Stock keeps under 128 rows and walks few chance loops, so it is unchanged. In GWX the
  costs that remain are the harbour's (the first hours off Brest: 83 units, a tick's
  mean 0.6–0.8 ms, of it physics 0.3–0.4 ms, nearly all the hulls' samples of the detailed
  sea, already exact and SIMD; `sea.md`) and the streaming update itself (about 9 ms a
  minute of game time, the next update's placements). The ten-day GWX patrol before the
  change: 291 rows, heap 61.5 → 102.5 MB, sensors 0.106 ms a tick over the run (0.79 ms in
  its busiest hour), ×241 reached.

- **Hull waves near the player** (Physics → "Sea"): the hulls within 3 km of the player's
  boat took their samples from the detailed sea at the drawn points (2048 components, two
  displacement steps and the height pass), and that was 55–60 % of the convoy tick
  (`stress_sim_tick_41_units`: sampling 125–140 µs of 200–250). Now only the boat itself
  rides the detailed sea (the other hulls the cheap one, `sea.md`), and its stations start
  from the displacement the last sample found, one step instead of two, closer to the
  drawn height than before. Before → after, two interleaved rounds under the bench lock
  (µs per tick): stock 242–271 → 160–161, OAE 262–315 → 161–162, GWX 257–271 → 158–203;
  physics 153–192 → 71–87. Contacts gained unchanged in every set; contacts lost unchanged
  in OAE and GWX, stock 57 → 91 (the boat's own samples moved by millimetres). Not to the
  bit the build before.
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
- **Removed units' rows** (the quiet sea after a long patrol): ×1024 is 20 480 ticks a
  second, 49 µs a tick with the streaming, and the game only asks for it on a quiet sea
  (the data caps compression near land and on contact). There the player's boat is
  often alone, but the state still holds a row for every unit the patrol ever streamed in,
  and the systems walked them all: sensors filled their per-unit terms, every loop over
  the units visited the removed ones to skip them. `SimState::live_ids` gives the rows not
  removed (the list taken again at each tick's start when a unit was removed or brought
  back; rows spawned since come too), and the per-unit loops whose body skips the dead
  walk it instead; `scratch::fill_live` fills a per-unit buffer with the removed rows'
  value and computes only the live ones. The sensors also skip a removed observer with no
  track to fade, and the visual pass takes a removed target's velocity only when a track
  of it is still not idle. Exact: the saved state after the benchmark is identical to the
  build before in every set. `stress_sim_quiet_sea` (`stress_sim.rs`, release, ignored;
  the convoy mission's boat alone, its ships streamed out, then the mission's groups
  streamed in for a minute and out again until 281 rows; µs per tick over five minutes,
  mean / best 30 s window, two rounds before and after alternately under the bench lock
  and a third run of the change alone):

  | Set | 41 rows | 281 rows before → after | Sensors (best window) |
  |---|---|---|---|
  | stock | 24–29 | 84–85 / 78–81 → 45–47 / 40–45 | 37–38 → 9–10 |
  | OAE | 26–42 | 84–128 / 77–89 → 45–90 / 37–62 | 35–42 → 8–11 |
  | GWX | 23–47 | 80–170 / 63–97 → 44–48 / 35–45 | 29–43 → 8–10 |

  The test asserts the best window under 60 µs. What the removed rows still cost (some
  20 µs at 281 rows) is spread over the systems' per-unit tables (fire, damage, crew,
  ASW, guns), each a few nanoseconds a row.
- **Streaming ahead** (a patrol's streaming update, once a game minute; `game/threads.md`,
  "Data on the simulation thread"): the update placed the campaign's groups for the next
  update's time to read their classes ahead, and every tenth update headquarters' report
  scan placed every group in its reach, both on the ticking thread (GWX 1942, timed inside
  the update: about 16 ms an update, of it 7.8 for the read-ahead's placements and 5.4 for
  the scans, each scan some 55 ms). A worker now makes both for the next update's time; the
  update finds them in the campaign's placement memo: 2.6 ms left on the thread (spawning
  the units 1.2, the streamer's own query 0.6, the rest of the world update 0.5). The
  career soak, one day, 1942 seed 1, HEAD and the change side by side: the state's hash
  every simulated hour and the end state's save text identical in both sets; the ticks
  over 1 ms whose slowest part is the streaming GWX 1491 (20.1 s in all) → 720 (1.7 s),
  stock 292 (9.4 s) → 169 (2.1 s); stock reached ×730 → ×783 asking for ×1024. The first
  day of a GWX patrol is the harbour's (×160–163 either way).

## Detail levels (`detail`)

Inside the streaming bubble (`campaign/living-world.md`) every unit used to get every
system whether or not anything could perceive it. Each unit now has a level
(`detail::Detail`), decided by what can be perceived, never by the render camera
(`instructions/code-conventions.md`, "Camera state never feeds world state"):

| Level | Who | What it gets |
|-------|-----|--------------|
| `Full` | every unit in play; the player's boat, aircraft and torpedoes always; every unit when there is no player boat | every system |
| `Kinematic` | a ship or AI submarine out of play | once a simulated second (`physics::kinematic::FAR_TICKS`, spread by unit id; its helmsman steers on that tick): the helmsman's or the convoy's course and speed orders, the speed with the hull's own speed dynamics and the turn's drag, the heading turned towards the ordered course at the steady rate of a full rudder (a rudder order without a course: that rudder's steady turn, the order kept; neither: straight on), the position along the arc (`step_ship_far`: engines answering at once, no rudder movement, heel, pitch or wave motion; a boat keeps her depth, a depth order waiting until she is in play). Coming into play, a unit below the floor or inside a hostile minefield is let out unharmed as one placed there (`detail::enter_play`; `simulation/sea-floor.md`, `simulation/hazards.md`). Far off only where it goes counts: over an hour and a half a lone ship ends within a few hundred metres (about 1 % of the way) of where full detail puts it (`tests/it/detail.rs`). No sensors as an observer (its contacts fade as out of sight) and nothing shown to any observer's eyes or ears (it is beyond every reach), no damage upkeep (it is whole: any damage brings it into play), no avoidance, ramming, escort AI or radar sweep, no guns, no floor or minefield checks, no collisions with another ship out of play |
| `Group` | the members on station of a convoy out of play | nothing of their own: the convoy's guide runs the route with its zig-zag, wheels, emergency turns and storm limit (`convoy`), and the members ride their stations at the formation's course and speed |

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
- a hostile unit (`sensors::acoustic::hostile`) and it are within either's reach of any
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
(its sensors look and listen, `DetailState::observes`) only while a hostile unit is within
either's reach of any target (the same test, reaches and margins as for play) or while it
is engaged, and for `hold` after the last such check. Otherwise it stays a target for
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
a reason to, and the grouped convoys are saved (`[sim detail]`, `saves.md`; a save without
the watching table loads with every unit watching until the next check): a loaded patrol decides and moves exactly as the saved one.
Everything is decided from the state, in unit order, with no clock or camera.

**Against full detail** (`tests/it/detail.rs`, the same synthetic scenario with full detail
forced on; a 3 × 3 convoy with four escorts passing the stopped boat at 8 km, a lone
merchant turning 90° out of play):

| Measure | Tolerance | Measured |
|---------|-----------|----------|
| Convoy guide when the group comes into play (at 25.8 km) | 100 m | 35 m |
| Merchants / escorts then | 200 m / 300 m | 79 m / 81 m |
| Lone ship after a 90° turn out of play, when it comes into play | 120 m | 51 m |
| The player's first sightings of each ship (same ships) | 15 s | 9.9 s |
| The escorts' first contact with the boat (same escorts) | 10 s | 5 s |
| Collisions (same hulls), depth-charge patterns | 10 s, equal | 5 s, equal |

The speed differs from full detail only in the engines' ramp (out of play they answer at
once) and the turn's speed loss after a hand-back; a group keeps exact station, where the
members at full detail lag and weave about theirs.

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
