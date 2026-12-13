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

### 2026-12-13 — Python edits turned LF files into CRLF
- What happened: scripted edits (`open(p).read()` / `open(p, 'w').write(...)`) rewrote
  seven LF source and note files with CRLF line endings.
- Cause: on Windows Python's text mode writes `\n` as `\r\n` unless `newline=''` is given.
- Fix: converted the files back to LF (`sed -i 's/\r$//'`); later edits open files with
  `newline=''` for both reading and writing.
- Prevention / migrated to: candidate rule for `instructions/tools.md` (encodings): read and
  write with `newline=''` in Python edit scripts.

## Sharing a cargo target dir between worktrees at different revisions
- **Mistake:** a bisect worktree and the main tree built into the same target dir; stale fingerprints then broke the main tree's build (missing modules) until a full clean.
- **Fix:** give every worktree its own `CARGO_TARGET_DIR` and delete it with the worktree.
