# Rendering: under water

## Under water

With a sea set, the space below it is a water volume (`frame.wgsl`, "Water"; uniforms
`Frame.water` and `Frame.water_optics`). Its optics are `WaterLook::underwater`
(`UnderwaterLook`: extinction `c`, albedo `b/c`, daylight falloff `K_d`, per channel; the
fade with distance; the tint). The default is clear open-ocean (Atlantic, oceanic) water,
the values below, with stock's fade and no tint; the game sets them from the data ("From the
data"). The game's picture is the specification's two layers
(twoteam/behaviour_spec_two_team.md 5.14): everything fades in a straight line with its
distance into the far water, whose colour is the tables' `UnderwaterFogColor`, and a
see-through tint of the tables' up and down colours lies over the picture by the depth along
the view ("Tint"). No light falls off with depth: a hull is lit alike at 5 and at 150 m.

- **Camera below the surface**: `OceanPass` keeps a CPU copy of the cascades' displacement
  (`ocean::HeightProbe`) and finds the wavy surface height above the camera (fixed-point
  search for the reference point displaced onto the camera's `(x, z)`, 4 iterations). Per
  pixel, `eye_underwater(dir)` compares the pixel's point on the near plane with that
  height, so the screen splits along the waterline while the camera passes through it and
  switches cleanly otherwise (no blend over time). The periscope stations use this as is:
  their camera sits at the periscope's drawn head on the model (`game/rendering.md` Cameras), so a
  head under the water
  (scope rising, a wave over it, the boat below periscope depth) shows the under-water look
  and a head at the surface the split waterline; the own boat is drawn in every optic.
- **From the data** (`UnderwaterLook::from_fog`, `with_fade`, `with_tint`, called by
  `opensh_app::sea::WaterTables`):
  - the fade (`frame.wgsl` `water_fade`, `UnderwaterLook::fade`): `EnvData.Underwater.Fog`'s
    first two values are its start and end in the scene's unit of ten metres
    (twoteam/behaviour_spec_two_team.md 5.14 (A)): stock and OAE −4 and 18, so a surface's
    own colour is a fifth faded at the eye (the fade starts 40 m behind it), half at 70 m
    and gone at 180 m; GWX's 15 ends it at 150 m (half at 55 m). In between a straight line;
    beyond the end only the far water shows. The third value is a packed colour, not a
    density, and like `Underwater.UpLight` / `DownLight` a start value the tables replace
    (A?): not used. `FogDistances[].UnderwaterObjectsRelativeZMin/Max` are not used either
    (no use found, A?);
  - the far water (`water_far`): what everything fades into and the empty background (the
    sky pass under water): the glow of the water looking at most level (the glow looking up
    is cut off by the surface), from the albedo below. With no falloff with depth it is the
    same in every direction and at every depth but for the sun's phase (brighter towards
    the refracted sun), so the far water is the fog colour as the exposure shows it. With
    the default's falloff a rising ray's glow up to the surface counts where it is brighter;
  - albedo: the colour set's `UnderwaterFogColor` (by sun altitude and weather) as the far
    water's colour: its luminance in linear light times `UNDERWATER_FOG_GAIN` 3.0, in the
    hue of its display values raised to `UNDERWATER_HUE_GAMMA` 1.25; the in-scattered light
    counts the downwelling light by its luminance, so the far water shows the data's hue.
    With the exposure below the gain no longer sets the water's displayed brightness, only
    how bright lit surfaces are against it (at 0.4 the sunlit hull shone white-gold at dusk).
    A fog colour darker than `UNDERWATER_FOG_FLOOR` (12,21,24, the stock tables' night
    water; *our choice*) is mixed with that colour up to its luminance, in linear light:
    GWX's table is 1,2,3 at a high sun and 0,0,0 at night (18,34,51 at 6°, about the
    floor's brightness at 45°), which left a water with no glow, a black frame from any
    depth and a lit hull hundreds of times brighter than the water round it. GWX's water
    by day is so a dark grey-blue, as its table has it for most of the day. The floor only
    keeps the frame from going black: GWX's water stays as dark as its own data, and the
    floor is not raised to make it bluer. It is ours (the original has no floor on the tint,
    the fog colour or the background, 5.14 (A), r6water round 7) and
    lifts the fog colour only, not the tint;
  - daylight falloff `K_d` 0 (5.14 (A): hulls take the tables' sun and ambient light at any
    depth, the fade depends on distance alone): the falloff's terms below ("Light falloff",
    "Light from above", the depth share of the pre-exposure, the surface's picture fading
    with the way down) act only on the default water;
  - the extinction `c` 0.0121 /m (`opensh_app::sea::UNDERWATER_EXTINCTION`, *ours*: the
    value once read from the fog's third value) shapes only the glow of a ray that meets the
    surface;
  - the exposure below is fitted to the views beside a surfaced VIIC
    (`notes/observed/presentation/underwater.md`: the deep water about the fog colour's own
    display values by day).
- <a id="tint"></a>**Tint** (`tonemap.wgsl`, `Params::water_tint`;
  `UnderwaterLook::tint_along`, `Renderer` `water_tint`, `water_cut`): a see-through layer
  of the tables' `UnderwaterUpColor` / `UnderwaterDownColor` lies over the under-water part
  of the 3D picture (the 2D interface not included), with their factors as its opacity
  (twoteam/behaviour_spec_two_team.md 5.14 (A); answers_round7_misc_water.md r6water (A):
  display values, the 3D view only, the factor the layer's opacity; A? whether the layer adds
  a fixed scaling of its own). At the picture's top and bottom edges the mix follows the depth of
  the point `UNDERWATER_TINT_REACH` 100 m out along that edge's line of sight (through the
  middle of the edge): at or above the surface the up colour, 100 m deep or more the down
  colour, a straight blend between; down the screen a straight blend from the top edge's to
  the bottom edge's. It follows the camera's depth and pitch, not the boat's: looking up near
  the surface the up colour (stock by day 125,152,181 at 0.2), from 100 m down or looking
  steeply down the down colour (stock 2,15,30 at 0.7, 0.9 at night; GWX 1,3,5 at 0.6 by day
  and black at 1.0 from a sun 6° high down). It is laid in display values after the tone
  curve, so the meter, which keys the frame on the fog colour, does not undo it; the
  depth's whole look is this layer. With the camera crossing the surface only the part below
  the waterline takes it, the part above shows the above-water picture untinted
  (answers_round7_misc_water.md r6water (A; A? the cut's shape)): the tonemap gets the
  waterline as a line in the picture (`prepare::uniforms::waterline_cut`, where the
  near-plane point lies below the surface above the camera, the same test as
  `eye_underwater`), so the tint also lies on the under-water strip of a camera just above
  the water. Before, the whole picture took it while the camera was below the surface and
  none of it while above (stills, game headless, the external camera at the surface: `tools/
  local/game/look/r7misc/`, local). There is no lower limit on the tint (r6water (A)):
  GWX's black down colour at 1.0 makes its picture black from dusk to dawn looking steeply
  down or from about 100 m, as in the original; the floor below lifts the fog colour only
  (a departure the answer calls acceptable).
- **Exposure**: while the camera is under water (`Renderer::camera_under_water`, the camera
  below the wavy surface above it) the auto exposure meters the frame in full (adaptation
  strength 1 instead of 0.75) and shows its average at the far water's own display
  brightness instead of mid-grey (`UnderwaterLook::key_ev`: the fog colour's luminance
  through the tonemap's curve, against the meter's key; −0.25 EV for the stock day's
  50,84,103, −2.5 for a night's 12,21,24) plus `UNDERWATER_EXPOSURE_EV` 0.25, its upper
  limit raised by `UNDERWATER_MAX_EV_RAISE` 2.5 EV: the water shows its fog colour at
  every time of day, in every weather and at every depth, as the original's does, in the
  brightness its table gives it. Shown at mid-grey, every water looked alike and a hull in
  a dark water (a night's, GWX's) came out white. With the above-water metering the water
  was half as bright as the original's by day, dark grey at dusk and black at night.
- <a id="pre-exposure"></a>**Pre-exposure** (`frame.wgsl` `water_eye_gain`, `water_stored`;
  `Renderer::water_eye_gain`): everything an eye under water sees is stored
  `exp(K̄ · the eye's depth)` times brighter (`UnderwaterLook::eye_gain`: the inverse of the
  glow's fade with depth; 1 from the data, whose light does not fall with depth), times what lifts a dim water's level glow to
  `UNDERWATER_STORE_LEVEL` 1/32 (`store_gain`: 1 for the stock day's water, about 8 for
  GWX's, some thousands at night; from the frame's sun, sky and moon,
  `FrameUniforms::water_downwelling`), at most 30 000 a channel (`WATER_STORE_MAX`: a blast's
  flash far down), a pixel that is not a number stored black. The factor is in the frame
  block (`water_optics[0].w`; 1 above the water) and applied where the water's fog is
  (`water_fog`, `water_veil`, the sky pass's water, the sun shafts). It comes out again:
  the tonemap's exposure is divided by it for a manual exposure and for a secondary view
  (which borrows the main view's metered exposure, times the main frame's factor); the
  main view's meter adapts on the frame as stored. With the camera's depth the scene
  darkens as the frame is stored brighter, so the state as it is keeps the picture: the
  exposure follows the depth at once, without adapting. When the dim water's lift changes
  (the camera passes the surface, the light fades) the state is carried over to the new
  frame (`ExposureUniforms::anchor[2]`, `ExposureReading::rebased`), so the picture does
  not jump. Its limits stay those of the
  scene: the upper one counts from the eye's depth. `Renderer::read_exposure` reports the
  scene's own values (+19 EV looking down from 86 m at noon). Why: the frame targets are
  16-bit floats, normal from 2⁻¹⁴ and 0 below 2⁻²⁴, and the filtered passes do not keep the
  subnormals between. The water's glow 45 m down is about 2⁻¹⁵: where a channel fell under
  2⁻¹⁴ the picture changed hue, an oval round the view's centre looking down; from some
  60 m down (and in GWX's water from a few metres) the frame was 0, black at any exposure.
- **Reflected highlights** (`forward.wgsl`, `submerged_reflection`). Full metering
  can leave pale paint almost white at depth in dark water. For exterior models the
  renderer compares reflected light with the horizontal water glow across the sun,
  both before spectral attenuation. The reference is independent of camera direction.
  A fitted soft roll-off grows with optical depth, retaining differences between
  bright panels. Local lights and emission bypass it. The usual spectral attenuation
  and view path through the water still apply to the result.
- **Night**: the downwelling light counts the night sky's glow, the moonlit sky and the moon
  (`frame.wgsl`, `water_inscatter`), and at least `WATER_NIGHT_LIGHT` 0.009 (the renderer's
  units, the noon sun about 3; a fitted floor): a moonless night's water is a dim blue, as
  in the original, not black.
  - The sea floor (terrain below 1 m under sea level) fades to grey silt (`SEABED_GREY`
    0.8 of the ground colour replaced by its luminance over 5 m, `terrain.wgsl`; OpenSH
    choice: the land's sand and grass textures are all the data has).
- **Clear-ocean default** (per channel R, G, B ≈ 620, 530, 490 nm; the display blue lies towards violet,
  where sea water is no clearer): absorption `a` = (0.29, 0.048, 0.018) /m (pure water,
  history: Pope & Fry 1997, plus a little chlorophyll, guess), scattering `b` = (0.025,
  0.032, 0.036) /m (history: Petzold's clear ocean ≈ 0.04 /m at 530 nm; spectral slope a
  guess), beam attenuation `c = a + b`, diffuse attenuation of daylight `K_d` = (0.30,
  0.052, 0.026) /m (history: Jerlov oceanic types I–IA). A dark hull fades out at about
  4.8 / c ≈ 60 m (green).
- **Light falloff** (the default water only; from the data `K_d` is 0; Beer–Lambert;
  `frame.wgsl` `water_light`): any lit point below the
  mean sea level is multiplied by `exp(−K_d·depth)` (forward pass), so hulls darken and
  turn blue-green with depth: the brightness by the falloff's luminance `K̄` at every
  depth, the hue by its spread between the channels over the first `WATER_HUE_DEPTH` 24 m
  only (*fitted*: with no end the blue left of the light was tens of times the red by
  60 m, and a dived hull a saturated blue against the water's grey-blue glow).
- **Surfaces under water** (`forward.wgsl`, `underwater_weight`, `water_environment`,
  `water_hemisphere`): below the mean sea level (blended in over the first 0.6 m) a
  surface's surroundings are the water, not the above-water sky and sea. Ambient light by
  the normal (`water_hemisphere`). Snell's window transmits 93% of the sky ambient
  on an upward-facing surface just below the water. Its directional share is
  the irradiance of a uniform cone (half-angle 48.2°) on a tilted surface
  (`window_share`, the horizon-clipped sphere-light form, Snyder 1996, history): about a
  fifth of the upward value facing sideways, none facing more than 138° from the zenith.
  At depth, a fitted fraction `0.45 (1 − exp(−K̄·depth))` spreads over all orientations
  with the same average projected share `(1 − cos α)/2`. This softens the transition
  from deck to keel. Only the directional sky component carries caustics.
  The rest of the sphere is the water's glow (`water_glow`: the glow looking down mixed
  with up to `WATER_GLOW_FLOOR` 0.6 of the glow looking level, from 20° below level, in full from 49°, so the reflection seen along the water keeps its fitted brightness; the single-scattering glow
  straight down is a tenth of the level one, and a hull's underside seen from below and
  the surface outside Snell's window came out black). Before a linear blend by the normal gave a vertical side half the sky's light,
  and the GWX boats' hulls (one light-grey paint texture, sRGB mean about 130, over the
  whole hull and saddle tanks) came out pale blue-white from below, brighter than
  the water around them, while the stock boats' dark-green bottoms hid it; the side now
  takes the water's dim blue and only the deck facing the window stays light
  (`tools/local/game/gwxhull/`). The reflection is the sky inside
  the window (`cos θ > 0.666`, IOR 1.34, edge smoothed ±0.06) and the water's glow outside
  it (total internal reflection of the water below). Paint meets water, not air: its
  normal-incidence reflectance drops from 4 % to 0.3 % (`(1.5 − 1.34)² / (1.5 + 1.34)²`,
  history). Before, a wet, glossy hull bottom seen from below at a grazing
  angle reflected the above-water sky at full Fresnel and showed as a smooth, pale
  blue-white shape (observed screenshot of the stock academy navigation course, the
  destroyer's hull near the surface beside the darker, deeper boat); the hull now shows
  its red bottom paint, dark (`tools/local/game/hullmat/`).
- **Fog along the view ray** (`frame.wgsl` `water_fog`, `water_veil`; forward geometry, the
  terrain, particles, the ocean seen from below): `mix(color, far, fade(d))`, the far water
  `water_far` along the ray and the straight-line fade above. The light scattered into the
  far water, `L_in = b/4π · lum(E₀ · phase) · exp(−K̄·z_cam) · (1 − e^{−k·d}) / k` to infinity
  (`water_inscatter`, `k = c − K̄·dir.y`; the single scattering of the downwelling light:
  angle-dependent sun transmission and 93% of skylight, counted by its luminance, so the
  water's glow keeps the albedo's hue). The phase is boosted towards the refracted sun
  (water scatters strongly forwards), with a broad lobe (`3 cos⁴`) for the original's bright
  patch high up towards a low sun. Near zero optical depth the mean `(1 − e^{−x}) / x`
  (`water_mean`, either sign of `x`) takes its first-order limit.
- <a id="light-from-above"></a>**Light from above** (the default water only; `frame.wgsl` `WATER_RISE_DEPTH` 12 m,
  *fitted*): the brighter water over the eye shows brighter only over the first 12 m of a
  ray's rise; light from higher up has come down to there through the water like all
  daylight and arrives as the light of that height. The in-scattered glow of a rising ray
  grows over that stretch (`k` negative there) and runs on at its level
  (`e^{K̄·12} · (e^{−c·s₁} − e^{−c·d}) / c`), a lit surface more than 12 m over the eye (a
  hull at the surface seen from far below) is lit like one 12 m over it
  (`water_from_above`, in `water_veil`), the sun shafts' columns likewise. The data's view
  extinction is a ninth of the daylight's falloff, so with no such end every ray more
  than 6° above level showed the surface's light undimmed, `e^{(K̄−c)·depth}` times the
  level glow: from some 50 m down a white upper half over a black lower half, a
  saturated blue boat between. Views from less than 12 m down are as before; from deeper
  the water is the fog colour level with the eye, lighter above (towards the sun most),
  darkening below.
- **The surface from below** (`ocean.wgsl`, `underside`): the wave normal (from the same
  filtered grids, blended towards vertical by 18% at 3 m to 50% at 32 m to retain
  nearby wave detail) turned to the water side. Inside Snell's window (refraction from
  IOR 1.34) the sky along the refracted ray (with the data's sky its sky picture,
  `sky_from_below`, not the sea's reflection picture, whose painted sun-glint streak every
  wave facet showed again as a flat white blob) and the sun as a lobe of the pixel's slope
  variance. Cloud shadow at the surface attenuates the bounded sun spot and the sun
  lighting the foam. Outside the window the surface reflects the water below
  (`water_glow`). Inside it the unpolarised Fresnel equations blend the reflection
  and transmission using both ray angles. The window's light is `UNDERSIDE_WINDOW_GAIN`
  0.4 of the sky and sun (not the radiance gain n² = 1.8), fades in over `UNDERSIDE_RIM_SOFT`
  0.35 of the refracted ray's height above the horizon (a soft, wave-broken rim). What the
  surface sends down to the eye has come down through the water like all daylight: the
  window's light by `exp(−K_d·d)` over the view ray, the mirror's glow by `exp(−K̄·reach)`
  (its hue kept), `reach` the view ray's length but no more than the window's longest slant
  to the eye's depth (`depth / 0.666`, `UNDERSIDE_WINDOW_COS`: the ray's length grows
  without end towards the horizon, the eye's depth does not), so window and mirror keep
  the ratio they have at the surface. Further than `WATER_RISE_DEPTH` away over that slant
  the surface's picture (window, sun, mirror, foam) fades into the glow in front of it,
  by `UNDERSIDE_IMAGE_FADE` 0.6 of `K̄ − c` a metre (*fitted*: the window against that glow
  as it was before the glow's growth got its end, "Light from above"; without it the
  sun's bounded spot stood as a disc with a ragged rim overhead at any depth). The surface
  is blue-grey close under, a bright
  window in a dim mirror at 10–15 m, a soft lighter window some 25 m down, and by 50 m
  only the water's own glow and the shafts, brighter towards the sun, with no rim
  ("Circles round the camera"); the
  sun's spot is widened (`UNDERSIDE_SUN_SPREAD` 0.01 slope variance) and bounded
  (`UNDERSIDE_SUN_MAX` 4, the hue kept). Wake foam overhead is a pale sheet in the data's
  `ShipWakeUnderWaterColor` (`effects/wake-foam-trail.md`, "Foam from below"); the
  whitecaps are the same patches as seen from above (`whitecaps`, `ocean/shading.md` "whitecaps",
  at their opacity there, `WHITECAP_OPACITY` 0.5) in the same colour and light, one foam
  layer with the wake's (the larger cover). Foam only lightens the water behind it, in that
  water's hue: its brightness against the water's at the surface (the mirror undimmed)
  from 1 to at most `UNDERSIDE_FOAM_OVER_WATER` 1.6 (the lit foam's own colour, through tens of metres of
  water, lost its red and drew saturated blue blotches over a 14 m/s sea). The foam's rows of the wake uniforms are written whenever they change,
  with or without wakes (`pass/ocean/foam.rs`, `write_wakes`). Then the water between
  camera and surface (`water_fog`), the foam with the rest: the wake fades into the
  water's colour with the distance like the hulls and the surface beside it. Waves
  break the window's edge into soft patches. Before, looking straight up from the boat's
  depth showed the window as a blown-out white disc with a hard ragged rim over a black
  surround, the same size at any depth; along the water the
  surface's streaks are as before (`tools/local/uwhull/`). Particles above the sea's mean
  level (spray off the crests) are not drawn with the eye under water (`effects.wgsl`):
  their part under a crest stood in front of the surface in full daylight, a sharp white
  half-disc cut by the wave.
- Particles below the surface are dimmed by the water above them and, seen from below,
  fogged by the water between them and the eye (no weather fog there).
- **Sun under water** (`forward.wgsl`, `water_sun`): below the surface the direct sun
  shines along its refracted direction. The hull, water glow and shafts use the
  same Fresnel transmission at the mean surface. The hull beam also scales by
  `cos θ_air / cos θ_water` to preserve flux through a horizontal patch, loses light
  over its extra slant distance and takes `WATER_SUN_DIRECT` 0.3, the share left as a beam (the
  waves spread the rest; at full strength the dived boat's deck and upper hull close up
  showed white, the original's a soft grey).
- **Caustics** (`forward.wgsl`, `caustics`): the data's caustics on the nodes that carry
  the `Caustics` controller (`opensh_assets::caustics`; 211 / 643 / 571 in stock / OAE /
  GWX, on hull, tower, weapon and sensor meshes; `notes/formats/controllers/dat-water.md`).
  The picture is `data/Misc/caustics.tga` (512 × 256 grey: four alike 512 × 64 frames
  stacked, each a light network at its top fading to an even grey at its bottom), set with
  `Renderer::set_caustics_texture` (frame binding 15; the game's `MissionSky` and the
  viewer hand it over from the data, `opensh_app::caustics`). Each material of such a node
  is a variant with `MaterialAsset::caustics` (`ModelBuilder::caustic_material`), carried by
  `MaterialDesc::caustics` into the material uniforms (`caustics`: `ScaleX`, `ScaleY`,
  `ScaleZ`, `OffsetY`; `caustic_tile`: the frame's band). The frames loop at the
  controller's `FPS` (16 on almost all) as a 1 × 4 flip-book of the texture animation code
  (`Caustics::flip_book`; `texanim::AnimatedMaterials` rewrites `caustic_tile` when the
  frame changes, on the simulation clock). Placement, *our reading* of the names (no
  description in our sources): along the node's own axes, across the band
  `u = (ScaleX·x + ScaleZ·z) / 8` (the band is 8 times as wide as tall; ours), down it
  `v = OffsetY + ScaleY·y`, clamped to the band (half a texel in, so the next frame never
  bleeds in). With the data's values (`ScaleY` −0.3 … −1, `OffsetY` 0.4 … 0.6 on hulls;
  torpedoes −7 and 0.8, `ScaleZ` 3) the network sits round the node's waterline and fades to
  the even grey a metre or two below it. The grey modulates the light at twice its value
  (mid-grey leaves it as it is; *our reading*, the usual "modulate 2x"): the direct sun in
  full and the window's diffuse light at half (`CAUSTIC_AMBIENT`), times the cloud deck's
  sun transmittance and the sun's height (none at night or under overcast) and fading over
  14 m of depth (`CAUSTIC_FADE`, ours). Materials without the controller get none.
  The original's patches (answers_round7_misc_water.md r6water (A; A? which models carry
  them and whether model data changes the rate)): only while the camera is under water,
  the picture read as 32 pictures of 64 × 64 at about 12 a second, projected onto the object
  and slid with the unit's forward travel, not faded with depth or distance (only by the
  distance fade and the tint), the sun's direct light on a dived hull at full strength at any
  depth. OpenSH keeps its own reading above (graphics: our choice; the layout of the picture
  as 32 tiles is to be checked from the bytes before any change).
  Before, OpenSH drew its own procedural network (two layers of drifting ridged noise,
  anchored to the world) on every surface under water. Comparison (game headless, the dived
  VIIC: side, astern and looking up at 08:00 and noon; local, not tracked):
  `tools/local/caustics/sheet_before_after.png`. Tests: `gpu_render_caustics_follow_the_data`
  (no pattern without the controller, the picture's columns across a plate with it, the
  next frame a sixteenth of a second later), `real_texanim_caustics_from_the_data` (the
  picture is a 1 × 4 sheet; the sensors library builds materials with caustics in every
  set).
- **Sun shafts** (`pass/sun_shafts.rs`, `sun_shafts.wgsl`; OpenSH's own look: no set's
  data has shafts or a value for them, and the observed original shows none): while the
  camera is under water in daylight a full-screen pass, after the forward pass and before
  the particles, marches each under-water pixel's view ray (`SunShaftSettings::steps`: 0
  off, 6 cheap, 12 default, 24 high; dithered per pixel and per 60 Hz tick of the effects
  clock, which the temporal anti-aliasing averages) up to what it hits, the surface or
  `SHAFT_RANGE` 60 m (faded over its last third). Each sample is traced up the refracted
  sun direction to the mean surface; there a light pattern says how much more or less than
  the mean the waves let through: two layers of a tileable ridged noise (128², made once;
  thin bright lines round dim cells) with tiles of 27.5 and 18.5 m (whole fractions of the
  frame anchor's 1017.5 m period, so they run on when the render origin moves), drifting
  across each other, multiplied and divided by the mean squared, minus 1. Only that
  difference is added, the single scattering of the sun's share of the water's glow
  (`water_inscatter`: the same light, phase towards the refracted sun and albedo hue) times
  `SHAFT_CONTRAST` 0.72. A quadratic remapping concentrates samples at the brighter
  end of the ray according to attenuation and viewing direction. Each sample is
  weighted by the local spacing to preserve the integral at the same sample count.
  Along the ray the light falls off with depth and
  the extinction as the glow does (no brighter than 12 m over the eye, "Light from
  above"), and the columns blur into the even glow with depth
  (`SHAFT_BLUR_DEPTH` 18 m, e-folding). None at night (no sun above the horizon: no pass),
  little under a cloud deck (its mean sun transmittance), none above the water or for
  pixels above the waterline when the camera crosses it. The data's caustics picture is not
  used: it is a stack of bands that fade down a hull, not a tile of the surface. Cost
  (RTX 4090, 1920×1080, looking up towards the sun, medians of 40 frames on the GPU timer's
  "effects" slot): 0.045 ms cheap, 0.07 ms default, 0.11 ms high; nothing when not under
  water. Sheets (viewer headless, the VIIC diving, off | on, local):
  `tools/local/underwater/sheet.jpg` (looking up towards the sun), `sheet_periscope.jpg`
  (about periscope depth, sun 25° up). Test: `gpu_under_water_sun_shafts_by_day_only`
  (lit columns and dim gaps by day, the mean kept within 10 %; byte for byte the same
  frame at night and above the water); `gpu_under_water_exposure_follows_the_depth`
  (looking down from 5 m and, a sixtieth of a second later, from 150 m: the same
  brightness, the exposure up by the daylight's fade between).
- **Foam from below, tests** (`gpu_wake_hull`): `gpu_whitecaps_show_pale_from_below` (a
  15 m/s sea 4 m down, looking at the surface 10 m off: 2881 of 24 576 pixels outside the
  window brighter with foam than without, none darker; a subtle mottle, at most 2 % brighter
  there, as sparse as the whitecaps above), `gpu_wake_foam_from_below_fogs_with_distance`
  (6 m down along a trail, at the under-water exposure: the foam's contrast against the
  surface beside it about 3.5 grey levels overhead, 1.2 some 50 m off, 0.3 at the far end,
  though the trail is densest there). Cost of the whitecaps from below: about 0.2 ms at 1920×1080 looking up at the
  surface (2.33–2.39 against 2.15–2.16 ms, best of 30 headless frames, GPU shared with other
  work); none above the water (the frames byte for byte the same).
- <a id="circles-round-the-camera"></a>**Circles round the camera** (what to check when a
  term depends on the view angle alone): a term that switches at a fixed angle from the
  vertical draws a circle on the sea that follows the camera and grows with its height or
  depth. Two did:
  - *From below*: only the window's light was dimmed with the way down (`exp(−K_d·d)`),
    the mirror round it kept the glow of the water just under the surface. The data's view
    extinction (0.0121 /m) is a ninth of the daylight's falloff (0.11 /m), so from some
    15 m down (away from the sun; at night from shallower still) the mirror outshone the window: a
    dark disc 97° wide overhead, with the waves' ragged rim, in a lighter, textured
    surface. Now both fade alike ("The surface from below"); the price is a dimmer mirror
    under 10 m too (0.37 of its glow at 6 m, 0.22 at 9 m: the surface's streaks seen along
    the water are fainter), the wake's and the whitecaps' foam kept as bright as before.
  - *From above*: the sea's reflection ended at 20° over the facet (`ocean/shading.md` "Shading",
    the low angles' curve), so a calm sea showed a dark disc 2.75 camera heights in radius
    under the camera, the pale reflected sky beginning at its edge. The curve now has no
    end.
  - Stills before | after (game headless, stock slice, local):
    `tools/local/game/watercircle/pair_*.jpg` (looking up from 49 m, `up_*`, from 6, 13
    and 26 m, `sh*`, under the own wake, `wake*`, and at night; a calm sea from 40–70 m
    up, `above_c`, `camp`, `low19`).
  - *Looking down from depth*: not a term of the view angle but the frame targets' range
    ("Pre-exposure"): the glow is darkest straight down, so a channel fell out of the
    16-bit floats' normal range inside an oval round the view's centre.
- **At depth, checked** (game headless, campaign patrol at 23.4° N in June, the sun
  overhead, clear; stock, OAE and GWX; pairs before | after, local,
  `tools/local/game/look/pair_*.jpg`): straight down at the boat 45 m below from 44 and
  86 m (stock before: an oval of another hue, then black; GWX: black), level with the
  boat at 5, 52 and 130 m, straight up from 35 and 96 m, at dusk and at midnight. What to
  check when a water term changes: the same views, in the three sets.
- **Fade and tint, checked** (game headless, the slice at noon, the VIIC dived at standard,
  the external camera 40 m off; stock and GWX; camera 20 m and 75 m down looking level and
  45° down; pairs before | after, local, `tools/local/game/look/r6water/pair_*.jpg`, sheets
  `sheet_stock.jpg`, `sheet_gwx.jpg`; sRGB box means of the water near the picture's top and
  bottom): stock level from 20 m 74,107,126 over 64,93,111 (before 79,116,134 over 23,42,51),
  from 75 m 67,98,118 over 38,59,76 (before 127,164,181 over 18,34,42), looking down from
  20 m 59,86,105 over 32,53,70, from 75 m 20,39,54 (the down colour); GWX level from 20 m
  16,29,37 over 16,24,31, looking down from 75 m 3,7,10.
- **Not yet**: the waterline meniscus, the original's band of dark specks along the
  waterline.
- **The dived boat close up** (`tools/local/uwhull/`, game headless, the VIIC at periscope
  depth at slow, the external camera 24 m out and 14° below; sheets before | after with
  numbers; sRGB box means; before the fade and the tint): at 08:00 the upper hull
  114,137,141 (the screenshot of the original 92,101,104), the lower hull 40,67,78
  (original 46,60,63), saturation 0.19 / 0.49 (original 0.12 / 0.27).
  Rain, heavy rain, storm and overcast at noon and dusk keep the hull's texture
  (`gpu_render_underwater_hull_keeps_texture_in_rain`).
- **Academy start** (`tools/local/underwater-compare/academy_after.png`, game headless,
  stock navigation course, `--ticks 2 --yaw 0 --pitch -8 --distance 70`): the whole hull and
  the floor 20 m down; far water 63,87,97 against the screenshot of the original,
  15,24,29. The open-Atlantic views and
  this one disagree by about 2 stops; which table or depth makes the academy's water dark
  is open (`open-values.md`), so the academy is now much too bright and its floor pale.
- **Cost** of the exposure, caustics and underside changes: a few dozen ALU and eight hashes
  per under-water fragment of forward geometry, a mix per surface pixel seen from below; no
  pass, target or texture. 1920×1080 under water beside the boat, best of eight runs on a
  GPU shared with other work: 3.6 ms with the caustics, 3.2 ms without (within the run-to-run
  spread of 1-20 ms).
- **Cost** of the height probe: copies the displacement grids once per `set_ocean` (12 bytes
  per cell, ≈ 3 MB for 4 × 256²; the game's headless `set_ocean` measured 2.4 ms against
  2.3 ms before); the camera height search is 5 bilinear lookups per cascade; shading adds
  a few ALU per pixel; no new pass or target.
