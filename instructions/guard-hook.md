# Working with the guard hook

The Claude Code hook `tools/claude-hooks/guard_assets.py` keeps `assets/`, `$OPENSH_GAME` and
`$OPENSH_PROTECTED` read-only (`assets.md`; what it checks: `tools/README.md`). Work with it,
never around it: no alternative commands, scripts or tools to get past a block. Rules for
changing the hook itself: `tools.md`.

## How it decides
- It is an allowlist: once a command touches a protected path, only known read-only commands
  pass.
- Anything it cannot resolve (unknown variables, `$(...)`, `${...}`, `read f`, `cd $x`)
  counts as touching protected paths, so the command is refused.
- It cannot see what a started program does (a script, `cargo run`): our code must never
  write to protected paths (`assets.md`).
- **False positives:** if a genuinely read-only action is blocked, use the Read/Glob/Grep
  tools or a read-only script in the scratchpad, and log the case in `mistakes.md` so the hook
  can be improved. Never rephrase a *write* to get past it.

## Reading the data
- The data is there to be read: any read-only way is fine (owner's decision, 2026-12-12).
  Read/Grep/Glob, inline Python (`python - <<'EOF' … EOF`, `python -c`), `xxd`/`od`/`head`,
  `cargo run` / `cargo test` and our own `--dump` tools are all allowed. What is forbidden is
  changing it: never write, move, delete or create anything there (`assets.md`).
- The hook has to see that a command only reads. It cannot look inside a saved script or a
  built binary, so a saved script or a binary started directly from `target/` (or a copy)
  that takes a protected path is blocked. Use inline code, `cargo run`/`cargo test` from
  `src/`, or a saved script that reads a read-only listing (below) instead.
- Repeated surveys or probes worth keeping belong in our Rust tools or real-data tests; a
  one-off probe can be a temporary `#[ignore]` test, deleted when done. Example: unit
  parameters with `cargo run --release -p opensh-sim --example units -- ../assets/stock [filter]`.

## Commands and edits near protected names
- Write file lists out instead of `$(...)` (e.g. `rustfmt` over touched files); use Grep
  instead of loops over `${...}` file names.
- Edit doc text that names a data variable or `assets/` with the Edit tool, or with a
  scratchpad script that takes the file as an argument: an inline script whose text names a
  protected path in a write position is blocked as "writes files" even when it only reads.
  For reading such files, Grep/Read is simplest.
- If a commit message mentions a protected folder name (e.g. the word for the data folder),
  the hook may read it as a path and block a heredoc commit: write the message to a file in
  `tools/local/` and use `git commit -F <file>`, then delete the file.
