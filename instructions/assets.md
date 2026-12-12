# Asset handling

## Read-only
- `assets/` is **strictly read-only research material**: never edit, delete, move or create
  anything in it (including temp files, caches, extracted data). The same applies to the
  original install (`$OPENSH_GAME`). Output (extracts, dumps, renders) goes to the scratchpad,
  `src/target/`, `tools/local/` or a path the user names.
- A Claude Code hook (`tools/claude-hooks/guard_assets.py`) blocks writes to both; never try to
  work around it (no alternative commands, scripts or tools to get past it). How to work with
  it: `guard-hook.md`.
- Second layer for `assets/` (not the original install, which the platform's launcher may need
  to update): an NTFS deny ACL for the user's account (write, append, delete, attributes,
  inherited by everything inside) plus a deny "delete child" on the repo folder itself, so
  `assets/` cannot be renamed or removed as a whole. Reads and copies out work normally.
  Check with `icacls assets` (first line shows `(DENY)`).
- The hook cannot see what a started program does (a script, `cargo run`). Therefore our own
  code and tools must never open protected paths for writing; review for this.
- Never commit asset bytes, extracted textures, or test fixtures copied from them.

## Exceptions (user-approved only)
Only the user can approve changing research data (e.g. removing material that is forbidden
under the clean-room rules). Process:
1. Claude lists the exact files/folders and why, and asks.
2. The user approves and temporarily disables the hook themselves (moves
   `.claude/settings.json` out of the project) and lifts the ACL from the repo root:
   `icacls assets /remove:d %USERNAME%` and `icacls . /remove:d %USERNAME%`.
3. Claude deletes exactly the approved items and verifies. Removed files are never named or
   recorded anywhere in the project (notes, docs, instructions or commit messages).
4. The user re-applies the ACL: `icacls assets /deny "%USERNAME%:(OI)(CI)(WD,AD,WEA,WA,DE,DC)"`
   and `icacls . /deny "%USERNAME%:(DC)"`. Claude restores `.claude/settings.json` if asked (never commit its removal), runs the
   self-test, and probes the live hook with a command that is harmless even if it were not
   blocked: `rm -f` of a file name that does not exist in a protected folder. Never probe with
   a command that would create or change anything.

## Contents
- `assets/stock`: the stock install's data, plus stock manuals/readmes (allowed).
- `assets/oae`, `assets/gwx`: mod-pack installs, `data/` only (see `notes/data-layout.md`).
  OAE also keeps the publisher's licence/readme at its root (byte-identical to stock's).
- No executables exist in `assets/`. If any appear, don't read them; tell the user.

## Data sets
- Supported data sets: stock (initial target), OAE, GWX (ADR 0003).
- The engine takes a data root (`--data <dir>` or `OPENSH_DATA`); each data set runs from its
  root. Mod layers over it: `OPENSH_MODS` (ADR 0003).
- Analysing the data: `format-analysis.md`; reading it without tripping the hook:
  `guard-hook.md`.
