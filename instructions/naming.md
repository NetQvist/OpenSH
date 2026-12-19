# Naming rule

- The game the data comes from is never named in this repository: not in code, comments,
  docs, commit messages, file names or crate names. Say "OpenSH", "the data" or "the data
  set" (stock, OAE, GWX). Don't name its publisher or its series either.
- The **full title**, in any capitalisation, spacing or punctuation, is never acceptable.
- The **short abbreviation** (and those of the other titles in the same series) should be avoided. Where unavoidable (e.g. quoting a real asset
  path), the line must carry the marker `name-check: allow-abbrev`; otherwise describe the
  file generically.
- The **compatibility fix's name** (game abbreviation + "fix", any spelling) is banned with no
  override. Call it "the compatibility fix".
- Identifiers and text: no digit straight after a word that ends in "sh" (it reads as the
  abbreviation; a sprite layer once had to be renamed to letters `A`/`B`/`C`); pick a plain name.

## Leaks through paths and file names
- The install path behind `$OPENSH_GAME` and some asset file names contain the name or
  abbreviation. Never paste raw listings or expanded paths into tracked files, commit
  messages or notes: write `$OPENSH_GAME/...` (or `$env:OPENSH_GAME`) and describe files
  generically.
- Tool output and messages must not print expanded install paths either.

## The check (run by hand before every commit)
No git hook runs it, so run `tools/name_check.py` yourself before **every** commit:
- `python tools/name_check.py --staged` (staged files and their paths),
- `python tools/name_check.py --msg <message file>` (the commit message),
- `python tools/name_check.py <files>` on files you touch (agents, before reporting), and
  `--all` before large commits and at milestones (also scans new untracked files).

Exit 0 = clean, 1 = violation, 2 = `OPENSH_FORBIDDEN_NAMES` missing: on 1 or 2, don't commit
(on 2, ask the user). The forbidden terms live only in that variable: never write its value
into tracked files, commit messages or notes. The checker misses inserted words, spelled-out
numbers and digit-for-letter swaps: still read what you write. Its internals and how to add a
term: `tools.md`, "The name checker".
