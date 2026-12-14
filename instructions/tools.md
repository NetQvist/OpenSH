# Tools folder and scripts

## The tools folder
- All scripts and helpers live in `tools/`, each listed in `tools/README.md`.
- Repo tooling is Python 3 (stdlib only) or shell. Engine-related tools that need parsing,
  and reusable inspection code, become Rust binaries in the workspace (`opensh-inspect`,
  ADR 0006) that reuse `opensh-formats`, not ad-hoc scripts in the repo.
- Tools never write into the data or the original install (`assets.md`).
- Scripts that launch the game, the viewer or a window example set `OPENSH_QUIET=1` in the
  child's environment (no visible window, no sound; `test-runs.md`).
- `tools/local/` is gitignored for local-only files. Prefer environment variables for
  private values so tools themselves can be committed.

## Python and file encodings
- Python on this machine defaults to cp1252: always pass `encoding='utf-8'` to `open()` (or run
  with `PYTHONUTF8=1`), and also `newline=''` (read and write) so LF files stay LF.
- Never open a file for writing before the new content is built (a cp1252 error after
  `open(p, 'w')` empties the file). Prefer the Edit tool for edits.
- When fixing file encodings, convert only files that are not valid UTF-8, and grep for
  mojibake (`â€`, `Ã`) afterwards.
