# Git

## Setup
- No git hooks (ADR 0022). Before every commit, check by hand: nothing staged from `assets/`
  (`git diff --cached --name-only`), and the name check of `naming.md` ("The check") passes.
- Repository reset (only when the user asks): delete `.git`, `git init`, check `git status`
  shows nothing unexpected, `git add .` (the one allowed use, for the initial commit), commit,
  then verify `git ls-files` has nothing from `assets/` or `tools/local/`.
- Line endings: LF, enforced by `.gitattributes`. Some working copies are CRLF
  (`core.autocrlf`): a file whose diff is line endings only is not a change and is never
  committed (in particular `opensh-formats/src/controllers.rs`, `controllers/schema.rs`,
  `controllers/schema_table.rs`).

## When and what to commit
- Commit on your own initiative whenever a feature or self-contained piece of work is
  finished (code + the gate of `test-runs.md`, or a finished batch of notes/docs/instructions),
  without asking. Don't commit half-done work.
- The coordinator commits each agent's verified work promptly, in topic commits, so shared
  docs always have a committed copy to restore (an agent's failed edit script once truncated
  a shared doc). Agents don't commit (`agents.md`).
- Small, focused commits; split unrelated changes into separate commits. Imperative subject
  (`formats: parse .tga headers`).
- Docs, notes and instructions go in the same commit as the code they describe
  (`documentation-workflow.md`).
- Never commit `assets/`, build output, or anything derived from original data or binaries.

## Staging: the index is shared
- **Several Claude sessions and parallel agents may share this working tree and index.**
  Never act on the whole index: no `git reset` without paths, no `--amend`, no `git commit`
  with a directory pathspec, no `git add -A` / `git add .`, never stage a folder
  (`git add path/to/dir/`: it can contain an agent's unfinished files), no `git stash`.
- Check `git status` first, then stage **named files only** (`git add <paths>`). Unstage with
  `git reset -- <files>`; commit with `git commit -- <files>` or a freshly staged set of named
  files. Check `git diff --cached --stat` before committing and `git show --stat HEAD` after
  each commit for files that aren't yours.
- Never commit through a private index (`GIT_INDEX_FILE`, `git read-tree`): its tree is HEAD
  as it was when you read it, so a commit from it reverts whatever other sessions committed
  in the meantime (for example during a long gate). To gate a clean copy, export your files
  any way you like, then commit with `git commit -- <your files>` on the shared index.
- **A file shared with another session** (it edits the same crate or doc): a whole-file
  `git add` takes its paragraphs too, even if the file held only your hunk a minute ago.
  Stage only your hunks:
  1. `git diff -- <file> > tools/local/my.patch`, then delete the other session's hunks from
     the patch (keep each kept hunk whole);
  2. `git apply --cached tools/local/my.patch` (from the repository root);
  3. read `git diff --cached` just before committing, then `git commit` (no pathspec: it
     commits the staged set; `git commit -- <file>` would take the whole file again).
- `git apply` run from a subfolder of the repository skips the patch's paths without an
  error: run it from the root, and check one changed line afterwards.
- Before a `git merge-file` (porting edits from a copy), normalise all three files to LF;
  restore the file's own endings afterwards.

## Commands
- Never run `git clean -x/-X` or `git stash --all`: `assets/` is gitignored and would be
  deleted or moved.
- Never commit in the same step as a command that might fail: check its output first. Put
  follow-up commands on the same `&&` chain, never on new lines after a heredoc.

## Remote
- `origin` on GitHub, default branch `main`. The coordinator may push `main` after a fully
  gated commit round; never force-push.
- There is no hosted CI (GitHub Actions removed because of billing); don't add workflows
  unless the user asks. The checks run locally (`test-runs.md`).
