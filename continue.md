# Continue: OpenSH state for the next session

Hand-off note, 2026-12-17. Volatile state only; rules live in `CLAUDE.md` and
`instructions/`. Update or remove it as work moves on.

## Read first
`CLAUDE.md`, `mistakes.md`, the instruction files the task needs (`instructions/README.md`),
then `documentation/missing.md` (**the work list**, ranked, with the questions for the
observer at the end), `documentation/status.md` and `documentation/open-values.md`.

## Where we are
- The game is feature complete in breadth (all but movies and the mission editor;
  multiplayer is built, ADR 0025, `game/multiplayer.md`). Work fills gaps from `missing.md`
  and matches the observations.
- Skeleton phase: compile + tiny unit tests; the commit gate is fmt + clippy + name check
  (`instructions/test-runs.md`).
- `main` equals `origin/main` after the last round (see `git log`).
- Open items and next work: `documentation/missing.md`.

## Right now
- No other session is known to be editing the tree; still stage named files only
  (`instructions/git.md`).
