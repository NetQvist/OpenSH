# .tga — Truevision TGA images

| | |
|-|-|
| **Status** | Likely (header layout, image types, footer and RLE all parse for every file; the meaning of the extra trailing blocks is unknown) |
| **Provenance** | Header bytes of every `.tga` file in `assets/stock/data`, `assets/oae/data`, `assets/gwx/data` (1127 + 2023 + 2259 files checked, all parsed). Layout from the public TGA format description (18-byte header, optional 26-byte v2 footer, 495-byte extension area), verified against the bytes. RLE packets were decoded to the full pixel count in every RLE file. |
| **Files** | `assets/<set>/data/<folder>/…` in all three sets. Stock 1127, OAE 2023, GWX 2259. Top-level folders (same 13 in every set): Air, Crew, Emblems, Land, Library (1 file), Markings, Menu, Misc, MissionEditor, Sea, Submarine, Terrain, Textures. |
| **OpenSH parser** | `opensh-formats::tga` — decodes every file of all three sets to RGBA8 (real-data test `real_tga_slow_all_files`); 32-bit pixels keep their fourth byte as alpha even with no alpha bits declared, unless it is zero everywhere; 16-bit colours are opaque, their alpha bit ignored; a run-length image reserves only what its remaining bytes can expand to ("Alpha bits", "RLE") |

## Layout

### Header (18 bytes, all files)
Field use as in the public format description. Values in the data:

| Field | In the data | Confidence |
|-------|----------|------------|
| ID length | 0 in most files; non-zero in a few OAE and GWX files (not counted) | Confirmed |
| Colour-map type | 0 or 1 only; type 1 in 2 (stock), 502 (OAE), 495 (GWX) files | Confirmed |
| Image type | 1, 2, 3, 9, 10, 11 only (no type 0) | Confirmed |
| Pixel depth | 8, 16, 24, 32 | Confirmed |
| Descriptor bit 5 (top-left origin) | set in 5 (stock), 24 (OAE), 24 (GWX) files | Confirmed |
| Descriptor bits 6–7 (interleave) | never set | Confirmed |
| Descriptor bits 0–3 (alpha bits) | 8, 1, 0 (see table) | Confirmed |
| X / Y origin | 0 in all files | Confirmed |

### Image types

| Image type | Stock | OAE | GWX |
|------------|------:|----:|----:|
| 1 colour-mapped, uncompressed | 2 | 91 | 493 |
| 2 true-colour, uncompressed | 1057 | 859 | 981 |
| 3 grey, uncompressed | 1 | 8 | 0 |
| 9 colour-mapped, RLE | 0 | 411 | 2 |
| 10 true-colour, RLE | 67 | 653 | 782 |
| 11 grey, RLE | 0 | 1 | 1 |
| **Total** | **1127** | **2023** | **2259** |

### Pixel depth

| Bits | Stock | OAE | GWX |
|-----:|------:|----:|----:|
| 8 | 3 | 511 | 496 |
| 16 | 47 | 7 | 39 |
| 24 | 401 | 329 | 553 |
| 32 | 676 | 1176 | 1171 |

### Alpha bits (descriptor low nibble)

| Alpha bits | Stock | OAE | GWX |
|-----------:|------:|----:|----:|
| 0 | 404 | 780 | 565 |
| 1 | 47 | 7 | 39 |
| 8 | 676 | 1236 | 1655 |

Against pixel depth (2026-12-13, every `.tga` under each `data/`; Confirmed):

| Depth / alpha bits | Stock | OAE | GWX |
|--------------------|------:|----:|----:|
| 8 / 0 | 1 | 421 | 2 |
| 8 / 8 | 2 | 90 | 494 |
| 16 / 1 | 47 | 7 | 39 |
| 24 / 0 | 401 | 329 | 553 |
| 32 / 0 | 2 | 30 | 10 |
| 32 / 8 | 674 | 1146 | 1161 |

**16-bit files** (stock 47, OAE 7, GWX 39): every one declares one alpha bit, and the bit
is clear in every pixel checked; so is it in the 16-bit pictures embedded in models (the
vegetation kit's leaf, palm, bush and trunk textures, `forests.md`, "Leaf textures"). Read
by the bit, each such picture is fully transparent. **Rule (OpenSH):** a 16-bit colour, as
a pixel or a colour-map entry, is opaque whatever its alpha bit and the descriptor say
(`opensh-formats::tga`, `Header::sixteen_bit_colour`; real-data test
`real_textures16_decode_opaque`). The decoded alpha of such a picture carries nothing, so a
cut-out material over one is cut by its background colour instead
(`opensh-assets::textures::colour_key`).

**32-bit files that declare no alpha bits** (stock 2, OAE 30, GWX 10): the fourth byte of
each pixel is zero everywhere in 0 / 1 / 1 files, 255 everywhere in 0 / 13 / 2, and varies
from 0 up to 180–255 in 2 / 16 / 7. The varying ones are images whose fourth byte is plainly
their alpha: soft particle sprites (bubbles, explosion halos, swirls, water spray; mean
fourth byte 7 to 61 of 255, most of the quad at 0), two cursor images, a few masked model
and terrain textures. One mod pack's bubble sprite for the particle library's bubble
material is such a file (128×128, colour a constant near-white, the bubbles only in the
fourth byte); the stock data embeds the same image with 8 alpha bits declared (same alpha,
mean 12.6). Read as opaque, every bubble drew as a full square. **Rule (OpenSH, Likely):**
a 32-bit pixel's fourth byte is the alpha whatever the descriptor says, unless it is zero in
every pixel (then it is padding and the image is opaque). Same for 32-bit colour-map
entries. The game's own rule is Unknown; the stock copy of the same image supports it.

### Dimensions

| | Stock | OAE | GWX |
|-|------:|----:|----:|
| Distinct width×height pairs | 52 | 173 | 157 |
| Both sides power of two | 1124 | 1724 | 1883 |
| Only one side power of two | 1 | 19 | 78 |
| Neither side power of two | 2 | 280 | 298 |

Most common sizes (all sets): 256×256, 32×32, 512×256, 512×512, 1024×1024, 16×16, 128×128, 64×64. Non-power-of-two sizes such as 8×64, 16×128, 1920×1080 and 256×32 occur; the loader must not assume power-of-two.

### Colour map (types 1 and 9)
- Map entry size is 24 bits in every file that has a map.
- Map length 256 in 2 (stock), 450 (OAE) and 495 (GWX) of the map files. The remaining OAE map files (52) have other lengths (2–255).

### Footer and extension area (TGA v2 footer)
| | Stock | OAE | GWX |
|-|------:|----:|----:|
| Files with the v2 footer signature | 1124 | 1765 | 2111 |
| Footer, no extension area | 1057 | 1566 | 1895 |
| Footer with extension area | 67 | 199 | 216 |
| Files with no footer | 3 | 258 | 148 |

- Extension-area size field: 494 in 67 (stock), 64 (OAE), 66 (GWX) files; 495 in 135 (OAE), 149 (GWX) files. The 494-field files still span 495 bytes up to the footer, so the field is off by one in those files.
- One GWX file has a developer-area offset set.
- One GWX file has 14835 bytes between the extension area and the footer (open question).

### Data after the pixel data
Pixel data end compared with the file end (after the footer and extension area are accounted for):

| Case | Stock | OAE | GWX |
|------|------:|----:|----:|
| Uncompressed: ends exactly at pixel data end (no footer) | 3 | 69 | 38 |
| Uncompressed: 532 bytes after pixel data, no footer | 0 | 15 | 4 |
| Uncompressed: footer, no extension area | 1057 | 867 | 1350 |
| Uncompressed: extension area directly after pixel data | 0 | 5 | 22 |
| Uncompressed: extension area after a 521-byte gap | 0 | 2 | 59 |
| Uncompressed: extension area after a 20-byte gap | 0 | 0 | 1 |
| RLE: ends at EOF (no footer) | 0 | 174 | 106 |
| RLE: footer only | 0 | 699 | 545 |
| RLE: extension area + footer | 67 | 164 | 105 |
| RLE: extension area + footer after a 521-byte gap | 0 | 28 | 29 |

A 521-byte gap equals the 495-byte extension area plus the 26-byte footer, and that is what it
is: in all 118 cases (OAE + GWX, uncompressed and RLE) the gap starts with an extension-area
size field of 495 and ends with a complete v2 footer (`TRUEVISION-XFILE.\0`, extension offset
0). The file was evidently re-saved by a tool that appended a fresh extension area + footer
after the old pair instead of replacing it. Harmless: read the pixels from the header and
ignore everything after them.

The 532-byte trailing block (19 files without a valid footer) likewise starts with an
extension area (size field 495 in 19/19) and ends with the footer signature **without** the
final NUL, a few bytes out of place, so the standard 26-byte footer test fails. Also harmless
for pixel decoding. (Checked 2026-12-11 by dumping the blocks.)

### RLE
All RLE files decode to exactly width×height pixels (stock 67/67, OAE 1065/1065, GWX 785/785). No RLE stream overruns the file.

The header's size is untrusted: the decoder reserves at most what the remaining bytes can
expand to (a packet's header byte and one pixel give at most 128 pixels, so under 128 bytes
out per byte in), never width × height up front, and refuses images over 2²⁶ pixels. A
65,535 × 65,535 header over a few bytes is a format error without a large allocation
(`opensh-formats` `robust_tests`, `huge_run_length_headers_are_refused`).

### Orientation
- Bottom-left origin (descriptor bit 5 clear): stock 1122, OAE 1999, GWX 2235.
- Top-left origin: stock 5, OAE 24, GWX 24.

## Stock vs OAE vs GWX
- Stock is almost entirely 32-bit or 24-bit true-colour. It has 2 colour-mapped uncompressed files, no 16-bit RLE, no grey RLE, and every extension area uses the 494 size field.
- OAE and GWX add a large set of colour-mapped (type 1, 9) and RLE files; about 15% (OAE) and 17% (GWX) of files have a non-power-of-two side.
- GWX has the most colour-mapped uncompressed files (493) and a large share of the extension-area and 521-byte-gap cases.
- Stock: only 3 files lack a footer, and there is no data beyond the pixels apart from the extension area and footer.
- 11 (OAE) and 3 (GWX) files (uncompressed or RLE) have colour-map type 0 with a non-zero map length, a non-standard combination (the map is not used). Stock has none.

## Open questions
- Why does the extension-area size field read 494 in some files (stock all, OAE 64, GWX 66) when the block still spans 495 bytes?
- One GWX file has 14835 bytes between its extension area and footer: which part is the real image?
- One GWX file has a 20-byte gap before its extension area.
- Files with colour-map type 0 but a non-zero map length (OAE 11, GWX 3): harmless, or a sign of a different writer?
- Whether the 3 stock files without footer and the 1 GWX file with a developer area need special handling in the loader.
