# Instructions index

Scoped rules for working on OpenSH. Each file covers one topic; keep them short and current.

| File | Scope |
|------|-------|
| `clean-room.md` | Allowed/forbidden sources, provenance. |
| `naming.md` | Never naming the original game; the name checker. |
| `original-install.md` | Using the user's original install for black-box observation. |
| `paths.md` | Relative paths and environment variables only. |
| `assets.md` | Read-only research data (stock, OAE, GWX). |
| `rust-style.md` | Rust mechanics: workspace structure, dependencies, lints, errors, tests. |
| `testing.md` | Test tiers and grouping, when to run which (full suites only at milestones), performance. |
| `code-conventions.md` | How to write code: reuse and shared libraries (with a table of shared building blocks), layering, modern techniques. Kept current. |
| `rendering.md` | wgpu / Vulkan rules. |
| `documentation-workflow.md` | notes/, documentation/, ADRs, mistakes.md, milestone review. |
| `tools.md` | The tools/ folder and hooks. |
| `git.md` | Commits and repository hygiene. |
| `format-analysis.md` | How to analyse data formats clean-room; tooling; note content. |
| `agents.md` | Subagent delegation, model choice (Haiku/Sonnet first), disk clean-up. |

New topic -> new file here + a row in this table + a line in `/CLAUDE.md`.
