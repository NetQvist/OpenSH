# Tools

Scripts and helpers for developing OpenSH. Every tool is listed here. Rules: `instructions/tools.md`; working with the guard hook: `instructions/guard-hook.md`.

| Path | Purpose |
|------|---------|
| `claude-hooks/guard_assets.py` | Claude Code PreToolUse hook (wired in `.claude/settings.json` via `$CLAUDE_PROJECT_DIR`). Keeps `assets/`, `$OPENSH_GAME` and `$OPENSH_PROTECTED` read-only: file tools are blocked by path; shell commands that touch a protected path must consist only of known read-only commands (allowlist; follows `cd`, checks redirects (quote-aware: `>` inside quotes is not a redirect) and copy destinations, inspects inline Python/Node heredocs (only path-shaped words and whole string literals count as paths, so prose such as "presentation assets" does not; `$OPENSH_*` text counts only if the script reads the environment), runs shell heredocs (`bash <<EOF`) through the same rules, and awk and sed programs (awk: `print > f`, pipes, `system()` and code-loading/file-writing gawk options are refused; sed: `-i`, `-f`, `w`/`W`/`e` commands, `s///w`/`s///e` flags and unparsable scripts are refused); `pdftotext` only with an explicit output outside the roots). Disguised paths count as touching: quotes inside words, unquoted globs/braces that could match a root, variables (expanded where known; unknown ones and `$(...)` count as touching; PowerShell object values such as `New-Object`/`[T]::M()` are neutral), a data variable read by bare name (`os.environ['OPENSH_GAME']`, `GetEnvironmentVariable('OPENSH_GAME')`, `%OPENSH_GAME%`), `cd` to an unknown place, Windows path forms (`\\?\`, admin shares, trailing dots/spaces, `:streams`). Always blocks `git clean -x/-X` and `git stash --all` (also behind git global options such as `-C`) and command-line git aliases. Variables = process ∪ Windows user registry. Block messages say why the command counts as touching (e.g. "mentions a path under assets/", "uses $p, whose value the hook cannot resolve"), naming roots by label, never by expanded path. Fails closed. |
| `claude-hooks/test_guard_assets.py` | Self-test for the guard hook, including cases for every protected root. Run after any hook change. |
| `name_check.py` | Forbidden-name checker (see `instructions/naming.md`). Terms come from `$OPENSH_FORBIDDEN_NAMES` (never stored in the repo). Exit 1 = violation, 2 = variable missing. |
| `test.py` | Test runner by group (`instructions/testing.md`): `quick <crate>…` (unit tests of touched crates, no GPU), `unit <crate>…` (with GPU), `area <area> [-p crate] [--sets stock,oae,gwx] [--slow]` (one real-data group; builds only the test binaries that define it), `real-fast` (all real-data groups minus slow/stress), `full` (coordinator: fmt, clippy, all tests, every ignored test, dependency audit), `audit` (`cargo audit` against the RustSec advisory database). Uses `cargo-nextest` and the profiles in `src/.config/nextest.toml` when installed, else `cargo test`; `--dry-run` prints the commands. |
| `../src/.config/nextest.toml` | nextest profiles (`default`, `quick`, `real-fast`, `real-full`), test groups capping concurrent real-data and GPU tests, the list of slow tests not yet named `_slow_`, JUnit output (`src/target/nextest/<profile>/junit.xml`). |
| `mod_docs_check.py` | Checks the approved mod-pack documents under `$OPENSH_MOD_DOCS` against the register `notes/mod-docs/README.md` (ADR 0020): changed or unregistered documents may not be used. Read-only. Exit 1 = a mismatch, 2 = variable missing. |
| `git-hooks/pre-commit` | Blocks commits touching `assets/`; runs the name check on staged files; refuses if the terms are missing (`OPENSH_NAME_CHECK_OPTOUT=1` overrides). Finds `python3`/`python`. Tracked as executable. |
| `git-hooks/commit-msg` | Name check on the commit message, same rules. |
| `../src/deny.toml` | Policy for `cargo deny` (licences must be GPL-3-compatible, crates.io only, advisories, duplicate versions warn). Audit, from `src/`: `cargo deny check` (all), `cargo audit` (RustSec), `cargo machete` (unused deps; verify hits by grep), `cargo outdated -R` (root deps). Install once: `cargo install --locked cargo-deny cargo-audit` (machete/outdated: use versions that build on the pinned rustc). |
| `local/` | **Gitignored.** Local-only files: analysis work folders and the agents' common briefs (`analysis/`), the analysis venv (`venv/`), observation frames (`observations/`), clean copies and the shared check target (`wt*`). |

## Setup after cloning
1. `git config core.hooksPath tools/git-hooks`
2. Get the value of `OPENSH_FORBIDDEN_NAMES` from the project owner and set it
   (`setx` on Windows). Without it the git hooks refuse commits.
3. Python 3 on PATH. Set `OPENSH_GAME` if an original install is available.

## Commands
- Full name scan: `python tools/name_check.py --all` (tracked files plus new, not-ignored ones)
- Hook self-test: `python tools/claude-hooks/test_guard_assets.py`
