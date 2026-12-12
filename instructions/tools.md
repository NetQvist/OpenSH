# Tools folder, scripts and hooks

Using the guard hook (as opposed to changing it): `guard-hook.md`.

## The tools folder
- All scripts and helpers live in `tools/`, each listed in `tools/README.md`.
- Repo tooling is Python 3 (stdlib only) or shell. Engine-related tools that need parsing,
  and reusable inspection code, become Rust binaries in the workspace (`opensh-inspect`,
  ADR 0006) that reuse `opensh-formats`, not ad-hoc scripts in the repo.
- Tools never write into protected paths (`assets.md`).
- `tools/local/` is gitignored for local-only files. Prefer environment variables for
  private values (e.g. the forbidden names) so tools themselves can be committed.

## Python and file encodings
- Python on this machine defaults to cp1252: always pass `encoding='utf-8'` to `open()` (or run
  with `PYTHONUTF8=1`), and also `newline=''` (read and write) so LF files stay LF.
- Never open a file for writing before the new content is built (a cp1252 error after
  `open(p, 'w')` empties the file). Prefer the Edit tool for edits.
- When fixing file encodings, convert only files that are not valid UTF-8, and grep for
  mojibake (`â€`, `Ã`) afterwards.

## Hooks and safety tools (changing them)
- If a hook or tool behaves wrongly, fix it; every hook or guard change comes with new
  self-test cases.
- Safety tools are designed adversarially: allowlists over denylists, fail closed on any
  error, and get an independent review that tries to bypass them (lesson from the first
  guard, which a review bypassed with ~40 commands).
- A guard hook is a second line of defence, not the only one: where the OS can enforce a
  rule (ACLs on `assets/`), it should. Treat anything the hook cannot resolve (unknown
  variables, `$(...)`, `cd $x`) as touching protected paths.
- Shell parsing in hooks must respect quoting: text inside quotes (an awk or Python
  program, a message) is not shell syntax, so `>` or `|` there is not a redirect or pipe.
  Analyse such programs with their own rules instead (as for inline Python, awk and sed),
  and remember that "read-only" tools often have write features (sed `w`, awk `print > f`).
- Decide "mentions a path" by how the text is used: in a shell command every word may be a
  path, but in a script body only path-shaped words and whole string literals are (prose in
  a replacement string is not), and `$VAR` text is only an expansion where something
  expands it.
- Block messages must say what matched (without expanded protected paths, which can contain
  the original's name), so false positives can be diagnosed.
