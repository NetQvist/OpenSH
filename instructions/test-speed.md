# Test speed: fast real-data tests and what costs time

How to keep tests short, and the measured run costs to budget them with. Tiers, naming and
the `_slow_` rule: `testing.md`; commands: `test-runs.md`; build times:
`documentation/building.md`, "Build speed".

## Keep real-data tests fast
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
  (`real_seabed_slow_single_missions`, `real_convoy_slow_escorts_by_year`,
  `real_audio_slow_decode_every_sound_file`). Over `&data_sets()` it gives each set its own
  `Arc<Vfs>` when a loader needs one.
- The sets' lines interleave: print one summary line per set, and put the set's label in
  every detail line.
- **Load only what is checked:** `UnitOptions { geometry_only: true, .. }` when the test
  looks at nodes, turrets, animations or bounds, not at textures (decoding a unit's
  textures is most of its load time).
- **Simulated time:** stop as soon as the asserted event is seen, with the old duration
  as the upper bound (`run_until`-style loops); budget the rest with the tick cost below.
- A test still over about 30 s is slow and is named `real_<area>_slow_<what>` (`testing.md`,
  "Tiers and grouping"); a very long one also gets a `priority` in `src/.config/nextest.toml`
  so that it starts first instead of running alone at the end of a run.

## Timing on a shared machine
Several agents and builds share this machine, so wall-clock timings drift with the load.
- Before a timed run, take the bench lock: create the directory `tools/local/bench.lock`
  (atomic; if it exists, wait), write your name in it, remove it when the timed run ends.
  Wait in a loop on the folder (`until [ ! -d tools/local/bench.lock ]; do sleep 5; done`),
  never by a glance at a listing. Never hold it while building, start no build or heavy run
  while someone holds it, and build nothing of your own between your own timed runs.
- Decide on load-independent measures where they exist: work counts, allocations, bytes
  read, draw calls, GPU timestamps.
- Compare timings as interleaved A/B runs (ABAB…) under the lock and give the spread.
- **Baselines** come from a clean copy of `HEAD` (a `git worktree` or an export), never from
  the working tree: a background build reads the sources when it reaches each crate, so edits
  made meanwhile give a half-edited baseline. Every build of an A/B has its own sources,
  target folder and output folder (`tools/soak.py`: `--src`, `--target-dir`, `--out`); `cmp`
  the two binaries before measuring (`build-folders.md`). After preparing a private copy,
  grep it for one of the changes before building it.
- An experiment switch is off when its variable is unset, not when it is empty
  (`std::env::var_os` gives `Some("")`).
- Numbers taken without the lock are marked as from a loaded machine.
- Tests never assert on wall-clock time.

## What costs time
**Unit run** (loaded machine): 2,141 unit tests in 38 test binaries, 11 s wall after a
build of about a minute (it was 45 s wall and 328 s CPU while 27 tests took over 1 s each:
the wall time of a run is at least its longest test). Keep every unit test under about
1 s; a longer synthetic test is a `stress_` test (`testing.md`).
The unit run's wall time is set by its 126 `gpu_*` tests (some 510 s of test time, the
longest 20 s): the `gpu` group runs 6 at once (`src/.config/nextest.toml`); at 2 the unit
run of a full run took 264 s wall.

**Full run** (`python tools/test.py full` on a clean copy, three sets, loaded machine): about
24 min in all: fmt and clippy 48 s, unit and gpu tests 87 s (185 s with the build), doctests
6 s, the 470 ignored tests 18 min (1,086 s; 20 min with the build).

**Real-data runs** (measured 2026-12-13, when there were 226 ignored tests; `realtest`, three
sets, the settings of `src/.config/nextest.toml`: 10 real-data tests at once, longest first,
stress tests beside at most one other): `real-fast` 64 s wall (was 187 s), all ignored tests
(`real-full`) 355 s (was 545 s). The full run's wall time is its longest test, the 30-minute
tanker-fire simulation × 20 seeds × 3 sets (`real_fire_slow_tanker_torpedoed_in_a_convoy`,
355 s, sequential); the other slow tests are opensh-sim simulations over every mission, unit
or seed, still one after another (candidates for `par_sets` / `par_map`). Per-test times:
`src/target/nextest/<profile>/junit.xml`.

- The simulation step on a 41-unit mission costs about 0.5 ms per tick (physics' wave
  sampling of the hulls 57 %, visual sensors' all-pairs pass 35 %), i.e. 30 simulated
  minutes ≈ 19 s. Budget a test's simulated time with that; long soaks are `_slow_`.
- Indexing a data set (`Vfs::new`) takes 0.15–0.22 s, a unit catalogue about 12 ms: a test
  need not avoid them, but should not repeat a mission load or a long run per assertion.
