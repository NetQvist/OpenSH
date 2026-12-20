# Rendering: under water, the water volume

With a sea set, the space below it is a water volume (`frame.wgsl`, "Water"; uniforms
`Frame.water` and `Frame.water_optics`). Its optics are `WaterLook::underwater`
(`UnderwaterLook`: extinction `c`, albedo `b/c`, daylight falloff `K_d`, per channel; the
fade with distance; the tint). The default is clear open-ocean (Atlantic, oceanic) water,
the values below, with stock's fade and no tint; the game sets them from the data ("From the
data"). The game's picture is two layers: everything fades in a straight line with its
distance into the far water, whose colour is the tables' `UnderwaterFogColor`, and a
see-through tint of the tables' up and down colours lies over the picture by the depth along
the view ("Tint"). No light falls off with depth: a hull is lit alike at 5 and at 150 m.

- **Camera below the surface**: `OceanPass` keeps a CPU copy of the cascades' displacement
  (`ocean::HeightProbe`) and finds the wavy surface height above the camera (fixed-point
  search for the reference point displaced onto the camera's `(x, z)`, 4 iterations).
  Add the hull map at the eye. During a crossing, `water_lens` measures both
  slopes of this combined surface by central differences over the near
  plane's bounding radius. The mesh follows that tangent out to the radius
  plus the first grid ring, easing back to the full wave by twice that
  distance. The correction fades over the same range vertically.
  `eye_underwater(dir)` and the tint's `waterline_cut` compare the near-plane
  point against the same tangent. This keeps the sky from showing through
  a gap under a sloping wave. The tint highlight still uses the ray's
  elevation above the true horizon. The periscope stations use this as is:
  their camera sits at the periscope's drawn head on the model (`game/rendering.md` Cameras), so a
  head under the water
  (scope rising, a wave over it, the boat below periscope depth) shows the under-water look
  and a head at the surface the split waterline; the own boat is drawn in every optic.
- **From the data** (`UnderwaterLook::from_fog`, `with_fade`, `with_tint`, called by
  `opensh_app::sea::WaterTables`):
  - the fade (`frame.wgsl` `water_fade`, `UnderwaterLook::fade`): `EnvData.Underwater.Fog`'s
    first two values are its start and end in the scene's unit of ten metres:
    stock and OAE −4 and 18, so a surface's
    own colour is a fifth faded at the eye (the fade starts 40 m behind it), half at 70 m
    and gone at 180 m; GWX's 15 ends it at 150 m (half at 55 m). In between a straight line;
    beyond the end only the far water shows. The third value is a packed colour, not a
    density, and like `Underwater.UpLight` / `DownLight` a start value the tables replace:
    not used. `FogDistances[].UnderwaterObjectsRelativeZMin/Max` are not used either
    (no use found);
  - the far water (`water_far`): what everything fades into and the empty background (the
    sky pass under water). For rising rays use the greater of the light scattered up to
    the surface and a level reference. That reference uses the horizontal projection of
    the view direction in the sun phase, keeping its length. This lets the bearing's
    influence fade smoothly to zero straight overhead. Normalizing the projection
    made a bright wedge converging on the zenith at dusk.
    `gpu_under_water_low_sun_has_no_zenith_seam` checks the central pixels at 130 m.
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
    floor is not raised to make it bluer. It is ours and
    lifts the fog colour only, not the tint;
  - daylight falloff `K_d` 0 (hulls take the tables' sun and ambient light at any
    depth, the fade depends on distance alone): the falloff's terms below ("Light falloff",
    "Light from above", the depth share of the pre-exposure, the surface's picture fading
    with the way down) act only on the default water;
  - the extinction `c` 0.0121 /m (`opensh_app::sea::UNDERWATER_EXTINCTION`, *ours*: the
    value once read from the fog's third value) shapes only the glow of a ray that meets the
    surface;
  - the exposure below is fitted to views beside a surfaced VIIC (*our fit*: the deep
    water about the fog colour's own display values by day).
- **Night**: the downwelling light counts the night sky's glow, the moonlit sky and the moon
  (`frame.wgsl`, `water_inscatter`), and at least `WATER_NIGHT_LIGHT` 0.009 (the renderer's
  units, the noon sun about 3; a fitted floor): a moonless night's water is a dim blue,
  not black.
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
- **Fog along the view ray** (`frame.wgsl` `water_fog`, `water_veil`; forward geometry, the
  terrain, particles, the ocean seen from below): `mix(color, far, fade(d))`, the far water
  `water_far` along the ray and the straight-line fade above. The light scattered into the
  far water, `L_in = b/4π · lum(E₀ · phase) · exp(−K̄·z_cam) · (1 − e^{−k·d}) / k` to infinity
  (`water_inscatter`, `k = c − K̄·dir.y`; the single scattering of the downwelling light:
  angle-dependent sun transmission and 93% of skylight, counted by its luminance, so the
  water's glow keeps the albedo's hue). The phase is boosted towards the refracted sun
  (water scatters strongly forwards), with a broad lobe (`3 cos⁴`) for a bright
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
