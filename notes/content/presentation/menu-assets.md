# Menu assets and movies — content catalogue

| | |
|-|-|
| **Status** | Likely (file inventory, dimensions, page list and counts are Confirmed from bytes; the purpose of a screen is inferred from names, referenced pages and `notes/observed/*`: the observer's screenshots of the original, 2026-12-11) |
| **Provenance** | Directory walk of `data/Menu`, `data/Movies` in `assets/{stock,oae,gwx}`; TGA headers read for every image; the page list and item counts from `menu_1024_768.ini` (all three sets); string-table id counts; small config files read directly. No screenshots were needed for the inventory; screens are cross-checked with `notes/observed/ui/front-end-menus.md`, `notes/observed/career/career-menus.md`, `notes/observed/ui/loading-screens.md`, `notes/observed/ui/museum.md`, `notes/observed/ui/hud.md`. 2026-12-11. |
| **Files** | `data/Menu`: stock 403 files (134 MB), OAE 652 (297 MB), GWX 611 (197 MB). `data/Movies`: stock 3 / OAE 2 / GWX 3. |

Formats: [notes/formats/menu-ini/README.md](../../formats/menu-ini/README.md), [notes/formats/tga.md](../../formats/tga.md), [notes/formats/off.md](../../formats/off.md),
[notes/formats/txt.md](../../formats/txt.md), [notes/formats/crd.md](../../formats/crd.md), [notes/formats/media.md](../../formats/media.md).

## Folder structure (stock; counts files)

| Path | Files | Content |
|------|------:|---------|
| `Menu/menu_1024_768.ini` | 1 | the whole 2D UI layout (87 pages, 2 812 item sections stock / 3 242 OAE / 3 296 GWX) |
| `Menu/<lang>_menu.txt`, `<lang>_help.txt` | 4 | strings and key-help text (see Strings) |
| `Menu/credits.crd`, `credits_ge.crd` | 2 | credits (stock en, de; GWX adds a third, OAE one) |
| `Menu/Data/` | 135 | full-screen backgrounds, small widgets, textures for list/scroll/check boxes |
| `Menu/Data/Damage/` | 33 | damage-control screen art per boat type |
| `Menu/Data/ofaces/` | 25 | officer portrait strips |
| `Menu/Fonts/` | 28 | 14 bitmap fonts (`.tga` + `.off` glyph table) |
| `Menu/Gui/` | 24 | in-game overlay art (periscope, binocular, map tools, log, radio, notes...) |
| `Menu/Gui/Layout/` | 44 | HUD layout pieces (orders, officers, torpedo bar, dials, compass, gramophone) |
| `Menu/Gui/RecManual`, `Shells`, `TDC`, `Units` | 27 / 4 / 4 / 20 | recognition-manual strips, shell icons, TDC panel, map unit symbols |
| `Menu/Loading/` | 6 | loading screens |
| `Menu/MouseCurs/` | 17 | 16 cursors + `Mouse.cfg` |
| `Menu/Net/` | 1 | multiplayer session background |
| `Menu/Patterns/` | 4 | `Pattern1..3.mis` (search-pattern waypoint sets) + `Patterns.cfg` |
| `Menu/cfg/` | 2 | `Dials.cfg` (44 dial definitions: type, bound command, angle range, real-value range, step sounds) and `Maps.cfg` (map symbol/line materials) |
| `Menu/cfg/game/` | 17 | `conning_barracks_0..12.cfg` (crew-screen layouts) + `damage_0..3.cfg` (damage zones per boat type) |
| `Menu/cfg/menu/` | 5 | `equip_0..3.cfg` (equipment/upgrade screen items per boat type) + `flotillas.cfg` (home-port positions) |

All images are TGA (uncompressed, 32-bit RGBA for most, some 24-bit; no DDS/PNG). Reference
canvas is 1024x768.

## Screens (pages) and the assets they use
`[Main groups and pages]` lists 87 entries (82 pages). Items per page and key background texture
(stock; `bumbutz` is the common overall background, 512x512):

| Group | Pages (item counts) | Notable images |
|-------|---------------------|----------------|
| Main / start | `Page main` 17, `Page background` 3 (`mask512`), `Page foreground`, `Page fore` | main menu parts |
| Career | `career new` 9, `career menu` 17, `career main` 50, `Page career` 19 (tabs 11-14), `LoadCareer` 12 (`LOAD CAREER2`), `SetPlayerName` 14, `barracks` 402 (`baracs`, `baracs01/02`, `BackPap2`), `Uboat` 67, `Uboat Upgrades` 34 (`UpgradesChart`), `Transfer` 40, `PersFiles` 9 (`personal file`), `UboatAces` 8 (`ub aces`), `Awards` 12 (`awards`, `insigne`), `patrolHist` 9 (`PATROOL HIST`), `CareerHist` 7 (`career`), `logs` 11 (`Birou01Strech`, `Hilightbirou`) | 1024x512 desk/office backgrounds |
| Missions | `single mission` 14 (`SPMission`, `SPstartN/S`), `SelMission` 8, `Campaign` 11 (`startcampain`), `LoadInMission` 8, `Replay` 8, `Academy` 18 (`navigation`), `NavalAcademy` 17 (`academy01/02`), `Museum` 16 (`muzeu`) | |
| Settings | `settings menu` 8, `settings` 15, `game` 1, `gameplay settings` 33, `audio settings` 28, `video settings` 16, `Ingame Options` 12 (`Check_*`, `ch_squarecheck`, `nc_squarecheck`) | |
| Credits / dialogs | `Credits` 6, `SaveInGame` 16 (`save01`), `message` 3 (`CBS03`), `Tool tip` 3, `Pause game` 3, `final` 12, `Console` 4 | |
| Multiplayer | `Net Main` 13, `Lobby` 13, `Session` 21, `SessionSettings` 24, `GameSettings` 12, `Mission Settings` 30, `Login` 6, `Results` 17, `Clasament` 14, `COM Main` 23, `COM Lobby` 14, `Chat`, `Final`, `Spectator`, `Group Net Status` 4 | `Net/Session` 1024x512 |
| In-game (HUD stations) | `shell` 42 (`Typ2/7/9/21_1`), `torpedo` 116, `layout` 286, `interior` 9, `exterior` 1, `navigation map` 19, `attack map` 31, `TDC` 173, `attack periscope` 152, `obs periscope` 139, `binocular` 362, `UZO` 114, `captain log` 15 (`CLog`), `mission order` 7 (`MOrderBgnd`), `radio messages` 9 (`RadioMsg`), `recognition manual` 42, `deckgun` 12, `37mm gun` 10, `20mm gun` 10, `event camera` 4, `gui event camera` 33, `gui replay`, `help` 9, `effects` 1 | `Gui/Periscope` 1024x1024, `Binocular`, `UZO`, `Bearing` 1024x16 strip, `Chrono`, `RedMask`, `Night_filter`, `MapTools`, `MapTarget`, `StrTactMap`, `DeckGun`, `Notes`, `Gui/TDC/*` |
| Equipment icons | `Equipment Icon`, `Typ2`, `Typ7`, `Typ9`, `Typ21` | |

Dial and gauge face art lives in `Gui/Layout` (`Dials`, `Dials1`, `DialsFdb`, `Indicators`,
`GCompass`, `Compass` 512x16 strip, `Orders1..3`, `OfficerA/B`, `Shortcuts`, `Guns00`, `torpsh`,
`TMSTor00/001`, `AmuBig/Small`, `Cap`...). `Menu/cfg/Dials.cfg` binds the HUD dials to engine
commands (`Set_torpedo_depth`, `Set_torpedo_speed`, `Set_torpedo_pistol`, ...), with
`DialVal` (screen angle range, e.g. -45..45) and `RealVal` (value range, e.g. 0..25 m); stepped
dials name sounds from the sound table (`Menu.TDC.Speed_S/M/F`).

## Image categories
- **Backgrounds** (`Menu/Data`, 1024x512 24-bit): about 26 full-screen pictures for career,
  barracks, logs, academy, museum, awards, save, replay, options, navigation, transfer, ...; two
  1024x1024 (`UpgradesChart`) and several 1024x256/128 strips. Total `Menu/Data` 60 MB.
- **Widgets**: 32x32/32x16/16x16 icon cells and 9-slice style pieces: check boxes (`Check_1/2`
  with `d` disabled and `o` over variants, 3 `squarecheck` states), scroll bars (`S_*` states
  `back`, `focus1/2`, `press1/2`, `unsel1/2`, `slide`), arrows (`vtarrow0..3`, `ar_lf/rt`),
  tabs (`tab11..14`), `Back`, `Border`, `Dot`, `Punct`, `scar0..3`, `scarr0..3`.
- **Damage screen** (`Data/Damage`): per boat `Comp-<type>` compartment sprite sheets, `Fludin-<type>`
  flooding-level art, `Repar<type>*` repair icons, `Coning*` conning tower pieces, `Guns`, `SSistem`,
  `Typ<type>` silhouettes (types 2, 7, 9, 21; 1024x1024 or 1024x128 sheets, 29 MB in stock).
- **Officer portraits** (`Data/ofaces`): `Off0<a><b>` (a = 1..3 portrait set, b = 1..4 face), each
  with a `_0` variant (probably highlighted/selected) plus `Off_sh` (a shared shadow/frame): 64x128
  and 256x64, 24-bit in stock, 8-bit in GWX. Looked at 2026-12-13 (stock, converted to PNG):
  `a` is the face (three faces, Likely the three `Head/OFF` heads), `b` 1 brown jacket
  bare-headed, 2 brown with the peaked cap, 3 blue bare-headed, 4 blue with the cap. Each
  `_0` strip holds seven 32 × 40 cells in a row: 0 the face, 1 with a light frame, 2 framed
  red, 3 framed red with the light frame, 4 all red, 5 all red with the light frame, 6 a
  blue frame (Likely: plain, under the pointer, wounded, dead, the blue one unknown), the
  size of the crew page's 32 × 40 seats (`Off_sh` 32 × 64, a dark silhouette).
- **Loading screens** (`Menu/Loading`): `Intro`, `Map`, `SingleMissions`, `museum` (1024x1024;
  stock 24/16-bit), `EndZone` (64x64) and `Point` (16x16) markers. The `Media.cfg` next to each
  mission (`Map=<file>.tga`, `Path=`, `EndZone=`) picks the map and the progress path/end marker
  points drawn on it (the `Path=` coordinate lists are commented out in stock).
- **Fonts** (`Menu/Fonts`): stock `FPArhi24`, `FPBro20/100`, `FPCond9/12/14/18`,
  `FPHunt12/15/26/38`, `FPPencil12`, `FPSmall`, `ShellsNr` (14; 4 KB-524 KB images). OAE 21 files
  (adds `HullInteg1/2`, `FPDickL`, `FPHand`, `MFPCond12`, `MFPHunt12/15`), GWX 22 (`Inconsolata_16`,
  `LatMon18`, `F7LatMon18`, `LatMonHI2`, `HI01`, `nos_15`, `FPHunt15a`, `FPHunt26A`).
- **Cursors**: 16 (`Default`, `Pencil`, `Eraser`, `Protractor`, `Compass`, `Course`, `Line`,
  `Square`, `Highlight`, `Drag`; the `...Ext` large variants 256x256 are drawing-tool overlays);
  `Mouse.cfg` has hot-spot offsets.
- **In-game map symbols** (`Gui/Units`, 20 images 8-64 px): torpedo, selection, destroyed ship/air,
  city, and military symbols for warship / merchant / submarine / aircraft in small, medium, large
  convoy sizes (naming `Unit<type>[M|L]`), driven by `Maps.cfg` (`MatSymb<X><Y>`).
  The symbols are white outlines with alpha (warship diamond, merchant square, submarine
  circle, aircraft triangle; 16 px, the M/L group sizes 32 px); `Selection` is a red pencil
  ellipse, `City` an 8 px dot. `Maps.cfg` also holds per map (`[Map0]` navigation, `[Map1]`
  attack) the chart `Resolution` in layout pixels (stock 1024 × 656 / 1024 × 768; OAE
  1920 × 1057, GWX 1920 × 950 for both), `ZoomLevels` in metres per layout pixel (stock
  navigation 1 … 40 000, initial 500; attack 1 … 20, initial 2; the mods change both),
  `MajorSqrs`/`MinorSqrs`/`PixPerUnit` (a screen grid of 50 px units; use unknown) and the
  zooms `SymbolZoom`, `GroupsZoom`, `CityZoom`, `KriegZoom`, `HarborZoom` (their comments:
  symbols from, groups from, city names up to, separate grid labels from, harbours from).
  `Gui/StrTactMap.tga` (1024 × 512) is the navigation chart's paper (a pale sea-chart sheet
  with a printed header and a compass rose); `MapTools`/`MapTools2` hold the tool button
  icons (zoom in/out, help, ruler, pencil line, eraser, protractor, compass, clear) in
  normal and highlighted rows. `Terrain/TerMaps.cfg` assigns the world rasters to zooms
  (`Map1` 10 000 m and up, `Map2` 500-4000, the cells 200 and below).
- **Recognition manual** (`Gui/RecManual`, 27 in stock, 48-57 in OAE/GWX): 256x32 or 512x64
  strip captions (one image per unit entry) plus a few 512x256 pages.
- **HUD overlay**: `Gui/Periscope`, `Binocular`, `UZO` (1024x1024 optics masks), `Night_filter`,
  `RedMask`, `Bearing`, `Chrono`, `TDCScale`, `Fade`.
- `Menu/Patterns/*.mis`: three search-pattern waypoint missions (stock 2 KB; OAE/GWX bigger).

### Stock vs OAE vs GWX
- OAE: 652 files (297 MB) - modern full-HD art: `Data/*` has twelve 1920x1080 24-bit pictures
  and `Gui/*` six more (UI scaled for 1920x1080), many extra sub-folders (`Angriffscheibe`,
  `Lagewinkelscheibe` = attack-disc art for the TDC; `Maptools`, `OKA*` dial/clock/compass/gyro/map-tool/UI
  folders; `Layout/DialsFdb`, `Layout/Gramophone`, `Layout/Shortcuts`), and an
  unrelated single-image folder. `Net` background becomes 1920x1080.
- GWX: 611 files (197 MB); `Data` backgrounds 8-bit 1920x1080 (18), `Loading` 1440x1440,
  `Gui/charts_and_tools` (27), `Gui/big_compass` (5), `Layout/DialsFdb`, `Gramophone`,
  `Shortcuts`; `Data/ofaces` portraits palettised (317 KB vs 891 KB).
- Menu config files (`cfg/game`, `cfg/menu`) are almost identical in size in all three sets;
  `Dials.cfg` grows 8.5 KB (stock) -> 35 KB (OAE) / 31 KB (GWX) (more dials), `flotillas.cfg`
  1.7 KB -> 2.3 KB (more home ports).

### The packs' map tools (layout and pictures)
Inspected the menu layout (`Menu/menu_1024_768.ini`, one file per set) and the tool pictures
in OAE (`Gui/OKAMapTools`) and GWX (`Gui/charts_and_tools`); stock has none of these.
- Sheets: single `Drag=true` pictures (type 1031) on the map pages and other station
  pages. Several OAE sheets share one item id
  (`0x31000006` four times, `0x26030004` three times). Confirmed.
- Tools: an invisible `Drag=true` handle (type 1031, no material) carrying `Drag=true`
  static parts (type 1030): OAE protractor (handle 100×20 over the wooden bar of the
  388×388 disc `Kompass3`), nomograph (handle 128×17 at the foot of a 128×737 picture) and
  the region templates; GWX protractor and nomograph with a wooden handle picture
  (`gwx_wood`). OAE's comments say the parts were made static "to be able to draw over
  it". Likely: the handle is the grip and the parts let the map tools through.
- No turning or sliding part exists in either layout: the protractors (`Kompass.tga`
  256×256 on GWX's attack map and OAE's, `Kompass2/3` 388×388) are one picture each, a
  degree ring (0 at the top, clockwise) round an inner reversed ring and a cross. Confirmed.
- The nomograph picture (OAE and GWX alike): three vertical logarithmic scales, knots
  0.5–30 (x 15), km 0.05–200 (x 50), minutes 0.5–200 (x 86). Measured from the tick
  marks: knots and minutes 1 at y 103 and 261 px per decade; km 1 at y 300 and 130.5 px
  per decade, so a straight line from speed to time crosses the distance
  (speed × time × 1.852 / 60). Confirmed (every major tick within 2 px).
- GWX's attack map keeps only the Help button: its zoom buttons (and the navigation map's)
  are emptied sections without a position. Confirmed.
- The optics' notepad group (`Accept/Reject`, the Ship/Range/Angle on bow/Speed rows) has
  the same items in GWX as in stock, without the `Bkgr notepad` picture; GWX's accept and
  reject pictures come from its own optics sheet. Likely (the rows compared by name).

## Strings and help
Counts of `<id>=<text>` lines: stock en 2 001 / de 2 001 (ids up to 4 975), OAE en 2 138 (up to
4 999), GWX en 2 172 / de 2 171 / fr 2 164 (up to 5 019). Help files `<lang>_help.txt`: stock
en, de; OAE en; GWX en, de, fr (key lists and manual pages with colour tags). The game language
set (`Cfg/Localization.cfg` `[NbLang] Nb=2`) has English and German folders for speech,
lip-sync, single missions, multi missions and the academy (see [../world/missions-and-misc.md](../world/missions-and-misc.md));
the third academy-manual entry (`NavalAcademyManual_fr.log`) exists in GWX.
Interior tooltips (`.cam`) and `Dials.cfg` references use ids from this table.

## Movies (`data/Movies`)
| File | Stock | OAE | GWX | Notes |
|------|------:|----:|----:|-------|
| `BackGrnd/Back1.bik` | 9.6 MB | 22.8 MB | 41.8 MB | looping background video of the main menu (the menu ini has one `Movie` type item and `MovieName=` on the background page) |
| `Intro/Intro.wmv` | 70.7 MB | absent | 68.2 MB | intro movie (768x576 in stock; both GWX movies are 1920x1080) |
| `Intro/Logo.wmv` | 8.2 MB | 8.2 MB | 12.3 MB | logo splash (short) |
| `Missions/` | empty | absent | empty | empty folder (placeholder; no per-mission movies shipped) |

So the start-up sequence is logo, intro, then the menu loops the `.bik`; which one plays when
is inferred from the folder names only. The remaining `.wmv` videos (ten in stock, one per
academy course and language) live under `NavalAcademy/` (see [../world/missions-and-misc.md](../world/missions-and-misc.md)).

## `Menu/cfg/game/conning_barracks_<n>.cfg` (the dockyard's tower and guns)

Read from the files (all three sets identical in keys and places), Likely, 2026-12-14. `<n>` is
the conning tower's `[CONING_TYPE<n>]` index (13 towers). `[CT]`: the tower picture over the
boat of `Page Uboat` (`Pos` x, y-up top, w, h on the 768 canvas; `Mat 0..2` with crops, the
comments name 1 focused and 2 selected), `PozEmblem` (the emblem's place: x, y-up on the
same canvas; tower 0 `509,594` lies on the tower picture `484,637,65,76`, so read as the
emblem's top-left, Likely; the page's `EMblema` item, 0x7000024 at 551,632, 20×20,
`Materials=1` with no picture, takes it, as does `Page barracks`' 0x67000024). `[M01]`, `[A01]`,
`[A02]`, `[S01]`..`[S03]`: the gun positions, each `Nb` entries `k` with `GunIdx<k>` (an
`[AMMO_TYPE]` index), `Pos<k>`, `Materials<k>` = 4 and `Mat<k> 0..3` / `Crop<k> 0..3` (three
states from `damage/Guns.tga` / `Guns2.tga`, negative widths mirrored, and the fourth "for
shadow": a light half-transparent silhouette); empty sections where the tower has no such
position. The XXI's tower (12) leaves `Mat0 0` empty: its 2 cm turrets are part of the tower
picture. `[ID<n>]` (damage compartments of the tower) as in `damage_<type>.cfg`. The page's
gun items are named `M1`, `A01`, `A01_1`, `37`, `37_1`, `37_2` with silhouette items `<name>s`
(no materials of their own; which item is which position is read from the names). Observed
(the 1939 IIA's dockyard): the twin 2 cm right of the tower, where `[A01]` places it.

## Career pages' pictures and the console page

Read 2026-12-14 from every set's `data/Menu/menu_1024_768.ini` and the pictures in
`data/Menu/Data/` (Confirmed for the items and files; the meanings Likely, from the
pictures):
- `Page_patrolHist` (all three sets): the `Patrols` list box, the `Hist` scroll text, the
  page name, `Info`, the back button, `Sel` and the backdrop `patrool hist.tga` only; no
  chart, marker, ribbon or route item, and no such picture among the menu art (the
  `harta01` / `harta02` charts belong to `Page career main`).
- Crew faces: `ofaces/Off0<a><b>` (twelve officer faces, each a 64 × 128 photograph and a
  `_0` seat strip) and `Off_sh` (an empty seat's shadow); no face set for petty officers or
  sailors in any set. Their pictures are figures: `PetSea00` (two 32 × 128 figures: the
  brown jacket and cap, the grey leathers), `PetSea01` (the 16 × 40 figure sheet),
  `PetSea02` / `PetSea03` (single small figures, GWX's layout uses `PetSea03`).
- `Page barracks`, the chosen man's file: `0x2707_0001` (64 × 80, 77 materials, none
  written: filled by the engine, the photograph's size), `0x2750_0001` (`petsea00`, the
  two large figures), `0x2708_0001` (`grade.tga` cells 0..4) and `0x2755_0001` (cells
  3..8), rank boards; `grade.tga` holds nine cells: three light boards, three dark
  gold-edged boards, three chevrons.
- `Page_Awards` (all sets): `M1..M5` one picture each from `insigne.tga` (M1 the U-boat
  war badge, M2 the front clasp, M3 the German Cross, M4 the Iron Cross second class with
  its ribbon, M5 the Iron Cross first class), `M6` five pictures (the Knight's Cross; with
  oak leaves; oak leaves and swords; with diamonds; golden oak leaves): the five grades of
  `Basic.cfg [PLAYER_RENOWN] MedalScore2..6` (file comments knight, oak leaves, swords,
  diamonds, all).
- `Page Console` (`0x21`, all sets alike): a static text over the top half (`TextFlags`
  0x18: wrapped, held to the bottom), a one-line edit box (`TextMaxLen=63`) and the
  backdrop `gui/ConsoleBgnd.tga`; nothing in the data says which commands it takes.

## Open questions
- Which pages show which background at runtime (some backgrounds are referenced only through
  `Mat` entries), and the exact crop-to-sprite order of multi-state images.
- When the original draws a gun position's "for shadow" silhouette (an empty position on
  offer?).
- The OAE `OKA*` and `Angriffscheibe`/`Lagewinkelscheibe` art belongs to a modified TDC/attack
  screen; how these are selected (probably through the mod's own `menu_1024_768.ini`).
