# Menu layout item sections: coordinates, textures, text, interaction keys

Split by topic from the menu layout note; status, provenance, file counts and open questions: [overview.md](overview.md).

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
  `y` 755 at the top right (`notes/observed/ui/front-end-menus.md`). A render with this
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
  pure absolute pixels on the canvas. Our anchor layout (ADR 0008, `documentation/ui/README.md`)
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
    the mod installed (open question in [overview.md](overview.md)).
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
    selector pills of horizontal list boxes). Exception: a crop from an inner origin
    whose size runs past the texture (`u,v,1,1`, the `No stretch` way of naming a cell by
    its corner) is drawn as `No stretch`: the only such items in the three sets are the
    sonar man's three order buttons in stock and OAE (`&>SO Report`, `&>SO Hydrophone`,
    `&>SO Sonar`, `Display=3` on the 256x128 order-icon sheet, 26x26 rect); the original
    draws them as 1:1 icon cells (notepad, dotted circles, sound arcs; the observer,
    2026-12-14, screenshot). Sliced, the whole sheet was squeezed into each button.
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
  format). `MatFlags` bit 0: the picture blends by its alpha; without it the picture is
  opaque (Likely: the damage team's silhouette panel, `0x0`, shows its alpha-0 ground
  opaque on the original's crew screens, `notes/observed/ui/ui-blending.md`; GWX sets the
  bit there). In stock 15 items lack it: `0x0` ×6 (`TexFmt=0x2`), `0x64` ×8 (pictures without
  transparent texels) and a movie (`0x8`).
  Bit 0x20: every `Periscope.tga`, `Binocular.tga` and `Chrono.tga` item (`0x21`, `0x29`);
  no visible effect on the blend (the lens rim blends as the rest). `TexFmt=0x5` (the crew
  page's swatches, figures, icons and badges, the `ciocan.tga` hammer, ...): the pictures
  in 4 bits per channel, rounded (Likely: the crew boxes' alpha 127 blends as 7/15 and
  `CrewIcon.tga`'s texels 199 show as 204 on the observer's crew screens,
  `notes/observed/ui/ui-blending.md`); `0x9` the full 8 bits (the lens rims). Other bits and
  `TexFmt` values: Unknown.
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
- Slot 2 is the hover look and slot 3 the pressed (down) look of buttons (Likely). Button
  slot patterns (two slots equal = same path and crop): stock 22, OAE 28, GWX 9 buttons
  repeat slot 1 in slots 0 and 2 and differ only in slot 3, a pressed cell: the fire
  buttons (`Torp launch` on the periscope and UZO pages, the TDC `Fire` group's button, a
  red push button with a darker pressed cell), the card's tick and cross, the recognition
  cover's Next/Previous/Close, the gramophone. GWX's `Torp launch` (periscopes, UZO, TDC)
  has three looks: slots 0/1 the lever up with a "Gesichert" tag, slot 2 the tag lifted,
  slot 3 the lever down; GWX/OAE slider arrows and some menu buttons also have distinct
  slots 2 and 3. Map tool buttons repeat one lit cell in slots 2 and 3. Four stock/OAE
  message-box buttons have only `Mat 3` (a highlight bar). The observer (2026-12-14): the
  attack periscope's fire button must go down only when clicked, not under the mere
  pointer, which fits slot 3 = pressed and slot 2 = hover.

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
