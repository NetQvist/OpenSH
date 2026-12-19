# OpenSH

OpenSH is an open-source game engine for an old Second World War submarine game. It runs that
game's data files (and the OAE and GWX mod packs) on its own engine written in Rust (x86-64)
with wgpu, targeting Vulkan first. Stock data is the initial target.

## Hard rules (read every session)

1. **Never name the game the data comes from** anywhere. Use "OpenSH", "the data" or "the
   data set". See `instructions/naming.md` (the name check before every commit). Beware of
   leaks through paths and file names: the install path behind `$OPENSH_GAME` and some asset
   file names contain the name or abbreviation, so never paste raw listings or expanded paths
   into tracked files; write `$OPENSH_GAME/...` and describe files generically.
2. **Never copy copyrighted content** (text, art, audio, code) into the repository. Third-party
   code and assets only where their licence allows it, with the notice kept
   (`instructions/sources.md`).
3. **`assets/` and the game install (`$OPENSH_GAME`) are strictly read-only.** Never edit,
   delete, move or create anything in them, never commit them. Exceptions only as described in
   `instructions/assets.md`.
4. Paths are relative or come from environment variables (`instructions/paths.md`).
5. **Always use the asset data (main rule).** Every value, text, rule or look the data carries is
   read from the data at load (through the mod layers), never hard-coded; constants and our own
   string table only where no set's data has it (`instructions/code-conventions.md`, Layering).
6. Keep `documentation/`, `instructions/`, `tools/README.md` and `mistakes.md` up to date in
   the same change as the code. `documentation/` describes OpenSH as it is now. One topic per
   file (`instructions/documentation-workflow.md`).

## Layout

| Path | Purpose |
|------|---------|
| `src/` | Rust Cargo workspace (all engine code). |
| `tools/` | Scripts and helpers (`tools/README.md`). `tools/local/` is gitignored for local-only files. |
| `assets/` | Read-only game data: `stock/`, `oae/`, `gwx/` (data only). Gitignored. |
| `$OPENSH_GAME` | A game install (outside the repo), read-only. |
| `instructions/` | Scoped rules for how to work. Index: `instructions/README.md`. |
| `documentation/` | Docs for the engine in topic folders. Start at `documentation/README.md`. |
| `notes/` | Research notes on the game data (formats, contents) and real-world history; not cited by `documentation/`. |
| `mistakes.md` | Mistakes, causes and fixes; distil into instructions, then prune. |

## Instruction files

Always: `instructions/naming.md`, `assets.md`, `paths.md`.
By task: load the files the task needs from the index with "load when…" hints,
`instructions/README.md`.

## Session start checklist
- `OPENSH_FORBIDDEN_NAMES` is set (`python tools/name_check.py --all` exits 0, not 2).
- Read `mistakes.md` and the instruction files relevant to the task.

## Environment variables
To start, an agent needs `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX`, `OPENSH_GAME`,
`OPENSH_FORBIDDEN_NAMES` and `OPENSH_BUILD`. The full table: `documentation/building.md`.

## Build

```
cd src
cargo build
python ../tools/test.py quick <crate>              # tests of a crate you changed (instructions/test-runs.md)
cargo run -p opensh -- --data ../assets/stock     # or set OPENSH_DATA (no default)
```
