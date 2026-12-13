# Rendering: under water

## Under water

With a sea set, the space below it is a water volume (`frame.wgsl`, "Water"; uniforms
`Frame.water` and `Frame.water_optics`). Its optics are `WaterLook::underwater`
(`UnderwaterLook`: extinction `c`, albedo `b/c`, daylight falloff `K_d`, per channel). The
default is clear open-ocean (Atlantic, oceanic) water, the values below; the game sets them
from the data ("From the data").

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
- **From the data** (`UnderwaterLook::from_fog`, called by `opensh_app::sea::WaterTables`):
  - extinction `c` = `EnvData.Underwater.Fog`'s third value read as 1/m (0.0121 in all
    sets, **Low**, `notes/formats/env.md`), the same in every channel: half the contrast is
    gone at 57 m, 1 % is left at 380 m;
  - albedo: the colour set's `UnderwaterFogColor` (by sun altitude and weather) as the far
    water's colour: its luminance in linear light over the haze's, times
    `UNDERWATER_FOG_GAIN` 0.3, in the hue of its display values (`UNDERWATER_HUE_GAMMA`
    1.0); the in-scattered light counts the downwelling light by its luminance, so the far
    water shows the data's hue;
  - daylight falloff `K_d = 0.1 + 0.02 · ln(max/channel)` of the fog colour in linear light
    (`UNDERWATER_KD_BASE`, `UNDERWATER_KD_HUE`; stock noon: 0.13, 0.11, 0.10 /m): lit
    surfaces dim and take the fog's hue with depth; the water's own glow fades by the
    falloff's luminance;
  - the gain, hue exponent and falloff are fitted by rendering the academy navigation start
    (`tools/local/game/seafloor/`) against the owner's side-by-side screenshot of the
    original stock game (2026-12-12): far water 15,24,29, the floor 20 m down at about
    32,40,43, the hull and the floor in view, dark and grey-blue (guesses, `open-values.md`).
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
- **Light falloff** (Beer–Lambert): any lit point below the mean sea level is multiplied by
  `exp(−K_d·depth)` (forward pass), so hulls darken and turn blue-green with depth.
- **Surfaces under water** (`forward.wgsl`, `underwater_weight`, `water_environment`,
  `water_hemisphere`): below the mean sea level (blended in over the first 0.6 m) a
  surface's surroundings are the water, not the above-water sky and sea. Ambient light by
  the normal (`water_hemisphere`): Snell's window carries the whole sky's light, so a
  surface facing up gets the sky's ambient; the window's share of other orientations is
  the irradiance of a uniform cone (half-angle 48.2°) on a tilted surface
  (`window_share`, the horizon-clipped sphere-light form, Snyder 1996, history): about a
  fifth of the upward value facing sideways, none facing more than 138° from the zenith;
  the rest of the sphere is the water's glow (`water_inscatter` looking down). Before
  (2026-12-12) a linear blend by the normal gave a vertical side half the sky's light,
  and the GWX boats' hulls (one light-grey paint texture, sRGB mean about 130, over the
  whole hull and saddle tanks) came out pale blue-white from below, brighter than
  the water around them, while the stock boats' dark-green bottoms hid it; the side now
  takes the water's dim blue and only the deck facing the window stays light
  (`tools/local/game/gwxhull/`). The reflection is the sky inside
  the window (`cos θ > 0.666`, IOR 1.34, edge smoothed ±0.06) and the water's glow outside
  it (total internal reflection of the water below). Paint meets water, not air: its
  normal-incidence reflectance drops from 4 % to 0.3 % (`(1.5 − 1.34)² / (1.5 + 1.34)²`,
  history). Before (2026-12-12), a wet, glossy hull bottom seen from below at a grazing
  angle reflected the above-water sky at full Fresnel and showed as a smooth, pale
  blue-white shape (the owner's screenshot of the stock academy navigation course, the
  destroyer's hull near the surface beside the darker, deeper boat); the hull now shows
  its red bottom paint, dark (`tools/local/game/hullmat/`).
- **Fog along the view ray**: `color·exp(−c·d) + L_in`, with `L_in` the single scattering of
  the downwelling light (sun and sky just below the surface, ≈ 3 % reflected) along the
  ray, integrated analytically because the light at depth `z − s·dir.y` is
  `exp(−K̄·depth)`: `L_in = b/4π · lum(E₀ · phase) · exp(−K̄·z_cam) · (1 − e^{−k·d}) / k`,
  `k = c − K̄·dir.y`, with `K̄` the luminance of `K_d` and the light counted by its
  luminance, so the water's glow keeps the albedo's hue. The phase is boosted towards the refracted sun (water scatters
  strongly forwards). Applied to forward geometry, the ocean seen from below, and the sky
  pass (rays that hit nothing: `d` → ∞).
- **The surface from below** (`ocean.wgsl`, `underside`): the wave normal (from the same
  filtered grids) turned to the water side; inside Snell's window (refraction from
  IOR 1.34) the sky along the refracted ray and the sun as a lobe of the pixel's slope
  variance, times `(1 − F)·n²` (radiance gains n² entering the denser medium); outside it
  total internal reflection of the water below (its in-scattered light); Fresnel by Schlick
  on the air-side angle. Then the water between camera and surface. Waves break the window's
  edge into the familiar bright patches.
- Particles below the surface are dimmed by the water above them and, seen from below,
  fogged by the water between them and the eye (no weather fog there).
- **Not yet**: sun shafts (god rays), caustics on hulls, wakes fogged under water, the
  waterline meniscus, the underside of whitecaps and wake foam.
- **Academy start** (`tools/local/game/seafloor/academy_start_after.png`, game headless,
  stock navigation course, `--ticks 2 --yaw 0 --pitch -8 --distance 70`): the whole hull and
  the grey floor 20 m down in dark grey-blue water; far water 14,25,30 against the original's
  15,24,29. Still brighter than the original: the hull's underside and the floor (auto
  exposure +5.4 EV lifts the dark scene; the original's hull is near black).
- **Screenshots** (`tools/local/render/under/`, viewer `--ocean` with negative `--pitch`):
  5, 20 and 70 m below a Type VIIC and the camera crossing the surface; the game's external
  camera at the same depths.
- **Cost**: the height probe copies the displacement grids once per `set_ocean` (12 bytes
  per cell, ≈ 3 MB for 4 × 256²; the game's headless `set_ocean` measured 2.4 ms against
  2.3 ms before); the camera height search is 5 bilinear lookups per cascade; shading adds
  a few ALU per pixel; no new pass or target.
