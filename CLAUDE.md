# OpenSH

OpenSH is a clean-room, open-source reimplementation of an old 32-bit game engine.
It runs the original game's data files (and the OAE and GWX mod packs) on a new engine written
in Rust (x86-64) with wgpu, targeting Vulkan first. Stock data is the initial target.

## Hard rules (read every session)

1. **Never name the original game** anywhere. Use "OpenSH" / "the original game". See
   `instructions/naming.md`; enforced by `tools/name_check.py` in the git hooks. Beware of
   leaks through paths and file names: the install path behind `$OPENSH_GAME` and some asset
   file names contain the name or abbreviation, so never paste raw listings or expanded paths
   into tracked files; write `$OPENSH_GAME/...` and describe files generically.
2. **No decompilation, disassembly or binary-code analysis of anything from the original.
   Ever.** No community documentation for now (mod-pack docs included). See
   `instructions/clean-room.md`.
3. **`assets/` and the original install (`$OPENSH_GAME`) are strictly read-only.** Never edit,
   delete, move or create anything in them, never commit them. A hook blocks writes; never work
   around it. Exceptions only as described in `instructions/assets.md`.
4. Paths are relative or come from environment variables (`instructions/paths.md`).
5. Keep `documentation/`, `notes/`, `instructions/`, `tools/README.md` and `mistakes.md` up to
   date in the same change as the code. One topic per file
   (`instructions/documentation-workflow.md`).

## Layout

| Path | Purpose |
|------|---------|
| `src/` | Rust Cargo workspace (all engine code). |
| `tools/` | Scripts, hooks and helpers (`tools/README.md`). `tools/local/` is gitignored for local-only files. |
| `assets/` | Read-only research data: `stock/`, `oae/`, `gwx/` (data only). Gitignored. |
| `$OPENSH_GAME` | The original install for black-box observation (outside the repo). |
| `instructions/` | Scoped rules for how to work. Index: `instructions/README.md`. |
| `documentation/` | Docs for the **new** engine, incl. `decisions/` (ADRs). |
| `notes/` | Knowledge about the **old** engine/data, learned clean-room. |
| `mistakes.md` | Mistakes, causes and fixes; distil into instructions, then prune. |

## Instruction files (load the relevant ones before working; index with "load when…" hints: `instructions/README.md`)

Always:
- `instructions/clean-room.md` — allowed/forbidden sources; mod-pack docs; stop at the boundary.
- `instructions/naming.md` — the naming rule, leaks through paths/file names, the checker.
- `instructions/assets.md` — read-only data and install; ACL; exception process; data sets.
- `instructions/paths.md` — relative paths and environment variables only.
- `instructions/guard-hook.md` — working with the guard hook; how to read the data.

By task:
- `instructions/provenance.md` — citing sources in notes; confidence; value precedence.
- `instructions/format-analysis.md` — analysing data formats from the bytes only.
- `instructions/original-install.md` — black-box use of the original install; screenshots.
- `instructions/documentation-workflow.md` — notes, docs, ADRs, images, mistakes.md, milestone review.
- `instructions/rust-style.md` — Rust workspace, crates, dependencies, errors.
- `instructions/code-conventions.md` — layering, modern techniques, readable code, performance (keep current).
- `instructions/shared-code.md` — reuse first; table of shared building blocks (keep current).
- `instructions/testing.md` — test tiers/groups; agents test only their changes; coordinator runs full suites.
- `instructions/rendering.md` — wgpu/Vulkan rules.
- `instructions/tools.md` — the tools folder, scripts, encodings, changing hooks.
- `instructions/git.md` — commits, staging in a shared index, hooks.
- `instructions/agents.md` — subagent delegation; Haiku/Sonnet where they fit; briefs.
- `instructions/build-folders.md` — cargo target dirs; disk clean-up.

## Session start checklist
- The guard hook is active (`.claude/settings.json` present; if unsure, run
  `python tools/claude-hooks/test_guard_assets.py`).
- `OPENSH_FORBIDDEN_NAMES` is set (`python tools/name_check.py --all` exits 0, not 2; the git
  hooks refuse commits without it) and
  `git config core.hooksPath` is `tools/git-hooks`.
- Read `mistakes.md` and the instruction files relevant to the task.

## Environment variables
`OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX`, `OPENSH_GAME`, `OPENSH_PROTECTED`,
`OPENSH_FORBIDDEN_NAMES`, `OPENSH_CONFIG` (game settings file, optional), `OPENSH_MODS` (mod layers over the data, optional), `OPENSH_PROFILE` (force stock/oae/gwx, optional), `OPENSH_BUILD` (build output root, optional) — see
`documentation/building.md`.

## Build

```
cd src
cargo build
cargo test
cargo run -p opensh -- --data ../assets/stock     # or set OPENSH_DATA (no default)
```
