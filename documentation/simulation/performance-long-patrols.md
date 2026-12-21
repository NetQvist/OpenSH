# Simulation performance: long patrols

How a long patrol's cost and memory follow the units in play rather than every unit it ever
streamed in, and the soaks that hold a patrol of any length to a written bound on its heap.
The tick's other costs and the measuring harness: `performance.md`; the career soak that
measures these: `documentation/game/tests.md`, "Soak".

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
  - *Spent units in play, formations, lights*: what was released went only with a removal,
    and four kinds of rows never were. A torpedo that ran out or went off belongs to no
    group and was never removed; a lost ship's wreck stays in play until her group leaves
    (a group of wrecks leaves by where they lie, so where the patrol fought it stays for
    days); a convoy formed for every campaign group that entered kept its members, route,
    zig-zag and hit times for the rest of the patrol; and a ship's searchlights (and a
    land group's site lights) stayed in the light list, walked every tick, after the ship
    or site had gone. Now, once a simulated second at the end of the tick
    (`SimState::release_spent`, after the mission script): a spent torpedo, and a lost ship
    or boat whose wreck is at rest (`DamageState::at_rest`) with nothing burning or about
    to (`FireState::idle`), is released as a removed unit is (`UnitInfo::released`; not
    removed: it stays in the snapshot as it was, and the other observers drop their idle
    tracks of it, which no pass visits: a pass skips targets not alive); never a player's
    boat or a unit the mission script may bring back; a formation whose members are all
    released frees its members, route, zig-zag and hits and the members' index entries
    (`ConvoyState::release_done`, the id and guide stay); a released ship's lights and a
    removed land group's site lights leave the list (`SearchlightState::release`,
    `land::remove_group`). Every system acts on live units only, so nothing that runs
    changes: the tests run each case beside a state that keeps the rows
    (`SimState::set_keep_spent`, test only) and compare the snapshot every 5–10 s and all
    events (`spent_torpedoes_give_back_their_rows_and_change_nothing`,
    `a_wreck_at_rest_gives_back_its_rows_and_changes_nothing`; a wreck is released some
    minutes after her loss, at rest); `a_convoy_streamed_out_whole_gives_back_its_rows`,
    `a_ship_removed_for_good_takes_her_lights_along`,
    `a_removed_group_takes_its_lights_along`, `a_wreck_released_at_rest_saves_and_loads_back`.
    The bodies, and so the replays' state hash, do not change; the save text does, as for
    the first release: `released=1` on the spent units and their freed lists, the freed
    formations' empty lists and members' index, the lights gone (the save format is the
    same, old saves load as before, and the final hash of a replay recorded before differs).
    Checked and left: the lifeboats and men in the water go at the end of their drift (2 h,
    20 min; `hazards::survivors`), whoever's ship it was; what stays is a sunk ship's
    entry in the launched list and its tally (some 20 bytes a sinking, not a unit). A
    spent torpedo's run stays (the snapshot's `launcher`), and the inline values of every
    row (about 6 KB a unit ever) stay by design.
  - *Removed land sites*: a land group that left kept its sites' rows whole (guns, names,
    model), and a group that enters again adds new sites. `land::remove_group` now frees
    a removed site's guns, name, class, model and loadout (`land::release_site`); a site
    never comes back into play, nothing reads them again (its guns fire and its light
    burns only in action, the snapshot draws only the sites in play, its rounds in flight
    carry what they need), and the row and its index stay. Reusing the site when its group
    enters again was left: the new site's index picks the batteries' random draws, so
    replays would change. A restored state frees the sites out of play too (old saves kept
    them whole). Test: `a_removed_group_gives_back_its_site_rows_and_changes_nothing`
    (beside a state that keeps the row: the same events, sites, rounds in flight and
    snapshot views; the freed row saves and loads back). The save text of a site out of
    play changes (no guns, empty name, class and model, no loadout); the format is the
    same and old saves load. The table still grows by a row's inline values (a few
    hundred bytes) for every site a patrol ever streams in, and the land tick and the
    guns' choice of a site walk every row.
  - *The snapshot of released units*: `Snapshot::capture_with` built a view for every
    unit ever streamed in (readers index `units` by id, and the effects read the burning
    oil of removed units too), so a publish grew with the patrol. `SnapshotCache` now
    keeps the view of each released unit, which nothing changes again but for the burning
    oil it spilled (filled anew each capture), and copies it while the unit's texts,
    flags and body still match (another state captured with the same cache builds it
    again; debug builds check every copy against a view built anew). Test:
    `released_units_keep_their_views_and_match_a_fresh_capture`. Measured with
    `stress_sim_snapshot_long_patrol` (stock convoy mission, 41 units in play, and 1000
    more streamed in for a minute and out for good; best of ten windows of 200 captures,
    three alternating rounds under the bench lock): 41 rows 26.4–34.4 µs a capture either
    way; 1041 rows 80.1–101.5 → 68.5–70.5 µs, the released units' share 54–75 → 42–44 ns
    a unit. What remained was the copy itself: a 336-byte view, its shared texts' counts and
    the old snapshot's drop, for every unit ever.
  - *The snapshot of the units in play*: `Snapshot::units` now holds only the units in play
    (walking `SimState::live_ids`; sunk ships, wrecks and spent torpedoes stay, flagged), a
    unit taken out of the scenario leaves it (`UnitView::removed` is gone), and the
    burning oil such units spilled is its own list (`Snapshot::removed_oil`, id order;
    `Snapshot::burning_oil` gives every patch in the old order with its place among its
    unit's, so the effects' fires and their seeds are the same). Readers find a unit with
    `Snapshot::unit(id)` (O(1): a slot per id up to the highest in play, kept in the
    `SnapshotCache` and shared between publishes while the units in play stay the same,
    rebuilt only when one enters or leaves) or, in a slice of views or interpolated poses
    in the list's order, `snapshot::unit_in` / `pose::pose_in` (a binary search); nothing
    indexes the list by id any more. Tests:
    `units_are_found_by_id_and_the_index_follows_the_units_in_play`,
    `burning_oil_comes_in_unit_order_with_each_units_places`,
    `released_units_keep_their_views_and_match_a_fresh_capture`, and in the effects a
    removed unit's oil burns as before. The snapshot is a read-side copy: the replay and
    multiplayer state hashes (`replay::state_hash`, `full_hash`) read the state and the
    save, never the snapshot, so they and the saves are unchanged.
    `stress_sim_snapshot_long_patrol` (as above, three alternating rounds under the bench
    lock on a machine shared with other builds): 41 rows 42.7–44.8 → 45.6–48.8 µs a
    capture; 1041 rows (41 in play) 105.0–115.8 → 19.7–34.5 µs, below the 41-row case
    (the convoy's state after the streaming has less to show). A publish now follows the
    units in play; what stays per unit ever is the cache's texts and the index's slot (4
    bytes), touched only when units enter or leave.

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
- **Per-row work for removed rows** (sensors, crew, collisions, detail check): the
  sensors' per-unit buffers (the visual terms, what each target shows, the hydrophones'
  and sonars' targets, operators, noise, rounds and memory, the disturbed water) are
  `sensors::rows::Rows`: a fill resets only the rows the last one wrote and works out the
  units in play, instead of rewriting a row (some 300 bytes for what a target shows) for
  every unit ever streamed in; the broad phases' indexes and the horizon bound walk the
  rows written, in id order. The rows' logical widths (`TrackTable::widen_all`) are
  widened once when the units or rows change, not every row every tick; the visual pool's
  count of observers that look walks the live rows; a listener that cannot listen skips
  its own-speed term (pure); the lists of units due a round and in play are reused. The
  crew's recount (every tick) counts the living men and takes each room's leader seats in
  its one pass over the men (the sums in roster order, the seats sorted on the stack by
  the same stable sort), and a petty officer's first qualification is read without
  building his list. Collisions against the quays reuse the shapes the hull pairs took
  (in id order) but for a hull a pair pushed this tick, which is worked out again (a
  shape reads only its own unit, and a push or a blow moves and damages only the hulls it
  strikes); their lists are reused. The detail check (once a second) keeps its lists and
  works out the reach, the perceivers, the hostiles' index and the reasons to watch for
  the live rows only (a unit the rules manage, a watcher and a live unit are never
  removed; every other row gets the value the removed rows got). Everything skipped is
  a no-op or reads the same values in the same order: events, random draws, saves and
  the state stay bit-identical.
  Measured together (two interleaved A/B rounds, shared machine): `stress_sim_tick_41_units`
  stock 224–293 → 181–243, OAE 242–297 → 225–227, GWX 196–243 → 132–174 µs a tick (orders
  62–76 → 24–37, ASW 8–14 → 1–6, crew 5–7 → 3 µs); the stock 1942 soak's median tick 23–24
  → 17 µs. The soak's hourly state hashes (stock, OAE, GWX), its save round trips and the
  contacts gained and lost are identical.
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

## Patrols of any length

OpenSH runs a patrol of any length without an engine fault, and its heap does not climb with
the days. The goal the soaks check: a whole patrol of 60 or more simulated days, headless,
asking for the set's highest compression all the way, in each set (stock, OAE, GWX) and
start year (1940, 1942, 1943). It passes with no engine fault (a combat loss is a valid
outcome, `ended=lost_in_combat`) and the heap's slope from day 10 to the end within the
bound below.

- **The bound**: 1 MB per simulated day (`HEAP_SLOPE_BOUND_MB` in `opensh/tests/stress_soak.rs`
  and `real_memory.rs`; *ours*, an open point: 60 MB over a 60-day patrol, under half the
  heap an OAE patrol holds after its first hour). The slope is the least-squares line
  through the hourly heap samples from day 10 on (`SLOPE_FROM_DAY`: the first days hold the
  harbour, the first traffic and the class data filling), checked once that window spans
  5 days (`SLOPE_MIN_DAYS`); a shorter run reports its slope from day 1, unchecked
  (`heap_slope_short` in the summary). `OPENSH_SOAK_HEAP_BOUND` changes the career soak's
  bound for a run.
- **The career soak's long mode** (`OPENSH_SOAK_DAYS=<days>`; `tools/soak.py` passes the
  environment through): the orders' hours on station are the goal's, so the boat keeps to
  her grid; once the goal day has passed the run sets them to 0, the station is done at the
  next update inside the grid and she goes home. The player's limited-fuel switch is off
  (a 60-day patrol at the transit's full speed outlasts the tanks). The run counts as
  stuck only 30 days past the goal (`LONG_RETURN_DAYS`; `OPENSH_SOAK_MAX_DAYS` overrides
  it), and adds a save → load round trip at half the goal (`long patrol`). The summary
  says `goal=met` or `goal=short` (lost before the goal day: valid, try another seed),
  `heap_slope` (MB per day) and the problem `HEAP SLOPE` above the bound.
- **Where the heap goes**: after the first hour the summary lists the heap by the
  allocator's tags (the process's, data opening included) and the simulation's tables and
  message log (their clones: lengths, not capacity; the counter is process-wide, so an
  estimate). At the end of each simulated day the run keeps the same figures, and the
  summary splits the growth over the slope's window (in a shorter run, from its middle day
  to its last) into the state, the message log and the rest (the patrol's campaign and
  world, the class data and caches, spare capacity), with the tags and tables that grew
  most.
- **Runs cut short**: each simulated day a `soak-day` line (heap, units in play and in the
  state, the slope so far) goes to stderr, which `tools/soak.py` writes to the run's log as
  it comes, and with `OPENSH_SOAK_OUT` the hours so far (heap, units in play, rows, wall
  time) go to `<set>-<year>-<seed>.progress.txt`, so a run stopped early keeps its slope.
- **One or two at a time**: `OPENSH_SOAK_DAYS=60 RAYON_NUM_THREADS=2 python tools/soak.py
  --sets gwx --years 1943 --jobs 1`. `RAYON_NUM_THREADS` caps the worker pool of a run on a
  shared machine; the step's results do not depend on the thread count. The time is the
  harbour's and the traffic's: the harbour hours of an OAE start cost 1-3 wall minutes each
  on a machine shared with builds, the open sea a few seconds.
- **The open-sea soak** (`real_memory_slow_open_sea_soak_heap_slope`,
  `opensh/tests/real_memory.rs`, run only with `OPENSH_MEMORY_SOAK=<set>:<year>[:<days>]`,
  60 days unless named): the headless patrol without the career and its captain at 50N 15W
  from 1 June of the year, 200 km of traffic, the boat at slow on a box course (6-hour
  legs, `LEG_HOURS`), the heap sampled each simulated hour against the same bound. It
  measures the world's and the simulation's growth apart from the captain's fights, and
  runs at about two to three wall minutes a simulated day with two runs on a machine
  shared with builds (16 days: 31 min OAE, 42 min stock).

Measured (release build on a machine shared with other builds; heap above the data opening):

| Run | Days | End | Heap after the first hour → end (MB) | Slope (MB/day) | Heap per unit in play, first → last quarter (MB) |
|---|---|---|---|---|---|
| career, stock 1940 seed 1 | 4.8 | home, but the hull lost at the berth (below) | 64.9 → 72.9 | +1.33 from day 1; second half +1.4 | 0.99 → 0.96 |
| career, OAE 1943 seed 1 | 1.9 | lost in combat at 46.7 h | 151.6 → 169.1 | +17.0 from day 1; second half +12.2 | 1.21 → 1.22 |
| open sea, stock 1942 | 16 | ran its days (264 units in the state) | 46.1 (day 1) → 54.8 | **+0.44 over days 10-16** (checked) | — |
| open sea, OAE 1942 | 16 | ran its days (214 units in the state) | 72.1 (day 1) → 67.4 | **+0.36 over days 10-16** (checked) | — |

The heap follows the traffic: over the stock career run's days 2-4 it grew 4.6 MB while the
units in play rose from 2 to 50 (the state's tables +1.0 MB, damage, sensors, fire and ASW
the most; the rest +3.6 MB; by tag untagged +2.1, simulation +1.8, parsed scene files
+0.7), and the heap per unit in play stayed flat in both career runs. After the first hour of the OAE start the state's
tables hold 1.4 MB; the heap is the patrol's data (allocator tags: untagged 98, parsed
scene files 30, campaign 18, simulation 15 MB).

Open: the 60-day runs of every set and year (one or two at a time) have not run yet. The
stock 1940 boat foundered at her berth as the patrol ended (114.7 h, flooding forward, no
enemy action in the last two hours, after two of the soak's tows): the soak counts it as a
`LOST` problem; its cause is not yet known.
