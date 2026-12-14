# Asset handling

## Read-only
- `assets/` is **strictly read-only research material**: never edit, delete, move or create
  anything in it (including temp files, caches, extracted data). The same applies to the
  original install (`$OPENSH_GAME`). Output (extracts, dumps, renders) goes to the scratchpad,
  `src/target/`, `tools/local/` or a path the user names.
- Second layer for `assets/` (not the original install, which the platform's launcher may need
  to update): an NTFS deny ACL for the user's account (write, append, delete, attributes,
  inherited by everything inside) plus a deny "delete child" on the repo folder itself, so
  `assets/` cannot be renamed or removed as a whole. Reads and copies out work normally.
  Check with `icacls assets` (first line shows `(DENY)`).
- No tooling checks this any more (ADR 0022): our own code, tools and commands must never
  open the data or the install for writing; review for this.
- Never commit asset bytes, extracted textures, or test fixtures copied from them.

## Exceptions (user-approved only)
Only the user can approve changing research data (e.g. removing material that is forbidden
under the clean-room rules). Process:
1. Claude lists the exact files/folders and why, and asks.
2. The user approves and lifts the ACL from the repo root:
   `icacls assets /remove:d %USERNAME%` and `icacls . /remove:d %USERNAME%`.
3. Claude deletes exactly the approved items and verifies. Removed files are never named or
   recorded anywhere in the project (notes, docs, instructions or commit messages).
4. The user re-applies the ACL: `icacls assets /deny "%USERNAME%:(OI)(CI)(WD,AD,WEA,WA,DE,DC)"`
   and `icacls . /deny "%USERNAME%:(DC)"`, and checks it with `icacls assets`.

## Reading the data
- The data is there to be read: any read-only way is fine (observer's decision, 2026-12-12).
  Read/Grep/Glob, inline Python, scripts, `xxd`/`od`/`head`, `cargo run` / `cargo test` and
  our own `--dump` tools are all allowed. What is forbidden is changing it.
- Repeated surveys or probes worth keeping belong in our Rust tools or real-data tests; a
  one-off probe can be a temporary `#[ignore]` test, deleted when done. Example: unit
  parameters with `cargo run --release -p opensh-sim --example units -- ../assets/stock [filter]`.

## Contents
- `assets/stock`: the stock install's data, plus stock manuals/readmes (allowed).
- `assets/oae`, `assets/gwx`: mod-pack installs: `data/`, plus the packs' patch settings file
  at the root (ADR 0024; see `notes/data-layout.md`).
  OAE also keeps the publisher's licence/readme at its root (byte-identical to stock's).
- No executables exist in `assets/`. If any appear, don't read them; tell the user.

## Data sets
- Supported data sets: stock (initial target), OAE, GWX (ADR 0003).
- The engine takes a data root (`--data <dir>` or `OPENSH_DATA`); each data set runs from its
  root. Mod layers over it: `OPENSH_MODS` (ADR 0003).
- Analysing the data: `format-analysis.md`.
