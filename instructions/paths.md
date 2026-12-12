# Paths

- Every path in the project is either **relative** (to the repo root, or to `src/` for Cargo)
  or comes from an **environment variable**. No absolute or machine-specific paths in tracked
  files, local tool files, code defaults, tests or docs.
- Variables (full table in `documentation/building.md`):
  `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX`, `OPENSH_GAME`, `OPENSH_PROTECTED`,
  `OPENSH_CONFIG`, `OPENSH_MODS`, `OPENSH_MOD_DOCS` (the audited mod-pack documentation, ADR 0020)
  (and the non-path `OPENSH_FORBIDDEN_NAMES`, `OPENSH_PROFILE`).
- Scripts locate the repo from their own file (`Path(__file__)`, `git rev-parse --show-toplevel`)
  and Claude hooks use `$CLAUDE_PROJECT_DIR`.
- Code reads env vars at the edge (CLI/`main`) and passes paths down; libraries take paths as
  arguments. Test output paths: `testing.md`.
- In docs and notes, write `$OPENSH_GAME/...`, never the expanded path (`naming.md`).
- Check before committing:
  `git grep -nIE '(^|[^A-Za-z])[A-Za-z]:[\\/]|(^|[\s"'"'"'])/[a-z]/|Users[\\/]' -- ':!LICENSE' ':!src/Cargo.lock'`
  should only match examples.
