# 0022 — Remove the enforcement hooks and scripts; the rules stay

**Status:** Accepted (2026-12-12, by the user's decision). Amends 0005 (enforcement only).

**Context:** Early in the project, tooling enforced several rules mechanically: a Claude
Code PreToolUse hook kept `assets/`, `$OPENSH_GAME` and `$OPENSH_PROTECTED` read-only, git
hooks refused commits that touched `assets/`, and a name checker (with its terms in
`OPENSH_FORBIDDEN_NAMES`) scanned files and commit messages. Workarounds for false positives
from these tools had become a large part of the instructions. The engine's structure is now
entirely different from the original's, so the user decided the tooling is no longer needed.

**Decision:**
1. Removed (the observer's choice, for speed): the guard hook (`tools/claude-hooks/`, `.claude/settings.json`), the git hooks
   (`tools/git-hooks/`, `core.hooksPath`) and `OPENSH_PROTECTED`.
2. **Every clean-room rule stays in force**, now kept by discipline and review rather than by
   tooling: the source policy (0005, 0007, 0012, 0017, 0020), no decompilation or
   binary-code analysis, never naming the original game, the read-only data and install,
   never committing data. The NTFS ACL on `assets/` stays (it is an OS setting, not a script).
3. Kept: `tools/name_check.py` (with its terms in `OPENSH_FORBIDDEN_NAMES`), now run by hand
   before every commit instead of by a git hook (`instructions/naming.md`); and
   `tools/mod_docs_check.py`, which decides whether a mod-pack document is approved (0020).

**Consequences:** Commands near the data no longer need workarounds (heredoc commits,
`cargo run` instead of a binary, no saved scripts). The name check runs by hand before every
commit; forgetting it is not caught by anything. Our own code
and tools must still never write to the data or the install.
