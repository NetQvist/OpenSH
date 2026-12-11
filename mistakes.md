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

### 2026-12-11 — guard hook blocks inline Python that edits notes
- What happened: inline Python (`python - <<'EOF'`) doing string replacements in
  `notes/**/*.md` and `instructions/*.md` was blocked with "Inline script writes files and
  mentions a protected path". The first case mentioned `$OPENSH_GAME` in the replacement
  text (understandable); the second mentioned no protected path at all (only `notes/...`
  paths and words like `raw.md`, `env.md`, `content/world.md`).
- Cause: unclear which token the hook treats as a protected path; possibly a substring match
  on a name in `OPENSH_PROTECTED` or on words like `raw`/`env`.
- Fix: made the edits with the Edit tool instead.
- Prevention / migrated to: hook could report the matched token; then decide whether the
  match is right.
