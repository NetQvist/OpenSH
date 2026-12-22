# Simulation performance

How the tick stays cheap with many units: broad phase, visual passes on the worker pool, long-patrol memory, sparse rows. The detail levels are in `detail-levels.md`; the contract is in `core.md`.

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
- **Visual sensors:** what a target shows (silhouette, top, its light) and
  the observer's eye terms are computed once per tick instead of once per pair; a pair
  beyond its eye's band and horizon (squared distance first) skips the exact rule. Both are exact. A contact the
  player's watch holds in sight is re-evaluated every 5 ticks (`HELD_RECHECK_TICKS`,
  staggered by observer and target) and kept in sight in between: its loss is noticed at
  most 0.2 s late against the 60 s it is kept anyway. Contacts being gained are evaluated
  every tick (detection times unchanged). An enemy eye looks at its rounds only (about once
  a second), at its held contacts too, and keeps them in between. In a convoy by day nearly
  every pair is in sight, so the two carry most of the gain.
- **Hulls that hide contacts** (`blocking::Screens`): the hulls in play are noted once per
  tick, and only a look that would catch a contact is tested against them, by place and
  height before any angle.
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
- **Ships' zone plans** (`damage::flotation`): how fast a ship can go is asked by her
  convoy, her engines and her rudder several times a tick, and each answer went through the
  names of her hundred or so zone boxes for her engine rooms, screws and rudders. Now a ship
  whose boxes are all whole and dry, as nearly every ship is, answers without looking at
  them; a box that takes no water is passed over before its zone is looked up, and the crush
  check turns her hull once, not once per box. Before → after on a loaded machine
  (`stress_sim_tick_41_units`, stock, µs per tick): 3095–3479 → 497–551, orders 1133–1280 →
  96–108, damage 426–472 → 47–56; contacts gained and lost unchanged. Run ahead of the other
  programs (high priority) the step takes 389–391 stock, 289–292 OAE and 292–296 GWX.
- **Long patrols** (rows kept for every unit ever streamed in, the removed units' rows,
  their per-row work, streaming ahead): `performance-long-patrols.md`.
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
- **Allocation-free orders and escort stages:** the helmsmen's orders, the alarm, the
  escorts' thinking and alarms, the charges and the guns no longer rescan every row ever
  streamed in per unit, nor allocate per tick. A ship out of the fight
  (`asw::dropped_out`, asked up to four times a ship a tick) first asks whether any
  compartment holds water (`DamageState::holds_water`) and stops after the heel test
  when none does: a dry hull's flotation sum and flooded share are 0, under both limits,
  so the compartments' list and the class's flotation boxes are looked up only for a
  flooding ship. The running torpedoes a lookout can see (`weapons::wake::fill_running`)
  are listed once where the helmsmen's dodges and the escorts' sightings start: with none
  the per-ship sightings are skipped, and otherwise each ship looks at that list
  (`sighted_among`, `nearest_threat_among`, same order, same pure test) instead of every
  row; a dead row gets no dodge worked out (its lookouts watch nothing). The escorts keep
  the rows not on patrol in a list while they think (each escort's turn changes only its
  own row, so the list is brought up to date after each turn): the count of hunters of a
  boat and "another escort leads the attack" walk that list instead of every row. An
  escort's own fix stops at the first quality that has one (the lower ones never win,
  and they are pure reads and stateless rolls). The hulls a charge may strike are listed
  only while a charge is in the water. The player boats' list, the boats' gun crews and
  each boat's flak mounts' levels (worked out once a unit, not once a mount) go to reused
  buffers, and the tick's refresh of the player boats and the live rows is one pass over
  the units. The helmsmen's per-row values (out of the fight, dodges, runners), their
  steering loop and the alarm's ship mask walk the live rows only, the alive submarines
  (and, in the alarm, the surfaced ones) taken once instead of once a runner or armed
  merchant: each of these skips a unit not alive before it changes anything, and a unit
  alive is never removed. Every change only skips work that is a no-op or reads the same
  values in the same order, so events, random draws and the state stay bit-identical.
- **Collisions in big harbours** (the career soak leaving Brest; `collisions.md`, "Quays
  and piers"): every hull in play asked the quays for the walls within her reach every
  tick and tested each of her boxes against each of them. The packs' Brest has far more
  walls than stock's (OAE 368 724, GWX 4 765, stock 3 714): in OAE some 700 walls lay
  within the reach of a hull at a quay, 35 hulls in play asked (each answer some 16–20 µs:
  finding the harbours, their cells and the distances) and some 280 000 box–wall tests ran
  a tick. Now a hull's walls are asked with 25 m to spare (`statics::WALL_SLACK`) and
  kept per hull in play; each tick takes the walls within her reach out of the kept
  answer until she leaves it, a hull lying still (origin, reach and bound the same to the
  bit) keeps last tick's lists, and only the walls that reach her bound (widened by 1 mm)
  meet her boxes. The same walls in the same order and the same contacts (the source
  gives exactly the walls within the radius, in an order of the walls' own; every box
  lies in the bound). `stress_soak_harbour_profile` (1942 seed 1, three rounds of 200
  ticks, µs per tick, the two builds one after the other): collision OAE 1 431–4 009 →
  14.5–15.5, GWX 402–507 → 15.8–18.6, stock 4.6–5.2 → 0.5–1.5 (the base's spread is the
  loaded machine's). The soak's first 0.1 day (2.4 simulated hours, the harbour): hour 0
  tick mean OAE 1 750 → 164, GWX 548 → 150, stock 45 → 43 µs; collision OAE 1.559 → 0.015,
  GWX 0.394 → 0.013 ms a tick; wall time OAE 359 → 55 s, GWX 107 → 34 s, stock 12 → 11 s
  (the OAE Brest build's 14 s included). The state's hash every simulated hour and the end
  state's save text are identical in all three sets (`OPENSH_SOAK_DUMP`).
- **Mission loading** (`mission::load_mission_bytes`; timed with
  `tests/it/real_load_profile.rs`, kept out of the test list: every mission of a set
  loaded with one catalogue, as the real-data tests do, or with `OPENSH_LOAD_FRESH` each
  with its own under a shared-data hold, as the game does). The load holds the shared data
  itself (`opensh_assets::shared::hold`), so tests and tools share it too; a submarine's
  assembled boat model (some 0.1 s in GWX) is built once per load for all its readers (the
  class, the escorts' tower box; `data::boat_model`, keyed by `shared::file_key`, the `SNK`
  snorkel mounted); a mission's classes and boat
  models are read side by side on up to 8 threads before the spawn (`UnitCatalog::preload`), and
  a catalogue keeps its classes and submarine fits (`load`, `submarine_fit`) and holds the
  set's tables (anti-submarine library, lamps, `HazardConfig::shared`, library scan;
  `hold_set_tables`, on the combat libraries' thread). Mean per mission, two interleaved
  rounds under the bench lock (within 2 %): one catalogue stock (38 missions) 199–201 →
  47–48 ms, OAE (12) 785–786 → 155–158, GWX (231) 808–812 → 166–167 (the run 187 → 38.5 s);
  a catalogue each, as the game (GWX: 80 missions) stock 94 → 86, OAE 458–462 → 405–411,
  GWX 436 → 355 ms. Before, a GWX run with one catalogue and no hold spent 31 % on the
  classes (mostly boat models), 38 % on the anti-submarine fits (the tower box's model, the
  library), 14 % on the guns. Still costly: the player's boat model, the guns' fits per
  class (`GunLibrary::unit_guns`); over many missions the tower box's boat model per
  mission (a catalogue keeps no models: they are large). The save text and the `Debug`
  text (hash maps sorted) of all 281 missions of the three sets, with one catalogue and
  with one each, are identical to the build before.

## Transit compression

The transit levels (×2048 to ×8192, `../game/threads.md`, "Time compression") ask for
40 960 to 163 840 ticks a second. The simulation thread runs what fits: a batch stops after
`BATCH_BUDGET` (16.7 ms) of wall time, the backlog beyond one batch is dropped, and the
HUD's readout shows the achieved rate. `real_transit_ticks_per_second`
(`opensh/src/sim_thread/tests.rs`, ignored, release; the thread's batches on the wall clock at
×8192 for 5 s, every publish taken, beside the bare `step` on the same state for 5 s; one
run per set on a machine loaded by other builds, so the absolute values are low and spread
widely):

| Set | Open sea (the built-in slice, 2 units): thread / bare step, ticks a second | Convoy single mission (41 units): thread / bare step |
|-----|----------------------------------------|-------------------------------|
| stock | 23 456 (×1173) / 17 401 (×870) | 355 (×18) / 482 (×24) |
| OAE | 23 240 (×1162) / 17 154 (×858) | 511 (×26) / 509 (×25) |
| GWX | 9 863 (×493) / 16 574 (×829) | 213 (×11) / 391 (×20) |

The thread reaches about the bare step's rate (the batches' publishes and checks cost
little beside the ticks); the spread between the two columns is the loaded machine's. At
the convoy's tick on a quiet machine (95–230 µs, above) the thread gives some 4 300 to
10 500 ticks a second (×220 to ×530): in a convoy even ×1024 runs at the achieved rate,
and the transit levels only pay off in open sea with few units in play, where nothing calls
for attention anyway.
