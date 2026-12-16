# Paths

- Every path in the project is either **relative** (to the repo root, or to `src/` for Cargo)
  or comes from an **environment variable**. No absolute or machine-specific paths in tracked
  files, local tool files, code defaults, tests or docs.
- The variables an agent needs to start: `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX`,
  `OPENSH_GAME`, `OPENSH_BUILD` (and the non-path `OPENSH_FORBIDDEN_NAMES`). Every variable
  with its meaning: `documentation/building.md`.
- Scripts locate the repo from their own file (`Path(__file__)`, `git rev-parse --show-toplevel`).
- Code reads env vars at the edge (CLI/`main`) and passes paths down; libraries take paths as
  arguments. Test output paths: `testing.md`.
- In docs and notes, write `$OPENSH_GAME/...` or `$OPENSH_BUILD/...`, never the expanded path
  (`naming.md`).
- Check before committing:
  `git grep -nIE '(^|[^A-Za-z])[A-Za-z]:[\\/]|(^|[\s"'"'"'])/[a-z]/|Users[\\/]' -- ':!LICENSE' ':!src/Cargo.lock'`
  should only match examples.
