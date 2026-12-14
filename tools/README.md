# Tools

Scripts and helpers for developing OpenSH. Every tool is listed here. Rules: `instructions/tools.md`.

| Path | Purpose |
|------|---------|
| `test.py` | Test runner by group (`instructions/test-runs.md`): `quick <crate>…` (unit tests of touched crates, no GPU), `unit <crate>…` (with GPU), `area <area> [-p crate] [--sets stock,oae,gwx] [--slow]` (one real-data group; builds only the test binaries that define it: a crate's `tests/it` binary or a separate `tests/<name>.rs`), `real-fast` (all real-data groups minus slow/stress), `full` (coordinator: fmt, clippy, all tests, every ignored test, dependency audit), `audit` (`cargo audit` against the RustSec advisory database). Uses `cargo-nextest` and the profiles in `src/.config/nextest.toml` when installed, else `cargo test`; `--dry-run` prints the commands. |
| `../src/.config/nextest.toml` | nextest profiles (`default`, `quick`, `real-fast`, `real-full`), test groups capping concurrent real-data and GPU tests, the list of slow tests not yet named `_slow_` (each `test(/\b<name>$/)`, matching the last segment of a `<module>::<name>` path; `test.py` reads it for the `cargo test` fallback), JUnit output (`src/target/nextest/<profile>/junit.xml`). |
| `soak.py` | Career patrol soak (`documentation/game/tests.md`, "Soak"): builds `opensh/tests/stress_soak.rs` once and runs one process per set × start year × seed in parallel (`--sets stock,oae,gwx --years 1940,1942,1943 --seeds 1 --jobs N --max-days D --station-hours H --src DIR --target-dir DIR --out DIR --no-build`), then prints a table (days, end, attacks, kills, dives, tows, save round trips, seconds per simulated hour, heap) and each run's problems and warning classes; logs and summaries in `tools/local/soak/`. Exit 1 on a failed run or a problem. |
| `name_check.py` | Forbidden-name checker (see `instructions/naming.md`), run by hand before every commit (no git hook since ADR 0022): `--staged`, `--msg <file>`, `--all` or files. Terms come from `$OPENSH_FORBIDDEN_NAMES` (never stored in the repo). Exit 1 = violation, 2 = variable missing. |
| `mod_docs_check.py` | Checks the approved mod-pack documents under `$OPENSH_MOD_DOCS` against the register `notes/mod-docs/README.md` (ADR 0020): changed or unregistered documents may not be used. Read-only. Exit 1 = a mismatch, 2 = variable missing. |
| `../src/deny.toml` | Policy for `cargo deny` (licences must be GPL-3-compatible, crates.io only, advisories, duplicate versions warn). Audit, from `src/`: `cargo deny check` (all), `cargo audit` (RustSec), `cargo machete` (unused deps; verify hits by grep), `cargo outdated -R` (root deps). Install once: `cargo install --locked cargo-deny cargo-audit` (machete/outdated: use versions that build on the pinned rustc). |
| `local/` | **Gitignored.** Local-only files: analysis work folders and the agents' common briefs (`analysis/`), the analysis venv (`venv/`), observation frames (`observations/`), clean copies and the shared check target (`wt*`). |

## Setup after cloning
1. Get the value of `OPENSH_FORBIDDEN_NAMES` from the project observer and set it
   (`setx` on Windows); the name checker needs it.
2. Python 3 on PATH. Set `OPENSH_GAME` if an original install is available.

## Commands
- Full name scan: `python tools/name_check.py --all` (tracked files plus new, not-ignored ones)
- Mod-pack document register check: `python tools/mod_docs_check.py`
