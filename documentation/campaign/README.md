# Campaign world (`opensh-campaign`)

The traffic a patrol and a single mission meet: convoys, independent merchants, patrols, task forces,
harbour ships, land defences and minefields, read from the data's three campaign layer files.

Crate: `src/crates/opensh-campaign` (layer 4, beside `opensh-sim`; it reuses the sim's
mission parser and unit/route types). Depends on `opensh-core`, `opensh-formats`,
`opensh-vfs`, `opensh-sim`.

## Files

| File | Covers | Read when |
|------|--------|-----------|
| `layers.md` | API, how the layers combine (random, scripted, land), determinism, movement, streaming, what the sim and game must do. | Read first when touching `opensh-campaign`. |
| `air-patrols.md` | Air patrols. | changing campaign aircraft. |
| `living-world.md` | The living world (`world`): air, land defences, contact reports, orders and packs, resupply and the dock prompt. | changing traffic, shore batteries, searchlights, harbours or packs around the player. |
| `other-boats-attacking.md` | Other boats attacking (`world::attacks`): AI boats joining attacks, AI torpedoes and their credit. | changing AI boats' attacks or their kills. |
| `careers/README.md` | Careers: flotilla and grids, getting home and renown, requests and outcomes at sea (grid change, abandon ship, surrender, headquarters' replies), between patrols (dockyard, barracks, awards, office), career save file. | changing a career, its requests, refits, awards or the career save. |
| `career-import.md` | Importing a career saved in the stock format (menu and `--import-career`): what is carried over, the rules of ours, the report. | changing the import or the career fields it fills. |
| `statistics.md` | Statistics from the real data. | checking spawn counts. |
| `generated.md` | Generated multiplayer battles (`opensh_campaign::generated`): the host's choices (year, time, weather, target, escorts, air cover, range) become a complete mission text with one seat per player. | changing the generated mode or its choices. |
