# Mistakes log

Record every mistake made while working on OpenSH: what happened, why, and how it was fixed.
When a pattern is clear, turn it into a rule in the relevant `instructions/*.md` file and
remove the entry here (note the migration in the commit message). Keep this file short.
Don't keep a history of migrated or removed entries here (no "migrated on …" remarks): git
has the history. With no open entries, the section just says _None._

## Format

```
### YYYY-MM-DD — short title
- What happened:
- Cause:
- Fix:
- Prevention / migrated to:
```

## Open entries

### 2026-12-11 — Python edits wrote CRLF line endings
- What happened: files edited with a Python script (`open(p, 'w')`) on Windows came out
  with CRLF line endings; git warned that it would normalise them.
- Cause: Python's text mode translates `\n` to the platform line ending on write.
- Fix: converted the touched files back to LF before committing.
- Prevention / migrated to: open files with `newline=''` in edit scripts (read and write),
  or use the Edit tool; migrate to `instructions/tools.md` if it happens again.
- Recurred 2026-12-11 (agent edit of `notes/formats/controllers.md`, whole file CRLF);
  converted back before commit. Migrate now: see the entry below.

### 2026-12-11 — A Python edit truncated a doc to 0 bytes
- What happened: an agent's Python script opened `documentation/rendering.md` for writing,
  then failed with a cp1252 encode error; the file was left empty with uncommitted edits
  from other agents in it (they had been committed shortly before, so nothing was lost).
- Cause: `open(p, 'w')` without `encoding='utf-8'` uses cp1252 on Windows; opening for
  write truncates before the content is encoded.
- Fix: restored from `HEAD`.
- Prevention / migrated to: edit scripts must read and write with
  `encoding='utf-8', newline=''` and build the full new text before opening for write; the
  coordinator commits finished agent work promptly so shared docs have a committed copy.
  Migrated to `instructions/tools.md` (with `newline=''`) and the agent brief.

### 2026-12-12 — An agent ran the game binary on the data from a scratchpad script
- What happened: an agent rendered a batch of screenshots by running the release binary of
  `opensh` against the data sets from a script in the scratchpad, not through `cargo run`
  from `src/`; the guard hook cannot see what such a script does.
- Cause: convenience (many screenshots in one loop); the rule was in the session hand-off
  but only loosely in the agent brief.
- Fix: the binary only reads data, so nothing was changed; later runs used `cargo run`.
- Prevention / migrated to: the agent brief now says data is read only by `cargo run` /
  `cargo test` from `src/`, never by scripts or copied binaries.

### 2026-12-12 — Guard hook false positive on an edit script mentioning the data folder
- What happened: a Python edit of `mistakes.md` whose text mentioned the data folder path was
  blocked as "writes files and mentions a path under" the protected folder.
- Cause: the hook matches the path text anywhere in an inline script that writes files.
- Fix: made the edit with the Edit tool.
- Prevention / migrated to: write such text with the Edit tool; if it recurs, teach the hook
  to tell the write target from mentioned text (with self-test cases).
- Recurred 2026-12-12 (UI agent): read-only inline Python that only opened the layout file
  for reading (`open(p,'rb')`) and printed slices was blocked as "writes files"; a `paste`
  in a grep pipeline was blocked too. Worked around with Grep and our own `--dump` tool.

### 2026-12-12 — Full name scan missed new files
- What happened: an agent reported `name_check.py --all` clean, but the pre-commit hook then
  flagged a helper called `hash` + `3` in its new files (the abbreviation inside a word).
- Cause: `--all` listed tracked files only (`git ls-files`), so new untracked files were
  never scanned before staging.
- Fix: renamed the helper `hash_triple`; `--all` now also scans untracked, not-ignored files.
- Prevention / migrated to: `tools/README.md`; avoid identifiers that embed digits after
  short words.

### 2026-12-12 — Guard hook blocked a loop writing inspect output to tools/local
- What happened: a shell loop running `cargo run -p opensh-inspect` over the unit folders
  (folder names from `ls` in a command substitution) and redirecting each dump into
  `tools/local/analysis/` was blocked as "output redirected into a protected path".
- Cause: the hook cannot resolve a command substitution in the redirect target, so it
  assumes the worst; the target was not protected.
- Fix: did the survey as an `#[ignore]` real-data test instead (now `real_units`).
- Prevention / migrated to: for batch surveys over the data, write a real-data test rather
  than a shell loop; if it recurs, teach the hook to see that the redirect target is fixed.
- Recurred 2026-12-12 (HUD agent): a loop dumping layout pages with `$(...)` in the
  redirect target was blocked; literal file names worked. Second occurrence: the hook fix
  above is now due.

### 2026-12-12 — A test's relative output path created a folder in the workspace's crates/
- What happened: a GPU test saving images to `OPENSH_UI_GPU_OUT=../tools/local/ui-gpu`
  wrote under `src/crates/tools/local/` (cargo runs tests in the package folder); the
  stray folder matched the workspace's `crates/*` member glob and broke every cargo
  command until it was removed.
- Cause: relative path resolved against the test's working directory (the crate folder),
  not `src/` or the repository root.
- Fix: moved the images to `tools/local/ui-gpu/`, removed the folder; the test now resolves
  the variable against the repository root (`CARGO_MANIFEST_DIR/../../..`).
- Prevention / migrated to: test outputs are built from `CARGO_MANIFEST_DIR`, never from the
  working directory; migrate to `instructions/testing.md` if it recurs.
