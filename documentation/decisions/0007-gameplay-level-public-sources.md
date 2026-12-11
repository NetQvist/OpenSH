# 0007 — Gameplay-level public sources allowed

**Status:** Accepted (2026-12-11). Amends 0005.

**Context:** 0005 forbids all community documentation, including wikis. General product and
gameplay facts (era, modes, features, target hardware) are useful for scoping OpenSH and carry
no risk of leaking format or engine internals.

**Decision:** Allowed, for **gameplay- and product-level facts only**: the original
publisher's official product pages, official store pages (e.g. Steam), and general
encyclopedia articles (Wikipedia). Anything those pages say about file formats, engine
internals, modding or mod packs is ignored.

Still forbidden: fan/community wikis (e.g. Fandom), forums, mod documentation, and any source
about formats or internals (0005 unchanged in that respect).

**Consequences:** Facts from these sources go into `notes/` with the source as provenance and
confidence at most **Likely** until confirmed by black-box observation.
