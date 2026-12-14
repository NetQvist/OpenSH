# menu_1024_768.ini and the menu text files — 2D UI layout and strings

| | |
|-|-|
| **Status** | Likely (structure and coordinates confirmed by statistics; per-key semantics of flags are inferred) |
| **Provenance** | Plain-text files, read directly; statistics over all items of all three data sets; cross-checked with the font files (`../off.md`), the texture headers, and the string files. Hypotheses on parent-relative coordinates and crop rectangles verified numerically (below). No manual/screenshot was needed for structure. "Observed" in this note means the observer's screenshots of the original (2026-12-11; `notes/observed/ui/front-end-menus.md`, `notes/observed/ui/hud.md`, `notes/observed/ui/stations.md`), which the renders were checked against. |
| **Files** | `data/Menu/menu_1024_768.ini` (stock 1.1 MB, OAE 1.28 MB, GWX 1.24 MB); `data/Menu/<lang>_menu.txt` (stock en, de; OAE en; GWX en, de, fr); `data/Menu/<lang>_help.txt`; related: `Menu/MouseCurs/Mouse.cfg`, `Menu/cfg/Dials.cfg`. |
| **OpenSH parser** | `opensh-formats::menu` (`MenuLayout::parse`, `StringTable::parse`); tests `real_menu_*` (tests/it/real_menu.rs). Placement and drawing: `opensh-ui` (`documentation/ui/README.md`). |

The ini file name carries the stock reference resolution (1024x768). It is the only menu
layout file in all three data sets (no other resolution variants exist), and the mods keep
the name, but **OAE and GWX lay their UI out on a 1920x1080 canvas** (see Coordinates in [items.md](items.md)). The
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
`.tga` of the font image; the `.off` with the same stem holds the glyph table (see `../off.md`).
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
the page id used in item ids (see [items.md](items.md)).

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
`documentation/ui/README.md`. Fonts are bitmap atlases sampled with alpha, drawn with filtered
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
