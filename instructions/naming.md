# Naming rule

- The original game is never named in this repository: not in code, comments, docs, commit
  messages, file names or crate names. Say "OpenSH", "the original game" or "the original
  engine". Don't name its publisher or its series either.
- The **full title**, in any capitalisation, spacing or punctuation, is never acceptable.
- The **short abbreviation** (and those of the other titles in the same series) should be avoided. Where unavoidable (e.g. quoting a real asset
  path), the line must carry the marker `name-check: allow-abbrev`; otherwise describe the
  file generically.
- The **compatibility fix's name** (game abbreviation + "fix", any spelling) is banned with no
  override. Call it "the compatibility fix".

## Leaks through paths and file names
- The install path behind `$OPENSH_GAME` and some asset file names contain the name or
  abbreviation. Never paste raw listings or expanded paths into tracked files, commit
  messages or notes: write `$OPENSH_GAME/...` (or `$env:OPENSH_GAME`) and describe files
  generically.
- Tool output and messages must not print expanded install paths either.

## The checker (run by hand before every commit)
- `tools/name_check.py` checks for the names. No git hook runs it any more (ADR 0022), so run
  it yourself before **every** commit:
  - `python tools/name_check.py --staged` (staged files and their paths),
  - `python tools/name_check.py --msg <message file>` (the commit message),
  - `python tools/name_check.py <files>` on files you touch, and `--all` before large commits
    and at milestones (also scans new untracked files).
  Exit 0 = clean, 1 = violation, 2 = `OPENSH_FORBIDDEN_NAMES` missing: on 1 or 2, don't commit
  (on 2, ask the user).
- The forbidden terms are **not** in the repository: they live in the environment variable
  `OPENSH_FORBIDDEN_NAMES` (persistent Windows user variable; the checker also reads it from
  the registry). Format: `;`-separated `hard:<term>` (always forbidden, any case/separators)
  and `soft:<term>` (abbreviations, allowed only with the marker).
- Never write the variable's value into tracked files, commit messages or notes. To add a
  term: `setx OPENSH_FORBIDDEN_NAMES "<old value>;hard:<new term>"`.
- The checker normalises case, separators, line breaks, accents, zero-width characters, HTML
  entities, URL escapes and common look-alike letters, and catches the abbreviation glued to
  a preceding word. It does **not** catch inserted words, spelled-out numbers or digit-for-
  letter swaps: still read what you write.
- Avoid identifiers that embed digits after a short word (a helper once tripped the checker
  that way); pick a plain name.
