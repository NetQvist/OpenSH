# Git

- Hooks: `git config core.hooksPath tools/git-hooks` (blocks `assets/` and forbidden names).
  Re-run it after every `git init`. Repository reset (only when the user asks): delete
  `.git`, `git init`, set hooksPath, check `.claude/settings.json` is present and
  `git status` shows nothing unexpected, `git add .` (the one allowed use, for the initial
  commit), commit, then verify `git ls-files` has nothing from `assets/` or `tools/local/`
  and that the hooks are executable (`git ls-files -s tools/git-hooks` shows 100755).
- Never run `git clean -x/-X` or `git stash --all`: `assets/` is gitignored and would be
  deleted or moved (the guard hook blocks them).
- Commit on your own initiative whenever a feature or self-contained piece of work is
  finished (code + tests passing, or a finished batch of notes/docs/instructions), without
  asking. Split unrelated changes into separate commits. Don't commit half-done work.
- While subagents work in parallel, stage **named files only**, never a folder
  (`git add path/to/dir/`) or `-A`: a folder can contain an agent's unfinished files. Check
  `git diff --cached --stat` before committing.
- **Several Claude sessions may share this working tree and index.** Never act on the whole
  index: no `git reset` without paths, no `--amend`, no `git commit` with a directory
  pathspec. Unstage with `git reset -- <files>`, commit with `git commit -- <files>` or a
  freshly staged set of named files, and check `git show --stat HEAD` after each commit
  for files that aren't yours (from `mistakes.md`, 2026-12-12).
- Remote: `origin` on GitHub, default branch `main`. Push only when the user asks. There is no
  hosted CI (GitHub Actions removed 2026-12-11 because of billing); don't add workflows
  unless the user asks. The checks run locally: the git hooks and fmt, clippy and tests.
- Never bypass hooks (`--no-verify`).
- Small, focused commits; imperative subject (`formats: parse .tga headers`).
- Never commit `assets/`, build output, or anything derived from original data or binaries.
- Commit docs/notes/instructions together with the code they describe.
- Line endings: LF, enforced by `.gitattributes`.
- Otherwise stage files explicitly (`git add <paths>`), not `git add -A`/`git add .`; check `git status` first. The
  user may temporarily remove `.claude/settings.json` (the asset hook) — never commit that.
- If a commit message mentions a protected folder name (e.g. the word for the data folder)
  the guard hook may read it as a path and block a heredoc commit: write the message to a
  file in `tools/local/` and use `git commit -F <file>`, then delete the file.
- Never commit in the same step as a command that might fail: check its output first. Put
  follow-up commands on the same `&&` chain, never on new lines after a heredoc.
