# Asset handling

## Read-only
- `assets/` is **strictly read-only research material**: never edit, delete, move or create
  anything in it (including temp files, caches, extracted data). Extract to the scratchpad or
  `src/target/` instead. The same applies to the original install (`$OPENSH_GAME`).
- A Claude Code hook (`tools/claude-hooks/guard_assets.py`) blocks writes to both; never try to
  work around it (no alternative commands, scripts or tools to get past it).
- The hook is an allowlist: once a command touches a protected path, only known read-only
  commands pass. **False positives:** if a genuinely read-only action is blocked, use the
  Read/Glob/Grep tools or a read-only script in the scratchpad, and log the case in
  `mistakes.md` so the hook can be improved. Never rephrase a *write* to get past it.
- PDFs: `pdftotext <protected pdf> <out>` is allowed when `<out>` is outside the protected
  roots or `-` (stdout). Always name the output: without it, pdftotext writes the `.txt` next
  to the PDF, so the hook blocks it. Run one plain call per file: inside a shell `for` loop
  the hook refuses it (it doesn't analyse loop bodies).
- The hook cannot see what a started program does (a script, `cargo run`). Therefore our own
  code and tools must never open protected paths for writing; review for this.

## Exceptions (user-approved only)
Only the user can approve changing research data (e.g. removing material that is forbidden
under the clean-room rules). Process:
1. Claude lists the exact files/folders and why, and asks.
2. The user approves and temporarily disables the hook themselves (moves
   `.claude/settings.json` out of the project).
3. Claude deletes exactly the approved items and verifies. Removed files are never named or
   recorded anywhere in the project (notes, docs, instructions or commit messages).
4. Claude restores `.claude/settings.json` if asked (never commit its removal), runs the
   self-test, and probes the live hook with a command that is harmless even if it were not
   blocked: `rm -f` of a file name that does not exist in a protected folder. Never probe with
   a command that would create or change anything.

## Contents
- `assets/stock`: the stock install's data, plus stock manuals/readmes (allowed).
- `assets/oae`, `assets/gwx`: mod-pack installs, `data/` only (see `notes/data-layout.md`).
  OAE also keeps the publisher's licence/readme at its root (byte-identical to stock's).
- No executables exist in `assets/`. If any appear, don't read them; tell the user.

## Working with the data
- Supported data sets: stock (initial target), OAE, GWX (ADR 0003).
- Never commit asset bytes, extracted textures, or test fixtures copied from them.
- The engine takes a data root (`--data <dir>` or `OPENSH_DATA`); each data set runs from its
  root. Layering of user-supplied mods is a later VFS feature (ADR 0003).
- When investigating a format, compare stock vs. both mod packs: mods often push formats
  beyond stock values and reveal optional fields.
- Record findings in `notes/formats/<ext>.md` (one file per format, from `_template.md`).
