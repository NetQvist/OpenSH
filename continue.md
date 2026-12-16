# Continue: OpenSH state for the next session

Hand-off note, 2026-12-16. Volatile state only; rules live in `CLAUDE.md` and
`instructions/`. Update or remove it as work moves on.

## Read first
`CLAUDE.md`, `mistakes.md`, the instruction files the task needs (`instructions/README.md`),
then `documentation/missing.md` (**the work list**, ranked, with the questions for the
observer at the end), `documentation/status.md` and `documentation/open-values.md`.

## Where we are
- The game is feature complete in breadth (all but movies, multiplayer and the mission
  editor). Work fills gaps from `missing.md` and matches the observations.
- Skeleton phase: compile + tiny unit tests; the commit gate is fmt + clippy + name check
  (`instructions/test-runs.md`).
- `main` equals `origin/main` after the last round (see `git log`).
- Open items and next work: `documentation/missing.md`.

## Right now
- **Another session** works on effects (render, app spray/effects, ocean, sim wave physics)
  in the same tree: never stage its files; stage mixed docs (`missing.md`,
  `open-values.md`) hunk by hunk (`instructions/git.md`).
- Two GPU wake tests in opensh-render failed during that session's work (check whether they
  still do; the foam test was rewritten since): `gpu_wake_foam_shows_pale_from_below`,
  `gpu_hull_wash_hugs_the_hull_in_a_choppy_sea`.
