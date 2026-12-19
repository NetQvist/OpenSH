# File formats

One note per extension (from `_template.md`); shared structures are documented once and
linked. Method: `instructions/format-analysis.md`.

Provenance in this folder: **what the data's bytes show**. A note records which data sets
(stock, OAE, GWX) and how many files it covers, and its confidence (Unknown / Likely /
Confirmed); cross-checks against other data files are named in the note. The five largest
notes are split into subfolders with their own index: `dat/`, `controllers/`, `sim/`,
`mis/`, `menu-ini/`; each has an `overview.md` holding the status, provenance and open
questions.

Inventory: file listing and first-bytes comparison of `assets/*/data` (2026-12-11);
counts and sizes recounted from a read-only listing on 2026-12-12 and checked against the
per-format notes. Counts are files; sizes in MiB. Extensions are case-insensitive.

| Ext | Stock | OAE | GWX | Family (from first bytes) | Note |
|-----|------:|----:|----:|---------------------------|------|
| dat | 293 / 574 | 622 / 1509 | 630 / 2217 | Shared binary container (`a4 0d 6d 71 02 00 00 0x`) | `dat/README.md` — container (all 7 exts) + 3D models: meshes, materials, embedded TGA, nodes |
| sim | 117 / 0.6 | 348 / 6.0 | 353 / 6.9 | Shared binary container | `sim/README.md` |
| zon | 108 / 0.9 | 338 / 3.1 | 355 / 3.0 | Shared binary container | `zon.md` |
| dsd | 98 / 0.2 | 289 / 0.5 | 304 / 0.4 | Shared binary container | `dsd.md` |
| val | 70 / 0.5 | 238 / 2.4 | 221 / 2.0 | Shared binary container | `val.md` |
| cam | 32 / 0.2 | 47 / 0.2 | 32 / 0.2 | Shared binary container | `cam.md`, `interior.md` (boat interiors: rooms, dials, cameras) |
| anm | 18 / 32 | 28 / 74 | 30 / 40 | Shared binary container (variant 1) | `anm.md` |
| cfg | 575 / 1.9 | 2487 / 2.5 | 2287 / 2.4 | INI-style text | `cfg.md` — shared INI dialect + unit/roster configs |
| eqp | 100 / 0.1 | 298 / 0.3 | 333 / 0.4 | INI-style text | `eqp.md` |
| sns | 98 / 0.1 | 292 / 0.2 | 328 / 0.2 | INI-style text | `sns.md` |
| log | 150 / 0.1 | 257 / 0.0 | 788 / 0.3 | INI-style text (museum info) | `log.md` |
| mis | 45 / 9.1 | 19 / 18.5 | 238 / 25.6 | INI-style text (missions) | `mis/README.md` |
| ini, txt | few | few | few | Text | `ini.md`, `txt.md`, `menu-ini/README.md` (UI layout), `music-cfg.md` (music playlists) |
| sdl | 1 | 1 | 1 | Binary with strings (sound definitions) | `sdl.md` |
| crd | 2 | 1 | 3 | Opaque bytes (credits) | `crd.md` (undecoded) |
| bfd / bfi | 1 / 1 | 1 / 1 | 1 / 1 | Binary terrain database + index | `bfd.md` |
| rl | 162 / 57 | 162 / 57 | 162 / 57 | Binary terrain maps | `rl.md` |
| raw | 4 / 243 | 4 / 243 | 4 / 243 | Headerless arrays (terrain, sea) | `raw.md`, `env.md`, `locations.md`, `forests.md` |
| off | 14 | 21 | 22 | Binary font metrics | `off.md` |
| tga | 1127 / 312 | 2023 / 603 | 2259 / 585 | TGA images (standard) | `tga.md` |
| ogg | 19189 / 327 | 10011 / 200 | 19230 / 450 | Ogg audio (standard) | `media.md` |
| wav | 223 / 89 | 329 / 141 | 269 / 282 | RIFF WAVE audio (standard) | `media.md` |
| wmv, bik, mp3, bmp, jpg, dds | few | few | few | Standard media | `media.md` |

Per-set details are in each note; the counts above agree with them (recount 2026-12-12).

## Cross-cutting open questions
- Resolved: world coordinates are 120 000 m per degree, equirectangular, for missions,
  terrain and locations (`mis/README.md`, `env.md`, `../content/world/world.md`).
- Euler axis order/handedness of node rotations (`dat/README.md`).
- Resolved: controller property trees have per-class schemas, catalogued in
  `controllers/README.md` (159 classes, strict parse 100 % stock); meanings of many numeric
  parameters remain open there.

## Index

| File | Covers | Read when… |
|------|--------|------------|
| `dat/README.md` | Shared chunk container (all seven binary extensions) and `.dat` 3D scenes: records, rendering frame, unit assembly. | you read any binary container file or a 3D model. |
| `controllers/README.md` | Controller classes and property-tree schemas (type 10/6 records) for all container files; `.dat`-home class schemas by family. | you decode a controller body or meet a class name. |
| `sim/README.md` | `.sim` behaviour parameters: ordnance, AI commanders, hull objects, units, weapons. | you need simulation parameters of a unit or weapon. |
| `zon.md` | `.zon` damage/collision zones per node. | you work on damage zones or collision boxes. |
| `dsd.md` | `.dsd` sound attachments per node. | you attach sounds to a model. |
| `val.md` | `.val` visual effects per node (wake, spray, damage): layout and the index of `val/` (`fast-generators.md`, `ship-wake.md`, `visual-damage.md`, `spray-and-exhaust.md`). | you work on wakes, spray or damage effects. |
| `cam.md` | `.cam` camera/interaction data (interiors, stations). | you work on station cameras or clickable interior objects. |
| `interior.md` | How a room's `.dat`/`.sim`/`.cam` and the camera library fit together; dials. | you build an interior room or its dials. |
| `anm.md` | `.anm` keyframe and vertex-morph animations. | you play crew or object animations. |
| `cfg.md` | Shared INI dialect; unit, roster and game configs (terrain, env, sound, museum, media and menu cfg: `cfg/terrain-env-menu.md`). | you parse any `.cfg` or other INI-style file. |
| `eqp.md` | `.eqp` equipment/mount assignment per unit. | you mount guns, towers or sensors on a unit. |
| `sns.md` | `.sns` sensor assignment per unit. | you give a unit its sensors. |
| `log.md` | `.log` museum unit info and academy lesson text. | you show museum or academy text. |
| `mis/README.md` | `.mis` missions and campaign layers: syntax, section keys, campaign semantics. | you load a mission or the campaign layers. |
| `ini.md` | `.ini` UI layout and rank-badge tables (other than the menu layout). | you read a small `.ini` file. |
| `menu-ini/README.md` | The menu layout ini and `<lang>_menu.txt` strings: items, widgets, the in-game HUD pages. | you lay out or draw any 2D UI. |
| `career-files.md` | The game's career folder in the player's documents: career, patrol history and crew files. | you read or import a career. |
| `patch-settings.md` | The packs' patch settings file (OAE/GWX). | you handle a mod pack's patch settings. |
| `music-cfg.md` | `music.cfg` playlists per situation. | you play music. |
| `txt.md` | `.txt` language strings, help, radio messages, briefs. | you load text other than the menu strings. |
| `sdl.md` | `.sdl` sound definition table. | you look up a sound by name or its parameters. |
| `media.md` | Ogg, WAV, MP3, WMV, BIK, BMP, DDS, JPG. | you load audio, video or non-TGA images. |
| `tga.md` | TGA images as used by the data. | you load textures. |
| `off.md` | `.off` bitmap-font glyph tables. | you draw text with the game's fonts. |
| `crd.md` | `.crd` credits (undecoded). | you meet a credits file. |
| `bfd.md` | `.BFD/.BFI` tiled terrain archive. | you work on world terrain or coastlines. |
| `rl.md` | `.RL/.RL2` run-length grids and world-map tiles. | you draw the world map. |
| `raw.md` | `.raw` world rasters (relief, terrain types). | you need relief or terrain-type rasters. |
| `env.md` | `Env/`: sea regions, colour tables, sky dome. | you work on sea regions, light colours or the sky. |
| `sky-scene.md` | The sky in the data: sky scene keys (sun size, picture tile by sun height), sky dome pictures and mapping, sun and halo textures, haze band, cloud layers. | you work on the sky, sun, halo or clouds. |
| `storm.md` | Rain, lightning and lens drops in the data: the `Rain` and `Flash` controllers, the lightning effects (light, bolt and glow sprites), the droplet map and settings, the cloud transition mask. | you work on rain, lightning, lens drops or weather changes in the sky. |
| `locations.md` | Ports and settlements on the globe. | you place ports or harbour content. |
| `forests.md` | Vegetation scatter patches. | you place vegetation on land. |
| `_template.md` | Template for a new format note. | you start a note for a new extension. |
