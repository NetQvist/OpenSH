# Rendering: volumetric clouds

Our own graphics option for the clouds the flat sky draws, raised from a flat layer into a
layer with depth and ray-marched: under the data's sky the data's cloud layer (`weather.md`,
"Clouds from the data": each weather type's texture, the transition wipe, the cloud tile
size and colour, see "The data's cloud layer"), under the model sky the
deck's cloud map (tiling, drift, cover, the clear-weather layer, the colour tables' hue). The
data sets' own cloud banks (GWX's sprites) are drawn on top of either (`sky-banks.md`).
Where the clouds are, how much of the sky they cover and what colour they have stays each
data set's; the volume gives them depth, shading, shadows and reflections.

## Setting

`WeatherSettings::clouds: CloudQuality` — `Off` (no clouds), `Flat` (the 2.5D deck),
`Volumetric`. The game's default is `Volumetric` (*our choice*: `Flat` is there for older
GPUs); the renderer's own, which tests, the viewer and stills without settings use, is
`Flat`, as is `WeatherSettings::LOW`. Viewer: `--clouds
off|flat|volumetric`. Volumetric needs compute shaders (the noise volumes are made on the
GPU); without them the sky keeps the flat deck. The game: the graphics page's "Clouds" row
and `Clouds=Off|Flat|Volumetric` in `[Video]` of the settings file (`game/settings.md`),
applied live (`opensh::graphics::apply`); a headless still takes it from `--config`.

## Density (`shaders/clouds.wgsl` `cl_extinction`)

- The layer runs from the deck's base up by the cloud kind's thickness
  (`CloudKind::thickness_m`: broken 1500 m, overcast 900 m, storm 2000 m, blended by the
  deck's mix, *our fit*), in spherical
  shells round the earth.
- Coverage: one smooth field, never the map's sharp mask (the mask extruded upward drew
  cloud sides as curtains of vertical streaks). The map blurred to about
  `CL_INTERIOR_BLUR` 600 m, read between two whole mip levels (blended, each with a smooth
  C1 bilinear filter, so neither terraces nor facets show), with the macro noise; the
  coverage is that density past the flat deck's cover threshold over `CL_INTERIOR` 0.45
  plus `CL_EDGE` 0.5. Overcast and storm use a steeper ramp of the same field: a continuous
  layer.
- Under the data's sky the coverage comes from the data's cloud layer instead (below).
- The base rises through a ramp of 15 % (25 % overcast) of the nominal thickness,
  scaled by the remaining span after lifting the underside. The rounded top lies at
  30–100 % by coverage (`cl_top`). The lighting and density use the same local height
  between that base and the actual top, including storm towers.
- In broken cloud, a broad Perlin field groups billows into taller, denser
  cores. The local top takes 30 % of the coverage height plus up to 58 % from
  that field and 12 % from the smaller billows. The top leans downwind by up
  to 45 seconds of wind travel, tapering quadratically to zero at the base.
  The density ramp widens to 0.4, detail erosion falls to 75 % strength and
  columns below 55 % coverage thin towards wisps. This grades out under
  overcast and in the data's cloud fog.
- Lower-layer turbulence follows the approach in takram's
  [sampleMedia](https://github.com/takram-design-engineering/three-geospatial/blob/main/packages/clouds/src/shaders/clouds.glsl).
  The detail texture's spare alpha stores three octaves of signed Perlin noise starting
  at four cells. An oblique slice through this texture changes across base repeats
  by whole strides over the macro tile, breaking up repetition towards the horizon.
  Its channels displace both noise fields together (`CL_TURBULENCE` 90 m scale fading
  through the bottom 45 % and from 5 to 20 km). View, reflection and light rays
  share it. The underside of broken cumulus takes up to 80 % more erosion in the
  bottom 42 % of the local column, admitting light between lobes.
- Erosion (after Schneider 2015): the profile × coverage minus (1 − base noise) ×
  `CL_EROSION` 0.8, then a ramp of `CL_RAMP` 0.26 (soft edges); the detail noise erodes that
  by `CL_DETAIL` 0.5 with the density doubled first, so the core stays solid and the edges
  fray (wispy at the base, billowy higher up). The marches towards the light leave the
  detail noise out and take its mean erosion, so they find the optical depth the view's
  march does. The base noise is a tiling 128³ Perlin–Worley (Perlin octaves at 8, 16, 32
  per repeat lifted over Worley octaves, eroded by a Worley fbm of 8 to 64 cells), the
  detail a 32³ Worley fbm of 2 to 16 cells, both with the squared-distance Worley noise
  that gives round, billowing cells (`shaders/cloud_noise.wgsl`, made once by compute:
  three-geospatial's shape recipes after Hillaire's TileableVolumeNoise), repeating every
  3.2 km and 170 m (whole repeats per map tile, so they drift with the map), the same scale
  upward (`CL_NOISE_SQUASH` 1); the remapped base noise lies in about 0.7–1 and is stretched
  from `CL_NOISE_RANGE` (0.72, 0.98) to 0–1. The noise fades out from 25 to 70 km (to
  `CL_FAR_FIELD` 0.6) and the detail from 10 to 20 km.
- Density rises with height inside a column, from `CL_BASE_DENSITY` 0.4 of the mean at the
  base to 1.6 at the top (the mean kept): soft, see-through bases under firm tops.
- Extinction: the deck kind's optical depth spread over the thickness ×
  `CLOUD_EXTINCTION_SCALE` 3 (the eroded clouds fill about a third of a column). The
  clear-weather layer is a 250 m sheet at the base (model sky).

## Overcast and storm

Driven by the weather's deck (`Weather::cloud_kind`, `cloud_mix`: the overcast share
`overcast_blend`, the storm share `storm_blend`, the base and thickness blended between the
kinds), so a change from broken through overcast to storm and back has no step
(`gpu_clouds_weather_changes_without_a_step`: in sixteenths of a deck the picture's cover
moves at most 0.079 and its light 17.9 % a step).

- **A full deck has no holes**: the coverage is the steeper ramp of the map, under the
  data's sky the layer's opacity × 1.6 (cloud wherever the flat layer draws any); the
  erosion falls to `CL_EROSION_OVERCAST` 0.35 and the ramp widens to `CL_RAMP_OVERCAST` 0.3
  (`gpu_clouds_overcast_and_storm_have_no_holes`: the clearest pixel's transmittance under
  0.01).
- **An uneven underside**. The eddies and base noise lift thin pockets by up to
  `CL_UNDERSIDE` (0.18 of the thickness for broken clouds, 0.28 under a full deck).
  The broad field adjusts the diffuse optical depth by up to 65 % either way.
- **Storm towers**: a storm deck's tops stand between `CL_STORM_TOPS` 0.55 and 1 of its
  2 km by the macro noise, over the lower base the kind gives.
- **Rain shafts** (`clouds_march.wgsl` `cl_rain`): where the weather has rain, shafts hang
  from the cloud base to the sea under the denser banks of the drifting cloud map, slanted
  downwind by the fall time (as `wx_storm_light` shapes the rain's own light); a few steps
  from 1.5 km out to where the ray meets the base, extinction `CL_RAIN_SIGMA` 3.5·10⁻⁴ /m
  at full rain, lit at `CL_RAIN_SHADE` 0.6 of the fog's light (the tables' `FogColor`
  under the data's sky), in front of the layer. In heavy rain the precipitation's own veil
  (`sky.wgsl`) hides them with the deck; they show in lighter rain and between squalls.
- **The rain's veil keeps the deck's shading** (`sky.wgsl` `SKY_VEIL_SHADE` 0.6, range
  0.55–1.25): under the volumetric clouds the veil over the sky is lit through them, darker
  under the deck's heavier parts, so a storm's sky is not one flat colour.
- **The light under the deck** is the weather's own (`weather_lighting`: the deck's mean
  transmittance, the greyed ambient, the storm's exposure); the volume does not change it.

## The data's cloud layer (`cl_layer_cover`, `cl_layer_color`)

Under the data's sky (`wx_layer_on`) the volume samples the weather type's texture
at the same wind-advected world position as its 3D noise (`wx_cloud_uv`). The
data's tile length sets the scale. Coverage, colour, shadows and the panorama
share this mapping. Moving the eye changes the paths through the columns and
the fog along those paths. The flat sky's eye-centred projection (`wx_dome_uv`)
would slide coverage across the billows as the eye moves.

The layer's opacity uses the same smooth whole-level filter as the deck's map, blurred
to `CL_INTERIOR_BLUR`. The opacity `a` becomes coverage `a / min(2 × mean, 1)` (the
layer's mean opacity, `WeatherUniforms::layer.z`: half at twice the mean, full beyond;
opaque overcast covers all; *our fit*: stock's broken texture has mean 0.19 and at most
0.78), then the same interior and overcast ramps as the deck's (edge 0.5); no
clear-weather sheet (the clear weather's own texture is the layer; stock's is empty, so
clear weather has no volume clouds). The transition wipe between types is the flat
layer's (`wx_layer_raw`). In
the sky pass the volume replaces the flat layer (the sun disc behind it).

**Behind a closed deck** (`weather.wgsl` `wx_sky_behind_deck`, *our choice*): far away the
deck fades into the air. Behind an overcast (the layer's mean opacity 0.6 → 0.95,
`WX_CLOSED_DECK`) that shows the tables' `FogColor`, in the sky and in the sea's reflection,
not the clear sky's blue; behind broken clouds the sky as it is.

**Colour and level from the data** (`cl_shade`, `cl_reference`): the volume's clouds have
the flat layer's colour there (the texture's own colour × the tables' `CloudsColor`,
alpha-weighted over the sample's footprint), lit as the model lights the sample against a
reference: `1 − (1 − colour)^rel` on the display colour (an exposure: a bright cloud colour
gains towards white without clipping), `rel` the sample's model light over the reference,
within `CL_SHADE_RANGE` 0.18–3. The reference is, for broken clouds, a cloud in the light
(`CL_REFERENCE_LIT` 0.5 of the sky's light on the layer plus `CL_REFERENCE_SUN` 0.06 of the
direct light, less of it for a low light), and under a full deck the light the base sends
down × `CL_REFERENCE_OVERCAST` 1.5 (the eye sees a little into the deck's brighter
inside). The data gives the clouds their colour and level. The volume shades the
texture according to the shape of the cloud bank. A 160 m minimum colour
footprint keeps small baked highlights from sparkling during a pan.

In daylight under broken clouds the direct beam fraction along the sun ray
sets the colour between the upper sky's fill and the sun at cloud height.
The hue contributes up to 48 % and fades out in the data's fog. A gain of
0.74–1.34 distinguishes the light passing through thin edges from the shade
under dense cores, including in the data's fog.

**The data's clouds fog** (`cl_layer_fog`, `wx_layer_data_fog`): with the data's clouds fog
ends known (`SkyLook::cloud_fog` and the dome's distances), each march sample's light is
mixed into the tables' `FogColor` (the band's colour) by `ds_cloud_fog` at the elevation of
the column's base from the eye, the direction in which the flat layer draws that column's
clouds. The data's fog then
replaces the weather's fog on it. A fully fogged sample only needs the light
march for broken clouds in daylight. Stock's dome lies beyond every fog level's end, so its
volume clouds are its `FogColor`; GWX's lies before every start, so its volume keeps its
full lighting; OAE's fogs only in heavy fog.

**Soft in the fog**. Where the fog is total the data supplies the colour, so
there the column turns into the flat layer's soft opacity instead of an eroded, firm
cloud: the layer read finer (`CL_FOG_BLUR` 200 m), the coverage the opacity itself (no
threshold), the top lower where the layer is thin, and the density the profile mottled by
the noise (`CL_FOG_NOISE` 0.7, its mean kept) with the optical depth `−ln(1 − a)` of the
layer's opacity spread over the column's height (`CL_FOG_FILL` 0.31 of it, the profile's
share) times the sine of the elevation the column's base is seen at, so the volume is as
opaque along any view as the flat layer is there
(`gpu_clouds_fogged_volume_is_as_opaque_as_the_flat_layer`: layer opacities 0.2 / 0.5 /
0.8 give 0.17 / 0.44 / 0.73 at 35° and 0.19 / 0.48 / 0.78 at 70° up). The fog colour
keeps diffuse relief from the local height and bank density, bounded to 0.65–1.35.
A full deck also keeps `CL_FOG_SHADE` 0.3 of the model shading. Partial fog blends
the two densities by the fog's share.

Without the data's ends the volume fades by the air and, in the sky pass, into the
weather's fog by its own opacity, as the flat layer fogs only its clouds.

With the clouds `Off` no clouds are drawn from the data's layer either
(`Renderer::cloud_layer_uniform` returns none): no layer in the sky, its reflection or the
shadows; and nothing dims the data's sun halo (the glare pass), which is otherwise dimmed by
the volume's transmittance towards the sun (the panorama), under the flat clouds by the
layer's opacity there or the deck's mean sun transmittance (`Renderer::apply_data_sky`;
test `gpu_data_sky_clouds_off_leave_the_halo_undimmed`). The data's cloud banks are not
drawn either (`sky-banks.md`).

## Lighting

- **The sun** (or the moon, when brighter at the deck; `CloudVolume`, `weather.rs`): a short
  march towards the light (`CL_LIGHT_STEPS` 6 from 30 m, doubling, last interval clipped
  to the spherical cloud top), Beer–Lambert with a
  powder term (`CL_POWDER`: 1 − 0.8 e^(−150 σ), thin parts scatter less), two-lobe Henyey–Greenstein (`CL_G_FORWARD` 0.8, `CL_G_BACK` −0.25, share
  0.3), eight multiple-scattering octaves (`CL_MS_A`, `CL_MS_B`, `CL_MS_C` 0.5 each: every
  octave scatters no more than it takes out, a ≤ b; the unit test
  `scattering_octaves_keep_their_energy` holds that and that the octaves' light through a
  deep slab stays under the two-stream diffuse transmittance).
- **Ambient**: the light on the layer's top from above by the deck's two-stream rule through
  the column above the sample (its height counted to the column's own top), from
  `CL_BASE_SKY` 0.55 at the base to 1 at the top, plus the sea's light from below
  (`CL_GROUND` 0.5). Broken clouds take the sky's share of the top light only
  (`cl_sky_light`, at least `CL_SKY_FLOOR` 0.12 of it): the sun lights them along its rays
  through the octaves, so the sides away from it stay shaded; a full deck spreads the sun's
  light inside itself and takes the whole top light, as the flat deck is lit.
- Under the model sky the light is the deck's (greyed for overcast as the flat deck is);
  under the data's sky it only shades the data's colour (above).

## Jitter (`pass/clouds/blue_noise.rs`)

Each interval's sample is jittered within its fixed boundaries, so the integrated
path length is independent of the jitter. The offset uses spatiotemporal blue noise, a tiling
64² × 16 volume, each slice blue in space and each texel's run over the slices blue in
time, made by our own code once per process when the first march needs it (void-and-cluster
ranking, Ulichney 1993, with the separable space/time energy of Wolfe et al. 2022; about
0.1 s). The camera samples the middle 55 % of each interval with one slice a frame
and shifts the tile every 16 frames. Noise is indexed by the ray's pixel, including
the current block offset. Panorama directions use the same slice and the middle
72 % of the interval on every update. Unit tests: the slices' spectra (low frequencies under a tenth of
the high ones), the texels' steps in time and even values.

## Pass (`pass/clouds.rs`, `pass/clouds/view.rs`)

Outdoors, above water, over the sky background, for the main view and the secondary view
(each its own pictures and history). The picture is half the view's resolution
(`Rgba16Float` light + transmittance, `Rg16Float` hidden air share + mean distance); the
sky pass (group 1) composites it in front of the sky, stars, moon and sun (`sky.wgsl`
`sky_clouded`), with the model sky and the data's sky picture, at any MSAA count.

- **Block march** (the usual frame): one pixel of each 2 × 2 block of the picture is marched
  (`fs_march`, 72 steps for a quarter of the picture's pixels, a sixteenth of the screen's),
  another one each frame. `fs_resolve` gives the marched pixel 26 % of its new value
  (`QUARTER_BLEND`) and fills the others from history reprojected at the mean cloud
  distance. It moves history 12 % towards the mean ± 1.5 standard deviations of the
  marched 3 × 3 neighbourhood (variance clipping, Salvi 2016). Both weights increase
  to 100 % as history transmittance leaves the neighbourhood range by 0.08 to 0.5.
- **Full march**: a turn over 1° or a move over 30 m between frames (`FAST_TURN_COS`,
  `FAST_MOVE_M`), or a picture under 400 pixels wide (a small secondary view), marches every
  pixel (also 72 steps) and blends 12 % of it into the history clamped to the 3 × 3 box (± 25 %).
- **Fresh march**: no picture yet, a cut (a turn beyond `CUT_COS` 0.85 or a move beyond
  1 km), a resize, new cloud textures or sky pictures (`Clouds::invalidate`), or a jump of
  the weather, the light or the clock (`Slow::jumped`) marches every pixel with 96 steps
  and no history.
- The steps grow with the square of the distance out to 60 km (`CL_MAX_MARCH`).
  In the data sky, the cloud picture and panorama lose contrast beyond 3.5 km
  as exp(−((distance − 3.5 km) / 26 km)²), using the opacity-weighted distance.
  The model sky keeps the flat deck beyond 150 km.
- A frame with the same inputs as the last (camera, weather, volume light, the data's layer
  and sky blocks) keeps its picture, so headless stills are deterministic.

Ghosting (`gpu_clouds_turning_leaves_little_ghosting`, broken cloud, a 1024 × 576 frame, 24
frames against a fresh march of the last view). The transmittance differs on average by
0.0085 standing still, 0.0105 panning 0.3° a frame, 0.0122 at 0.9° and 0.0105 turning 3° a
frame. The largest single-pixel errors at cloud edges reach 0.744. A cut leaves nothing
of the old view (`gpu_clouds_a_cut_leaves_no_ghost`).

Two tests freeze the weather and use a patterned data layer to separate rotation
from translation. Panning 6° and back through both march modes gives a mean
absolute transmittance difference of 0.0095
(`gpu_clouds_panning_back_recovers_the_same_data_sky`). Moving the eye 625 m
sideways and 300 m up changes which side of the 0.9 light threshold 75 of
65 536 fixed sun rays fall on, down from 20 288 with the eye-centred projection
(`gpu_clouds_camera_motion_keeps_the_same_world_columns`).

## Reflection (`pass/clouds/pano.rs`, `weather.wgsl` `wx_volume_over`)

The sea reflects the volume: a panorama of the clouds round the main camera (512 × 128:
the bearing by the height to the power 2/3, more rows near the horizon), marched as a view
of its own by blocks (56 steps, including the first frame). Each bearing keeps
its own result until sampled again, blending 55 % to 100 % of the update
according to the change in transmission. The pass copies it into a texture
with four mip levels that the frame group binds (binding 17). At the horizon the
shader clamps the latitude independently on each mip before interpolation. The
sea's sky reflection (`ocean.wgsl` `data_sky_over`, `wx_sky_with_clouds`) composites it as
the sky pass composites the picture, read at the mip level of the reflection's cone (a
rippled sea reflects blurred clouds), under the data's layer × the data's
`CloudsReflection`. The secondary view's sea reads the main camera's panorama (the last
main frame's: it is drawn first). The data's sun halo is dimmed by the panorama's
transmittance towards the sun.

## Shadows and light shafts (`pass/clouds/shadow.rs`, `weather.wgsl` `wx_volume_*`)

A Beer shadow map from the light: the layer's transmittance along the light's rays over a
40 km square round the main camera (512², 78 m a texel), marched with the view march's own
density (`fs_shadow`, 24 steps through the layer's thickness, no detail noise). A ray is
named by where it meets the sea, so every point under the layer finds its texel whatever
the light's height. `cloud_shadow.wgsl` finishes it into the map the frame group binds
(binding 16, `Rg16Float`):

- r, the sun's share on a surface: the transmittance to the power 0.6 (`WX_SHADOW_DEPTH`,
  as the flat deck shadows), under the data's layer scaled so the map's mean is the deck's
  mean sun transmittance (the pattern is the volume's, the level the weather's, as the
  flat layer's shadow). `wx_cloud_shadow` reads it for the sea, ships, the boat, the land
  and the particles in place of the flat lookups; beyond the map's edge the mean. Against
  the view's march (`gpu_clouds_shadow_map_matches_the_march`, the sun overhead): a mean
  difference of 0.064.
- g, the light against its mean (mean 1): **light shafts**. It is r's scaled light over
  the deck's mean; where the volume shades less of the map than that mean asks (few dense
  clouds, so the scale would clip at black and lift the mean), the volume's own light over
  its mean instead, so the mean stays 1. The fog's forward-scattered sun
  light (`wx_fog_light`'s sun lobe, only that) is scaled by the mean of g at eight points
  along the view ray, placed at equal shares of the fog's in-scattering
  (`wx_shaft_light`): brighter in the sun's gaps, darker in the clouds' shadows, the mean
  kept. The lobe exists only in fog (`fog_share`), and the data's sky picture is never
  fogged, so the shafts show in the fog over the sea and the scene and never darken the
  data's sky.

The map is anchored to the world on its texel grid and marched again every eighth frame
while its inputs only creep (drift, the boat's way), at once when they jump or the eye has
moved two texels; not below a light height of 0.03 (the mean shadow then, as the flat
lookups). It follows the volume's light: the sun, or the moon when it lights the clouds.
The weather's light level on the CPU (`weather_lighting`, the mean sun transmittance) stays
the deck's.

## Cost

Lower-layer turbulence adds a small-volume lookup per covered sample and
broken clouds another for their broad shape. In total fog the march skips
the layer colour and fine erosion lookups.

`cargo test -p opensh-render --profile realtest --test it stress_weather_volumetric_clouds_cost --
--ignored --nocapture` (1920×1080, MSAA 4×, the camera turning 0.2° a frame so every frame
marches; frame + readback, the best of three runs of 40 frames on the development GPU,
shared with other work, so runs differ by some tenths of a millisecond):

| Sky | Flat | Volumetric | Extra time |
|---|---|---|---|
| partly cloudy | 1.847 ms | 2.184 ms | 0.337 ms |
| overcast | 1.834 ms | 2.072 ms | 0.238 ms |
| storm | 1.879 ms | 2.093 ms | 0.214 ms |
| partly cloudy + 2 700 bank puffs (`sky-banks.md`) | 1.926 ms | 2.305 ms | 0.379 ms |

This test keeps the eye still, so the
panorama and the shadow map are marched once and kept; in play they follow the boat
(`frame-cost.md`, "Volumetric clouds").

The first frame without history (96 steps at every pixel, the panorama and shadow map
afresh, and once the noise volumes and the blue noise) costs more.

## Tests

Unit (`pass/clouds/tests.rs`, `blue_noise.rs`): the octaves' energy bound, the shadowing
share equal to the shader's, the march rules (fresh on a cut or a jump, full on a fast
turn, blocks otherwise), what counts as a jump, the blue noise's spectrum. GPU
(`tests/it/gpu_clouds.rs`): no holes in overcast and storm, the weather's change without a
step, the shadow map against the march and the shafts' mean, no ghost after a cut, little
ghosting while turning, frame differences in the cloud image, panorama and sea with
frozen waves and a 0.1 mm camera step, the clouds in the secondary view, the
fogged volume's opacity and its shading with opacity divided out. In `gpu_data_sky.rs`
the volume follows the data's layer and takes
its fog. `Renderer::read_cloud_maps` reads the shadow map, the panorama and the main
picture back for them.

## References

Techniques: Schneider and Vos 2015, Schneider 2017 (the layer's shape, erosion,
Beer-powder); Hillaire 2016 (energy-conserving integration, Beer shadow maps); Wrenninge,
Kulla and Lundqvist 2013 (multiple-scattering octaves); Salvi 2016 (variance clipping);
Ulichney 1993 and Wolfe, Morrical, Akenine-Möller and Ramamoorthi 2022 (void-and-cluster,
spatiotemporal blue noise; the texture is our own). takram three-geospatial (MIT, © 2024
Shota Matsuda) is the worked example the pass follows: its shape and detail noise
recipes (after Sébastien Hillaire's TileableVolumeNoise, MIT, © 2017), its detail-erosion
step and modifier, its octave constants and its powder term are taken from its shaders
(`THIRD-PARTY-NOTICES.md`); the block march, shadow map and shafts follow its design.

## Not yet

The far light of the view's march from the shadow map (its short light march only); the
shadow map's reach beyond 20 km (the mean there); volume shadows for a light under 0.03
high; low-cloud sides still show faint vertical streaks in close upward views; the
panorama is the main camera's also in a far secondary view.
