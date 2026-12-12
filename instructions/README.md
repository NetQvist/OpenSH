# Instructions index

Scoped rules for working on OpenSH. Each file covers one topic, and each rule lives in one
file (others link to it); keep them short and current. The hard rules are in `/CLAUDE.md`.

## Always (every session)
| File | Load when… |
|------|------------|
| `clean-room.md` | Always: allowed and forbidden sources, the audited mod-pack documents, what to do at the boundary. |
| `naming.md` | Always: never naming the original game; leaks through paths and file names; the name checker. |
| `assets.md` | Always: `assets/` and the original install are read-only; the ACL; the user-approved exception process; the data sets. |
| `paths.md` | Always: relative paths and environment variables only. |
| `guard-hook.md` | Any command near the data or the original install, reading the data, or a blocked command. |

## By task
| File | Load when… |
|------|------------|
| `provenance.md` | Writing or checking a note: citation forms, confidence levels, value precedence. |
| `format-analysis.md` | Analysing a data format from the bytes; writing a format note. |
| `original-install.md` | Observing the original game (playing, screenshots, timings). |
| `documentation-workflow.md` | Writing notes, docs or ADRs; images; `mistakes.md`; the milestone review. |
| `rust-style.md` | Writing Rust: workspace and crates, dependencies, errors, logging, formatting. |
| `code-conventions.md` | Writing engine code: layering, modern techniques, readable code, performance. |
| `shared-code.md` | Before adding a helper: reuse rules and the table of shared building blocks. |
| `testing.md` | Writing or running tests: tiers, commands, who runs what, checks before reporting, measured costs. |
| `rendering.md` | Renderer, shaders, visual tools, screenshots, UI scaling. |
| `tools.md` | Writing scripts or tools; Python encodings; changing hooks or safety tools. |
| `git.md` | Committing and staging (shared index), hooks, remote. |
| `agents.md` | Delegating to subagents: model choice, briefs, what agents may edit. |
| `build-folders.md` | Building with cargo (target dirs) and cleaning up disk space. |

New topic -> new file here + a row in this table + a line in `/CLAUDE.md`.
