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
- Block messages and tool output must not print expanded protected paths either
  (`tools.md`).

## The checker
- Enforced by `tools/name_check.py`, run by the git hooks in `tools/git-hooks/` on staged files
  and commit messages. The forbidden terms are **not** in the repository: they live in the
  environment variable `OPENSH_FORBIDDEN_NAMES` (persistent Windows user variable; the checker
  also reads it from the registry). Format: `;`-separated `hard:<term>` (always forbidden, any
  case/separators) and `soft:<term>` (abbreviations, allowed only with the marker).
- Never write the variable's value into tracked files, commit messages or notes. To add a
  term: `setx OPENSH_FORBIDDEN_NAMES "<old value>;hard:<new term>"`.
- The checker normalises case, separators, line breaks, accents, zero-width characters, HTML
  entities, URL escapes and common look-alike letters, and catches the abbreviation glued to
  a preceding word. It does **not** catch inserted words, spelled-out numbers or digit-for-
  letter swaps: still read what you write.
- `--all` also scans new untracked files. Avoid identifiers that embed digits after a short
  word (a helper once tripped the checker that way); pick a plain name.
- Run `python tools/name_check.py <files>` on every file you touch, and `--all` before large
  commits. Exit code 2 means the variable is missing: the hooks then **refuse** the commit.
  `OPENSH_NAME_CHECK_OPTOUT=1` overrides for one command; only the user may decide to use it.
