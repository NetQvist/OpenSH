# Build folders, caches and clean-up

Build output is large (4–7 GB per target folder) and accumulates fast: before these rules,
stale folders and copies reached over 100 GB. Everything below is disposable unless listed
under "Keep".

**Disk budget:** the build root's drive holds 100 GB in all and cannot grow. Keep at least
15 GB free: agents build with `CARGO_INCREMENTAL=0` by default (no `incremental/` folders,
often half a target folder), no more than about eight agent target folders exist at once,
and the coordinator checks the free space after every commit round and clears what the table
below allows.
- Trade-off: incremental rebuilds are about 8x faster (`documentation/building.md`, "Build
  speed") but cost disk, so an agent may leave `CARGO_INCREMENTAL` unset for its single-crate
  edit loop while the drive has more than the 15 GB free.

## Where builds go
- **Build root:** `OPENSH_BUILD` (on the observer's machine a Dev Drive folder; see
  `documentation/building.md`). Outside the repo, so nothing there can show up in git.
- **Compile cache:** `sccache` is the rustc wrapper for this repo (local, gitignored
  `.cargo/config.toml`; its cache folder and its size cap are in sccache's own config, local
  disk only). It shares compiled crates between all target folders, so a fresh target folder
  rebuilds dependencies from the cache in seconds. It trims itself to its cap. It refuses an
  explicit `CARGO_INCREMENTAL=1`: for an incremental build leave the variable unset.
- **Agents** always build in `$OPENSH_BUILD/<task>`, set as an absolute `CARGO_TARGET_DIR`
  (or `tools/test.py --target-dir`), never in `src/target` and never with a relative
  `--target-dir target/<task>`.
- **Every git worktree gets its own target folder,** deleted with the worktree. Two trees
  at different revisions sharing one target folder leave stale fingerprints that break the
  other tree's build (missing modules) until a full clean. An A/B pair built in one folder
  can also come out identical (the second tree's older files count as fresh): `cmp` the two
  binaries before measuring.
- **Commit check:** when the coordinator gates a clean copy, it is always the same folder
  (`tools/local/wtc`, filled with the files to commit) with the same target
  (`$OPENSH_BUILD/check`), so our own crates rebuild only what changed. Incremental
  compilation is off there (`CARGO_INCREMENTAL=0`). The commit itself is made on the shared
  index (`git.md`).
- Run cargo from `src/`. A relative `--target-dir` is read from the folder cargo runs in: run
  from the repo root, `src/src` or `tools/`, it creates stray build folders (`src/src/target`,
  `tools/src/target`) that show up as untracked changes. Prefer an absolute
  `CARGO_TARGET_DIR`.

## What is disposable
| Output | Observer | Delete when |
|---|---|---|
| An agent's target folder (`$OPENSH_BUILD/<task>`, or an old `src/target/<task>`) | the agent (the coordinator each round for finished agents) | at the end of its task, always |
| An agent's private `git checkout-index` copy (`tools/local/wt-<task>`) | the agent | at the end of its task, after porting back |
| Probe renders, dumps, logs, temporary tests | the agent | at the end of its task, unless named in its report |
| The commit-check copy (`tools/local/wtc`), entry lists, `commit-msg.txt` contents | the coordinator | right after the commit (the folder may be reused, its contents not) |
| The full-run export (`tools/local/fullrun`) and its target (`$OPENSH_BUILD/full`) | the coordinator | after the full run (`test-runs.md`) |
| `incremental/` inside any target folder | anyone | when the folder is not in use; it is rebuilt on demand and is often half the folder |
| The check target (`$OPENSH_BUILD/check`) | the coordinator | when it passes about 40 GB (old crate versions pile up in `deps/`); sccache makes the rebuild cheap |
| `src/target/debug`, `src/target/release` | the observer's own builds | only when the observer agrees, or for `incremental/` as above |
| Stills and analysis output in `tools/local/game/`, `tools/local/analysis/` | whoever made them | once the topic is committed and no open question needs them; keep the newest set per topic |
| Stray build folders anywhere in the repo (`**/target/` outside `src/target`) | the coordinator | at once (they are ignored by git, but waste space) |

## Keep
- `assets/` and the original install: never touched (`assets.md`).
- `tools/local/venv/`, `tools/local/analysis/brief-*.md`, the sccache cache (it limits itself).
- Anything a running agent uses: before deleting a task folder, check the agent list; a task
  folder whose agent is still running is not yours to delete.
- Screenshots or files an open report or question still refers to.

## When and how
- **Agents:** last step of every task: delete your target folder, private copy and scratch
  output; say in the report what you kept and where.
- **Coordinator:** after each commit (copy, entry lists); as soon as each agent reports, its
  build folders, worktrees and any it left behind (the observer, 2026-12-18: never let old
  folders pile up until the drive fills); at a quiet point once a day, a size check:
  `du -sh src/target/* tools/local/* "$OPENSH_BUILD"/*` and remove what the table allows.
- Spell paths out literally in delete commands (no `$(...)` around them), delete only inside `src/target`, `tools/local` and `$OPENSH_BUILD`, and never
  with a pattern that could reach `assets/`.
