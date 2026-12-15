# How the interface's layers blend (as observed)

| | |
|-|-|
| **Status** | Confirmed (measured on screenshots) for the two cases below; the rule for the whole interface is *our reading*, Likely |
| **Provenance** | The observer's crew screens of the eight stock boats (2026-12-15, 1024 × 768); the stock attack periscope raised at periscope depth, observed by an agent playing the original stock game (2026-12-13, 1024 × 768). Measured 2026-12-15 against the data's texels. |

## Half-black swatches
The crew page's boxes and panels are the data's `bb00.tga` (2 × 2 black texels, alpha 127)
stretched over the page's grey background. On all eight screens the box ground reads about
(80–96, 82–98, 86–104) where the background beside it reads about (174–190); the panels
below the row (91, 94, 100). Half of the encoded value: a blend of the sRGB values (gamma
space). A blend in linear light would read about 136 over 185.

## The periscope lens rim
The attack periscope's frame (`Periscope.tga`, `MatFlags=0x21`) has black texels whose alpha
falls from 255 to 0 over about 100 px inside the lens. Along a row through the sky, the
screenshot's brightness as a share of the lens centre's equals `1 - alpha` of the texel
there: 0.41 at alpha 153, 0.58 at 105, 0.71 at 72, 0.79 at 53, 0.84 at 41, 0.88 at 31
(predicted 0.40, 0.59, 0.72, 0.79, 0.84, 0.88). Again a gamma-space blend; in linear light
the rim would be about twice as wide and light.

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
