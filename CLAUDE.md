# OpenSH

OpenSH is a clean-room, open-source reimplementation of an old 32-bit game engine.
It runs the original game's data files (and the OAE and GWX mod packs) on a new engine written
in Rust (x86-64) with wgpu, targeting Vulkan first. Stock data is the initial target.

## Hard rules (read every session)

1. **Never name the original game** anywhere. Use "OpenSH" / "the original game". See
   `instructions/naming.md`; run `tools/name_check.py` by hand before every commit (no hook). Beware of
   leaks through paths and file names: the install path behind `$OPENSH_GAME` and some asset
   file names contain the name or abbreviation, so never paste raw listings or expanded paths
   into tracked files; write `$OPENSH_GAME/...` and describe files generically.
2. **No decompilation, disassembly or binary-code analysis of anything from the original.
   Ever.** No community documentation for now (mod-pack docs included). See
   `instructions/clean-room.md`.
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

## Instruction files (load the relevant ones before working; index with "load when…" hints: `instructions/README.md`)

Always:
- `instructions/clean-room.md` — allowed/forbidden sources; mod-pack docs; stop at the boundary.
- `instructions/naming.md` — the naming rule, leaks through paths/file names, the checker (run by hand).
- `instructions/assets.md` — read-only data and install; ACL; exception process; reading the data; data sets.
- `instructions/paths.md` — relative paths and environment variables only.

By task:
- `instructions/provenance.md` — citing sources in notes; confidence; value precedence.
- `instructions/format-analysis.md` — analysing data formats from the bytes only.
- `instructions/original-install.md` — black-box use of the original install; screenshots.
- `instructions/documentation-workflow.md` — layout of docs/notes (folders, README indexes, size cap), ADRs, images, mistakes.md, milestone review.
- `instructions/rust-style.md` — Rust workspace, crates, dependencies, errors.
- `instructions/code-conventions.md` — layering, modern techniques, readable code, performance (keep current).
- `instructions/shared-code.md` — reuse first; table of shared building blocks (keep current).
- `instructions/testing.md` — test tiers, groups and layout.
- `instructions/test-runs.md` — test commands; agents test only their changes; coordinator runs full suites.
- `instructions/test-speed.md` — fast real-data tests; measured costs.
- `instructions/rendering.md` — wgpu/Vulkan rules.
- `instructions/tools.md` — the tools folder, scripts, encodings.
- `instructions/git.md` — commits, staging in a shared index.
- `instructions/agents.md` — subagent delegation; Haiku/Sonnet where they fit; briefs.
- `instructions/build-folders.md` — cargo target dirs; disk clean-up.

## Session start checklist
- `OPENSH_FORBIDDEN_NAMES` is set (`python tools/name_check.py --all` exits 0, not 2).
- Read `mistakes.md` and the instruction files relevant to the task.

## Environment variables
`OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX`, `OPENSH_GAME`, `OPENSH_MOD_DOCS`,
`OPENSH_FORBIDDEN_NAMES` (terms for `tools/name_check.py`), `OPENSH_CONFIG` (game settings file, optional), `OPENSH_MODS` (mod layers over the data, optional), `OPENSH_PROFILE` (force stock/oae/gwx, optional), `OPENSH_BUILD` (build output root, optional), `OPENSH_IMPORT_CAREERS` (folders to look for the original's careers to import, optional) — see
`documentation/building.md`.

## Build

```
cd src
cargo build
cargo test
cargo run -p opensh -- --data ../assets/stock     # or set OPENSH_DATA (no default)
```
