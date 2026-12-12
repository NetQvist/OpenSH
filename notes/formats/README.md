# File formats

One note per extension (from `_template.md`); shared structures are documented once and
linked. Method: `instructions/format-analysis.md`.

Inventory: file listing and first-bytes comparison of `assets/*/data` (2026-12-11).
Counts are files; sizes in MB. Extensions are case-insensitive.

| Ext | Stock | OAE | GWX | Family (from first bytes) | Note |
|-----|------:|----:|----:|---------------------------|------|
| dat | 293 / 574 | 599 / 1460 | 628 / 2213 | Shared binary container (`a4 0d 6d 71 02 00 00 0x`) | `dat.md` — container (all 7 exts) + 3D models: meshes, materials, embedded TGA, nodes |
| sim | 117 / 0.6 | 333 / 5.9 | 351 / 6.9 | Shared binary container | `sim.md` |
| zon | 108 / 0.9 | 324 / 3.0 | 353 / 3.0 | Shared binary container | `zon.md` |
| dsd | 98 / 0.2 | 285 / 0.5 | 302 / 0.4 | Shared binary container | `dsd.md` |
| val | 70 / 0.5 | 232 / 2.3 | 221 / 2.0 | Shared binary container | `val.md` |
| cam | 32 / 0.2 | 47 / 0.2 | 32 / 0.2 | Shared binary container | `cam.md`, `interior.md` (boat interiors: rooms, dials, cameras) |
| anm | 18 / 32 | 27 / 68 | 30 / 40 | Shared binary container (variant 1) | `anm.md` |
| cfg | 576 / 1.9 | 2440 / 2.4 | 2284 / 2.4 | INI-style text | `cfg.md` — shared INI dialect + unit/roster configs |
| eqp | 100 / 0.1 | 294 / 0.3 | 331 / 0.4 | INI-style text | `eqp.md` |
| sns | 98 / 0.1 | 288 / 0.2 | 326 / 0.2 | INI-style text | `sns.md` |
| log | 150 / 0.1 | 251 / 0.0 | 782 / 0.3 | INI-style text (museum info) | `log.md` |
| mis | 38–45 / 9 | 15 / 18.5 | 59 / 22.5 | INI-style text (missions) | `mis.md` |
| ini, txt | few | few | few | Text | `ini.md`, `txt.md`, `menu-ini.md` (UI layout), `music-cfg.md` (music playlists) |
| sdl | 1 | 1 | 1 | Binary with strings (sound definitions) | `sdl.md` |
| crd | 2 | 1 | 3 | Opaque bytes (credits) | `crd.md` (undecoded) |
| bfd / bfi | 1 / 1 | 1 / 1 | 1 / 1 | Binary terrain database + index | `bfd.md` |
| rl | 162 / 57 | 162 / 57 | 162 / 57 | Binary terrain maps | `rl.md` |
| raw | 4 / 243 | 4 / 243 | 4 / 243 | Headerless arrays (terrain, sea) | `raw.md`, `env.md`, `locations.md`, `forests.md` |
| off | 14 | 21 | 22 | Binary font metrics | `off.md` |
| tga | 1127 / 294 | 1959 / 567 | 2211 / 566 | TGA images (standard) | `tga.md` |
| ogg | 19182 / 317 | 10010 / 198 | 19222 / 437 | Ogg audio (standard) | `media.md` |
| wav | 164–223 / 67 | 254 / 117 | 197 / 236 | RIFF WAVE audio (standard) | `media.md` |
| wmv, bik, mp3, bmp, jpg, dds | few | few | few | Standard media | `media.md` |

Exact per-set counts are in each note (the table above came from a quick listing; some file
names contain spaces).

## Cross-cutting open questions
- Resolved: world coordinates are 120 000 m per degree, equirectangular, for missions,
  terrain and locations (`mis.md`, `env.md`, `../content/world.md`). Still to confirm by
  black-box timing that in-game distances use it directly.
- Euler axis order/handedness of node rotations (`dat.md`).
- Resolved: controller property trees have per-class schemas, catalogued in
  `controllers.md` (159 classes, strict parse 100 % stock); meanings of many numeric
  parameters remain open there.

Files: `_template.md` (template for new notes); `controllers.md` (controller classes and
property-tree schemas shared by all container files).
