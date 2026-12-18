# Testing: tiers, groups and layout

How tests are organised and written. Running them (commands, who runs what, the checks
before reporting or committing): `test-runs.md`. Fast tests and measured costs:
`test-speed.md`. Test-data policy: ADR 0004. Keep these files current when a new test group
or tool is introduced.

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
  three data sets, with counts compared to the notes. A new byte parser also joins the
  damage test (`opensh-formats` `robust_tests`: every cut and flipped byte of a synthetic
  fixture, and `real_formats_robust_mutations` over small real files, must not panic;
  the asset readers' counterpart is `opensh-assets` `tests/it/robust.rs`).
- Real-data tests read the data roots from `OPENSH_DATA`, `OPENSH_DATA_OAE`,
  `OPENSH_DATA_GWX` (relative roots resolve against `src/`) and skip cleanly if unset.
  Read them through `opensh_testkit::data_root` (or `data_sets`, `stock_root`), never
  `std::env::var_os`: with `OPENSH_REQUIRE_DATA` set (`1`/`all`, or the sets as
  `stock,oae,gwx`; `tools/test.py full` sets it to its `--sets`) a required set's missing
  variable fails the test instead of skipping it.
  Set all three at once, each to its own set: `OPENSH_DATA` is always stock (tests that
  loop over the sets expect stock there and fail when it points at a pack). In a checkout
  copy deeper in the tree (`tools/local/wtc/`) a relative root no longer reaches
  `assets/`: give absolute roots there.
- Group by **area** (one format, one subsystem), so a group can be run alone by name
  filter: `python tools/test.py area tga`.
- **Slow** real-data tests (over about 30 s for the three sets in release: long simulated
  soaks, many seeds, whole-campaign or whole-data surveys) are named
  `real_<area>_slow_<what>`; the name is the only mechanism: `real-fast` leaves out every
  test whose name holds `_slow_`. When you add or find a slow test, rename it. Prefer a short
  default (one seed, one set, one minute) and put the sweep in a `_slow_` test.
- One integration-test module per area (see "Layout"); data roots and per-process caches
  come from the dev-dependency `opensh-testkit` (`data_sets()`, `first_set()`,
  `stock_root()`, `shared(key, || load())`), not from a copied `data_sets()` helper.
  Synthetic boats shared by a test binary live in its `tests/it/common.rs` (opensh-sim:
  `viic_hull`, `viic_at`, `boat_class`, `viic_boat`, `target_scenario`); a test that needs a
  different boat builds on them with struct update instead of copying the literal. A test
  that takes its `Vfs` by value (a `Ui` does) or wants the root paths uses
  `opensh_testkit::fresh_sets()` / `set_roots()`. A synthetic test that cannot run under
  about 1 s is a stress test: `#[ignore = "slow: ..."]`, named `stress_<area>_<what>`, in
  its area's module.
- **Keep real-data tests fast**: how (sets and items in parallel, loading only what is
  checked, budgeting simulated time) and what costs time: `test-speed.md`.
- Real-data and stress tests run in `--release` and print timings for their group, so
  regressions are visible; record notable numbers (e.g. "all stock scenes parse in N s") in
  `documentation/` when a milestone is reached.

## What a test checks
- Test an effect where it shows, not where it is set: a control at the output (the mixer's
  pitch, not the value handed to `SetPitch`), a drawn item by its drawn size and place, not
  only by how many there are.
- Test placements and data-derived looks on every data set, never stock alone (the packs use
  other canvases and records).
- Never loosen a look test's bound to make it pass: measure the pixels against the data's
  texels first (`notes/observed/ui/ui-blending.md`).
- A test of an image difference exposes the frame so the difference spans several 8-bit
  levels; a comparison of sub-level values in a near-black frame passes or fails by noise.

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
  `#[global_allocator]` or measures the whole process (the only ones:
  `opensh/tests/real_memory.rs`, `opensh/tests/stress_soak.rs`). Say why in its `//!` comment.

## Test output paths
Cargo runs tests in the package folder. Build output paths from `CARGO_MANIFEST_DIR`
(e.g. `../../..` for the repository root), never from the working directory or a relative
environment variable: a stray `src/crates/tools/` folder once matched the workspace's
`crates/*` member glob and broke every cargo command.
