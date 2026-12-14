# .off — bitmap-font glyph table (paired with a .tga atlas)

| | |
|-|-|
| **Status** | Confirmed (layout); Likely (advance/spacing/line-height semantics) |
| **Provenance** | Bytes of the data files only. Hypothesis built on a few files, checked on every .off in all three sets; glyph rectangles cut out of the paired image and inspected as contact sheets (scratchpad, not tracked). The menu layout file names the font images (see `menu-ini/README.md`). |
| **Files** | `data/Menu/Fonts/*.off`: stock 14, OAE 21, GWX 22 (each .off has a .tga of the same stem, except two OAE files, see below). |
| **OpenSH parser** | `opensh-formats::off` (`Font::parse`); test `real_off_all_files` (tests/it/real_terrain_fonts.rs). |

All integers little-endian. A font is a pair: `<stem>.off` (glyph table) and `<stem>.tga`
(atlas). The font list in the menu layout file names the `.tga`; the `.off` is found by
replacing the extension (inferred; no file stores the reference).

## Layout

File size = 12 + 17 × count in 59/59 files (stock 14, OAE 21, GWX 22 + variants).

Header (12 bytes):

| Offset | Size | Type | Meaning | Confidence |
|-------:|-----:|------|---------|------------|
| 0 | 4 | u32 | glyph count N | Confirmed (size formula in all files) |
| 4 | 4 | u32 | flag, 0 or 1 | Unknown meaning. 1 in stock FPCond12 (proportional, 9 distinct glyph heights) and in OAE/GWX: MFPCond12, an Inconsolata-style 16, a 13-glyph digit font, one GWX digit font. 0 in all other files. No visible correlation with layout. |
| 8 | 4 | u32 | always 0 | Confirmed (all files), probably reserved |

Glyph record (17 bytes, N of them, starting at offset 12):

| Offset | Size | Type | Meaning | Confidence |
|-------:|-----:|------|---------|------------|
| 0 | 1 | u8 | character code | Confirmed |
| 1 | 4 | u32 | x of rectangle in atlas, pixels | Confirmed |
| 5 | 4 | u32 | y of rectangle, pixels, measured from the TOP of the image | Confirmed |
| 9 | 4 | u32 | width w | Confirmed |
| 13 | 4 | u32 | height h | Confirmed |

Evidence (contact sheets of every stock font, plus several OAE/GWX ones): cutting
(x, y, w, h) out of the atlas yields the glyph for the character code, upright.

Details:
- Character codes are single bytes, in the Windows Western (cp1252-like) layout: ASCII
  33..126 plus 128..252 (euro sign, trade mark, accented Latin letters, guillemets, etc. found
  at the cp1252 positions). Min 33, max 252 in every font with letters. No code 32 (space) is
  present in any file: the width of a space is not stored in the table (open question). No
  duplicate codes inside a file (0 duplicates in all files).
- Records are in atlas packing order (row by row), not sorted by code. Do not assume order.
- Digit-only fonts exist (10 or 11 glyphs, codes 48..57 plus ':' in one), a 7-glyph font
  (codes 68..85, a few letters), a 13-glyph one (digits, '+', '-', 'P'), etc. Glyph count in
  stock: 121 (most), 119, 144 (FPCond12), 11, 10, 10, 7.
- No per-glyph advance, bearing, baseline or kerning field exists. The rectangle is the only
  metric.
- Rectangle layout in the atlas: shelf-packed rows; row pitch is constant per font (e.g. 14,
  18, 22, 23, 25, 36, 63) and h is at most the pitch. Neighbouring rects in a row are separated
  by 1 px (proportional fonts) or touch (fixed-pitch fonts, e.g. the largest typewriter face
  uses 24x36 cells with the ink centred).
- Vertical placement: in the proportional "condensed" font h differs per glyph (5..14) and the
  ink touches the bottom edge of the rect in 142 of 144 glyphs while the top margin varies
  (0 for caps/ascenders, more for x-height letters, a high margin for '-' etc.). So the rect
  starts at the line top and is trimmed at the bottom: draw each glyph with its rect top
  at the line top, no offset (Likely). Line height is therefore not stored; the maximum h
  or the row pitch is the natural line height (Likely).
- Horizontal advance is not stored. Natural choice, consistent with the packed 1 px gaps:
  advance = w (+ optional letter-spacing). For the fixed-pitch faces w is the pitch. Not
  verifiable from data alone; the original's station titles show advance = w with no
  letter spacing (`notes/observed/ui/hud.md`, "Station title label"). The rectangles are cut
  tight to the ink in the stock proportional faces (alpha above 0: no blank left column in
  nearly all glyphs, a blank right column in 0–20 of 121–144), except the pencil face,
  whose rectangles keep one blank column on the right in 104 of 119 glyphs: its gap is in
  its rectangles.
- Rects may extend 1 px outside the image (stock digit font 64x32: one glyph has x + w = 65).
  Clamp when sampling. A handful of stray ink pixels lie outside all rects in some atlases
  (authoring noise, <= 100 px per font).
- Data quirk (stock, OAE, GWX FPHunt38): the largest typewriter face has 28 glyph records that
  share the rectangle of another glyph (duplicate positions) and the atlas has an extra row
  (accented lowercase) that no record points to. Rect positions of the accented capitals use
  the wrong row. Only ASCII is reliable in that font. Other fonts have no duplicate rects
  (except a few OAE/GWX special fonts: HullInteg1 6, HI01 7, LatMonHI2 9).

## Font image (.tga)

Standard TGA (public spec). In all 14 stock fonts: image type 2 (uncompressed truecolor),
no colour map, 32 bits per pixel, image descriptor 0x08 (8 alpha bits, bottom-left origin,
so rows are stored bottom-up and y in the .off counts from the top of the *displayed*
image after flipping), no image ID, followed by a TGA 2.0 footer (26 bytes: two zero offsets, then the standard signature). Dimensions are powers of two: 64x16, 16x16, 64x32, 128x64, 128x128, 256x64, 256x128,
256x256, 512x128, 512x256. File size = 18 + w*h*4 + 26.

Pixels: RGB is constant white (0xFFFFFF) in every stock font pixel (14/14 files: exactly 1
distinct RGB value); the glyph shape is in the alpha channel only, with antialiasing
(from 3 distinct alpha values in the 16x16 font to 256 in the large ones; alpha 0 elsewhere).
Intended use: sample alpha as coverage and multiply by a tint colour (the menu items give a
colour, see `menu-ini/README.md`). A premultiplied/straight choice is not relevant with white RGB.

Do not hard-code that TGA subset: mod sets also ship RLE-compressed fonts (image type 10), files
without footer, and fonts with coloured RGB.

Rectangles vs atlas (parser real-data test, 2026-12-11): every glyph rectangle lies inside
its atlas except one: in a stock 20-px digit font with a 64×32 atlas, the glyph for `0`
spans x 52..65, one pixel past the right edge (data slip). A loader must clamp rectangles
to the atlas. The same slip is in OAE and GWX. GWX additionally has two fonts whose glyph
table does not fit its atlas (a 256×128 atlas with rows reaching y = 132: 21 rects; a
256×32 atlas with rows reaching y = 89: 7 rects): table and image evidently come from
different versions of the font. Counts outside the atlas: stock 1, OAE 1, GWX 29.

## Stock vs OAE vs GWX

- Stock: 14 pairs, as above (28 files).
- OAE: all 14 stock pairs byte-identical to stock (28/28 .off + .tga identical). Added:
  HullInteg1/HullInteg2 (RGB .tga, HullInteg1 is a non-white coloured 3476-colour face, 62
  glyphs; HullInteg2 is an alias-sized white face, 121 glyphs), MFPCond12, MFPHunt12,
  MFPHunt15 (RLE .tga, type 10, with non-white RGB: coloured variants of the stock fonts), and
  two .off files without any .tga in the data set (FPDickL, FPHand: 36 glyphs, codes 48..57 and
  65..90, 15x20 cells; the images are absent, so they are unusable and unreferenced by the
  menu file).
- GWX: every stock .off is present and identical except FPHunt15 and ShellsNr (header flag and
  digit widths differ). The .tga atlases differ from stock for all 14 shared fonts (most are
  RLE-compressed, type 10, with coloured RGB instead of white; the rectangles still fit). New fonts: F7LatMon18, LatMon18 (124 glyphs), LatMonHI2, HI01 (39 glyphs,
  coloured), Inconsolata_16 (144 glyphs, flag 1), nos_15 (13 glyphs), FPHunt15a, FPHunt26A.
- The coloured RGB variants mean a font's colour is not always pure white: do not assume
  alpha-only; tint multiply (colour * texel) still works.

## Open questions
- Space width, inter-glyph spacing and line gap are not in the file. Observed on the
  station titles (`notes/observed/ui/hud.md`, "Station title label"): no inter-glyph
  spacing (advance = rectangle width), a space of about 8 px in the 18-px condensed face
  (its `0` is 8 px wide). Other faces not checked.
- Meaning of header flag at offset 4.
- Exact mapping of codes above 127 to Unicode (assumed cp1252; the glyph shapes in the paired atlases agree).
- Whether the engine applies a half-pixel or 1-px offset when sampling rect edges.
- How text with codes not in the table (e.g. 32, and codes missing from some fonts) is drawn.
