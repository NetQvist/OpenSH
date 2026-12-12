# 0020 — Audited clean-room rewrites of mod-pack documentation

**Status:** Accepted (2026-12-12, by the user's vote, after two audits that did not reject the
documents: "they are the mod community's work and not the original creator's work").
Amends 0005.

**Context:** OpenSH runs the OAE and GWX mod packs. The packs change a lot of behaviour,
values and interface, and their documentation describes what they change: features,
options, settings, tuning values, dates and known limits. 0005 forbids all community
documentation, mod-pack documentation included, because some of it describes the original
executable's code (patches, addresses, hooks). The source is the documentation that ships
with the released OAE and GWX mod packs. The user has had that documentation rewritten
into a separate set of clean-room Markdown files: behaviour, options and values only, with
code, addresses, patch and loader mechanics, engine internals, binary-format layouts and the
original's name removed. The rewrites have been reviewed several times, and a first audit
(2026-12-12) found no code, addresses, mechanics, layouts or forbidden names, with a short
list of wording and privacy fixes for the user.

**Decision:** The rewritten mod-pack documentation may be used as a reference for
how the mod packs behave, under these rules:

1. **Voted and audited only.** A document may be used only when the user has voted it in and
   an audit is recorded for it. The register of approved documents (document, date of the
   vote, audit date and result, and a fingerprint of its files) lives in
   `notes/mod-docs/README.md`; `tools/mod_docs_check.py` checks the fingerprints. A document
   not in the register does not exist for OpenSH; a document changed after its audit needs a
   new audit.
2. **Where it is.** The set lives outside the repository, at the path in `OPENSH_MOD_DOCS`
   (`instructions/paths.md`). It is read-only like `assets/`: never written, moved or copied.
3. **What it may be used for.** Mod behaviour and values: what a mod or option does, its
   settings, defaults, ranges and dates, which data files it changes, and the player-visible
   effects and known limits. Never for the original's formats or internals; anything about a
   format is still learnt from the bytes only (`instructions/format-analysis.md`).
4. **Precedence.** The data files always win. Observation of the original wins over the
   documentation for stock behaviour. A mod document's values rank above history and guesses
   for that mod's behaviour, and below data and observation.
5. **Provenance.** Cite it as "mod-pack documentation (clean-room rewrite, <document>)". Never
   copy its text or images into the repository; write our own notes in our own words.
6. **Stop rule.** If a document turns out to contain anything 0005 forbids (code, addresses,
   patch or loader mechanics, internals, format layouts, the original's name), stop using it,
   tell the user, and record nothing from it.
7. **Scope.** Only the documents of the mod-pack releases whose data is in `assets/`.

**Consequences:** Agents can implement the packs' features from their documented behaviour
instead of guessing, and per-pack values get a documented source. The cost is a vote and an
audit per document, and one more source to keep provenance for.
Other community documentation (wikis, forums, format descriptions) stays banned by 0005.
