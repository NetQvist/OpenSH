# Shared code: reuse before writing

Where the shared building blocks live. Load before adding a helper. **Keep these files
current**: add a row when a shared building block appears, change it when one moves. A row
naming several crates goes under its lowest crate by layer (`documentation/architecture.md`;
on a tie, the crate listed first in the row).

## Reuse before writing
- Before adding a helper, search the workspace (`Grep` for the concept, read the crate's
  `lib.rs` docs and `documentation/architecture.md`) and the tables in this folder. Extend the existing
  helper rather than writing a second one.
- Something needed by two crates moves down to the lowest layer that both may depend on
  (ADR 0006). Never copy code between crates; if a lower crate lacks it, add it there.

## Crate to file

Each file holds a table `| Need | Use | Crate |`, grouped by crate.

| Crate | File |
|-------|------|
| `opensh-core`, `opensh-vfs`, `opensh-formats`, `opensh-save`, `opensh-memtrack`, `opensh-testkit`, workspace dependencies (`glam`) | `base.md` |
| `opensh-assets`, `opensh-world`, `opensh-ocean`, `opensh-audio` | `assets-world.md` |
| `opensh-sim`, `opensh-campaign` | `sim.md` |
| `opensh-gfx`, `opensh-render` | `render.md` |
| `opensh-ui`, `opensh-app`, `opensh-fxdata`, `opensh-present`, `opensh-map`, `opensh-player`, `opensh-gamesound`, `opensh-hud`, `opensh` (the game crate) | `ui-app.md` |
