# Test speed: fast real-data tests and what costs time

How to keep tests short, and the measured costs to budget them with. Tiers, naming and the
`_slow_` rule: `testing.md`; commands: `test-runs.md`.

## Keep real-data tests fast
The observer's priority (2026-12-13): less time testing.
nextest runs every test in a process of its own, so a per-process cache
(`shared`, `data_sets()`) only pays under `cargo test`; what shortens a long test is
running its independent parts at once and doing no work the assertions do not use:
- **Sets in parallel:** `opensh_testkit::par_sets(|set, vfs| { … })` runs the body once
  per configured data set, each on a thread of its own (results in set order; a panic
  re-raised with its message). Inside the closure `continue` becomes `return`. Use it
  for a survey over all three sets (whole-data decodes, every unit, every room).
- **Items in parallel:** `opensh_testkit::par_map(&items, |item| …)` maps files,
  missions or seeds on all cores (results in item order); each call gets its own state
  (cache, simulation), so collect per-item results and sum them afterwards
  (`real_seabed_single_missions`, `real_convoy_escorts_by_year`,
  `real_audio_decode_every_sound_file`). Over `&data_sets()` it gives each set its own
  `Arc<Vfs>` when a loader needs one.
- The sets' lines interleave: print one summary line per set, and put the set's label in
  every detail line.
- **Load only what is checked:** `UnitOptions { geometry_only: true, .. }` when the test
  looks at nodes, turrets, animations or bounds, not at textures (decoding a unit's
  textures is most of its load time).
- **Simulated time:** stop as soon as the asserted event is seen, with the old duration
  as the upper bound (`run_until`-style loops); budget the rest with the tick cost below.
- A test still over about 30 s is slow (`testing.md`, "Tiers and grouping"); a very long one also gets a `priority`
  in `src/.config/nextest.toml` so that it starts first instead of running alone at the
  end of a run.

## Timing on a shared machine

Several agents and builds share this machine, so wall-clock timings drift with the load.
- Before a timed run, take the bench lock: create the directory `tools/local/bench.lock`
  (atomic; if it exists, wait), write your name in it, remove it when the timed run ends.
  Never hold it while building, and start no build or heavy run while someone holds it.
- Decide on load-independent measures where they exist: work counts, allocations, bytes
  read, draw calls, GPU timestamps.
- Compare timings as interleaved A/B runs (ABAB…) under the lock and give the spread.
- Numbers taken without the lock are marked as from a loaded machine.
- Tests never assert on wall-clock time.

## What costs time (measured 2026-12-12/13, machine shared with other builds)
- **Building**: a release build of all ~140 test binaries took 52 min at 4 jobs, because the
  release profile's thin LTO runs again for every test binary; never build
  `--workspace --release` tests to run one group (`tools/test.py` uses `realtest`: no LTO,
  incremental). With the build settings of `documentation/building.md` ("Build speed"), all
  test binaries build in about 1.5 min from cached dependencies; a rebuild after a one-line
  change takes 5–7 s (dev) or 6–10 s (`realtest`), most of it our crates' own compile time.
  A change in the game crate (`opensh`, unoptimised in dev) rebuilds `cargo build -p opensh`
  in about 7.5 s without incremental and the binary plus its `it` test in about 6 s with it
  (was 16–17 s at `opt-level = 1`; `documentation/building.md`, "Build speed").
- **Running** (2026-12-13, `realtest`, three sets, the settings of `src/.config/nextest.toml`:
  10 real-data tests at once, longest first, stress tests beside at most one other):
  `real-fast` 64 s wall (was 187 s), all 226 ignored tests (`real-full`) 355 s (was
  545 s). The full run's wall time is its longest test, the 30-minute tanker-fire
  simulation × 20 seeds × 3 sets (`real_fire_tanker_torpedoed_in_a_convoy`, 355 s,
  sequential); the other slow tests are opensh-sim simulations over every mission, unit
  or seed, still one after another (candidates for `par_sets` / `par_map`). Per-test
  times: `src/target/nextest/<profile>/junit.xml`.
- The simulation step on a 41-unit mission costs about 0.5 ms per tick (physics' wave
  sampling of the hulls 57 %, visual sensors' all-pairs pass 35 %), i.e. 30 simulated
  minutes ≈ 19 s. Budget a test's simulated time with that; long soaks are `_slow_`.
- Indexing a data set (`Vfs::new`) takes 0.15–0.22 s, a unit catalogue about 12 ms: a test
  need not avoid them, but should not repeat a mission load or a long run per assertion.
