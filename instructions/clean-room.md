# Clean-room rules

OpenSH must be an independent implementation. Treat these as absolute.
Decision records: `documentation/decisions/0005-clean-room-sources.md`, amended by
`0007-gameplay-level-public-sources.md`, `0012-historical-reference-sources.md`,
`0017-reviewed-gameplay-videos.md`, `0020-audited-mod-pack-documentation.md` and
`0024-mod-pack-documentation-and-configuration.md` and `0026-two-team-clean-room.md`
(the two-team method: we are the implementing team).

- If unsure whether a source is allowed, don't use it — ask the user.
- If anything you meet may cross the boundary (a tool built on the original's code, community
  internals, a forbidden source), stop at once and tell the user (an agent tells only its
  coordinator). Never write it into notes, docs, `mistakes.md` or comments.
- How to record where knowledge came from: `provenance.md`.

## Forbidden
- Decompiling, disassembling, debugging-into, or hex-inspecting **code** in original
  executables, DLLs or other binaries (launchers, patchers, mod tools, hook DLLs included).
- Using decompiled output, leaked source, or reverse-engineered code produced by others.
- Reading the analysis team's working material (ADR 0026): only its finished behaviour
  specifications are an input. Never ask the analysis team how the original implements
  something; ask only what it does.
- **All community documentation about the original, for now** (except ADR 0007): wikis, forum posts,
  third-party descriptions of the original's proprietary formats. Mod-pack documentation,
  configuration and comments are allowed for the packs' behaviour (ADR 0024,
  `sources.md`, "Mod packs"), never for how the original's code works.
- **Recalled or searched knowledge about the original's proprietary formats or internals.**
  An AI model may "remember" community findings (format layouts, tool behaviour). Do not use
  that, and do not web-search the original's formats. Every fact about a proprietary format
  must come from inspecting the data (or black-box observation) and be recorded with that
  provenance. If you notice you "already know" something, verify it from the data or drop it.
- Native code plugins (`.act`), executable patchers and loader DLLs (their code), and any file
  or passage describing offsets, memory addresses, hooks or patched code of the original.
  Never read them. The packs' patch *settings* file and other mod configuration are fine
  for what they set (ADR 0024).
- In mod-pack documents and settings: anything about how the original's code works or is
  changed (addresses, offsets, hooks, patched instructions, internal names, loader
  mechanics, format layouts). Skip such passages and record nothing from them; if a
  document is mostly that, stop and tell the user.
- Copying text, art, audio or other copyrighted content into the repository.
- Naming the original game (`naming.md`).

## Allowed (summary; details and conditions per source: `sources.md`)
- **Data files** in `assets/` (stock, OAE, GWX), read to learn their structure
  (`format-analysis.md`).
- **The original as a black box**: playing, screenshots, recording, its own logs; no
  debuggers or memory inspection (`original-install.md`).
- The stock install's own manuals and readmes.
- **Gameplay videos the observer reviewed and approved** (ADR 0017), picture only.
- **Gameplay- and product-level facts** from official pages and encyclopedias (ADR 0007).
- **Real-world history** from general history sources (ADR 0012), never to identify a field.
- **Public specifications** of standard formats and libraries.
- **Techniques from other games and engines**, reimplemented in our own code, and
  **third-party code whose licence allows it** (MIT, BSD, Apache and the like), studied,
  reimplemented, or used and ported directly, whichever gives the better result: keep its licence notice in the header of
  each file holding it, add a section to `THIRD-PARTY-NOTICES.md`, cite it in
  `documentation/`. Never take code or assets without a stated licence. (None of this applies
  to the original, which stays walled.)
- **The observer's own knowledge and observations** of play, black-box only.
- **The mod packs' documentation, configuration and patch settings** for what the mods do
  (ADR 0020, 0024).
- **The two-team behaviour specification** written by the analysis team (ADR 0026), at
  `$OPENSH_TWOTEAM`. An item that contains code, internal names, program structure, shader
  text or a format layout is not used: report its item number to the user.
