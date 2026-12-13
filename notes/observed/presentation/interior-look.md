# Command room look: colour, light, fog (as observed)

| | |
|-|-|
| **Status** | Observed values Confirmed for these three views; the shading model behind them Likely (fitted, see below) |
| **Provenance** | Observed by an agent playing the original stock game (2026-12-13), from the owner's screenshots (1920×1440, stock install, type VIIC command room, day, the room's main eye turned three ways): `tools/local/observations/2026-12-13/interior-look/` (21:02:09, 21:02:13, 21:02:15; local only). Measured with throw-away Python (mean colour, saturation, luminance percentiles of the 3D part above the HUD; region means) against OpenSH renders from the same views. Data values from `notes/formats/interior.md`. |

## Views
| Shot | What | OpenSH view matching it |
|------|------|-------------------------|
| 21:02:09 | forward: periscope column, planesmen at the depth gauges, valve-wheel wall, a man standing right | camera 3, look yaw ≈ −12°, zoom ≈ 0.78 |
| 21:02:13 | the officer before the telegraph and gauge wall | camera 3, yaw ≈ +52°, zoom ≈ 0.78 |
| 21:02:15 | chart table with two men, torpedo-computer dials, the brass clock | camera 3, yaw ≈ 168°, pitch −4°, zoom ≈ 0.8 |

All three show more of the room than OpenSH's camera 3 at zoom 1 (75° read as horizontal):
either the wheel zoom was out or the field of view is wider (Unknown).

## Measured (sRGB 0–1, 3D area only)
| Shot | Mean RGB | Mean saturation | Luminance 5 / 25 / 50 / 75 / 95 % |
|------|----------|-----------------|-----------------------------------|
| 21:02:09 | 0.22 0.21 0.19 | 0.18 | 0.075 / 0.11 / 0.16 / 0.26 / 0.48 |
| 21:02:13 | 0.17 0.17 0.16 | 0.14 | 0.078 / 0.10 / 0.14 / 0.20 / 0.37 |
| 21:02:15 | 0.17 0.17 0.16 | 0.15 | 0.075 / 0.10 / 0.14 / 0.20 / 0.35 |

Regions of 21:02:09: the curved left wall 0.25 0.24 0.21; the ceiling 0.28 0.26 0.22; the
large depth gauge's face 0.54 0.48 0.33; a white shirt 0.28 0.27 0.24; a blue-grey shirt
0.13 0.15 0.15.

## What it looks like
- Low saturation, grey-green steel, a faint blue-grey haze; no black: the darkest tenth of
  the image sits at about 0.075, the colour of the room's fog (`#333a3c` is 0.20 0.23 0.24)
  mixed in. Gauge faces cream, not glowing.
- Lamps: warm white glass with a soft round glow round each (radius about 0.1 m at 1.5–2 m),
  the ceiling round them a little brighter.
- Crew: lit about as the walls round them, colours muted (blue-grey, light grey, grey-green).

## Fitted reading (Likely)
Comparing renders with the same textures and light maps: the screen shows **base texture ×
light map** (a plain multiply, not doubled) at a fixed brightness, then **the room fog**
linearly from the data's near −2 m to far 10 m in its stored colour, with no filmic curve
and no eye adaptation. With that model OpenSH's renders match the table above within about
10 % in mean and percentiles and 0.01–0.03 in saturation (exposure 0.85 in OpenSH's
terms). A light-map doubling would make the rooms twice as bright as observed; leaving the
fog out leaves the corners black and the colours twice as saturated. The crew's own
lighting is Unknown; four times the room's mean light-map level matches the shirts above.

## Open questions
- The field of view (above).
- How the lamp glow is drawn (the `Halo_*` glow effects; size and colour not read from the
  data).
- Whether the gauge glass dims the faces (our faces are about 25 % brighter).
