# menu_1024_768.ini and the menu text files — 2D UI layout and strings

| | |
|-|-|
| **Status** | Likely (structure and coordinates confirmed by statistics; per-key semantics of flags are inferred) |
| **Provenance** | Plain-text files, read directly; statistics over all items of all three data sets; cross-checked with the font files (`off.md`), the texture headers, and the string files. Hypotheses on parent-relative coordinates and crop rectangles verified numerically (below). No manual/screenshot was needed for structure. |
| **Files** | `data/Menu/menu_1024_768.ini` (stock 1.1 MB, OAE 1.28 MB, GWX 1.24 MB); `data/Menu/<lang>_menu.txt` (stock en, de; OAE en; GWX en, de, fr); `data/Menu/<lang>_help.txt`; related: `Menu/MouseCurs/Mouse.cfg`, `Menu/cfg/Dials.cfg`. |
| **OpenSH parser** | not yet |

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
  of 0xFFFFFFFF, an orange 0xE26522FF, a transparent 0xFFFFFF00. Some are written without
  alpha (`0x255CFF`, `0xFF`): treat as 0x00RRGGBB with full alpha (Unknown; very rare).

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
- `Pos=x,y,w,h` (4 numbers; all integers in stock; may be negative). Pages have `Pos=0,0,0,0`
  (meaning full screen; Likely). Absolute screen coordinates are in the 1024x768 reference
  canvas.
- **Children are placed relative to the parent's top-left**: of 1,128 children of groups,
  939 lie inside the canvas when interpreted parent-relative, only 144 when interpreted as
  absolute (Confirmed statistically; negative child coordinates occur inside groups).
- Items directly under a page: 1,271 of ~1,600 fully inside 1024x768; ~211 exceed y+h > 768,
  51 start at negative x and y (e.g. items meant to slide or be clipped); 9 extend beyond x
  1024. Max extents seen: x+w 1115, y+h 1903 (scrolling/animated lists). So the layout is
  authored on a 4:3 canvas with elements allowed outside it. No anchors, margins or
  percentages exist: this data is pure absolute pixels on 1024x768. Our anchor layout
  (ADR 0008) must map these; full-screen backgrounds are stretched images, not tiling.
- 3 stock items use exactly `0,0,1024,768`.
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
  exactly (so a Crop typically selects one sprite cell of a sheet, drawn 1:1). Origin top-left
  presumed (Likely; not tested against image content).
- `Display=<n>;<label>`: scaling mode of the bitmap: 0 No stretch, 1 Centered, 2 Linear,
  3 Middle, 4 All directions, 5 Linear&rotation (stock counts 903/8/899/61/137/59). Likely
  meanings: 0 draw at native size (1:1), 2 plain stretch to the rect, 4 probably a nine-slice
  (stretch in all directions with fixed corners). The exact behaviour is open.
- `MatFlags` (0x1 ×1449, 0x9, 0x21, 0x29, 0x64, ...) and `TexFmt` (0x9 ×1117, 0x5 ×599, 0xB, 0x29,
  0x2, ...) are bit-flag/format codes (probably texture load options: mipmaps, colour key,
  format). Unknown.
- `Color=0xRRGGBBAA` tint of the item (default 0xFFFFFFFF); `MatColor` once.
- `StatesColors=` always four comma-separated RGBA colours (1,531 items), one per interaction
  state in the order of `CmdStatesColors` (not selectable, selectable, selected,
  highlighted; Likely). Buttons typically use a grey 0x8B8989FF, a pale 0xEBCF99FF, and an
  orange 0xDD5800FF for selected and highlighted.

### Text
- `Text=<id>` is an integer string id into `<lang>_menu.txt` (771 stock items; 641 distinct
  ids referenced from the ini via Text/ToolTipText/TextID<n>; 640 resolve in stock en, 1 id
  (2560) is missing). No inline text strings occur (0 non-numeric `Text=` in stock).
- `ToolTipText=<id>` (393 items) tooltip string id; `ToolTipBox=<ItemID>, <ItemID>` links an
  item to the item that displays its tooltip (50 items). `TextID0`, `TextID1`.. (68 items,
  list boxes) one string id per row.
- `Font=<k>` font id (see `[Fonts]`), `TextFlags=` bit field (0x0 ×333, 0x4, 0x5, 0x6, 0x15,
  0x10, 0x2, ...), `TextPosFlags=` (0x0/0x1/0x2, 95 items), `TextOffsetY=`, `TextMaxLen=`
  (edit boxes). The bits most likely encode alignment (low bits 0..2 look like
  left/centre/right and vertical alignment: 0x4/0x5/0x6 are the commonest on Static text,
  0x0 on Buttons) plus wrap/clip/shadow in higher bits; not decoded (Unknown). Test against
  screenshots.
- `CharText=` one character (progress bar glyph), `Text` strings may use the formats described
  below.

### Interaction/state keys
`Drag`, `BmpState` (0 or 1), `NeedFocus`, `SelOne` (true/false), `IdGroup` (radio/array
exclusive group id), `CheckBoxWidth`; lists: `MaxNumItems`, `VisibleItems`, `NumItems`,
`AllocationType` (0/1/2), `AllocationParameter`; progress bar: `RGB=` two colours, `Horizontal`,
`Dir`; sliders: `SliderValue`, `SliderNumSteps`, `HorizSlide`/`VertSlide`/`Vertical`; pages:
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
- Inline markup: `|` separates lines/parts (609 values; `||` 135 times), `|R`/`|S`/`|D`/...
  (a vertical bar followed by a capital letter: probably a colour/style code), printf-style
  placeholders `%s` (143), `%d` (83), `%02d`, `%.0f`, `%03.0f`, `%.02f` etc.; tabs in de. Not
  decoded further.
- `en_help.txt` (117 lines, small): a short list of key/command descriptions in a
  `<key><TAB><description>` form with `#` heading lines and some backtick-delimited tokens
  (text, not layout).
- `credits.crd`: 5,073 bytes, apparently not text (obfuscated/binary); same size in all
  three sets and `_ge`/`_fr` variants. Unknown; not parsed.
- Related small text configs: `MouseCurs/Mouse.cfg` (`[Mouse]`, `Cursors=n`, `[Cursor k]` with
  `Name=<tga stem>`, `XO`, `YO` hotspot offsets; 16 cursors) and `cfg/Dials.cfg`
  (`[DIALS]`, `DialsNo=44`, `[Dial<k>]` instrument definitions: `Type`, `Cmd`, ids, ranges).

## Stock vs OAE vs GWX
- Same header layout and 87 page entries in all three. Items: 2,812 / 3,242 / 3,296.
  Additional fonts in the mods (above). Mods comment out keys with `;`, mistype key names and
  leave 93 (GWX) or 8 (OAE) items without `Pos` (inherit/ignore: tolerate).
- GWX adds `de`, `fr` menus and three credits variants; OAE only `en`. String count and max id
  grow (5000 -> 5020).
- OAE sets SlidingSpeed to 999999, GWX 12000.

## Implications for OpenSH layout (ADR 0008)
Data is absolute pixels on a fixed canvas (stock 1024x768; OAE/GWX 1920x1080, see
Coordinates), parent-relative, no anchors. An anchor layer
must be derived: e.g. treat full-screen backgrounds (page-level items covering the canvas)
as stretch-to-screen or letterboxed; tree nodes positioned relative to the 4:3 content box
and centred on wider screens, optional anchors for the edges. Fonts are bitmap atlases
sampled with alpha; scale by integer factors or by filtered resampling of the atlas.

## Open questions
- Page `Pos=0,0,0,0` meaning (full screen assumed) and `LoadingMode`.
- How OAE/GWX display the pages that keep stock 1024x768 positions (tabulated under
  Coordinates): at pixel scale in a corner, centred, or scaled to the 1920x1080 canvas.
  Not in the data; the user doesn't know either (2026-12-12). Answer by observation of a
  mod install (own or approved video), e.g. the pause menu or in-game options.
- Bit meanings of `TextFlags`, `TextPosFlags`, `MatFlags`, `TexFmt`, `Display` 3/4/5, `BmpState`.
- Draw order (document order within a page assumed; z-order of siblings) and clipping of
  children outside their group.
- Whether `Crop` v is top-down or bottom-up in the texture.
- Text markup after `|`; what the `|R/|S/...` codes select.
- `.crd` format; ids that are referenced but missing (2560).
