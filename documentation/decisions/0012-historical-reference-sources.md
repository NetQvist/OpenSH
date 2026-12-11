# 0012 — Historical reference sources allowed

**Status:** Accepted (2026-12-11). Amends 0005.

**Context:** 0005 allows only the original's data, black-box observation, its manuals and
standard specifications; 0007 adds official pages and encyclopedias for gameplay-level
facts. Real-world naval history of the Second World War (boat types, specifications,
patrols, losses, sensors, doctrine) is useful for checking content, writing our own
defaults and judging realism. It is public knowledge about history, not about the original
game, so it carries no risk of leaking its formats or engine internals. The first source
proposed by the user is uboat.net.

**Decision:** General historical sources are allowed for **real-world historical facts
only**: dedicated history sites (e.g. uboat.net), history books, national archives, museum
sites and encyclopedia articles on historical subjects. Rules:

- Only pages about real history. Ignore any page, section or link about computer games,
  simulators, mods or the original, and skip user-generated parts (forums, comment
  sections, discussion boards).
- Record facts in our own words with provenance (source, page, access date). Never copy
  text, tables, photos or drawings into the repository (copyright).
- Never use a historical value to guess or confirm what a field in the original's data
  means. Formats are learned from the bytes only (`instructions/format-analysis.md`). If a
  value in the data matches history, record that as a separate observation after the field
  was identified from the data.
- Historical facts are kept apart from knowledge of the original: they go in
  `notes/history/` (created when the first fact is recorded), not in `notes/formats/` or
  `notes/content/`.

Still forbidden: everything 0005 forbids about the original (community documentation,
format knowledge, mod documentation, fan wikis).

**Consequences:** OpenSH can check and supply historically grounded values (e.g. for
defaults or for content not taken from the original's data) with clear provenance. Where
the original's data and history disagree, the data decides what the original does;
history only informs our own choices.
