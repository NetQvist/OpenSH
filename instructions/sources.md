# Sources for values and code

What OpenSH builds from, and the conditions for each. How values are marked and ranked:
`provenance.md`.

## The data
- The data files in `assets/` (stock, OAE, GWX) and in a user's data root: models, textures,
  configs, missions, sounds, and the profile settings. Read them to learn their structure
  (`format-analysis.md`) and take every value they hold from them (`code-conventions.md`).
  They are read-only (`assets.md`).

## The mod packs' documentation
- The OAE and GWX packs' own documents (register with fingerprints: `notes/mod-docs/README.md`,
  checked by `tools/mod_docs_check.py`), configuration and patch settings file may be read for
  what the packs do: features, options, settings, values, ranges, dates. Our own words only;
  notes on it live in `notes/content/mods/`.

## Playtests and measured runs
- OpenSH's own runs: headless runs, real-data tests, stills and screenshots of OpenSH, timed
  play. Their results set tuning targets and confirm rules; record them in tests and in
  `documentation/` as OpenSH's own figures.

## History
- **Real-world historical facts** from general history sources: naval-history sites, history
  books, national archives, museum sites and encyclopedia articles on historical subjects.
  Use them in our own words; never copy text, tables or images. Mark such values
  *historical* in `documentation/`.

## Standards, libraries and other engines
- **Public specifications of standard formats and libraries** (TGA, BMP, DDS, WAV, Ogg
  Vorbis, MP3, WMV/ASF, ZIP, INI conventions, Direct3D/Vulkan/wgpu documentation, general
  graphics and physics literature).
- **Techniques from other engines** (public talks, papers, devlogs and documentation, for
  example the Crest ocean system) may be reimplemented in our own code. Code or assets are
  copied only where their licence allows it (MIT, BSD, Apache and the like): keep the
  licence notice in the header of each file holding it, add a section to
  `THIRD-PARTY-NOTICES.md` and name the source in `documentation/`. Never take code or assets
  without a stated licence.

## Never
- Copying copyrighted text, art, audio or other content into the repository.
- Naming the game the data comes from (`naming.md`).
- If unsure whether a source may be used, ask the user.
