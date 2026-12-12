# Asset handling

## Read-only
- `assets/` is **strictly read-only research material**: never edit, delete, move or create
  anything in it (including temp files, caches, extracted data). Extract to the scratchpad or
  `src/target/` instead. The same applies to the original install (`$OPENSH_GAME`).
- A Claude Code hook (`tools/claude-hooks/guard_assets.py`) blocks writes to both; never try to
  work around it (no alternative commands, scripts or tools to get past it).
- Second layer for `assets/` (not the original install, which the platform's launcher may need
  to update): an NTFS deny ACL for the user's account (write, append, delete, attributes,
  inherited by everything inside) plus a deny "delete child" on the repo folder itself, so
  `assets/` cannot be renamed or removed as a whole. Reads and copies out work normally.
  Check with `icacls assets` (first line shows `(DENY)`).
- The hook is an allowlist: once a command touches a protected path, only known read-only
  commands pass. **False positives:** if a genuinely read-only action is blocked, use the
  Read/Glob/Grep tools or a read-only script in the scratchpad, and log the case in
  `mistakes.md` so the hook can be improved. Never rephrase a *write* to get past it.
- PDFs: `pdftotext <protected pdf> <out>` is allowed when `<out>` is outside the protected
  roots or `-` (stdout). Always name the output: without it, pdftotext writes the `.txt` next
  to the PDF, so the hook blocks it. Loops are fine when the variables are literal in the
  command (`S=...; for f in a b; do pdftotext "$D/$f.pdf" "$S/$f.txt"; done`); a value the hook
  cannot resolve (`$(...)`, `read f`) makes the output path unknown, so it is refused.
- The hook cannot see what a started program does (a script, `cargo run`). Therefore our own
  code and tools must never open protected paths for writing; review for this.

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

## Working with the data
- Supported data sets: stock (initial target), OAE, GWX (ADR 0003).
- Never commit asset bytes, extracted textures, or test fixtures copied from them.
- The engine takes a data root (`--data <dir>` or `OPENSH_DATA`); each data set runs from its
  root. Layering of user-supplied mods is a later VFS feature (ADR 0003).
- When investigating a format, compare stock vs. both mod packs: mods often push formats
  beyond stock values and reveal optional fields.
- Record findings in `notes/formats/<ext>.md` (one file per format, from `_template.md`).
- Read the data only through `cargo run` / `cargo test` (the guard allows nothing else):
  never start a built binary from `target/` with a data path. A one-off probe goes into a
  temporary `#[ignore]` test, deleted when done.
- Spell every data path out literally in the command (no shell variables, `$(...)` or
  `${...}` around it): the guard reads the command text and treats what it cannot resolve
  as touching protected paths.
