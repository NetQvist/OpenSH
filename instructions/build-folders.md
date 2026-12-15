# Build folders, caches and clean-up

Build output is large (4–7 GB per target folder) and accumulates fast: before these rules,
stale folders and copies reached over 100 GB. Everything below is disposable unless listed
under "Keep".

**Disk budget:** the build root's drive holds 100 GB in all and cannot grow. Keep at least
15 GB free: agents build with `CARGO_INCREMENTAL=0` (no `incremental/` folders), no more
than about eight agent target folders exist at once, and the coordinator checks the free
space after every commit round and clears what the table below allows.

## Where builds go
- **Build root:** `OPENSH_BUILD` (on the observer's machine a Dev Drive folder; see
  `documentation/building.md`). Outside the repo, so nothing there can show up in git.
- **Compile cache:** `sccache` is the rustc wrapper for this repo (local, gitignored
  `.cargo/config.toml`; its cache folder and its size cap are in sccache's own config, local
  disk only). It shares compiled crates between all target folders, so a fresh target folder
  rebuilds dependencies from the cache in seconds. It trims itself to its cap. It refuses an
  explicit `CARGO_INCREMENTAL=1`: for an incremental build leave the variable unset.
- **Agents** build in `$OPENSH_BUILD/<task>` (`CARGO_TARGET_DIR`) when they must not block
  others; otherwise in the default `src/target`.
- **Every git worktree gets its own target folder,** deleted with the worktree. Two trees
  at different revisions sharing one target folder leave stale fingerprints that break the
  other tree's build (missing modules) until a full clean.
- **Commit check:** the coordinator's clean copy is always the same folder
  (`tools/local/wtc`) with the same target (`$OPENSH_BUILD/check`), so our own crates rebuild
  only what changed. Incremental compilation is off there (`CARGO_INCREMENTAL=0`).
- Run cargo from `src/`. A relative `--target-dir` is read from the folder cargo runs in: run
  from the repo root, `src/src` or `tools/`, it creates stray build folders (`src/src/target`,
  `tools/src/target`) that show up as untracked changes. Prefer an absolute
  `CARGO_TARGET_DIR`.

## What is disposable
| Output | Observer | Delete when |
|---|---|---|
| An agent's target folder (`$OPENSH_BUILD/<task>`, or an old `src/target/<task>`) | the agent | at the end of its task, always |
| An agent's private `git checkout-index` copy (`tools/local/wt-<task>`) | the agent | at the end of its task, after porting back |
| Probe renders, dumps, logs, temporary tests | the agent | at the end of its task, unless named in its report |
| The commit-check copy (`tools/local/wtc`), its private index (`tools/local/c*-index`), entry lists, `commit-msg.txt` contents | the coordinator | right after the commit (the folder may be reused, its contents not) |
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
- **Coordinator:** after each commit (copy, index, entry lists); when an agent finishes (its
  leftovers, if any); at a quiet point once a day, a size check:
  `du -sh src/target/* tools/local/* "$OPENSH_BUILD"/*` and remove what the table allows.
- Spell paths out literally in delete commands (no `$(...)` around them), delete only inside `src/target`, `tools/local` and `$OPENSH_BUILD`, and never
  with a pattern that could reach `assets/`.
