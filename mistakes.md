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
