# Data layout

| | |
|-|-|
| **Status** | Confirmed (structure only) |
| **Provenance** | Directory listing of `assets/` stock / OAE / GWX (2026-12-11). |

## assets/stock
Top level: `data/`, `documentation/` (stock manuals, mission-editor guide, quick reference,
map image), an empty `DirectX/`, the game folder (data only), readmes and licence files.
`data/` subfolders: Air, Animations, Campaigns, Cfg, Crew, Emblems, Env, Interior, Land,
Library, Markings, Menu, Misc, MissionEditor, Movies, MultiMissions, Museum, NavalAcademy,
Objects, Ordnance, Roster, Sea, SingleMissions, Sound, Submarine, Terrain, Textures,
plus `Zones.cfg`, `scene.dat`, `scene.dsd`, `scene.sim` at the root.
Size ≈ 2.5 GB.

## assets/oae and assets/gwx
Installs with the mod pack applied; each contains `data/` and, at the root, the packs'
patch settings file (`notes/formats/patch-settings.md`; ADR 0024). OAE also keeps the
publisher's licence/readme text at the root.
Both have far more `.cfg`/`.dat`/`.zon`/`.sim` files than stock (expanded content).

## Notable data files
- Single-mission folders contain `.txt` briefings next to `.mis` files.
- `data/Menu/` holds `*_menu.txt`, `*_help.txt`, `menu_1024_768.ini`, credits (`.crd`).
- `data/Terrain/Data/TerrainData.BFD` + `.BFI` (terrain database), `data/Movies/BackGrnd/*.bik`
  (video), `data/Sound/*.sdl` (sound definitions), `data/Env/SeaInf.bmp`.
- Empty folders (e.g. many `data/Roster/<nation>/<type>`) are part of the original layout.

## Notes
- No original executable is present in `assets/`; the stock install's game folder contains only data. Black-box
  observation of the original requires a separate install.
- Terrain behaviour must be learned from the terrain data files and observation. **Confidence:** Confirmed (listing).
