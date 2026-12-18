# Tools folder and scripts

## The tools folder
- All scripts and helpers live in `tools/`, each listed in `tools/README.md`.
- Repo tooling is Python 3 (stdlib only) or shell. Engine-related tools that need parsing,
  and reusable inspection code, become Rust binaries in the workspace (`opensh-inspect`,
  ADR 0006) that reuse `opensh-formats`, not ad-hoc scripts in the repo.
- Tools never write into the data or the original install (`assets.md`).
- Scripts that launch the game, the viewer or a window example set `OPENSH_QUIET=1` in the
  child's environment (`agents.md`, "No visible windows, no sound").
- `tools/local/` is gitignored for local-only files. Prefer environment variables for
  private values so tools themselves can be committed.

## Python and file encodings
- Python on this machine defaults to cp1252: always pass `encoding='utf-8'` to `open()` (or run
  with `PYTHONUTF8=1`), and also `newline=''` (read and write) so LF files stay LF; or read and
  write bytes. Text mode on Windows writes `\n` as `\r\n`. After a scripted edit, check
  `git diff --stat` for whole-file changes (a line-ending flip).
- Never open a file for writing before the new content is built (a cp1252 error after
  `open(p, 'w')` empties the file). Prefer the Edit tool for edits.
- When fixing file encodings, convert only files that are not valid UTF-8, and grep for
  mojibake (`â€`, `Ã`) afterwards.

## The name checker
How to run it and what its exit codes mean: `naming.md`. Internals:
- The forbidden terms are **not** in the repository: they live in the environment variable
  `OPENSH_FORBIDDEN_NAMES` (persistent Windows user variable; the checker also reads it from
  the registry). Format: `;`-separated `hard:<term>` (always forbidden, any case/separators)
  and `soft:<term>` (abbreviations, allowed only with the marker `name-check: allow-abbrev`).
- To add a term: `setx OPENSH_FORBIDDEN_NAMES "<old value>;hard:<new term>"`.
- The checker normalises case, separators, line breaks, accents, zero-width characters, HTML
  entities, URL escapes and common look-alike letters, and catches the abbreviation glued to
  a preceding word. It does **not** catch inserted words, spelled-out numbers or digit-for-
  letter swaps.

## Scripted edits
- A scripted edit that cuts between two markers anchors both ends on text unique to the block
  (or on the parsed item), never on a bare closing token such as `});`; compare the number of
  lines removed with the block's size. A file cut by mistake is taken again read-only with
  `git show HEAD:<path>`, never by a checkout.
