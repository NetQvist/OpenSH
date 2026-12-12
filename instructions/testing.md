# Testing

How tests are organised and when to run which. Test-data policy: ADR 0004. Keep this file
current when a new test group or tool is introduced.

## Tiers and grouping
| Tier | What | Where / how marked | Run by default |
|------|------|--------------------|----------------|
| **unit** | Small, fast, synthetic fixtures (never original bytes) | `#[cfg(test)] mod tests` next to the code | yes (`cargo test`) |
| **real** | Parser/converter over every relevant file of the data sets, counts compared with the notes | `tests/real_<area>.rs`, every test `#[ignore]`, named `real_<area>_<what>` | no |
| **gpu** | Headless render checks; skip cleanly without an adapter | `tests/gpu_<area>.rs`, named `gpu_<area>_<what>` | yes, but skip without GPU |
| **stress / perf** | Large inputs, timings, soak runs, benchmarks | `tests/stress_<area>.rs` or `benches/`, `#[ignore]`, named `stress_<area>_<what>` | no |

- Group by **area** (one format, one subsystem), so a group can be run alone by name
  filter: `cargo test -p opensh-formats --release -- --ignored real_tga`.
- One integration-test file per area; shared helpers (data-root lookup) in a common module or,
  once a third crate needs them, a shared test-support crate (`code-conventions.md`).

## When to run what
- **While writing new code:** keep tests minimal — enough to exercise the function you are
  building (a unit test or two, or the one relevant real-data group). Don't build out full
  coverage while the design still moves.
- **When a part is done:** complete its unit tests (edge and error cases) and its real-data
  group, and run them.
- **During development generally:** run only the affected crate/group
  (`cargo test -p <crate> <module>::`), not the workspace.
- **Full suites** (`cargo test --workspace` plus all `real_*` groups over stock/OAE/GWX, and
  `gpu_*`) only at a **milestone** (see `documentation-workflow.md`, milestone review) or when
  the user asks. Before a commit: fmt, clippy and the unit tests of the touched crates.
- **Stress/perf tests:** minimal during development; run them when a performance-relevant part
  is finished, at milestones, or when investigating a regression.

## Test output paths
Cargo runs tests in the package folder. Build output paths from `CARGO_MANIFEST_DIR`
(e.g. `../../..` for the repository root), never from the working directory or a relative
environment variable: a stray `src/crates/tools/` folder once matched the workspace's
`crates/*` member glob and broke every cargo command.

## Performance
- Always consider performance in important processes: data loading and parsing, asset
  conversion, streaming, the simulation step, rendering a frame. Pick algorithms and data
  layouts with that in mind from the start (`code-conventions.md`).
- Real-data and stress tests run in `--release` and print timings for their group, so
  regressions are visible; record notable numbers (e.g. "all stock scenes parse in N s") in
  `documentation/` when a milestone is reached.
- Don't micro-optimise unmeasured code; measure first (timings, a profiler), then optimise.
