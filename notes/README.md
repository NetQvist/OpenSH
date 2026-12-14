# Notes on the original engine and data

Clean-room findings only (see `instructions/clean-room.md`). Each note records its provenance
and confidence (**Confirmed / Likely / Unknown**; `instructions/provenance.md`). Every folder
has a `README.md` index with a "read when…" hint per file: start there.

The top-level split encodes **where the knowledge came from**, which decides how far a value
can be trusted (value precedence: data first, then observation, then history, guesses last):

| Folder | Source (provenance) | Covers | Read when… |
|--------|---------------------|--------|------------|
| `formats/README.md` | Byte inspection of the data files only. | How each file type is encoded: containers, 3D scenes, controller schemas, `.sim` parameters, configs, missions, UI layout, terrain, media. | you parse or write any data file. |
| `content/README.md` | Inspection of the data files' contents (counts per set), cross-checked with manuals and observations; `content/mods/` adds the audited mod-pack documentation. | What the data contains: world, units, rule tables, presentation assets, mod-pack behaviour. | you need a value, unit, table or asset from the data. |
| `observed/README.md` | Black-box observation of the running original: our play, the observer's play and screenshots, an agent playing the stock game, one reviewed old video. | Screens, handling measurements, combat, rendering and sound, crew. | you match behaviour or timings of the original; these observations rank above history and guesses. |
| `manual/README.md` | The stock install's own manuals and printed map (paraphrased). | Controls, systems, procedures and the mission editor as the manuals state them. | you need the documented intent of a feature (still to be confirmed by observation). |
| `history/README.md` | Real-world history sources (ADR 0012); **not** knowledge of the original. | WWII U-boats, ships, aircraft, ASW, weather, campaign dates. | the data and observations are silent; never to identify a data field. |
| `mod-docs/README.md` | Register of the approved, audited mod-pack documents (ADR 0020) with their fingerprints (read by `tools/mod_docs_check.py`). | Which mod-pack documents may be read. | before reading any mod-pack document. |

Top-level notes:

| File | Covers | Read when… |
|------|--------|------------|
| `game-overview.md` | Product and gameplay facts from public product pages (ADR 0007): era, modes, crew, realism, target hardware. | you need the big picture of the original. |
| `data-layout.md` | Directory structure of the data root and the two mod packs. | you look for where a kind of file lives. |
