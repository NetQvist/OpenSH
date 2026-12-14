# 0024 — Mod packs' documentation, configuration and patch settings

**Status:** Accepted (2026-12-14, by the user's decision after an independent clean-room
review: "mods and their documentation, configs and practical changes are ok to implement as
long as we don't read anything about how it's implemented from the actual original game
code"). Amends 0005 and 0020.

**Context:** OpenSH runs the OAE and GWX mod packs. Beyond their `data/` folders the packs
bring documentation, the settings file of their executable patch (24 numeric keys with
range and default comments, at the root of each pack install) and comment blocks written by
the mod authors inside their data files. 0005 forbade executable patchers' configs and all
mod-pack documentation, and 0020 allowed only audited rewrites of the documentation. An
independent review (2026-12-14) found the patch settings file and the data-file comments in
use under an approval that no rule recorded.

**Decision:** The mod packs are community work, not the original's. What they say and
configure about their own behaviour may be read and implemented:

1. **Allowed:** the packs' documentation (the audited rewrites of 0020 and the packs' own
   documents), their configuration and settings files, the settings file of their
   executable patch, and comments inside their data files, for what a mod does: features,
   options, settings, values, ranges, defaults, dates, which data a mod changes, and
   player-visible effects. OpenSH implements those effects in its own code.
2. **Still forbidden:** anything about how the original game's code works or is changed:
   addresses, offsets, hooks, patched instructions, internal function or variable names,
   loader mechanics, decompiled or disassembled code, and binary-format layouts taken from
   documents instead of the bytes. Passages like that are skipped and never recorded; if a
   document is mostly such content, stop and tell the user. Executable code (the original's,
   the patch's, `.act` plugins, loader DLLs) is never inspected.
3. **Records:** facts from these sources are written in our own words with their source
   (`instructions/provenance.md`); text is never copied into the repository. The packs'
   patch settings file is named in prose as "the packs' patch settings file"; its file name
   appears only where code must open it.
4. **Precedence** is unchanged: the data, then observation, then documents and settings
   comments (`instructions/provenance.md`).

**Consequences:** the patch settings file's values and the data-file comments already in use
are covered. The 0020 register stays the preferred, audited set; the packs' own documents may
be read under rule 2's skip rule.
