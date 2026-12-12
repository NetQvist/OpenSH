# Mistakes log

Record every mistake made while working on OpenSH: what happened, why, and how it was fixed.
When a pattern is clear, turn it into a rule in the relevant `instructions/*.md` file and
remove the entry here (note the migration in the commit message). Keep this file short.
Don't keep a history of migrated or removed entries here (no "migrated on …" remarks): git
has the history. With no open entries, the section just says _None._

## Format

```
### YYYY-MM-DD — short title
- What happened:
- Cause:
- Fix:
- Prevention / migrated to:
```

## Open entries

### 2026-12-12 — guard hook false positives during game wiring
- What happened: the guard blocked three harmless commands: a read-only `sed -n` loop whose
  file name came from a `${...}` expansion; an inline Python doc edit whose replacement text
  named the `OPENSH_MODS`/`OPENSH_PROFILE` variables; running the built game binary from
  `target/` with `--data ../assets/stock` (only `cargo run` is allowed).
- Cause: the hook cannot resolve expansions, treats any mention of a data variable in a
  writing script as a data read, and allows data paths only for `cargo run`/`cargo test`.
- Fix: Grep instead of the loop; the doc edits as scripts in the scratchpad taking the file
  as an argument; `cargo run --release` for every screenshot.
- Prevention / migrated to: (open) same family as the guard item in `status.md` "Next up".
