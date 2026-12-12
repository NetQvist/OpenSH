# Git

## Hooks and setup
- Hooks: `git config core.hooksPath tools/git-hooks` (blocks `assets/` and forbidden names).
  Re-run it after every `git init`. Never bypass hooks (`--no-verify`).
- Repository reset (only when the user asks): delete `.git`, `git init`, set hooksPath, check
  `.claude/settings.json` is present and `git status` shows nothing unexpected, `git add .`
  (the one allowed use, for the initial commit), commit, then verify `git ls-files` has
  nothing from `assets/` or `tools/local/` and that the hooks are executable
  (`git ls-files -s tools/git-hooks` shows 100755).
- Line endings: LF, enforced by `.gitattributes`.

## When and what to commit
- Commit on your own initiative whenever a feature or self-contained piece of work is
  finished (code + tests passing, or a finished batch of notes/docs/instructions), without
  asking. Don't commit half-done work.
- Commit finished agent work promptly, so shared docs always have a committed copy to restore
  (an agent's failed edit script once truncated a shared doc). Agents don't commit
  (`agents.md`).
- Small, focused commits; split unrelated changes into separate commits. Imperative subject
  (`formats: parse .tga headers`).
- Docs, notes and instructions go in the same commit as the code they describe
  (`documentation-workflow.md`).
- Never commit `assets/`, build output, or anything derived from original data or binaries.
  The user may temporarily remove `.claude/settings.json` (the asset hook): never commit
  that.

## Staging: the index is shared
- **Several Claude sessions and parallel agents may share this working tree and index.**
  Never act on the whole index: no `git reset` without paths, no `--amend`, no `git commit`
  with a directory pathspec, no `git add -A` / `git add .`, never stage a folder
  (`git add path/to/dir/`: it can contain an agent's unfinished files).
- Check `git status` first, then stage **named files only** (`git add <paths>`). Unstage with
  `git reset -- <files>`; commit with `git commit -- <files>` or a freshly staged set of named
  files. Check `git diff --cached --stat` before committing and `git show --stat HEAD` after
  each commit for files that aren't yours.

## Commands
- Never run `git clean -x/-X` or `git stash --all`: `assets/` is gitignored and would be
  deleted or moved (the guard hook blocks them).
- Never commit in the same step as a command that might fail: check its output first. Put
  follow-up commands on the same `&&` chain, never on new lines after a heredoc.
- A commit message that names a protected folder may be blocked by the guard hook: use
  `git commit -F` (`guard-hook.md`).

## Remote
- `origin` on GitHub, default branch `main`. Push only when the user asks.
- There is no hosted CI (GitHub Actions removed 2026-12-11 because of billing); don't add
  workflows unless the user asks. The checks run locally: the git hooks and fmt, clippy and
  tests (`testing.md`).
