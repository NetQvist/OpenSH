# Rendering: volumetric clouds

Our own graphics option for the clouds the flat sky draws, raised from a flat layer into a
layer with depth and ray-marched in the main view: under the data's sky the data's cloud
layer (`weather.md`, "Clouds from the data": each weather type's texture, the transition
wipe, the cloud dome's mapping, the texture's hue; below, "The data's cloud layer"), under
the model sky the deck's cloud map (tiling, drift, cover, the clear-weather layer, the
colour tables' hue). The data sets' own cloud banks (GWX's sprites) are drawn on
top of either (`sky-banks.md`).

## Setting

`WeatherSettings::clouds: CloudQuality` — `Off` (no clouds), `Flat` (the 2.5D deck),
`Volumetric`; `Flat` is the default. `WeatherSettings::LOW` uses `Flat`. Viewer: `--clouds
off|flat|volumetric`. Volumetric needs compute shaders (the noise volumes are made on the
GPU); without them the sky keeps the flat deck. The game: the graphics page's "Clouds" row
and `Clouds=Off|Flat|Volumetric` in `[Video]` of the settings file (`game/settings.md`),
applied live (`opensh::graphics::apply`).

## Density (`shaders/clouds.wgsl` `cl_extinction`)

- The layer runs from the deck's base up by the cloud kind's thickness
  (`CloudKind::thickness_m`: broken 700 m, overcast 900 m, storm 2000 m, blended by the
  overcast share; *our fit*: flat cumulus, several times wider than high), in spherical
  shells round the earth.
- Coverage: one smooth field, never the map's sharp mask (the mask extruded upward drew
  cloud sides as curtains of vertical streaks). The map blurred to about
  `CL_INTERIOR_BLUR` 600 m, read between two whole mip levels (blended, each with a smooth
  C1 bilinear filter, so neither terraces nor facets show), with the macro noise; the
  coverage is that density past the flat deck's cover threshold over `CL_INTERIOR` 0.45
  plus `CL_EDGE` 0.5 (so the eroded clouds cover about as much sky as the flat deck: 61 %
  against 57 % looking up 35° at cover 0.5). Overcast and storm use a steeper ramp of the
  same field: a continuous layer.
- Under the data's sky the coverage comes from the data's cloud layer instead (below).
- Height profile: a flat base rising over the lowest 10 % (25 % overcast), a rounded top
  at 30–100 % of the layer by coverage (thin coverage, low tops: tops narrower than bases).
- Erosion (after Schneider 2015): the profile × coverage minus (1 − base noise) ×
  `CL_EROSION` 0.8, then a ramp of `CL_RAMP` 0.1; the detail noise erodes that by
  `CL_DETAIL` 0.5 (wispy at the base, billowy higher up). The base noise is a tiling 64³
  Perlin–Worley, the detail a 32³ Worley (`shaders/cloud_noise.wgsl`, made once by
  compute), repeating every 3.2 km and 800 m (whole repeats per map tile, so they drift
  with the map), squashed 2:1 vertically (`CL_NOISE_SQUASH`); the remapped base noise
  lies in about 0.7–1 and is stretched from `CL_NOISE_RANGE` (0.72, 0.98) to 0–1. The noise
  fades out from 25 to 70 km (to `CL_FAR_FIELD` 0.6) and the detail from 20 km.
- Extinction: the deck kind's optical depth spread over the thickness ×
  `CLOUD_EXTINCTION_SCALE` 3 (the eroded clouds fill about a third of a column). The
  clear-weather layer is a 250 m sheet at the base.

## The data's cloud layer (`cl_layer_cover`, `cl_layer_tint`)

Under the data's sky (`wx_layer_on`) the flat sky draws the weather type's cloud texture
on the cloud dome by the view's direction (`wx_dome_uv`). A column of the volume at
horizontal offset `rel` from the eye reads the layer's texel in the direction of the
column's base from the eye (its height the cloud base less the Earth's drop `r² / 2R`), so
a view ray meets the volume's clouds exactly where the flat layer draws them at the base;
the column stands upright above it. Mip level and blur use the dome's UV change per metre
there (the larger of across, the dome's UV radius over the distance, and along, its
change by elevation; near the horizon the dome stretches the texture into streaks): the
layer's opacity read with the same smooth whole-level filter as the deck's map, blurred
to `CL_INTERIOR_BLUR`. The opacity `a` becomes coverage `a / min(2 × mean, 1)` (the
layer's mean opacity, `WeatherUniforms::layer.z`: half at twice the mean, full beyond;
opaque overcast covers all; *our fit*: stock's broken texture has mean 0.19 and at most
0.78), then the same interior and overcast ramps as the deck's (edge at 0.5); no
clear-weather sheet (the clear weather's own texture is the layer; stock's is empty, so
clear weather has no volume clouds). The transition wipe between types is the flat
layer's (`wx_layer_raw`). The scattered light takes the texture's own hue (its colour
over its luminance, each channel at most 2; the light already has the tables'
`CloudsColor`). Beyond the deck's far distance the deck's shade with the layer's coverage
is used. In the sky pass the volume replaces the flat layer in the main view (the sun
disc behind it).

The volume fades as the flat layer does (`cl_layer_fog`, `wx_layer_data_fog`): with the
data's clouds fog ends known (`SkyLook::cloud_fog` and the dome's distances), each march
sample's light (sun, ambient, the texture's hue) is mixed into the tables' `FogColor` (the
band's colour, `DataSkyUniforms::band_color`) by `ds_cloud_fog` at the elevation of the
column's base from the eye, the direction in which the flat layer draws that column's
clouds; the far deck beyond the march by `ds_cloud_fog` along the view. The data's fog then
replaces the volume's own air fade and the weather's fog on it (the flat layer takes no
weather fog either), and where a sample is all fog its light march is skipped. Stock's dome
lies beyond every fog level's end, so its volume clouds are the flat `FogColor` (grey, no
lit sides; their shapes and edges are still the volume's); GWX's lies before every start,
so its volume keeps its full lighting; OAE's fogs only in heavy fog. No values of our own:
the ends, the dome's distances and the colour are the data's, as the flat layer reads
them. Without the data's ends the volume fades by the air and, in the sky pass, into the
weather's fog by its own opacity, as the flat layer fogs only its clouds.

With the clouds `Off` no clouds are drawn from the data's layer either
(`Renderer::cloud_layer_uniform` returns none): no layer in the sky, its reflection or the
shadows; and nothing dims the data's sun halo (the glare pass), which is otherwise dimmed by
the deck's mean sun transmittance (`Renderer::apply_data_sky`; test
`gpu_data_sky_clouds_off_leave_the_halo_undimmed`). The data's cloud banks are not drawn
either (`sky-banks.md`).

## Lighting

Short march towards the light (`CL_LIGHT_STEPS` 6 from 30 m, doubling), Beer–Lambert with a
powder term, two-lobe Henyey–Greenstein (`CL_G_FORWARD` 0.8, `CL_G_BACK` −0.25, share
0.3), three multiple-scattering octaves (`CL_MS_A` 0.6, `CL_MS_B` 0.25, `CL_MS_C` 0.4: sunlit
tops and sides white, shadowed parts lit by the higher orders); ambient the deck's light
from above (the flat deck's formula by height in the cloud, from `CL_BASE_SKY` 0.55 at the
base to 1 at the top: bases darker than tops) plus the sea's light from below (`CL_GROUND`
0.5). The light is the sun or, when brighter at the deck, the moon
(`CloudVolume`, `weather.rs`), in the data's cloud hue, greyed for overcast as the flat
deck is, so overcast and storm keep the deck's calibrated grey.

## Pass (`pass/clouds.rs`)

Main view only, outdoors, above water, over the sky background. At half resolution
(`Rgba16Float` light + transmittance, `Rg16Float` hidden air share + mean distance):
`fs_march` marches 40 steps (96 without history) out to 60 km (`CL_MAX_MARCH`), the steps
growing with the square of the distance (short near the camera, where cloud sides are
seen large) and jittered per pixel and frame by white noise (interleaved gradient noise
varies mostly along x and striped the sides); beyond the deck's far distance (150 km) the flat deck's shade is
used; the air in front fades the clouds as the flat deck fades. `fs_resolve` reprojects the
previous result at the mean cloud distance, clamps it to the 3×3 neighbourhood (±25 %) and
blends 12 % of the new frame in (`HISTORY_BLEND`); a turn beyond `CUT_COS` 0.85 or a move
beyond 1 km drops the history. A frame with the same inputs as the last (camera,
weather, volume light, the data's layer uniform) keeps its picture (headless stills are
deterministic); new cloud textures or sky pictures drop it (`Clouds::invalidate`). The sky pass (group 1) composites the picture in
front of the sky, stars, moon and sun (`sky.wgsl` `sky_clouded`), with the model sky and
the data's sky picture, at any MSAA count.

The ocean's reflection, the cloud shadows, `weather_lighting`, the mean sun transmittance
and the secondary view keep the flat clouds: the data's layer under the data's sky (where
the volume's clouds are), else the deck.

## Cost

`cargo test -p opensh-render --release --test it stress_weather_volumetric_clouds_cost --
--ignored --nocapture` (1920×1080, MSAA 4×, the camera turning so every frame marches;
frame + readback, the best of three runs of 40 frames on the development GPU):

| Sky | Flat | Volumetric |
|---|---|---|
| partly cloudy | 1.92 ms | 2.24 ms |
| overcast | 2.07 ms | 2.17 ms |
| storm | 2.15 ms | 2.23 ms |
| partly cloudy + 2 700 bank puffs (`sky-banks.md`) | 2.30 ms | 2.45 ms |

The march adds about 0.3 ms partly cloudy and 0.1 ms overcast (the dense layer ends the
march early), inside the 1.5 ms budget; the banks about 0.2–0.4 ms. The first frame
without history (96 steps, and once the noise volumes) costs more.

## Not yet

Volumetric clouds in the sea's reflection and the secondary view; shadows from the volume
(the deck's shadow map is used); god rays; low-cloud sides
still show faint vertical streaks in close upward views; the data's clouds fog on the
volume (stock's flat layer is all `FogColor`, the volume stays lit).
