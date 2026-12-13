# Testing

How tests are organised, when to run which, and the checks before reporting or committing.
Test-data policy: ADR 0004. Keep this file current when a new test group or tool is
introduced.

## Tiers and grouping
| Tier | What | Where / how marked | Run by default |
|------|------|--------------------|----------------|
| **unit** | Small, fast, synthetic fixtures (never original bytes) | `#[cfg(test)] mod tests` next to the code | yes (`cargo test`) |
| **real** | Parser/converter over every relevant file of the data sets, counts compared with the notes | `tests/it/real_<area>.rs` (see "Layout"), every test `#[ignore]`, named `real_<area>_<what>` | no |
| **gpu** | Headless render checks; skip cleanly without an adapter | `tests/it/gpu_<area>.rs`, named `gpu_<area>_<what>` | yes, but skip without GPU |
| **stress / perf** | Large inputs, timings, soak runs, benchmarks | `tests/it/stress_<area>.rs` or `benches/`, `#[ignore]`, named `stress_<area>_<what>` | no |

- Unit-test fixtures are small synthetic bytes we author ourselves; never commit original
  asset bytes.
- Each parser/converter has synthetic unit tests and an `#[ignore]` real-data test over all
  three data sets, with counts compared to the notes.
- Real-data tests read the data roots from `OPENSH_DATA`, `OPENSH_DATA_OAE`,
  `OPENSH_DATA_GWX` (relative roots resolve against `src/`) and skip cleanly if unset.
  Set all three at once, each to its own set: `OPENSH_DATA` is always stock (tests that
  loop over the sets expect stock there and fail when it points at a pack). In a checkout
  copy deeper in the tree (`tools/local/wtc/`) a relative root no longer reaches
  `assets/`: give absolute roots there.
- Group by **area** (one format, one subsystem), so a group can be run alone by name
  filter: `cargo test -p opensh-formats --release -- --ignored real_tga`.
- **Slow** real-data tests (over about 30 s for the three sets in release: long simulated
  soaks, many seeds, whole-campaign or whole-data surveys) are named
  `real_<area>_slow_<what>`; `real-fast` leaves them out. Older slow tests are listed by name
  in the `real-fast` filter of `src/.config/nextest.toml` until they are renamed; when you
  add or find one, rename it or add it there. Prefer a short default (one seed, one set,
  one minute) and put the sweep in a `_slow_` test.
- One integration-test module per area (see "Layout"); data roots and per-process caches
  come from the dev-dependency `opensh-testkit` (`data_sets()`, `first_set()`,
  `stock_root()`, `shared(key, || load())`), not from a copied `data_sets()` helper.
- **Keep real-data tests fast** (the owner's priority, 2026-12-13: less time testing).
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
  - A test still over about 30 s is slow (above); a very long one also gets a `priority`
    in `src/.config/nextest.toml` so that it starts first instead of running alone at the
    end of a run.
- Real-data and stress tests run in `--release` and print timings for their group, so
  regressions are visible; record notable numbers (e.g. "all stock scenes parse in N s") in
  `documentation/` when a milestone is reached.

## Layout
Each crate has **one integration-test binary**: `tests/it/main.rs` declares one module per
area, `tests/it/<module>.rs`. Every extra test binary costs a link of the crate and all its
dependencies (`documentation/building.md`, "Build speed"), so do not add `tests/<name>.rs`
files.

- **Module names** keep the tier prefix: `real_<area>`, `gpu_<area>`, `stress_<area>`, or the
  subsystem's name for fast tests (`streaming`, `attack`). A test's path is
  `<module>::<test>` (`real_tdc::real_tdc_notepad_ranges`); the nextest filters
  (`(^|::)real_`, `(^|::)gpu_`) and `tools/test.py area` rely on these prefixes.
- **Adding a test:** add the `#[test]` to the area's module; for a new area create
  `tests/it/real_<area>.rs` (with a `//!` line saying what it covers and how to run it) and
  add `mod real_<area>;` to `tests/it/main.rs` (alphabetical).
- **Shared helpers** are modules of the binary too (`tests/it/common/mod.rs`, more files as
  `pub mod` of it) and are used as `use crate::common::...`. Data roots and caches come from
  `opensh-testkit`.
- **Separate binary only** when a test needs a process of its own: it installs a
  `#[global_allocator]` or measures the whole process (`opensh/tests/real_memory.rs`). Say
  why in its `//!` comment.
- **opensh-sim** still has one file per area (`tests/<name>.rs`) until its tests move;
  `tools/local/consolidate_tests.py <src> <crate> --docs` (local helper) moves a crate's
  files into `tests/it/` and fixes the references in docs and notes.

## Commands (`tools/test.py`)
Uses `cargo-nextest` when installed (`cargo install --locked cargo-nextest`: per-test times,
binaries in parallel, profiles in `src/.config/nextest.toml`), otherwise `cargo test`.
Run from the repository root; `--sets stock` (or `oae`, `gwx`, comma-separated) limits a
real-data run to those sets, `--target-dir target/<task>` keeps a private build
(`build-folders.md`).

| Who / when | Command | What runs |
|------------|---------|-----------|
| Agent, while coding | `python tools/test.py quick <crate>...` (or `cargo test -p <crate> <module>::`) | unit tests of the touched crates, debug, no GPU |
| Agent, its area | `python tools/test.py area <area> [-p <crate>] --sets stock` (all three sets only when the change depends on the data set: mod-pack values, pack-only units or files) | `real_<area>*`, `realtest` profile (release without LTO), ignored only, without slow tests; `--slow` adds the slow ones and `stress_<area>*` |
| Agent, before reporting | `quick` of its crates + `area` of its area, plus fmt/clippy of its crates | |
| Coordinator, before a commit | on the clean snapshot: fmt check, clippy `-D warnings`, `cargo test --workspace` (unit + gpu), and the `area` groups the commit touches | |
| Coordinator, daily and at milestones | `python tools/test.py full` | fmt check, clippy `-D warnings`, all unit + gpu tests, doctests, every ignored test (real incl. slow, stress), dependency audit (`cargo audit`, RustSec advisories: a known vulnerability fails, an unmaintained crate only warns; `python tools/test.py audit` alone) |
| Anyone, wide check | `python tools/test.py real-fast [--sets ...]` | all real-data groups except slow ones and stress |

Area names are the test-name prefix after `real_` (`tdc`, `map`, `breakup`, `shelling`,
`ui_hud`, …); `area` builds only the test binaries that define such a test (the crate's
`it` binary, or an opensh-sim file).

## When to run what
- **While writing new code:** keep tests minimal — enough to exercise the function you are
  building (a unit test or two, or the one relevant real-data group). Don't build out full
  coverage while the design still moves.
- **When a part is done:** complete its unit tests (edge and error cases) and its real-data
  group, and run them.
- **During development generally:** run only the affected crate/group
  (`cargo test -p <crate> <module>::`), not the workspace.
- **Agents test only what they change:** the unit tests of the modules they touched and the
  real-data group of their area, never `--workspace` suites, `full` or full real-data sweeps.
  If an agent suspects its change breaks something elsewhere, it says so in its report
  instead of running everything.
- **Full suites** (`python tools/test.py full`: `cargo test --workspace` plus all `real_*`
  groups over stock/OAE/GWX incl. slow and stress, `gpu_*`, the audit) are run only by the
  coordinator: once a day, at a **milestone** (`documentation-workflow.md`, milestone review)
  and when the user asks. A commit needs the lighter gate in the table (unit + gpu tests of
  the whole workspace and the real-data groups of the areas it touches); anything the daily
  full run finds is fixed in a follow-up commit. The owner's priority (2026-12-13): less time
  testing, more time writing code.
- **Stress/perf tests:** minimal during development; run them when a performance-relevant part
  is finished, at milestones, or when investigating a regression.
- **A real-data scenario misbehaving on one data set only:** print the units' events (hits,
  damage, crew losses) before suspecting physics or values; the mod packs arm and change
  units the test may assume from stock (an armed merchant shelling the boat once read as a
  propulsion bug).

## Before reporting or committing
- `cargo fmt` (or `rustfmt --edition 2024` on your files, `rust-style.md`) and
  `cargo clippy -p <crates> --all-targets -- -D warnings` on the touched crates, then the
  tests above for your role.
- Grep the change for leftover probes (`println!`, `dbg!`, temporary marker comments).
- `python tools/name_check.py <touched files>` exits 0 (`naming.md`).

## Test output paths
Cargo runs tests in the package folder. Build output paths from `CARGO_MANIFEST_DIR`
(e.g. `../../..` for the repository root), never from the working directory or a relative
environment variable: a stray `src/crates/tools/` folder once matched the workspace's
`crates/*` member glob and broke every cargo command.

## What costs time (measured 2026-12-12/13, machine shared with other builds)
- **Building**: a release build of all ~140 test binaries took 52 min at 4 jobs, because the
  release profile's thin LTO runs again for every test binary; never build
  `--workspace --release` tests to run one group (`tools/test.py` uses `realtest`: no LTO,
  incremental). With the build settings of `documentation/building.md` ("Build speed"), all
  test binaries build in about 1.5 min from cached dependencies; a rebuild after a one-line
  change takes 5–7 s (dev) or 6–10 s (`realtest`), most of it our crates' own compile time.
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
