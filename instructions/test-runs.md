# Test runs: commands, who runs what, checks before reporting

When to run which tests and how. Tiers, groups and the test layout: `testing.md`; fast tests
and measured costs: `test-speed.md`.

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
| Coordinator, daily and at milestones | `python tools/test.py full` | fmt check, clippy `-D warnings`, all unit + gpu tests, doctests, every ignored test (real incl. slow, stress; with `OPENSH_REQUIRE_DATA` set to the chosen sets, so a set without data fails rather than skips), dependency audit (`cargo audit`, RustSec advisories: a known vulnerability fails, an unmaintained crate only warns; `python tools/test.py audit` alone) |
| Anyone, wide check | `python tools/test.py real-fast [--sets ...]` | all real-data groups except slow ones and stress |

Area names are the test-name prefix after `real_` (`tdc`, `map`, `breakup`, `shelling`,
`ui_hud`, …); `area` builds only the test binaries that define such a test (the crate's
`it` binary, or an opensh-sim file).

## No visible windows, no sound
- Every run by an agent is **headless** by default (`--seconds`, `--ticks`, `--screenshot`:
  no window and no sound device, quiet or not). A windowed run (the game, the viewer, the
  examples, `--bench`, `--perf-log`, `--exit-after-frames`) sets `OPENSH_QUIET=1` (or
  `--quiet`): invisible, unfocused, no full screen or cursor grab, sound to the null output
  with the mixer still running (`documentation/game/running.md`, "Quiet mode").
- Never launch the game visibly unless the observer asks, or a specific test genuinely
  needs a visible window or real sound output (say why in the report). Scripts in `tools/`
  that launch the game set `OPENSH_QUIET=1` themselves.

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
- **Agents skip the documentation examples (doctests):** test with `--lib`, `--tests` or
  `--test <name>`, never a bare `cargo test -p <crate>`. Each doctest builds a throwaway
  `rust_out.exe` in the temp folder, which the virus scanner may quarantine. The
  coordinator runs them on purpose (`cargo test --workspace --doc`) in the full suites.
- **Full suites** (`python tools/test.py full`: `cargo test --workspace` plus all `real_*`
  groups over stock/OAE/GWX incl. slow and stress, `gpu_*`, the audit) are run only by the
  coordinator: once a day, at a **milestone** (`documentation-workflow.md`, milestone review)
  and when the user asks. A commit needs the lighter gate in the table (unit + gpu tests of
  the whole workspace and the real-data groups of the areas it touches); anything the daily
  full run finds is fixed in a follow-up commit. The observer's priority (2026-12-13): less time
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
