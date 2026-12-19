# Instructions index

Scoped rules for working on OpenSH. Each file covers one topic, and each rule lives in one
file (others link to it); keep them short and current. The hard rules are in `/CLAUDE.md`.

## Always (every session)
| File | Load when… |
|------|------------|
| `naming.md` | Always: never naming the game the data comes from; leaks through paths and file names; the name check, run by hand before commits. |
| `assets.md` | Always: `assets/` and the game install are read-only; reading the data; the data sets. |
| `paths.md` | Always: relative paths and environment variables only. |

## By task
| File | Load when… |
|------|------------|
| `sources.md` | What OpenSH builds from: the data, its own playtests, history, standards, libraries and other engines' techniques; licences. |
| `asset-exceptions.md` | The user approved changing the research data: the ACL and the exception process. |
| `provenance.md` | Documenting a value: markers, confidence levels, value precedence, fitting values. |
| `format-analysis.md` | Analysing a data format from the bytes; writing a format note. |
| `documentation-workflow.md` | Writing notes or docs: the layout of `documentation/` and `notes/` (topic folders, README indexes, size cap), adding or moving a file; images; `mistakes.md`; the milestone review. |
| `rust-style.md` | Writing Rust: workspace and crates, dependencies, errors, logging, formatting. |
| `code-conventions.md` | Writing engine code: layering, values from the data, camera and world state, size limits, modern techniques, readable code. |
| `simulation.md` | Building or fitting the simulation's physical models (motion, buoyancy, planes, forces): sign checks, force and moment from the same terms, probes after a change. |
| `performance.md` | Work on loading, the simulation step or the renderer's frame: performance patterns, measuring. |
| `shared-code/README.md` | Before adding a helper: reuse rules and the tables of shared building blocks, one file per crate group (`shared-code.md` is a stub pointing there). |
| `testing.md` | Writing tests: tiers, naming and groups, the one-binary layout, what a test checks, test output paths. |
| `test-runs.md` | Running tests or committing: who runs what in the current phase, `tools/test.py` commands, the commit gate. |
| `test-speed.md` | A real-data test is slow, or budgeting one: running sets and items in parallel, loading less, timing on a shared machine, measured run costs. |
| `rendering.md` | Renderer, shaders, visual tools, screenshots, UI scaling, graphics settings; light and exposure rules and the stills that check them. |
| `tools.md` | Writing scripts or tools; scripted edits; Python encodings; the name checker's internals. |
| `git.md` | Committing and staging (shared index, single hunks), remote and push. |
| `agents.md` | Delegating to subagents: model choice, briefs, headless runs, what agents may edit; the coordinator's routine. |
| `build-folders.md` | Building with cargo (target dirs) and cleaning up disk space. |

Knowledge itself lives in `documentation/README.md` (the engine); follow the folder indexes
down. `notes/` holds research notes on the game data and real-world history;
`documentation/` does not cite them.

New topic -> new file here + a row in this table.
