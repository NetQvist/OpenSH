# How the interface's layers blend (as observed)

| | |
|-|-|
| **Status** | Confirmed (measured on screenshots) for the cases below; the rule for the whole interface is *our reading*, Likely |
| **Provenance** | The observer's crew screens of the eight stock boats (2026-12-15, 1024 × 768); the stock attack periscope raised at periscope depth, observed by an agent playing the original stock game (2026-12-13, 1024 × 768); the stock UZO with a target locked, the same (2026-12-12). Measured 2026-12-15 against the data's texels. |

## Half-black swatches
The crew page's boxes and panels are the data's `bb00.tga` (2 × 2 black texels, alpha 127)
stretched over the page's grey background. On all eight screens the box ground reads about
(80–96, 82–98, 86–104) where the background beside it reads about (174–190); the panels
below the row (91, 94, 100). About half of the encoded value: a blend of the sRGB values
(gamma space). A blend in linear light would read about 136 over 185.

Measured pixel for pixel against OpenSH's render of the same page (the background picture
matches within a level; measured 2026-12-15 on all eight screens, the panels below the row,
about 180 000 channel values): the boxes keep **0.533** of the background beneath, not the
0.502 of alpha 127/255 (that left them 6 levels too dark). 0.533 is 8/15: alpha 127 held in
4 bits (rounded to 7 of 15). The same 4-bit rounding shows in the colours of the same
page's `CrewIcon.tga` squares: their light frame, texels (199, 199, 199), reads exactly
(204, 204, 204) = 12 x 17 on every screen. Both pictures belong to items with `TexFmt=0x5`;
*our reading* (Likely): that format holds the pictures in 4 bits per channel (rounded to
nearest). The lens rims above (`TexFmt=0x9`) blend by the full 8-bit alpha.

## The periscope lens rim
The attack periscope's frame (`Periscope.tga`, `MatFlags=0x21`) has black texels whose alpha
falls from 255 to 0 over about 100 px inside the lens. Along a row through the sky, the
screenshot's brightness as a share of the lens centre's equals `1 - alpha` of the texel
there: 0.41 at alpha 153, 0.58 at 105, 0.71 at 72, 0.79 at 53, 0.84 at 41, 0.88 at 31
(predicted 0.40, 0.59, 0.72, 0.79, 0.84, 0.88). Again a gamma-space blend; in linear light
the rim would be about twice as wide and light.

The page's day surround (`Black`: `redmask.tga` quarters, white texels whose alpha falls
from 255 to 0 between about 295 and 212 px from the lens centre, tinted black at alpha 100)
lies under the same rim. Drawn over the lens it would darken the rim further: 0.21, 0.35,
0.49, 0.61, 0.70 at the frame alphas 172, 118, 77, 55, 42 instead of the measured 0.33,
0.54, 0.70, 0.78, 0.84. The original does not darken the lens with it by day.

## The UZO lens rim
The same on the stock UZO page with a torpedo locked (an agent playing the original stock
game, 2026-12-12, 1024 × 768), along y 190 through the sky of the left lens,
as a share of the sky at x 330: 0.39, 0.62, 0.76, 0.85, 0.91 at x 118–150 where the frame
`uzo.tga` gives `1 - alpha` 0.34, 0.55, 0.68, 0.76, 0.81 (a little brighter: the frame's
lens texels are not fully clear, alpha 13–25, so the reference point is dimmed too). With
the `Filter` surround (`Binocular.tga` pieces tinted black at alpha 140) over it, 0.15,
0.26, 0.36, 0.45, 0.56. The frame alone shades the rim here too.

## Pictures without the alpha bit
The damage team's silhouette panel (`Repar*.tga`, `MatFlags=0x0`): its texels around the
boat have alpha 0 and colour (192, 193, 195); the crew screens show a light, opaque ground
there, about (198, 195, 198) — the texels' colour with the alpha ignored. In the stock
layout the other items without bit 0 of `MatFlags` are the career tabs' full-screen dark
swatch (`Page career`, not drawn by OpenSH), pictures without transparent texels and a
movie; GWX sets the bit on the silhouette panel (`0x21`).

(our note) OpenSH draws every interface layer so: texels filtered in linear light, then
blended in gamma space; pictures of items whose `MatFlags` lack bit 0 opaque
(`documentation/rendering/ui-backend.md`, "Blending").
