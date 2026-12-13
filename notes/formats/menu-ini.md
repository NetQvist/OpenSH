# menu_1024_768.ini and the menu text files — 2D UI layout and strings

| | |
|-|-|
| **Status** | Likely (structure and coordinates confirmed by statistics; per-key semantics of flags are inferred) |
| **Provenance** | Plain-text files, read directly; statistics over all items of all three data sets; cross-checked with the font files (`off.md`), the texture headers, and the string files. Hypotheses on parent-relative coordinates and crop rectangles verified numerically (below). No manual/screenshot was needed for structure. "Observed" in this note means the owner's screenshots of the original (2026-12-11; `notes/observed/front-end-menus.md`, `hud.md`, `stations.md`), which the renders were checked against. |
| **Files** | `data/Menu/menu_1024_768.ini` (stock 1.1 MB, OAE 1.28 MB, GWX 1.24 MB); `data/Menu/<lang>_menu.txt` (stock en, de; OAE en; GWX en, de, fr); `data/Menu/<lang>_help.txt`; related: `Menu/MouseCurs/Mouse.cfg`, `Menu/cfg/Dials.cfg`. |
| **OpenSH parser** | `opensh-formats::menu` (`MenuLayout::parse`, `StringTable::parse`); tests `real_menu_*` (tests/it/real_menu.rs). Placement and drawing: `opensh-ui` (`documentation/ui.md`). |

The ini file name carries the stock reference resolution (1024x768). It is the only menu
layout file in all three data sets (no other resolution variants exist), and the mods keep
the name, but **OAE and GWX lay their UI out on a 1920x1080 canvas** (see Coordinates). The
user reported the mods' full-HD UI; confirmed from the bytes 2026-12-12.

## File format basics (ini)
- Text, CRLF line endings (52,280 lines stock, all CRLF), Latin-1/cp1252 byte values, begins
  with an empty line. Sections `[Name]`, keys `Key=Value`. Value text after `;` is a comment
  in several places (e.g. `SlidingSpeed=200;pixels per second`, `Type=1030;Static bmp`: the
  number before `;` is the value, the text is a label). In OAE/GWX whole lines are commented
  out with a leading `;`; keys appear in odd spellings (case variants like `IDGroup`/`IdGroup`,
  `MatFLags`, `Tooltip`, a `Type=1030 ` with a trailing space, `Font=;14` meaning "no value"):
  the parser must be tolerant: case-insensitive keys, trim, strip `;` comments.
- Header sections (in order): `[Menu Editor]` (leftovers of the authoring tool: editor window
  positions, `DrawBBox`, a `Bakground color` (sic) 0x406478FF), `[Fonts]`, `[Settings]`,
  `[Main groups and pages]`, then 2,812 item sections (stock; OAE 3,242; GWX 3,296).
- Colours are hex RGBA with alpha in the least significant byte (0xRRGGBBAA), e.g. a default
  of 0xFFFFFFFF, an orange 0xE26522FF, a transparent 0xFFFFFF00. Short values are plain
  numbers, not padded (Likely, 2026-12-12): `0xFF` (stock 103 `Color` + 184 `StatesColors`
  entries) is opaque black, `0xFE` black, `0x64` and `0x8C` black at partial alpha. The
  partial-alpha blacks tint the dimming panels around the periscope optics (items named
  Top/Bottom/Left/Right), `0xFE` the dial needles; both readings make sense only as black.
  `0x255CFF` (progress bars, 13 + 12) is then a dark blue `00 25 5C` at full alpha.

## `[Fonts]`
`Fonts=<n>` then `Font<k>=<path to .tga>`. Stock: `Fonts=18` but only 14 entries; ids 2, 8, 9, 12
are not defined (Fonts= is max id + 1). Path uses forward slashes with a `DATA/` prefix, the
`.tga` of the font image; the `.off` with the same stem holds the glyph table (see `off.md`).
Items refer to the font by integer id via `Font=<k>`. Stock: every `Font=` id used is
declared; ids 6, 7, 11 are declared but never used. OAE adds ids 18, 19 (HullInteg1/2), GWX adds
18..24 (Inconsolata_16, LatMon18, nos_15, F7LatMon18, FPHunt15A, HI01, LatMonHI2): the ids
are not stable across data sets, always resolve through the ini of the data set in use.
Font usage frequency in stock (items): id 5 ×290, 1 ×229, 0 ×220, 14 ×96, 13 ×93, 4 ×44,
3 ×28, 15 ×16, 10 ×3, 16 ×1, 17 ×1.

## `[Settings]`
- `SlidingSpeed=<n>` pixels per second (stock 200; OAE 999999 and GWX 12000, i.e. effectively
  instant page slides in the mods).
- `CmdStatesColors=` four RGBA colours with the comment order: not selectable, selectable,
  selected, highlighted (default item state tints, stock: 0xAAAAAAFF, 0xFFFFFFFF, 0xFFFFFFFF,
  0xFFEEAAFF).

## `[Main groups and pages]`
`GroupsNo=87` (all three sets), then `<n>=<hex id>;<page name>` for n = 1..87: the list of
top-level pages (some also non-pages: "Group", the main background page id F0). The hex id is
the page id used in item ids (see below).

## Item sections `[G<pageHex> I<n>]`
- Section name = hexadecimal page id (2 hex digits, no zero padding rule: G0A, G10, GF0) and a
  running item number starting at 1. Item 1 is the page itself (Type 1027) in 82 of the sections
  (other sections start with a group). In stock 82 pages; the same page ids exist in OAE/GWX.
- 400 stock sections sit under a header whose page number differs from the top byte of their
  ItemID (e.g. one header holds items with ids of pages 0x24..0x27): the header is just file
  organisation; **ItemID and ParentID are authoritative**.
- ItemID (hex, e.g. `0x3F01000C`): bits 31..24 page id, 23..16 group index inside the page,
  15..0 item index; the page itself and groups have lower bytes 0. ParentID is the ItemID of the
  parent (0x0 for pages). Verified: 0 unresolved parents in 2,812 stock items; tree depth up to
  4 below pages (counts by depth 0/1/2/3/4: 87/1613/547/514/51; depth 0 also includes 5 groups
  and the 82 pages).
- `Name=` optional (1,876 of 2,812 stock items); 258 names occur more than once, so names are
  not unique keys.
- `Type=<number>;<label>`: only the number matters. Stock counts: 1026 Menu group 183, 1027
  Menu page 82, 1029 Static text 479, 1030 Static bmp 492, 1031 Stat bmp array 977, 1032
  Button 366, 1033 Check box 58, 1034 Slider 3, 1035 Edit box 18, 1036 Radio 40, 1037 List box
  25, 1038 Movie 1, 1039 Progress bar 43, 1040 Scroll text 20, 1041 Horiz list box 24, 1043
  Anim Scroll 1. (1031 is the commonest: multi-state bitmap items, also used for clickable
  images; 1042 unused.)

### Coordinates
- `Pos=x,y,w,h` (4 numbers; all integers in stock; may be negative). Pages have `Pos=0,0,0,0`.
- **y is up** (Confirmed 2026-12-12): `y` is the item's *top* edge measured upwards, `h`
  extends downwards from it. Evidence: every full-canvas item is `0,768,1024,768` (stock) or
  `0,1080,1920,1080` (mods), never `0,0,...` at the root; the main-menu buttons have falling
  `y` (550, 510, ..., 230) in the observed top-to-bottom order (GO TO GAME, NAVAL ACADEMY,
  ..., EXIT GAME); the version label at `y` 28 sits at the bottom right and the title at
  `y` 755 at the top right (`notes/observed/front-end-menus.md`). A render with this
  reading matches the observed main menu to within a few pixels.
- **Children are relative to the parent's top-left corner**, y up: absolute y-up top =
  parent's absolute y-up top + `y` (negative = further down); x = parent x + `x`. A page is
  `0,0,0,0`, i.e. its "top" is the canvas bottom, so the same rule makes page children
  measured from the bottom of the canvas: top-down screen y = canvas height − absolute y.
  Statistics (all items, `real_menu_coordinates_are_y_up`): stock 2,593 of 2,730 placed
  items inside the canvas with this reading vs 2,270 read y-down; OAE 2,897 vs 2,622; GWX
  2,911 vs 2,496. Items outside are slide-in covers and scrolling lists (e.g. the
  periscope "Cover" group starts at y 1018, above the canvas). (The earlier y-down
  statistics in this note were measuring the wrong reading.)
- Stock max right edge x+w 1115. No anchors, margins or percentages exist: this data is
  pure absolute pixels on the canvas. Our anchor layout (ADR 0008, `documentation/ui.md`)
  maps them; full-screen backgrounds are stretched images, not tiling.
- **Draw order: the first sibling in the file is in front** (Likely, 2026-12-12): groups end
  with their background item (`Bkgr`, `Msg bkgr`, `Bkgr capture`: in stock every group
  item named like that is the last child), and the background page lists its porthole frame
  (with a transparent opening) before the movie that shows through it. Draw siblings in
  reverse file order.
- **Canvas per data set** (all items' `Pos`, parent-relative values counted as stored,
  2026-12-12): full-canvas sizes — stock 58 items 1024x768; OAE 52 items 1920x1080 (6 still
  1024x768), GWX 54 items 1920x1080 (4 still 1024x768). Items with x+w > 1100: stock 1, OAE
  236, GWX 306. So the mods author on a 1920x1080 (16:9) canvas, with some stock-sized
  leftovers from unchanged pages. The canvas must be chosen per data set (or per page), not
  from the file name.
- **Per page in the mods** (2026-12-12; items whose `ItemID` and `Pos` equal stock's counted
  as unchanged; "rebuilt" = under 80 % unchanged). Three kinds:
  - *Rebuilt on the 1920x1080 canvas* — OAE 47 and GWX 52 pages, among them the main and
    career menus, logs, museum, academy, settings and gameplay settings, the periscopes and
    UZO, both maps, the HUD (`Page layout`), torpedo, deck and flak gun, captain's log,
    radio, mission orders, recognition manual and help. The TDC page is rebuilt in GWX
    (0/198 unchanged) but mostly stock in OAE (163/175).
  - *Stock positions plus a new 1920-wide background item* — OAE 18 pages (e.g. barracks,
    career, U-boat and upgrades, binoculars, save game, audio settings, the multiplayer
    pages), GWX 5 (binoculars, upgrades, barracks, career, audio settings).
  - *Unchanged from stock* — OAE 12 pages (console, pause, in-game options, message,
    tooltip, event camera GUI, multiplayer status/chat/login), GWX 8 (console, pause, event
    camera GUI, multiplayer status/chat/login/mission settings).
  How the mods show the last two kinds on a 1920x1080 screen (top-left at pixel scale,
    offset, or scaled) is not in the layout data: needs observation of the original with
    the mod installed (open question below).
- **The event camera page** (`Page event camera`, 0x23; read 2026-12-13) is rebuilt in both
  mods but has no wide item, so the rule below leaves it at 1024x768. Its items fit only
  the 1920x1080 reading: OAE's `Border` (y-up top 883) and `Close` (872) lie above a
  768-high canvas; on 1080 lines they frame the window at canvas 2,197 with the button
  in the frame's top right, GWX's at 9,748 likewise. Both mods' frames are the same
  size (363x363 `EvCamB.tga`, frame crop 340x255 / 356x265 drawn `No stretch`), the
  stock-sized group (228x150) stays as a leftover, and a material-less `Cam Area`
  (180x175) is added. Likely. OpenSH puts the page on the HUD page's canvas.
- OpenSH's per-page canvas rule (a page is 1920x1080 when an item reaches right of x 1180 or
  is wider than 1100, `opensh-ui::tree`) gives: stock 0 of 87 page-list entries wide; OAE 63
  wide, 24 at 1024x768; GWX 59 wide, 28 at 1024x768 (the 1024 counts include the five
  icon groups and small pop-up pages). The y extent is no evidence: stock slide-in covers
  start above the canvas.

### Textures
- `Materials=<n>` then `Mat <i>=<path>` for i = 0..n-1 and optional `Crop <i>=u,v,w,h`
  (`Crop` appears 5,890 times). 7,407 `Mat` entries in stock, all resolve (case-insensitively,
  backslashes or slashes, relative to the data root's parent: paths start with `data/` or
  `DATA\`) to a .tga (7,406) or a .bik video (1) found in the data set; 0 missing.
  (For ~361 items `Materials` differs from the number of `Mat` keys: unlisted slots are
  empty/unused. Likely.)
- Referenced texture headers (stock): 7,043 are 32-bit uncompressed TGA, 358 24-bit, 4 RLE
  32-bit, 1 16-bit, 1 other; 7,374 of 7,407 have power-of-two sizes in both axes.
- `Crop` is a rectangle in normalised texture coordinates (u, v, w, h as fractions of
  the texture size, e.g. 0.171875 = 44/256). Of 5,890 crops, 5,438 multiply out to integer
  pixel rectangles (<0.01 px error) on the real texture and 3,212 match the item's `Pos` w,h
  exactly (so a Crop typically selects one sprite cell of a sheet, drawn 1:1). Origin
  top-left of the displayed image (Likely): of the crops whose two readings differ and stay
  inside the image, stock 80 hit ink only in the top-down reading and 31 only bottom-up
  (`real_menu_crop_orientation`), and the top-down reading renders the expected sprites
  (station icons, officer portraits, dial faces).
- With `Display=0` the crop's w, h are mostly the placeholder `1.0, 1.0` (e.g. station
  icons `0.0078125, 0.841797, 1.0, 1.0` on a 64x512 sheet, a 40x41 item): only u, v count,
  and the texture is drawn **1:1 from (u, v) for the item's size** (Likely; renders the
  right icon cell for all station and order buttons).
- **Negative crop sizes mirror** (Likely): `w` or `h` of -1.0 (and other negatives, e.g.
  -0.34375 on needles) occur on corner pieces of the optics surrounds, e.g. BottomLeft and
  BottomRight share one image with opposite signs. A crop from u 0 with width -1 (the
  weapons page's bow-facing torpedo slots, `0, v, -1, h` on `tmstor00.tga`) is read as the
  whole row mirrored (the span wraps to the far edge); drawn so, the bow slots show their
  torpedoes pointing at the bow, as observed.
- `Display=<n>;<label>`: scaling mode of the bitmap: 0 No stretch, 1 Centered, 2 Linear,
  3 Middle, 4 All directions, 5 Linear&rotation (stock counts 903/8/899/61/137/59 in the
  layout; per drawn bitmap item 754/8/795/47/137/59, `real_ui_display_survey`). 0 is 1:1
  from the crop origin (above), 2 a plain stretch of the crop to the rect. From the sizes
  of source and rect (all Likely; rendering them so gives the observed screens):
  - **1 Centered**: the source (mostly smaller than the rect) is drawn 1:1, centred in the
    rect (e.g. the single-mission Start button).
  - **3 Middle**: three-slice along the long axis: both end halves 1:1, the middle texel
    stretched (32x32 `back` on a 359x32 bar, the 32x16 slider track on 300x16, the
    selector pills of horizontal list boxes).
  - **4 All directions**: nine-slice: four corners 1:1, edges and centre stretched; 132 of
    the 137 sources are smaller than the rect (4x4 orange selection frame, 8x8 tooltip
    border, list and scroll-text backs, message-box paper).
  - **5 Linear&rotation**: stretched like 2 and turned about the rect centre by a runtime
    angle: needles of gauges and chronometers, the volume knobs (57x57 crops); the angle
    comes from `cfg/Dials.cfg` (below) or the screen.
- **Crops of several whole images** (Likely, 2026-12-12): `Crop i=0,0,4,4` (stock 69,
  OAE 66, GWX 61) and `0,0,8,8` (16, 16, 8) select n×n copies of the image from the
  origin, i.e. the texture repeats. Every one is on a one-colour swatch of 2×2 to 8×8
  texels: `bkgr.tga` (4×4 black at alpha 0x80), `bb00.tga` (2×2 black, 0x7F), `bgr00.tga`
  (2×2 white, 24-bit), GWX `bg-d.tga` (8×8 black, 0xCC): the message boxes' dark panels,
  the contact dialog's box and answer bars, notepad backs. Read so (OpenSH stretches the
  swatch over the rect, the same as repeating it); cut at the image edge instead, the
  contact dialog's panel showed as a small square in its top-left corner. GWX also has
  three odd crops with a size above 1 off the origin (`29,0,…`, `15.25,8.5,…`,
  `0.63,0.21,10.1,0.2`): Unknown, not treated as repeats.
- `MatFlags` (0x1 ×1449, 0x9, 0x21, 0x29, 0x64, ...) and `TexFmt` (0x9 ×1117, 0x5 ×599, 0xB, 0x29,
  0x2, ...) are bit-flag/format codes (probably texture load options: mipmaps, colour key,
  format). Unknown.
- `Color=0xRRGGBBAA` tint of the item (default 0xFFFFFFFF); `MatColor` once.
- `StatesColors=` always four comma-separated RGBA colours (1,531 items), one per interaction
  state in the order of `CmdStatesColors` (not selectable, selectable, selected,
  highlighted; Likely). Buttons typically use a grey 0x8B8989FF, a pale 0xEBCF99FF, and an
  orange 0xDD5800FF for selected and highlighted (matches the observed cream menu entries
  turning orange on hover). They colour the **text**: 184 icon buttons (stations, officer
  portraits, orders) have `0xB0B0B0FF, 0xFF, ...`, i.e. black when selectable, yet show
  in colour on screen (observed HUD), so bitmaps are not tinted by them (Likely).
- Buttons with four material slots show one per state in the same order (slot 1 =
  selectable; the officer buttons' slot 0 is a different sheet; Likely).

### Text
- `Text=<id>` is an integer string id into `<lang>_menu.txt` (771 stock items; 641 distinct
  ids referenced from the ini via Text/ToolTipText/TextID<n>; 640 resolve in stock en, 1 id
  (2560) is missing). No inline text strings occur (0 non-numeric `Text=` in stock).
- `ToolTipText=<id>` (393 items) tooltip string id; `ToolTipBox=<ItemID>, <ItemID>` links an
  item to the item that displays its tooltip (50 items). `TextID0`, `TextID1`.. (68 items,
  list boxes) one string id per row.
- `Font=<k>` font id (see `[Fonts]`), `TextFlags=` bit field (0x0 ×333, 0x4, 0x5, 0x6, 0x15,
  0x10, 0x2, ...), `TextPosFlags=` (0x0/0x1/0x2, 95 items), `TextOffsetY=`, `TextMaxLen=`
  (edit boxes). Reading used by OpenSH (`real_ui_text_survey`):
  - bit 0 centre, bit 1 right, bit 2 vertically centred (Likely, matches the observed main
    menu: entries 0x4 = left + middle, the title 0x2 = right, version label 0x6).
  - 0x8 bottom aligned (Likely: tab labels sitting under their icons).
  - 0x10 word wrap (Likely: the 433x516 briefing text, scroll texts, the message-box text
    0x15; long strings fit only when wrapped).
  - 0x20 Unknown. On the main menu it marks the zero-width static text at x 1024 in
    `Page fore` whose string is the motto shown in the observed bottom banner, moving right
    to left: OpenSH treats 0x20 there as a ticker (ours). That page (`fore`) keeps the
    1024x768 canvas in the mod sets whose `main` is 1920x1080; the line's y and the x 1024
    fit the paper strip at the bottom-left of their backgrounds only when the page sits in
    the bottom-left corner at the same scale (Likely). Also on the Transfer page's
    check boxes, where it has no visible meaning yet.
- Trailing blanks in strings are significant: the title "MAIN MENU" has two, and the
  observed title ends about two glyphs short of its right-aligned box.
- `CharText=` one character (progress bar glyph), `Text` strings may use the formats described
  below.

### Interaction/state keys
`Drag`, `BmpState` (0 or 1), `NeedFocus`, `SelOne` (true/false), `IdGroup` (radio/array
exclusive group id), `CheckBoxWidth`; lists: `MaxNumItems`, `VisibleItems`, `NumItems`,
`AllocationType` (0/1/2), `AllocationParameter`; progress bar: `RGB=` two colours, `Horizontal`,
`Dir`; sliders: `SliderValue`, `SliderNumSteps`, `Vertical`; groups: `HorizSlide`/`VertSlide`
(slide-out panels, below); pages:
`LoadingMode` (1/2/3: 50/29/3 pages, probably how the page is loaded/streamed), `Warnings`,
`File=` (a page may point to another ini that is **absent** from every data set: 5 stock
references to a UBoats menu ini). `MovieName=` a .bik video for the background page.
Semantics Unknown beyond names.

## `<lang>_menu.txt` (strings)
- Text, CRLF, cp1252 bytes (e.g. bytes 0x91/0x92 curly quotes), one `[STRINGS]` section
  header, then a key (a 10-letter key, value 5000 stock/OAE, 5020 GWX = max id + 1), `;`
  comment lines (35 stock), then `<id>=<text>` lines. 2,001 entries in stock en (ids 0..4975,
  unique, sparse; not sorted), de equally 2,001; OAE en 2,138 (max 4999); GWX en 2,172 / de
  2,170 / fr 2,164 (max 5019). Text may be empty (3 empty), have trailing blanks (88).
- Inline markup: `|` breaks lines (609 values; `||` 135 times = blank line). In stock en no
  value has a code after `|`: every `|` + capital letter is the start of a word on the
  next line (`FORE|TUBES`, `RENOWN|VALUE`), so `|` is only a line break (Likely; the
  earlier "colour code" guess is withdrawn). Placeholders in stock en are C printf
  conversions: `%s` 143, `%d` 83, `%02d` 22, `%.0f` 11, `%03.0f` 10, `%.02f` 6, `%03d` 6,
  `%2d` 6, `%02.0f` 5, `%04d` 4, `%c` 3, `%3d` 2, `%.1f` 2, `%%` (e.g. "Realism %d%%"),
  plus 7 odd `%, s` and 2 lone `%` (typos; printed as is). Tabs in de.
- `en_help.txt` (117 lines, small): a short list of key/command descriptions in a
  `<key><TAB><description>` form with `#` heading lines and some backtick-delimited tokens
  (text, not layout).
- `credits.crd`: 5,073 bytes, apparently not text (obfuscated/binary); same size in all
  three sets and `_ge`/`_fr` variants. Unknown; not parsed.
- Related small text configs: `MouseCurs/Mouse.cfg` (`[Mouse]`, `Cursors=n`, `[Cursor k]` with
  `Name=<tga stem>`, `XO`, `YO` hotspot offsets; 16 cursors) and `cfg/Dials.cfg`
  (`[DIALS]`, `DialsNo=44`, `[Dial<k>]` instrument definitions: `Type`, `Cmd`, ids, ranges).

## Widgets at runtime (from the bytes and the observed screens)
- **Check boxes** (`1033`): 8 material slots = interaction state × 2 + checked (slots 0/1
  disabled, 2/3 normal, 4/5 selected, 6/7 highlighted; file names end `0..3` / `1d,2d,1,2,1o,2o`;
  Likely). `CheckBoxWidth` (stock 0 ×66, 32 ×27, a few 1/24/40/46) is the box size, drawn
  square at the left, label to its right (`TextPosFlags=2`; 1 probably box right,
  Unknown); `TextOffsetY` lowers top-aligned labels.
- **List boxes** (`1037`): 12 slots; 8..11 are the scroll arrows (8 up, 10 down, 9/11
  probably pressed); `VisibleItems` rows of equal height over the rect; arrows at the
  right edge top and bottom (matches the observed lists). Row text colours from
  `StatesColors`: slot 1 normal, 2 selected (orange), 3 hover. Rows come from the game
  (missions, boats) or `TextID<n>`.
- **Horizontal list boxes** (`1041`, the language selectors): slots 4..7 the pill
  back (`Display=3`), 8/9 left arrow, 10/11 right arrow; the value shows centred; arrows
  step the value.
- **Sliders** (`1034`): slots 0..3 the track (`Display=3`), 4..7 the thumb (16x16);
  `SliderValue`, `SliderNumSteps` (value snaps to steps), `Vertical`. On the video page two
  separate buttons with ball images sit at the track ends; OpenSH steps the value with them
  (ours; Unknown).
- **Edit boxes** (`1035`): `TextMaxLen` characters.
- **Dials** (`cfg/Dials.cfg`, `[DIALS] DialsNo=44`, `[Dial<k>]`): `Name`, `Type`, `Cmd`
  (command id), `Dial` (group item id), `CrtVal` (needle item: the current value), `NewVal`
  (second needle: the ordered value), `DialVal` (angles in degrees, pairs with) `RealVal`
  (value range), `Circular` (43 of 44), `CmdOnDrag`, `RelativeDrag`, `Logarithmic` (1
  dial), `Dynamic`, `SndStep`, `SndList`. Value → angle linear between the two pairs
  (Likely; log mapping of the one logarithmic dial Unknown).
- **Message box**: root group `Page message` (`0x10000000`; stock at 320,300, centred on
  the 1024x768 canvas), title `0x10000001` (TextFlags 0x15), text item id `0x64`, four
  buttons `0x7..0xA` left to right on a nine-sliced paper (`CBS03`). The mods place only
  buttons `0x7` and `0x8`. Strings: 10 Yes, 11 No, 12 OK, 59/2375 "Are you sure?", 1960
  "Quit game?". Tooltip group `0x11000000` (`Tip text`, `Tip box` with a nine-sliced border).
- **Modal groups**: full-canvas groups inside a page are pop-ups (they hold a click-capture
  layer); hidden until opened.

## In-game HUD and station pages (from the bytes, checked against renders and observations)
- **Officer menus** (`Page layout`): an officer button `&>X` opens order group `X`; `&X`
  is an order, `&>Page X` / `&WA>Page X` open pages. Entries with `Color` alpha 0
  (`FFFFFF00`) are unused and not shown (e.g. `Speed dials`, `Direction dials`, `Depth
  dials`, `&>CE Dive modes`, `RO Request`, `RO Radio`, `WA Torpedo attack`, `WA Reports`).
  With them hidden the counts match the observed menus (chief engineer 5 categories; rows
  of 6/5/2/3 orders; navigator 4, weapons 4, sonar 3, radio 3 categories). Likely.
- **Tooltips**: `ToolTipText` (string id) with `ToolTipBox` (the id of the text item that
  shows it, e.g. the strip above the officers). Likely (observed caption position).
- **Selection / Highlight**: two frame items in the HUD, gold `D2AA00` = selected officer,
  orange `D26400` = hovered button; drawn over the target button. Likely.
- **Dial types** (`Dials.cfg` `Type`): 0 depth, 1 speed, 4 throttle, 5 rudder, 12 compass,
  13/14/40/41 chronometer hands, 15–33 TDC settings, 34 fuel, 35 compressed air, 36
  battery, 39 CO2, 42 notepad angle on bow. The mods keep the codes and add dials (OAE 140,
  GWX 152 in all), so binding by type works across sets. Likely.
- **Throttle** (`DialVal=45,-15`, `RealVal=0,10`): the end angle below the start means a
  clockwise sweep through 0 (300°). The face's ten 30° segments have their dividers at
  45° + 30° k (measured on the rendered face): the needle at value `i + 0.5` sits in
  segment `i`; 0..4 astern (red, right), 4..5 stop (bottom), 5..10 ahead (left, flank at
  the top left). Likely.
- **Speed** `RealVal=0,10.3` is m/s: the face reads 0–20 knots over the same sweep. Likely.
- **Rudder** `RealVal=35,-35`: positive values are port (needle left of 0, `Bb` side).
- **`Circular=No`** (fuel): a linear marker; `DialVal` is the marker's travel in canvas px
  (bottom edge below the group top). Likely.
- **`NoStretch` crops past the texture edge wrap**: the gauges pop-up (`Bkgr` of `FBAC
  levels`) starts at u 0.789 of a 512-wide sheet and is 512 px wide; wrapped it shows the
  fuel column followed by battery, compressed-air and CO2 gauges, as in the original. Likely.
- **Periscope water level** (`Water level` group): the item name `Gradation (4,33)(10,228)
  (20,412)` is a calibration, (depth m, px above the group bottom); the yellow `Sub level`
  column is the keel depth and `Periscope level` the red marker; the `Glass` item (467x22)
  needs a 90° turn to cover the vertical scale (centres agree). Likely.
- **Stealth meter**: stock levels are named by minutes to detection (`3 min - highest` ..
  `1000 min - lowest`) plus `Contour`; OAE renames them `Fog_*` (a weather display there).
- **Optics openings**: stock periscopes have surround pieces (`Black` day, `RedLight`
  night; `Left/Right/Top/Bottom` plus corners) around a 590x590 opening at canvas (68,48)
  (centre 0.355, 0.445 of the screen as observed); UZO `Filter` with `Background left/…`;
  binocular `Viewport`. OAE and GWX keep those groups off-canvas or empty and draw the frame
  as one full-screen `Background` with a transparent lens; OAE also adds a `Reticule`.
- **Slide-out panels** (`HorizSlide`/`VertSlide` on a Group, canvas px; 2026-12-12). Key
  census of all three sets: besides the interaction keys above, no visibility or toggle key
  exists, so these two keys are the only layout-side way panels hide. Evidence: stock
  `Group shortcuts` (the stations column) `HorizSlide=-30` and the navigation/attack map
  `Buttons` strips `VertSlide=30` are exactly the pieces observed collapsed to a sliver and
  expanding on hover (`notes/observed/hud.md`, `stations.md`); `[Settings] SlidingSpeed`
  (stock 200 px/s, OAE 999999, GWX 12000) is their speed. The amount is about the group's
  size and pushes it off its nearest canvas edge (top-down shift = `(HorizSlide,
  -VertSlide)`): a sliver or nothing remains. Mod panels using it: OAE `Group feedback`
  0x3F010020 (big compass, 601x601, `VertSlide=601`; a second group of that name, the
  quick controls, follows it), the six-dial compass group 0x3F0C0000 (`VertSlide=601`),
  `FBAC levels slideout` (`HorizSlide=-512`), `Lagewinkelscheibe` (AOB disc in the
  navigator's orders, `HorizSlide=600`), `Angriffscheibe` (attack disc in the weapons
  officer's orders, `VertSlide=720`), `Rudder` and `Depth 260` (`VertSlide=-344`), the
  periscope pages' `Bearing` group inside `TorpedoesAttPer` (`VertSlide=960`),
  `Group shortcuts` (`HorizSlide=-54`); GWX `DOpticsTDC`/`NOpticsTDC` on UZO, night and
  attack periscope (785,0 1144x274, `VertSlide=222`), the TDC page's `TDC` group
  (`HorizSlide=1095`), `Angriffscheibe` (`VertSlide=744`), `Group shortcuts`
  (`HorizSlide=-24`). Reading: collapsed by default, open while the pointer is over the
  sliver or the open panel. Confirmed for the stock pieces (observed), Likely for the mods'
  panels (same keys; with it the stock buttons are uncovered on all three sets). OAE's
  navigation map `… Handle menu` BitmapArrays with child templates are draggable pull-outs,
  not slides (Unknown, not bound).
- **GWX big compass overlays**: GWX nests `Group feedback` (1150,230 640x640) and `Large
  Compass` inside the bottom strip's `Group feedback`, far above the strip, without slide
  keys; read as overlays the strip opens on demand and hidden by default (Likely).
- **GWX HUD strip pictures** (2026-12-12): two check boxes in `Group messages` carry the
  strip's art: `Dials switch` (910x198, `CheckBoxWidth=910`, i.e. the box is the whole item)
  with `gwx_dials_0`/`_1` (dark and lit faces of telegraph, rudder with `Hauptruder`, compass
  ring and depth gauge, plus two small buttons; the dark one has a translucent band, alpha
  105), and `Icons switch` (942x130) with `gwx_icons_0`/`_1` (the log's icon plate). Slots
  `0,0,1,0 | 1,0,1,1` by (state, checked); slot 2 (normal, unchecked) is the lit picture,
  as in the owner's side-by-side screenshot with GWX (2026-12-12). The dial groups
  (`Throttle`, `Rudder`, `Heading`, `Depth 25/200`, in `Group feedback`, which comes first
  in the file and so lies in front) draw their scale overlays (`*_m`, `*_s`) and needles
  over that picture; `Rudder` has no face of its own. Tooltip string 5008. Confidence:
  Likely. The strip's other backings `Bkgr block 1–4` use `BarBkgrTransp.tga` (4x4, 32-bit,
  descriptor without alpha bits, every texel 0,0,0,0): transparent (observed: no box);
  the 50 % dark panels are `bkgr.tga` (`Bkgr msgs`, `Bkgr dials`, `Bar dials`).
- **32-bit TGAs without alpha bits** (census of all three sets, 2026-12-12): stock 2 (both
  graded alpha), OAE 30 (13 all 255, 1 all 0, 16 graded), GWX 10 (2 all 255, 1 all 0, 7
  graded). The interface decodes their fourth byte as alpha (`assets::decode_tga`); the
  all-zero ones are the transparent dial-bar backings above. Likely.
- **Anchoring at very wide aspects** (the owner's side-by-side screenshot with GWX,
  2026-12-12, about 2576 px wide, measured): the bottom strip pieces (`Group messages`
  394–1205, `Group feedback` 1154–1867) and the `Title` sit at the centred canvas's offset
  (about 330 px); `Group shortcuts` (x −1) at the left edge; the chart tabs (`Charts`
  1860–1921, nested in `Group messages`) and the chronometer `Dial` (1890–2207) at the
  right edge, the sheets running off-screen so only their labelled left strips show. Read
  as: pieces reaching a canvas edge stick to it, the rest move with the centred canvas.
- **GWX renames** the observation periscope page `Page night periscope` (same page id
  0x2B) and its night lighting group `DimmedLight` (stock `RedLight`); the frame art is
  `Background` with a transparent lens as in OAE.
- **Target markers**: `SeaTarget` / `AirTarget` StaticBitmaps (the two halves of
  `target.tga`, 16x16) on the optics pages are target designation marks the engine
  positions; the layout parks them inside the view (stock binoculars 103,335), where they
  showed as a stray gun icon. Hidden until a target is designated (Likely).
- **Notepad sheets** (optics `Solution`): `SolParams` rows plus transparent Buttons `Ship`,
  `Range`, `Angle on bow`, `Speed`, `Expert targeting` over them; sheet groups `Range`
  (`Ship val`, `Mast val`, `Angle val`, `Range val`, `Get angle` = the stadimeter button, 2
  states), `Angle on bow` (`AOB dial`, `AOB crt val` needle with `Display=5`, `Angle on bow
  val`), `Speed` (`Ship val`, `Time val`, `Speed val`, `Range1..3 val`, `Start chrono`),
  `Accept/Reject`. Reading: a row button opens its sheet over `SolParams`, accept/reject
  close it (Likely). Labels: strings 2001–2009.
- **Progress bars**: `RGB=fill, background` (`0xRRGGBBAA`), `Horizontal`, `Dir`; the crew
  page's efficiency bars use `0x38B173FF, 0x223E2FFF`. Drawn as a background rectangle
  with the fill fraction from the runtime value.
- **Captain's log** (`Page captain log`): one large StaticText (the log), buttons by
  string 4020–4023 (First/Previous/Next/Last), 4025 (Add Log Entry) opening
  `AddLogEntryGrp` (EditBox `LogText`, `TextMaxLen=1014`, `Ok`, `Cancel`). **Radio
  messages**: two ListBoxes (`VisibleItems=7`), an overlapping StaticText (message view),
  buttons 4030/4031 (send status/contact report) and `BackB` (GWX `BackB back to
  messages`). **Recognition manual**: groups `Cover`, `Unit`, `Unit info`, `Browsing`,
  `Critical zones`, item `Profile` (the silhouette), `Name`, value texts with labels
  2016–2022, `Selected` check, `Prev unit`/`Next unit`. Likely (names and observed pages).
- **Crew page** (`Page barracks`, 0x67): one flat page for the barracks in base and the
  crew screen at sea. Per compartment a CheckBox (strings 245–256) with a 22x22 icon at the
  same left x, a ProgressBar under it, a box frame (`BB00`), a 32x40 leader slot, and
  `petsea01` figure BitmapArrays (16x40 cells, the looks) laid out in the box (the largest
  arrangement, see `notes/content/rules-crew.md`); `crew_sign` place markers and `QSmall`
  badges at the places, `comp-2`/`Snorkel` compartment overlays on the cutaways, the
  cutaway BitmapArray (`Typ2/Typ7/Typ9/Typ21` states), `Info` (date, boat) and an unnamed
  text under it (hull integrity, string 589). Base-only: the Enlist/Dismiss/Awards
  buttons, the Radio rows, crewman detail texts, the title (string 18). Which items the
  at-sea screen shows is our reading of the observation (`notes/observed/stations.md`),
  Likely.
- **Text of faded items** (Likely, 2026-12-12): a Button or Scroll text with its own
  `StatesColors` and a `Color` alpha below 0xFF draws its text with the state colour's
  alpha (`Color` fades the bitmap only). Stock items so: the contact dialog's three answer
  lines (`0xFFFFFF32`) and its title (`0xFFFFFF00` scroll text), the HUD's time buttons
  `Plus`, `Minus`, `Pause` (`0xFFFFFF32`; observed legible "+", "−", "P"), the help page's
  and the in-game options' text buttons (`0xFFFFFF00`), the notepad labels below; the
  officer-menu entries with alpha 0 are hidden by the HUD anyway.
- **Contact dialog** (`Page layout` group `Group automatic target spotting`): see
  `documentation/ui.md`, "Contact dialog"; no frame, and its full-screen `Bkgr capture`
  is transparent in all three sets (no dimming).
- **In-game options** (`Page Ingame Options`, 0x3D): `Dialog Box` with `Game options`
  (title 3032, button `Reset default` = string 3034 "Reset default action"),
  `Multiplayer options` (title 3033, check boxes 3030/3031), `Btn Ok` (12), `Btn Cancel`
  (88). Unchanged in OAE; GWX makes the dialog smaller; the mods keep the string ids.
- **Notepad labels**: the optics' `SolParams` rows `Ship`, `Range`, `Angle on bow`,
  `Speed` are Buttons with `Display=0`, a fully transparent `Color` and their own
  `StatesColors` (`0x111111FF`): the labels are drawn in the state colour alone (dark, as
  observed); their `… val` texts hold the values. The tick of the `Accept/Reject` group
  is the card's accept. No realism switch near it in the data.
- **Weapons page** (`Page torpedo`, G40): `AutoLoading` CheckBox (string 29); groups
  `ForeTorpedo` (bow tubes `Torpedo4_1..6`, bow reserve `Torpedo6_1..17` in three columns
  from the right, a `BackTorpedo…` plate under each slot, tube plates `0x6F8E8E`, reserve
  plates `0x585858`, lamps `Tube I..VI` on `coning.tga` in three cells grey/red/green,
  labels 618/620/621), `AftTorpedo` (`Torpedo3`, `Torpedo3_1` stern tubes, `Torpedo5`,
  `Torpedo5_1` stern reserve, lamps `Tube I..II`, label 617), `ExternTorpedo`
  (`Torpedo1`, `Torpedo1_1..3` stern-side containers, `Torpedo2`, `Torpedo2_1..7`
  bow-side containers), `TorpedoRooms` (labels 619, 616), `Description` (`TorpDesc`
  ScrollText, `TorpedoPict` 14-cell picture, `TorpedoBack`), `Submarine` (BitmapArray,
  cells by boat type), `Go`, the drag helpers `Sel`, `Sel1`, `Shadow` and the gun markers
  `S01..S03`, `A01`, `A02`, `M01`, `CT`. Slot pictures are 14-cell BitmapArrays on
  `tmstor00.tga`; cell n is torpedo type n (`[TORPEDO_TYPEn]`; type 0 silver, type 2
  yellow, matching the observed G7a and G7e). The card text is menu string 622 + the type,
  `|` separating its lines (name, propulsion, speeds, ranges, guidance, notes). All Likely
  (names, strings and the observed screen).
- **Deck gun page** `Range` item: a BitmapArray at the page's left edge (94,512, 64×256)
  with a 4×4 corner of `bkgr.tga` and tooltip string 2216 (Range); no scale is drawn in
  `deckgun.tga` and no dial entry names it. OpenSH draws its own range scale there.
- **Station title strings**: 3700–3727 (3D stations), 3740–3745 (map, attack map,
  crew/damage, orders, captain's log, radio messages). Readout strings: 2700 `Kts`, 2704
  `Port`, 2705 `Stb`, 2027 `m`, 2702 `x`, 955 `0;min`.

## Stock vs OAE vs GWX
- Same header layout and 87 page entries in all three. Items: 2,812 / 3,242 / 3,296.
  Additional fonts in the mods (above). Mods comment out keys with `;`, mistype key names and
  leave 93 (GWX) or 8 (OAE) items without `Pos` (inherit/ignore: tolerate).
- GWX adds `de`, `fr` menus and three credits variants; OAE only `en`. String count and max id
  grow (5000 -> 5020).
- OAE sets SlidingSpeed to 999999, GWX 12000.
- String 13 of `en_menu.txt` (the main menu's motto line): stock and GWX a quotation; OAE
  its pack name with a version number (`1.5`) instead (Confirmed, read 2026-12-12).
- OpenSH tells the sets apart by `SlidingSpeed` (200 / 999999 / 12000) and confirms with
  `data/Cfg/Main.cfg` (packs only); the OAE version comes from string 13
  (`opensh_app::profile`, ADR 0019).

## Implications for OpenSH layout (ADR 0008)
Data is absolute pixels on a fixed canvas (stock 1024x768; OAE/GWX 1920x1080, see
Coordinates), y-up, parent-relative, no anchors. The anchor layer OpenSH derives from it
(screen pages centred, HUD pieces anchored by position) is described in
`documentation/ui.md`. Fonts are bitmap atlases sampled with alpha, drawn with filtered
resampling.

## Open questions
- Page `Pos=0,0,0,0` meaning (full screen assumed) and `LoadingMode`.
- How OAE/GWX display the pages that keep stock 1024x768 positions (tabulated under
  Coordinates): at pixel scale in a corner, centred, or scaled to the 1920x1080 canvas.
  Not in the data; the user doesn't know either (2026-12-12). Answer by observation of a
  mod install (own or approved video), e.g. the pause menu or in-game options.
- Bit meanings of `TextFlags` 0x20, `TextPosFlags` 1, `MatFlags`, `TexFmt`, `BmpState`.
- Clipping of children outside their group.
- Why the stock main-menu frame (`mask512`, `0,768,1024,768`) draws its top bar about 6
  canvas px lower than observed (texture content, or a different vertical mapping).
- Mapping of the logarithmic dial; what the slider end buttons do; list rows observed in
  cream on some lists vs black on paper.
- `.crd` format; ids that are referenced but missing (2560).
