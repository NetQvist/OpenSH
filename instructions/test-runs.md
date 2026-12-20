# Test runs: who runs what, commands, the commit gate

When to run which tests and how. Tiers, groups and the test layout: `testing.md`; fast tests
and measured run costs: `test-speed.md`; headless runs: `agents.md`, "No visible windows, no
sound".

## Current phase: the skeleton phase
The user's policy while the project is a skeleton: little time testing, most time
writing code.

| Role | Runs | Never, unless the user asks |
|------|------|---------------------------------|
| Agent, while coding and before reporting | compile the crates it touched (`cargo check -p` / `cargo clippy -p <crates> --all-targets -- -D warnings`), `cargo fmt` of its files, and at most a unit test or two for new logic (`python tools/test.py quick <crate>`); after a `.wgsl` edit one headless `gpu_*` test of the pass (`rendering.md`) | real-data suites, surveys, tuning loops, screenshot sheets, GPU runs, `--workspace` runs |
| Coordinator, before every commit (the gate) | `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `python tools/name_check.py` (`naming.md`) | — |
| Coordinator, when the user asks or at a milestone | `python tools/test.py full` or `real-fast` (`documentation-workflow.md`, "Milestone review") | — |

- **Agents test only what they change.** If an agent suspects its change breaks something
  elsewhere, it says so in its report instead of running more. A change to saves, the
  scenario preparation or what the campaign adds at run time is named in the report, so the
  coordinator can run `tools/soak.py` (it checks five save points a patrol) when the
  user wants a real-data run.
- **Agents skip the documentation examples (doctests):** test with `--lib`, `--tests` or
  `--test <name>` (or `tools/test.py`), never a bare `cargo test -p <crate>`. Each doctest
  builds a throwaway `rust_out.exe` in the temp folder, which the virus scanner may
  quarantine. Never build `--workspace --release` tests either: the release profile's LTO
  relinks every test binary (`test-speed.md`).
- Every agent builds in `$OPENSH_BUILD/<task>` (`build-folders.md`).

## Commands (`tools/test.py`)
Uses `cargo-nextest` when installed (`cargo install --locked cargo-nextest`: per-test times,
binaries in parallel, profiles in `src/.config/nextest.toml`), otherwise `cargo test`.
`--sets stock` (or `oae`, `gwx`, comma-separated) limits a real-data run to those sets;
`--target-dir` takes the agent's absolute `$OPENSH_BUILD/<task>` (or set `CARGO_TARGET_DIR`).

| Command | What runs |
|---------|-----------|
| `python tools/test.py quick <crate>...` | unit tests of the named crates, debug, no GPU |
| `python tools/test.py unit <crate>...` | unit + `gpu_*` tests of the named crates |
| `python tools/test.py area <area> [-p <crate>] [--sets stock]` | `real_<area>*`, `realtest` profile (release without LTO), ignored only, without slow tests; `--slow` adds the slow ones and `stress_<area>*` |
| `python tools/test.py real-fast [--sets ...]` | all real-data groups except slow ones and stress |
| `python tools/test.py full [--sets ...]` | fmt check, clippy `-D warnings`, all unit + gpu tests, doctests, every ignored test (real incl. slow, stress; with `OPENSH_REQUIRE_DATA` set to the chosen sets, so a set without data fails rather than skips), dependency audit |
| `python tools/test.py audit` | `cargo audit` alone (RustSec advisories: a known vulnerability fails, an unmaintained crate only warns) |

Area names are the test-name prefix after `real_` (`tdc`, `map`, `breakup`, `shelling`,
`ui_hud`, …); `area` builds only the test binaries that define such a test (the crate's
`it` binary, or one of the few separate binaries).

**Full run on a clean copy:** the coordinator runs `full` on an export of `HEAD`
(`git archive HEAD src tools` unpacked into `tools/local/fullrun`, `CARGO_TARGET_DIR` set to
`$OPENSH_BUILD/full`; unset `RUSTC_WRAPPER` if sccache errors), never on the working tree,
which other sessions are editing.

**A real-data scenario misbehaving on one data set only:** print the units' events (hits,
damage, crew losses) before suspecting physics or values; the mod packs arm and change units
the test may assume from stock (an armed merchant shelling the boat once read as a
propulsion bug).

## After the skeleton phase
Kept for when the user ends the skeleton phase; not in force now.

| Who / when | Command |
|------------|---------|
| Agent, while coding | `quick` of the touched crates |
| Agent, its area | `area <area> --sets stock` (all three sets only when the change depends on the data set: mod-pack values, pack-only units or files) |
| Agent, before reporting | `quick` of its crates + `area` of its area, plus fmt/clippy of its crates |
| Coordinator, before a commit | on a clean snapshot: the gate above plus `cargo test --workspace --lib --tests` (unit + gpu) and the `area` groups the commit touches |
| Coordinator, daily and at milestones | `full` |

- **While writing new code:** keep tests minimal, enough to exercise the function being
  built; don't build out full coverage while the design still moves.
- **When a part is done:** complete its unit tests (edge and error cases) and its real-data
  group, and run them.
- **When a rule changes:** find the real-data tests that measure it (grep `tests/it/` for its
  constants and names) and run them, or name them for the coordinator's run; refit their
  bounds by a measurement in the same change, so no real-data test is left measuring the
  old rule.
- **Stress/perf tests:** run when a performance-relevant part is finished, at milestones, or
  when investigating a regression.
- Anything the daily full run finds is fixed in a follow-up commit.

## Before reporting
- `cargo fmt` (or `rustfmt --edition 2024` on your files, `rust-style.md`) and clippy of the
  touched crates as in the table.
- Grep the change for leftover probes (`println!`, `dbg!`, temporary marker comments).
- `python tools/name_check.py <touched files>` exits 0 (`naming.md`).
