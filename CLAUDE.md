# OpenSH

OpenSH is a clean-room, open-source reimplementation of an old 32-bit game engine.
It runs the original game's data files (and the OAE and GWX mod packs) on a new engine written
in Rust (x86-64) with wgpu, targeting Vulkan first. Stock data is the initial target.

## Hard rules (read every session)

1. **Never name the original game** anywhere. Use "OpenSH" / "the original game". See
   `instructions/naming.md` (the name check before every commit). Beware of
   leaks through paths and file names: the install path behind `$OPENSH_GAME` and some asset
   file names contain the name or abbreviation, so never paste raw listings or expanded paths
   into tracked files; write `$OPENSH_GAME/...` and describe files generically.
2. **No decompilation, disassembly or binary-code analysis of anything from the original.
   Ever.** Community documentation about the original stays forbidden. The mod packs' own
   documentation, configuration, patch settings file and data-file comments may be used for
   what the mods do, never for how the original's code works or is changed (ADR 0020, 0024).
   See `instructions/clean-room.md`.
3. **`assets/` and the original install (`$OPENSH_GAME`) are strictly read-only.** Never edit,
   delete, move or create anything in them, never commit them. Exceptions only as described in
   `instructions/assets.md`.
4. Paths are relative or come from environment variables (`instructions/paths.md`).
5. **Always use the asset data (main rule).** Every value, text, rule or look the data carries is
   read from the data at load (through the mod layers), never hard-coded; constants and our own
   string table only where no set's data has it (`instructions/code-conventions.md`, Layering).
6. Keep `documentation/`, `notes/`, `instructions/`, `tools/README.md` and `mistakes.md` up to
   date in the same change as the code. One topic per file
   (`instructions/documentation-workflow.md`).

## Layout

| Path | Purpose |
|------|---------|
| `src/` | Rust Cargo workspace (all engine code). |
| `tools/` | Scripts and helpers (`tools/README.md`). `tools/local/` is gitignored for local-only files. |
| `assets/` | Read-only research data: `stock/`, `oae/`, `gwx/` (data only). Gitignored. |
| `$OPENSH_GAME` | The original install for black-box observation (outside the repo). |
| `instructions/` | Scoped rules for how to work. Index: `instructions/README.md`. |
| `documentation/` | Docs for the **new** engine in topic folders, incl. `decisions/` (ADRs). Start at `documentation/README.md`. |
| `notes/` | Knowledge about the **old** engine/data, learned clean-room, by source. Start at `notes/README.md`. |
| `mistakes.md` | Mistakes, causes and fixes; distil into instructions, then prune. |

## Instruction files

Always: `instructions/clean-room.md`, `naming.md`, `assets.md`, `paths.md`.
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
