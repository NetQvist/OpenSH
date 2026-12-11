# 0004 — Test data policy

**Status:** Accepted (2026-12-11)

- Unit tests use small synthetic fixtures we author (byte arrays or
  `src/crates/<crate>/tests/fixtures/`). Never bytes copied from original data.
- Real-data tests are `#[ignore]` integration tests reading the root from `OPENSH_DATA`
  (optionally `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX`); they skip with a message when unset.
  Run with `cargo test -- --ignored`.
- Automated checks run fmt, clippy and fixture tests only; they never have game data. (Hosted
  CI was removed on 2026-12-11; the checks run locally.)
- The research data folder is gitignored and never part of the repo.
