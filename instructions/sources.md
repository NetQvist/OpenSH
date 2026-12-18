# Allowed sources in detail

The conditions for each source `clean-room.md` allows. The forbidden list and the stop rule
are in `clean-room.md` (always read); citation forms and precedence: `provenance.md`.

## The data and the original
- Reading and analysing **data files** (models, textures, configs, missions, sounds...) in
  `assets/` — stock, OAE and GWX — to learn their structure (`format-analysis.md`).
- Running the original as a black box: playing it, screenshots, recording, logging its
  observable output (its own log files, timing, on-screen behaviour). No debuggers/memory
  inspection. Details: `original-install.md`.
- The stock install's own manuals and readmes.

## Videos (ADR 0017)
- **Gameplay videos the user has reviewed and approved**, with the installation the user
  states: picture and on-screen text only (no commentary, captions or comments), confidence
  at most Likely, frames only in gitignored `tools/local/observations/`, video names and
  paths never in tracked files.

## Official pages and encyclopedias (ADR 0007)
- **Gameplay- and product-level facts** from the original publisher's official pages,
  official store pages and general encyclopedia articles (Wikipedia). Ignore anything they
  say about formats, internals or modding. Fan wikis (e.g. Fandom) stay forbidden.

## History (ADR 0012)
- **Real-world historical facts** from general history sources: dedicated naval-history
  sites (e.g. uboat.net), history books, national archives, museum sites and encyclopedia
  articles on historical subjects. Only pages about real history; skip anything about games,
  simulators or mods, and skip forums and comment sections. Record facts in our own words in
  `notes/history/` (citation: `provenance.md`); never copy text, tables or images. Never use
  a historical value to identify or confirm a field in the original's data; formats come
  from the bytes only.

## Standards and other engines
- **Public specifications of standard formats and libraries** (TGA, BMP, DDS, WAV, Ogg
  Vorbis, MP3, WMV/ASF, ZIP, INI conventions, Direct3D/Vulkan/wgpu documentation, general
  graphics/physics literature). These are not knowledge about the original.
- **Techniques from other games and engines** (the observer): public talks, papers, devlogs,
  patch notes and documentation of other games (for example another submarine game's water,
  the Crest ocean system, the Sea of Thieves talk) may be borrowed or reimplemented as ideas
  for rendering and engine techniques. Reimplement in our own code; copy code or assets only
  where their licence allows it, and credit the source in `documentation/`. Pages about the
  original game stay forbidden even when they sit beside other games' pages.

## The observer's knowledge
- **The user's own knowledge and observations**: screenshots, videos, logs of observable
  output, and descriptions of how the game plays and behaves, from the user's own play.
  Record these in `notes/` as "user observation" (`provenance.md`). This is black-box,
  observed behaviour, the core of clean-room work. It must not include knowledge the user
  got from decompilation, memory inspection or community reverse-engineering documents. If
  something sounds like that kind of knowledge (addresses, internal function names, exact
  hidden formulas), ask where it came from.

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

## Two-team specification (analysis team) (ADR 0026)
- The analysis team's **behaviour specification** at `$OPENSH_TWOTEAM` (read its `README.md`
  first; the specification is `behaviour_spec_two_team.md`): plain-language rules and
  numbers about what the original does. Each item is marked **D** (a value quoted from a data
  file), **A** (analysis) or **A?** (analysis the analysis team is unsure of).
- **Answers relayed in chat** (the user's decision): an answer the observer passes on from the
  analysis team is recorded in `$OPENSH_TWOTEAM` as `answers_relayed_<date>_<topic>.md`, with
  a row in its `README.md`, and cited "the analysis team, relayed by the observer, <date>".
  Nothing else in that folder is edited. Our questions for the team stay on our side, in
  `tools/local/twoteam/questions-for-analysis-team.md`.
- **Rank (the user's decision):** below the data files, above observation, history and guesses for
  behaviour. Where an observation and an item disagree, the item wins, but the observation is
  taken into account: it stays recorded with a note, the disagreement goes on the analysis
  team's question list, and observation still decides what the specification leaves open; where the data file and a **D** item disagree, re-read the data and use
  it. **A?** items are built as the best reading, marked as A? in the code comment and in
  `documentation/open-values/`, with their open points on the analysis team's question list.
- **Graphics are the exception:** for how things look (rendering, lighting, sky, water,
  weather visuals, effects' appearance, models, animation), observation and our own rendering
  choices may override an item.
- It is not observation: never cite it as observed, and keep it out of the observation
  folders and their rules.
- **The wall:** we never read the analysis team's working material, never ask how the
  original implements something (only what it does), and never use an item that contains
  code, internal names, program structure, shader text or a format layout: report its item
  number to the user instead. Format layouts stay learnt from the bytes.
- Our own words only, never copied text; citation: `provenance.md`.

## Audited mod-pack documentation (ADR 0020)
- The clean-room rewrites of the documentation bundled with the released OAE and GWX mod
  packs, at `$OPENSH_MOD_DOCS`, may be read for **how the mod packs behave**: features,
  options, settings, defaults, ranges, dates, which data files a mod changes, player-visible
  effects and known limits.
- Only documents in the register `notes/mod-docs/README.md` whose fingerprint still matches
  (`python tools/mod_docs_check.py`). Anything else there is not approved.
- Read-only; never copy their text or images into the repository; write our own notes in our
  own words. Citation and precedence: `provenance.md`.
- Never for the original's formats or internals: formats are learnt from the bytes only.
- If a document holds anything `clean-room.md` forbids (code, addresses, patch or loader
  mechanics, internals, format layouts, the original's name), stop, tell the user, and
  record nothing from it.
