# Notes: the game data and history

Research notes on what the game's data files hold, and on the real-world history behind them.
`documentation/` describes OpenSH itself and does not cite these notes. Each note records the
data sets and files it was checked against and its confidence (**Confirmed / Likely /
Unknown**; `instructions/provenance.md`). Every folder has a `README.md` index with a "read
when…" hint per file: start there.

| Folder | Source | Covers | Read when… |
|--------|--------|--------|------------|
| `formats/README.md` | Byte inspection of the data files. | How each file type is encoded: containers, 3D scenes, controller schemas, `.sim` parameters, configs, missions, UI layout, terrain, media. | you parse or write any data file. |
| `content/README.md` | The data files' contents (counts per set). | What the data contains: world, units, rule tables, presentation assets. | you need a value, unit, table or asset from the data. |
| `history/README.md` | Real-world history sources. | WWII U-boats, ships, aircraft, ASW, weather, campaign dates. | the data is silent and a historical value is needed. |
| `mod-docs/README.md` | Register of the mod-pack documents (with their fingerprints, read by `tools/mod_docs_check.py`). | Which mod-pack documents are used. | before reading a mod-pack document. |

Top-level notes:

| File | Covers | Read when… |
|------|--------|------------|
| `data-layout.md` | Directory structure of the data root and the two mod packs. | you look for where a kind of file lives. |
