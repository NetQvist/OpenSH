# Asset handling

## Read-only
- `assets/` is **strictly read-only research material**: never edit, delete, move or create
  anything in it (including temp files, caches, extracted data). The same applies to the
  original install (`$OPENSH_GAME`), the observation folder and the mods folder. Output
  (extracts, dumps, renders) goes to the scratchpad, `src/target/`, `tools/local/`,
  `$OPENSH_BUILD` or a path the user names.
- An NTFS deny ACL protects `assets/` as a second layer (`icacls assets` shows `(DENY)` on
  its first line). No tooling checks this (ADR 0022): our own code, tools and commands must
  never open the data or the install for writing; review for this.
- Only the user can approve changing research data; the ACL and the process:
  `asset-exceptions.md`. Removed files are never named or recorded anywhere in the project.
- Never commit asset bytes, extracted textures, or test fixtures copied from them.

## Reading the data
- The data is there to be read: any read-only way is fine. Read/Grep/Glob, inline Python,
  scripts, `xxd`/`od`/`head`, `cargo run` / `cargo test` and our own `--dump` tools are all
  allowed. What is forbidden is changing it.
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
