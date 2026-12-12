# Tools folder

- All scripts and helpers live in `tools/`, each listed in `tools/README.md`.
- Repo tooling is Python 3 (stdlib only) or shell; engine-related tools that need parsing
  should become Rust binaries in the workspace (e.g. `src/crates/opensh-tools`) and reuse
  `opensh-formats`.
- Tools never write into `assets/`; output goes to the scratchpad, `src/target/` or a path
  the user names.
- `tools/local/` is gitignored for local-only files. Prefer environment variables for
  private values (e.g. the forbidden names) so tools themselves can be committed.
- If a hook or tool behaves wrongly, fix it and extend its self-test.
- Python on this machine defaults to cp1252: always pass `encoding='utf-8'` to `open()` (or run
  with `PYTHONUTF8=1`), and never open a file for writing before the new content is built.
  Also pass `newline=''` (read and write) so LF files stay LF.
- Hook or guard changes must come with new self-test cases.
- Safety tools are designed adversarially: allowlists over denylists, fail closed on any
  error, and get an independent review that tries to bypass them (lesson from the first
  guard, which a review bypassed with ~40 commands).
- Shell parsing in hooks must respect quoting: text inside quotes (an awk or Python
  program, a message) is not shell syntax, so `>` or `|` there is not a redirect or pipe.
  Analyse such programs with their own rules instead (as for inline Python, awk and sed),
  and remember that "read-only" tools often have write features (sed `w`, awk `print > f`).
- A guard hook is a second line of defence, not the only one: where the OS can enforce a
  rule (ACLs on `assets/`), it should. Treat anything the hook cannot resolve (unknown
  variables, `$(...)`, `cd $x`) as touching protected paths.
- Decide "mentions a path" by how the text is used: in a shell command every word may be a
  path, but in a script body only path-shaped words and whole string literals are (prose in
  a replacement string is not), and `$VAR` text is only an expansion where something
  expands it. Block messages must say what matched (without expanded protected paths, which
  can contain the original's name), so false positives can be diagnosed.
- Prefer the Edit tool for doc text that mentions a data folder: an inline script whose text
  names a protected path is blocked as "writes files" even when it only reads. For reading,
  use Grep/Read or our own `--dump` tools, not inline Python.
- Batch surveys over the data are real-data tests (`#[ignore]`, `real_*`), not shell loops:
  the hook cannot resolve `$(...)` in a redirect target and assumes the worst. Literal
  redirect targets are fine.
- Working with the guard, not around it: write file lists out instead of `$(...)` (e.g.
  `rustfmt` over touched files); use Grep instead of loops over `${...}` file names; edit
  doc text naming a data variable or `assets/` with the Edit tool or a scratchpad script
  that takes the file as an argument; for checks over the data, first make a read-only
  listing into the scratchpad, then let a script read only that listing.
- When fixing file encodings, convert only files that are not valid UTF-8, and grep for
  mojibake (`â€`, `Ã`) afterwards.
