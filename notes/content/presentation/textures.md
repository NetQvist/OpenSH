# Common texture library (`data/Textures`) — content catalogue

| | |
|-|-|
| **Status** | Likely (counts, sizes and folder structure Confirmed from headers and listings; category assignments are by file-name heuristics and are approximate) |
| **Provenance** | Directory walk and TGA header read (width, height, bits per pixel, image type) of every file in `data/Textures/**` in `assets/{stock,oae,gwx}`; name-based grouping; cross-check of external texture names inside stock `.dat` material records against the tree (2026-12-11). No image was visually reviewed. |
| **Files** | stock 269 `.tga` (80 MB), OAE 439 (82 MB), GWX 685 (165 MB). |

Format: [notes/formats/tga.md](../../formats/tga.md); material records that name these files: [notes/formats/dat/README.md](../../formats/dat/README.md)
(type 2 material, type 13 extra maps).

## Folder structure: two quality tiers
`data/Textures/` has only two sub-folders, each containing one `tex/` folder with the files
flat inside (no further nesting):

| Tier | Meaning (our note) | Stock | OAE | GWX |
|------|--------------------|------:|----:|----:|
| `TLowRes/tex` | the base ("low resolution") library | 266 files, 79 MB | **absent** | 267 files, 80 MB |
| `TNormal/tex` | the "normal resolution" set: replacements/overrides of the same file name at a higher resolution | 3 files, 1 MB | 439 files, 82 MB | 418 files, 85 MB |

- Stock: 3 `TNormal` files (`German`, `German_m`, `NBB_BismarkC`) have a same-named `TLowRes`
  file: the `TNormal` one is the same size (`German*`, 128x64) or **2x larger in both axes**
  (`NBB_BismarkC` 1024x512 vs 512x256). That identifies the two tiers as quality variants of
  the same name; the renderer presumably picks `TNormal` when it exists, otherwise `TLowRes`
  (our note, Likely; the quality setting that selects the tier is not in the data).
- OAE ships **only `TNormal`** (195 of its names are also in GWX `TNormal`; 3 names coincide with
  stock `TLowRes`). GWX keeps stock `TLowRes` unchanged (267 vs 266 files) and adds a large `TNormal`
  (418 files; only 2 same-name pairs with `TLowRes`: `NCVE_Casablanca`, `kk1CompleteMap`).
- There is therefore **no systematic 2x resolution pairing**: the mods mostly add new names to
  `TNormal` rather than re-saving stock names at two sizes.
- Lookup is by file name only (case-insensitive): in stock `.dat` files 669 external
  material-texture references (136 distinct names) exist; 173 resolve to this folder and 10 into
  `data/Crew`; 48 distinct names resolve nowhere (the rest are embedded in the model file).

## Image formats
All TGA, uncompressed (type 2) except one 8-bit grey image (type 1 palette, stock).
Stock `TLowRes`: 24-bit 166 files, 32-bit (with alpha) 94, 16-bit 5, 8-bit 1. Dimensions in
stock (counts): 256x256 152, 512x256 47, 512x512 31, 128x128 13, 4x4 4, 8x8 4, 16x16 3, 64x64 3,
a handful of others (128x64, 64x128, 64x32, 521x261 odd-size one). Power-of-two for nearly all
(one 521x261 file is an exception).
OAE `TNormal`: 256x256 148, 128x128 68, 32x32 55, 512x512 35, 1024x1024 30, 64x64 26,
1024x512 14, 256x128 12; 32-bit 169, 24-bit 75, **8-bit 191** (palettised, mostly small
paint/effect images), 16-bit 4.
GWX `TNormal`: 256x256 92, 32x32 61, 512x512 49, 128x128 43, 256x128 36, **243x129 31** (a
non-power-of-two size), 64x64 22, 1024x1024 16; 24-bit 183, 32-bit 132, 8-bit 103.

## Naming and categories (stock `TLowRes`, approximate counts from name patterns)

| Category | Count | Naming pattern | Examples (generic) |
|----------|------:|----------------|--------------------|
| Ship and vehicle skins | 73 | `N<class code>_<name>`, with `_T01..T04` variants per ship | `NDD_*` (destroyers), `NCL_*` (cruisers), `NBB_*` (battleships), `NCV*`/`NCVE_*` (carriers), `NF_boat_*` (fishing/small boat), `NPT*` (patrol boats), `NK*`/`NL*`/`NO*`/`NV*` (merchant classes) |
| Complete ship maps | 38 | `<class>C`, `...Complete`, `...CompleteMap` (512x256 24-bit) | single sheets that cover a whole hull/superstructure UV layout |
| Own-boat exterior | 27 | `Typ <n>_Hull/Deck`, `NSS_Uboat7c_*`, `Turm7c_*`, `Turm9c*`, `deck*`, `9D2_deck` | hull, deck, conning-tower and deck-gun maps for boat types 2A/2D, 7C, 9, 21 |
| Interior | 68 | `cadrane*` (dials), `druck*` (pressure gauges), `int_*`, `LM*`/`IR*_LM*` (lightmaps 256x256 or 512x512), `uzat_*`, `detalii_*`, `Placute*`, `blueprint`, `black*`, `Lm_*`, `21IC_*`, `7cIC_*`, `CR9C_*` | gauge faces, lightmaps and panel textures for the rooms in `Interior` (these are the externally referenced ones; most interior textures are embedded in the room `.dat`) |
| Aircraft skins | 16 | one per type: `Avenger1..3`, `Catalina`, `Hurricane`, `JU87Stuka`, `JU88`, `Liberator`, `MesserschmittBF109`, `Sunderland`, `Swordfish`, `Walrus`, `FW200`, `Sparviero`, `arado01_small` | 256x256 24-bit |
| Glass and specular | 8 | `BRk_GLASS*`, `GLASS_SPEC` (16x16) | transparency/specular masks for interiors |
| Halos | 8 | `halo*`, `haloi`, `int_halo`, `*_haloi` (4x4 to 128x128) | light glows |
| Other | 31 | `decoys`, `guns`, `Pistol`, `Torpedo` (128x256), `Pick`, `strategica`, `Tactical*`, `G_Helix`, `German` / `German_m` (128x64 16-bit national markings), `Pick` (8x8 colour) | misc |

GWX adds about 37 more skins to the ship/vehicle category (110 in total), plus 6 interior items.
OAE `TNormal` consists largely of **non-ship content** (385 names in "other": harbour/dockyard
workers `*_muncitori*`, `Santier` shipyard, `16in_Director`, boat exhaust-smoke sprites `2A/2B/2D_Exhaust_L1..3`/`R1..3`,
crew body/head textures such as `01_OFF_Helmet01_D`); only 9 ship skins and 12 interior
items. GWX has 393 names in "other" for the same kind of content.

## Other texture-like folders (for orientation)
- `data/Misc` (41/67/43 files): effect sprites ([../world/missions-and-misc.md](../world/missions-and-misc.md)).
- `data/Menu/*`: 2D UI art ([menu-assets.md](menu-assets.md)).
- `data/Terrain/*.tga` (62/70/68): terrain tiles/colour maps (Terrain note by another author).
- `data/Sea/<unit>/*.tga` (140/502/455): per-unit textures stored beside the models.
- `data/Crew/*`: figure textures ([interior-and-crew.md](interior-and-crew.md)).
- Many interior and ship models **embed** their textures (type-3 records inside `.dat`); the
  shared library holds mainly what several models reuse.

## Stock vs OAE vs GWX
Stock library 269 files (a single 80 MB low-res set); OAE restructures to a normal-res-only
439-file set; GWX = stock low-res set + a bigger normal set = 685 files, 165 MB. Some mod files
use 8-bit palettised images and non-power-of-two sizes (243x129, 521x261) that the loader must
accept.

## Open questions
- How the engine chooses between the two tiers (a video quality option? always `TNormal`
  first?). Observation in the original with a mod would answer it.
- Meaning of the `_T01..T04` suffix (likely camouflage/paint variants chosen per unit instance)
  and of the `Complete` maps versus the `_Alpha` ones.
- The 48 external names that resolve nowhere in stock (probably unused leftovers).
