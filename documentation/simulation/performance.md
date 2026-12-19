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
  beyond its eye's band and horizon (squared distance first) skips the exact rule. Both are exact. A held contact in sight is re-evaluated every 5 ticks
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
