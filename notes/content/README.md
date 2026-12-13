# Data content

What the original's data **contains** (as opposed to how files are encoded, which is in
`../formats/`). Clean-room, from the data of stock, OAE and GWX; each note states its
provenance and checks. Provenance in this folder: inspection of the data files (counts per
set in each note), cross-checked against the manual notes and observations; the `mods/`
notes add the audited mod-pack documentation (ADR 0020).

| Folder | Covers | Read when… |
|--------|--------|------------|
| `world/README.md` | World extent and coordinates, regions and ports, the naval grid, missions/campaign files and other folders. | you work on the map, positions, the campaign world or mission files' content. |
| `units/README.md` | Unit folders and inventory, playable submarines, roster and dates, shared components, boat electronics, ASW and weapon models, boat handling data. | you need what a ship, aircraft, boat or weapon is and which files make it. |
| `rules/README.md` | The game-rule tuning tables: simulation constants, sensors, realism, supplies, career, crew, boats, flotillas, damage zones and the damage page, commands and keys, misc. | you need a gameplay constant, a table from the main configs or a default key. |
| `presentation/README.md` | Interior rooms and crew figures, sounds and voices, menu assets, the common texture library. | you work on interiors, audio, menus or textures. |
| `mods/README.md` | OAE and GWX behaviour differences from stock and which data carries them. | you support a mod pack or a profile key. |
