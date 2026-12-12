# Testing

How tests are organised, when to run which, and the checks before reporting or committing.
Test-data policy: ADR 0004. Keep this file current when a new test group or tool is
introduced.

## Tiers and grouping
| Tier | What | Where / how marked | Run by default |
|------|------|--------------------|----------------|
| **unit** | Small, fast, synthetic fixtures (never original bytes) | `#[cfg(test)] mod tests` next to the code | yes (`cargo test`) |
| **real** | Parser/converter over every relevant file of the data sets, counts compared with the notes | `tests/real_<area>.rs`, every test `#[ignore]`, named `real_<area>_<what>` | no |
| **gpu** | Headless render checks; skip cleanly without an adapter | `tests/gpu_<area>.rs`, named `gpu_<area>_<what>` | yes, but skip without GPU |
| **stress / perf** | Large inputs, timings, soak runs, benchmarks | `tests/stress_<area>.rs` or `benches/`, `#[ignore]`, named `stress_<area>_<what>` | no |

- Unit-test fixtures are small synthetic bytes we author ourselves; never commit original
  asset bytes.
- Each parser/converter has synthetic unit tests and an `#[ignore]` real-data test over all
  three data sets, with counts compared to the notes.
- Real-data tests read the data roots from `OPENSH_DATA`, `OPENSH_DATA_OAE`,
  `OPENSH_DATA_GWX` (relative roots resolve against `src/`) and skip cleanly if unset.
- Group by **area** (one format, one subsystem), so a group can be run alone by name
  filter: `cargo test -p opensh-formats --release -- --ignored real_tga`.
- **Slow** real-data tests (over about 30 s for the three sets in release: long simulated
  soaks, many seeds, whole-campaign or whole-data surveys) are named
  `real_<area>_slow_<what>`; `real-fast` leaves them out. Older slow tests are listed by name
  in the `real-fast` filter of `src/.config/nextest.toml` until they are renamed; when you
  add or find one, rename it or add it there. Prefer a short default (one seed, one set,
  one minute) and put the sweep in a `_slow_` test.
- One integration-test file per area; data roots and per-process caches come from the
  dev-dependency `opensh-testkit` (`data_sets()`, `first_set()`, `stock_root()`,
  `shared(key, || load())`), not from a copied `data_sets()` helper.
- Prefer one test binary per crate for new real-data tests (a module per area under
  `tests/real/`); see "What costs time".
- Real-data and stress tests run in `--release` and print timings for their group, so
  regressions are visible; record notable numbers (e.g. "all stock scenes parse in N s") in
  `documentation/` when a milestone is reached.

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
`ui_hud`, …); `area` builds only the test binaries that define such a test (a release build
of every test binary takes most of an hour, see below).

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

## What costs time (measured 2026-12-12, machine shared with other builds)
- **Building**, not running, is the larger cost: a release build of all ~140 test binaries
  took 52 min at 4 jobs, because the release profile's thin LTO runs again for every test
  binary. Relinking opensh-formats' six test binaries: 53 s with LTO, 10 s without; the same
  six files as modules of one binary (`tests/real/main.rs`): 12 s with LTO, 7 s without. So
  never build `--workspace --release` tests to run one group.
- **Running** all 168 ignored tests: 4474 s of test time, 33.5 min wall with nextest at
  4 threads. One test was 31 % of it (a 30-minute convoy simulation × 20 seeds × 3 sets);
  the 18 tests over 30 s took 79 %. `real-fast` (the other 137) ran in 3.7 min wall
  (191 s of tests); `area tdc --sets stock` in 41 s including the build check.
- The simulation step on a 41-unit mission costs about 0.5 ms per tick (physics' wave
  sampling of the hulls 57 %, visual sensors' all-pairs pass 35 %), i.e. 30 simulated
  minutes ≈ 19 s. Budget a test's simulated time with that; long soaks are `_slow_`.
- Indexing a data set (`Vfs::new`) takes 0.15–0.22 s, a unit catalogue about 12 ms: a test
  need not avoid them, but should not repeat a mission load or a long run per assertion.
