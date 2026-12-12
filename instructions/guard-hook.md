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
- Read the data only through `cargo run` / `cargo test`, run from `src/` (the hook must see
  the command): never start a built binary from `target/` with a data path, never run a copied
  binary or a scratch script on it. Several screenshots = several `cargo run` calls. A one-off
  probe goes into a temporary `#[ignore]` test, deleted when done. Example: unit parameters
  from the data with `cargo run --release -p opensh-sim --example units -- ../assets/stock [filter]`.
  *(Open conflict, owner to decide: `format-analysis.md`, "Tooling", still allows inline
  Python and `xxd`/`od`/`head` for reading `assets/`.)*
- Spell every data path out literally in the command (no shell variables, `$(...)` or
  `${...}` around it).
- Batch surveys over the data are real-data tests (`#[ignore]`, `real_*`, `testing.md`), not
  shell loops: the hook cannot resolve `$(...)` in a redirect target and assumes the worst.
  Literal redirect targets are fine.
- For checks over the data, first make a read-only listing into the scratchpad, then let a
  script read only that listing.
- PDFs: `pdftotext <protected pdf> <out>` is allowed when `<out>` is outside the protected
  roots or `-` (stdout). Always name the output: without it, pdftotext writes the `.txt` next
  to the PDF, so the hook blocks it. Loops are fine when the variables are literal in the
  command (`S=...; for f in a b; do pdftotext "$D/$f.pdf" "$S/$f.txt"; done`); a value the hook
  cannot resolve (`$(...)`, `read f`) makes the output path unknown, so it is refused.

## Commands and edits near protected names
- Write file lists out instead of `$(...)` (e.g. `rustfmt` over touched files); use Grep
  instead of loops over `${...}` file names.
- Edit doc text that names a data variable or `assets/` with the Edit tool, or with a
  scratchpad script that takes the file as an argument: an inline script whose text names a
  protected path is blocked as "writes files" even when it only reads. For reading, use
  Grep/Read or our own `--dump` tools, not inline Python.
- If a commit message mentions a protected folder name (e.g. the word for the data folder),
  the hook may read it as a path and block a heredoc commit: write the message to a file in
  `tools/local/` and use `git commit -F <file>`, then delete the file.
