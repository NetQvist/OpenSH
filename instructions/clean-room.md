# Clean-room rules

OpenSH must be an independent implementation. Treat these as absolute.
Decision records: `documentation/decisions/0005-clean-room-sources.md`, amended by
`0007-gameplay-level-public-sources.md`, `0012-historical-reference-sources.md`,
`0017-reviewed-gameplay-videos.md`, `0020-audited-mod-pack-documentation.md` and
`0024-mod-pack-documentation-and-configuration.md`.

- If unsure whether a source is allowed, don't use it — ask the user.
- If anything you meet may cross the boundary (a tool built on the original's code, community
  internals, a forbidden source), stop at once and tell the user (an agent tells only its
  coordinator). Never write it into notes, docs, `mistakes.md` or comments.
- How to record where knowledge came from: `provenance.md`.

## Forbidden
- Decompiling, disassembling, debugging-into, or hex-inspecting **code** in original
  executables, DLLs or other binaries (launchers, patchers, mod tools, hook DLLs included).
- Using decompiled output, leaked source, or reverse-engineered code produced by others.
- **All community documentation about the original, for now** (except ADR 0007): wikis, forum posts,
  third-party descriptions of the original's proprietary formats. Mod-pack documentation,
  configuration and comments are allowed for the packs' behaviour (ADR 0024, "Mod packs"
  below), never for how the original's code works.
- **Recalled or searched knowledge about the original's proprietary formats or internals.**
  An AI model may "remember" community findings (format layouts, tool behaviour). Do not use
  that, and do not web-search the original's formats. Every fact about a proprietary format
  must come from inspecting the data (or black-box observation) and be recorded with that
  provenance. If you notice you "already know" something, verify it from the data or drop it.
- Native code plugins (`.act`), executable patchers and loader DLLs (their code), and any file
  or passage describing offsets, memory addresses, hooks or patched code of the original.
  Never read them. The packs' patch *settings* file and other mod configuration are fine
  for what they set (ADR 0024).
- Copying text, art, audio or other copyrighted content into the repository.
- Naming the original game (`naming.md`).

## Allowed
- Reading and analysing **data files** (models, textures, configs, missions, sounds...) in
  `assets/` — stock, OAE and GWX — to learn their structure (`format-analysis.md`).
- Running the original as a black box: playing it, screenshots, recording, logging its
  observable output (its own log files, timing, on-screen behaviour). No debuggers/memory
  inspection. Details: `original-install.md`.
- The stock install's own manuals and readmes.
- **Gameplay videos the user has reviewed and approved** (ADR 0017), with the installation
  the user states: picture and on-screen text only (no commentary, captions or comments),
  confidence at most Likely, frames only in gitignored `tools/local/observations/`, video
  names and paths never in tracked files.
- **Gameplay- and product-level facts** (ADR 0007) from the original publisher's official
  pages, official store pages and general encyclopedia articles (Wikipedia). Ignore anything
  they say about formats, internals or modding. Fan wikis (e.g. Fandom) stay forbidden.
- **Real-world historical facts** (ADR 0012) from general history sources: dedicated
  naval-history sites (e.g. uboat.net), history books, national archives, museum sites and
  encyclopedia articles on historical subjects. Only pages about real history; skip anything
  about games, simulators or mods, and skip forums and comment sections. Record facts in our
  own words in `notes/history/` (citation: `provenance.md`); never copy text, tables or
  images. Never use a historical value to identify or confirm a field in the original's
  data; formats come from the bytes only.
- **Public specifications of standard formats and libraries** (TGA, BMP, DDS, WAV, Ogg
  Vorbis, MP3, WMV/ASF, ZIP, INI conventions, Direct3D/Vulkan/wgpu documentation, general
  graphics/physics literature). These are not knowledge about the original.
- **Techniques from other games and engines** (the observer): public talks, papers, devlogs,
  patch notes and documentation of other games (for example another submarine game's water,
  the Crest ocean system, the Sea of Thieves talk) may be borrowed or reimplemented as ideas
  for rendering and engine techniques. Reimplement in our own code; copy code or assets only
  where their licence allows it, and credit the source in `documentation/`. Pages about the
  original game stay forbidden even when they sit beside other games' pages.
- **The user's own knowledge and observations**: screenshots, videos, logs of observable
  output, and descriptions of how the game plays and behaves, from the user's own play.
  Record these in `notes/` as "user observation" (`provenance.md`). This is
  black-box, observed behaviour, the core of clean-room work. It must not include knowledge
  the user got from decompilation, memory inspection or community reverse-engineering
  documents. If something sounds like that kind of knowledge (addresses, internal function
  names, exact hidden formulas), ask where it came from.

## Mod packs (ADR 0024)
- The packs are community work. Their documentation (the audited rewrites below and the
  packs' own documents), configuration and settings files, the settings file of their
  executable patch, and the mod authors' comments inside data files may be read and
  implemented for **what the mods do**: features, options, settings, values, ranges,
  defaults, dates, which data a mod changes, player-visible effects.
- Never for **how the original's code works or is changed**: addresses, offsets, hooks,
  patched instructions, internal names, loader mechanics, decompiled code, format layouts.
  Skip such passages and record nothing from them; if a document is mostly that, stop and
  tell the user. Executable code is never inspected.
- Our own words only, with the source (`provenance.md`); in prose the patch's settings file
  is "the packs' patch settings file" (its file name only where code opens it).

## Audited mod-pack documentation (ADR 0020)
- The clean-room rewrites of the documentation bundled with the released OAE and GWX mod
  packs, at `$OPENSH_MOD_DOCS`, may be read for
  **how the mod packs behave**: features, options, settings, defaults, ranges, dates, which data
  files a mod changes, player-visible effects and known limits.
- Only documents in the register `notes/mod-docs/README.md` whose fingerprint still matches
  (`python tools/mod_docs_check.py`). Anything else there is not approved.
- Read-only; never copy their text or images into the repository; write our own notes in our
  own words. Citation and precedence: `provenance.md`.
- Never for the original's formats or internals: formats are learnt from the bytes only.
- If a document holds anything this file forbids (code, addresses, patch or loader mechanics,
  internals, format layouts, the original's name), stop, tell the user, and record nothing
  from it.
