# Rendering: ocean

## Ocean

The sea surface (ADR 0009 "Ocean", first version) from the spectral wave model of ADR 0015
(`opensh-ocean`, `documentation/ocean.md`). The renderer takes only plain grids
(`opensh_render::ocean`, `src/pass/ocean.rs`, `shaders/ocean.wgsl`); it does not depend on
`opensh-ocean` (only its tests and example do), so the wave model can change or run on the
GPU later without touching the render API.

**Per frame**, the caller (the game) does:

```rust
let grids = field.evaluate(time, threads);            // opensh_ocean::WaveField (renderer copy, ADR 0015)
let ocean = OceanFrame {
    cascades: grids.cascades.iter().map(|c| OceanCascade {
        patch_size: c.patch_size, resolution: c.resolution as u32,
        displacement: &c.displacement, derivatives: &c.derivatives,
    }).collect(),
    origin,            // DVec2: world (x, z) of the render frame's local origin (ADR 0014)
    sea_level: 0.0,    // local y of the mean surface
    wind_speed,        // U10 m/s: sub-grid ripples (Cox–Munk) and whitecap coverage
};
renderer.set_ocean(Some(&ocean))?;   // validates, prepares at once (mips, tables); None = no sea
renderer.render_to_surface(&mut surface, &frame)?;
```

The window does the preparation off the render thread instead (see "Upload"):
`OceanSet::build(&frame, &renderer.ocean_uploader(), prev)` on the sea worker for each grid
set, and per frame
`renderer.set_ocean_blend(Some(OceanBlend { a, b, w, origin, sea_level }))` with the two sets
around the shown time. Either call keeps its state until called again, like the overlay. 1–4 cascades of equal
power-of-two resolution; texel layouts as `FieldGrids` (`documentation/ocean.md`). The
camera's world position is `origin + camera.xz`, reduced modulo each patch size in `f64` on
the CPU (`ocean::cascade_offset`), so the shader's `f32` texture coordinates are
camera-relative and exact anywhere in the world (tested 2,500 km from the origin).

- **Preparation** (`OceanSet`, `PreparedCascade`): each grid gets a full mip chain (2×2
  box, CPU) and a table of the slope variance each mip level no longer resolves (mean
  `h_x² + h_z²` of level 0 minus that of the level). Two `texture_2d_array`s (layer =
  cascade), `Repeat` sampling, trilinear + 16× anisotropic. Format `Rgba32Float` when the
  adapter offers `FLOAT32_FILTERABLE` (requested if available), else `Rgba16Float` (packed
  on the CPU; `Renderer::ocean_texels` says which).
- <a id="upload"></a>**Upload** (`ocean/set.rs`, `pass/ocean/grids.rs`,
  `shaders/ocean_blend.wgsl`): the window's sea worker (`opensh-app/src/sea/worker.rs`) prepares
  every grid set it evaluates into an `OceanSet` with the renderer's `OceanUploader` (its
  device and texel format): the mips, the texels packed in the GPU's format and written
  from the worker thread into a mapped upload buffer (below), the variance tables, the foam
  samples, a CPU copy of the heights, and the second moments of the slopes and heights,
  also mixed with the set before it (`E[a·b]`). A frame hands the renderer the two sets
  around the shown time and the weight (`set_ocean_blend`: only the statistics are worked
  out, in microseconds; the render thread copies no texels). When a frame draws the sea, a
  new set's upload buffer is first copied into the set's own storage buffer on the GPU
  (`OceanSet::record_upload`, once per set), then a
  compute pass blends the two sets' buffers into the sampled textures (storage-written,
  every mip level and cascade, one dispatch per level), unless the same blend is already
  there. A set's buffer lives as long as the set (the worker holds up to eight sets ahead,
  ≈ 8.4 MB each at 3 × 256² `Rgba32Float`); a dropped set's buffer goes back to the
  renderer's pool (`SetPool`, up to four) for the next set. The upload buffers
  (`MAP_WRITE | COPY_SRC`) are a ring of their own (`Staging`): the worker takes a mapped
  one of the set's size (or makes one mapped at creation), copies the packed texels in and
  unmaps it; after the submission that copied from it the renderer maps it again
  (`OceanPass::after_submit`, after each of its submissions), and it comes back to the
  free list (up to six) once the GPU is done with it; a set dropped before it was shown
  hands its upload buffer back the same way. So the sets made every frame or two
  allocate and free no GPU memory and the queue holds no writes of theirs
  (`rendering/frame-cost.md`; test: the end of `gpu_ocean_blend_matches_the_cpu_blend`). The box filter is linear, so the blend of
  the mips is the mip of the blend; the blend's variances follow exactly from the moments
  (`(1 − w)² E[a²] + 2w(1 − w) E[ab] + w² E[b²]`; sets not built one after the other: blended
  linearly), the foam threshold from the blended samples, the heights from the blended
  probes. Frames match the old CPU blend byte for byte (`gpu_ocean_blend_matches_the_cpu_blend`).
  While motion vectors are on, a new blend first copies the displacement shown so far
  (every level) into a texture of its own: the previous frame's sea, for the waves' motion
  vectors (`ocean.wgsl` `vs_motion`, `temporal.md`, "Motion vectors").
  Frames that draw no sea (a room, a map over the view) upload and blend nothing; the next
  frame that draws it shows the sets of its own time (the worker keeps evaluating for the
  heights the effects and the world use).
  A foam threshold is set on the CPU too: the Jacobian quantile (4096 fixed points, all but
  the smallest cascade, each cascade averaged over a box of its cells about
  `WHITECAP_TEXEL` = 4 m wide, as the shader reads it) at the whitecap coverage of the wind
  (`ocean::whitecap_coverage`, *our fit* to the original, `notes/observed/presentation/sea-state.md`:
  none up to 3.5 m/s (`WHITECAP_ONSET`), 0.4 % at 5 m/s, 2 % at 8, 4 % at 10, 6 % at 12,
  9 % at 15, 13 % from 20; linear between; several times the open ocean's
  `3.84·10⁻⁶ U^3.41` of Monahan & O'Muircheartaigh 1980, 1 % at 10 m/s and 4 % at 15, which drew
  a few small specks where the original shows patches everywhere). Each set has its own
  wind below which there are none: stock 9, OAE 7, GWX 5 m/s (`WhitecapFoam::onset` from
  `opensh_app::foam::whitecap_onset` by the data profile; twoteam/behaviour_spec_two_team.md
  5.10 (A), no data key holds them); above it the table's coverage ramps in over 1 m/s
  (`ocean::whitecap_coverage_above`, `WHITECAP_ONSET_RAMP`, *our choice*: stock still 4 % at
  10 m/s, as observed). The onset is applied where the pass takes a blend
  (`OceanPass::set_blend`, the threshold worked out again for the lower coverage). The foam ramps in over a
  Jacobian range around the threshold of at most 0.12, narrowed to the standard deviation of
  the sampled Jacobians (on a calm sea the Jacobian hardly varies, and a fixed 0.12 ramp put
  lacy foam on most of the surface at 1–2 m/s). The same samples give the axis the waves run
  along (`FoamRamp::axis`, sign unknown: `atan2(⟨2 Dxz (Dxx + Dzz)⟩, ⟨Dxx² − Dzz²⟩)/2`),
  along which the whitecaps are smeared and streaked.
- **Geometry**: a camera-centred polar grid (`ocean::polar_grid`): a centre vertex and rings
  of `segments` vertices, radius growing geometrically from 0.25 m to `max_distance`
  (100 km), radial step 3× the angular one (grazing views foreshorten it). One mesh, no
  seams or T-junctions; it does not rotate with the view. The vertex shader adds the summed
  cascade displacements, each sampled at the mip level of the local vertex spacing, so the
  mesh never aliases short waves; far away the mips reach the mean and the sea becomes a flat
  plane. Then `y −= d²/2R` on the map sphere (ADR 0014, `R` = 6,875 km, setting
  `curvature`), so the sea ends at the true horizon. Vertices beyond the camera's far plane
  are clamped just in front of it (reverse-Z), so a short `far` does not cut the sea.
  The camera changes only the level of detail, not the sea: every lookup (vertex
  displacement, per-pixel slopes, Jacobian, foam noise, the wakes' patterns) is at a world
  point (`cascade_offset`), and the vertices sliding over the waves with the camera move
  the height drawn at a world point by about a tenth of the waves drawn there, under a
  pixel (a CPU mirror of the mesh, 10 m/s, 512 segments, the camera walked round a point
  at a fixed distance: 7 mm at 10 m, 14 mm at 30 m, 48 mm at 100 m, 45 mm at 300 m, waves
  0.35–0.53 m s.d.; `drawn_sea_at_a_world_point_hardly_moves_with_the_camera`; a vertex
  mip bias of 1.5 instead of 0.5 halves that but flattens the mid-distance waves by 15 %,
  1024 segments too, at four times the triangles).
- **Shading** (per pixel, all in the renderer's linear units, consistent with the sky):
  - normal `normalize(T_z × T_x)` and the Jacobian from the filtered grids (Tessendorf,
    "Simulating Ocean Water", 2001);
  - shading normal from the grids read one mip level coarser than the pixel footprint
    (`NORMAL_BIAS`; the slopes it drops count as unresolved), the smallest cascade's slopes
    at weight 0.55 and the middle one's at 0.7 (`ocean::DETAIL_WEIGHT`, `MID_WEIGHT`; the
    rest of their variance widens the glint). The smallest cascade is read twice, the second
    copy turned by 1.1 rad and scaled by 0.77, blended by 50 m value noise plus a
    finer world-anchored variation (128 cells per large patch, amplitude 0.4,
    filtered to zero with distance). The blend uses weights
    `a² + b² = 1` (slope statistics kept), so its 37.5 m patch does not repeat visibly.
    Together these replace the fine, high-contrast pattern of dashes and the bright/dark
    pixel speckle the full-resolution slopes drew at mid distance with soft, broad waves;
  - sky reflection by the water look's curve `bias + intensity · rise`, the bias (the data's
    `ReflBias`, scaled) added at every angle, not a floor, the intensity the wind band's
    `ReflIntensity` (twoteam/behaviour_spec_two_team.md 5.12 (A)), at most 1. The rise is
    the larger of `(1 − cos θ)^p` and the low angles' curve `1 / (1 + (e / 10°)^2.5)` of the
    view's elevation `e` over the facet (`REFLECTION_MOSTLY_DEG` 10: the sea mostly reflected
    sky from about 10° above the horizon down, fully at grazing; spec 5.12 (A), no data key;
    `REFLECTION_TAIL` 2.5, *ours*: water's own reflectance from 17° up, with no end:
    `under-water.md` "Circles round the camera"),
    with the exponent widened by the unresolved slopes (`p·e^{−2.69σ}`, the exponent of
    Bruneton et al. 2010, eq. 15) and the rise damped by `1 / (1 + 60 σ^1.5)` (their damping
    has 22.7; 60 is *our fit* to the daylight comparison with the original: the far sea
    reflects about 0.4–0.6 of the sky, so the clear sea stays dark teal up to a crisp
    horizon, the sea 30 px under the horizon at 0.37–0.40 of the sky's linear brightness
    against the original's 0.39–0.45, 0.91 before; σ is the slope s.d. of the unresolved
    slopes along the view, so the near, resolved water keeps the look's full rise), times the sky radiance along the reflected ray from the atmosphere
    model (`atmosphere.wgsl`, 8 steps) with its elevation scaled by 0.5
    (`REFLECTION_FLATTEN`): the original's sea carries its pale horizon colour, not the
    deep blue of the upper sky (observed in screenshots of the original, `notes/observed/presentation/environment.md`, "Sea surface"; the flattening is our fit). With the data's sky
    the reflected sky is instead the dome's reflection picture (`reflex_*`) along the same
    flattened ray (`sky.md`, "Sky from the data"). Hulls, buildings and the coast replace it where the
    reflection pass's picture shows them (`reflections.md`);
  - the reflected sky is averaged over a cone around the reflected ray, half-angle
    `√2·α` (`REFLECTION_CONE`: slope s.d. `α/√2` of the glint's roughness, doubled by the
    reflection) plus twice the turn of the shading normal across the pixel (its screen
    derivatives): the cloud deck is read at the mip of the cone's footprint on the deck,
    and the broken clouds' edge is widened by the density's spread inside that footprint
    (`wx_cloud_level_filtered`: edge `√(0.3² + (2.5σ)²)`, σ from the map's R² channel),
    so the result is the share of the footprint under cloud, not a threshold of its mean.
    The reflected sky also passes the weather's fog out to 200 km as the sky pass draws
    it, so rays near the horizon carry the visible horizon's colour. Through twilight
    (the weather's `twilight_sky_gain` above 1) the reflection instead sees the sky over
    the dark haze band, by `(gain − 1) / 4` (`TWILIGHT_REFLECTION_CLEAR`), and the glow's
    luminance, grey, once more per unit of the extra gain (`TWILIGHT_REFLECTION_EXTRA`: 9 ×
    the glow at the full gain where the dome takes 5 ×), tinted warm
    (`TWILIGHT_REFLECTION_TINT` 1.25, 1, 0.92 linear). *Our fit* to the daylight
    comparison's 21:00 (`notes/observed/presentation/daylight.md`): the original's far sea
    (76, 82, 89) is twice as bright as its horizon band, about 0.6 of the sky over it, and a
    warm grey; ours reflected the band (28, 41, 51), then a blue 70, 81, 90, now 76, 81, 89. Before (observed screenshots under broken cloud): one sharp ray per pixel through the
    rippled normals turned the sea into a pixel-sharp mask of flat grey (cloud) and dark
    navy (gap) blotches at every distance, and dotted white lines at grazing views; the
    unfogged far deck behind the horizon drew thin dark lines on wave faces turned away
    from a low eye. Stills before/after in `tools/local/game/water/`
    (`before_*`/`after_*`, viewer `--demo --ocean --weather partly|overcast|storm`);
    `gpu_render_ocean_cloud_reflection_has_no_hard_split` (640×360, broken cloud, 5/8/12
    m/s, looking 30° down from 12 m and 3° down from 3 m: neighbours jumping by more than
    8 sRGB levels were 4.4–8.2 % of the sea before, 0–0.3 % after; limit 1.5 %);
  - sun glint: none under the data's sky (`data_sky_reflects`: the sea reflects the data's
    `reflex_*` picture, chosen by the sun's height, whose painted glitter the ripples break
    up through the reflected rays; twoteam/behaviour_spec_two_team.md 5.13 (A); the
    original shows strong glitter where the tables' `SunReflectColor` is black,
    `notes/observed/presentation/environment.md`, so that colour no longer tints a
    highlight). On the atmosphere model's sky (no data sky, tools):
    GGX with `α²` = unresolved slope variance of the pixel footprint (table above,
    by the footprint's mip level per cascade) + sub-grid ripples (Cox & Munk 1954 total
    `0.003 + 5.12·10⁻³ U` minus what the grids hold, at least 0.002) + the sun disc. Distant
    and small-scale waves therefore widen the glitter path instead of flickering (after
    Bruneton, Neyret & Holzschuch, "Real-time Realistic Ocean Lighting using Seamless
    Transitions from Geometry to BRDF", 2010), plus a broad, faint lobe (`α² + 0.03`, weight
    0.35: the sheen round the glitter). The sum is softly capped
    at 2 × the luminance of the sky just above the horizon, falling towards steeper views as
    `(1 − sin depression)^8` (`g·C/(C + g)`, `GLINT_OVER_HORIZON`, `GLINT_CAP_VIEW_POWER`: the
    original's glitter is brightest just under the horizon and a dim sheen near the camera,
    sRGB 72–104 about 12° down at every sun height from 9.5° to 35°, where ours stayed at the
    cap down to the sun's mirror point, 148 at 08:00 and 205 at 18:00, now 94 and 115;
    "Sixth round" of the daylight comparison; the horizon luminance comes from the CPU in
    `frame.weather.night_sky.w`, clouds and the night and twilight glow included) and made
    half grey (`GLINT_NEUTRAL`: the stock tables' `SunReflectColor` is grey from 15° up).
    *Our fit* to the daylight comparison (`notes/observed/presentation/daylight.md`): the
    original's glitter is a broad silver sheen, never clipped; ours was a clipped white
    column at a low sun with the hull a black cut-out in it (the meter exposed for it). In
    fog (level 1 and up, × the fog share `thin.y`) the sun's glint is dimmed by the fog
    layer's transmittance along the sun's direction from the eye (*our fit*: the original
    shows no glitter in GWX heavy fog with the sun 6.8° up). Fires' glints are not capped;
  - moon glint (the moon's glitter path; only with a moonlit scene, i.e. where the set has its
    own moonlight, OAE: stock and GWX draw none, `weather.md` "Night"): the same GGX lobe for the moon's light (dimmed by
    the deck), softly capped on its own at 0.5 × the moonlight's illuminance (luminance of
    `frame.weather.moon_light`, `MOON_GLINT_OVER_LIGHT`, no fall towards steeper views) and
    made half grey: a silver column with the swell in it from the horizon to below the
    moon, a ship in it a dark cut-out. Under the sun's cap (2 × the night horizon, which is
    near black) the path was gone: full moon 21° up, 6 m/s, clear, the path 34 against the
    sea's 22 sRGB just under the horizon, now 56 against 25 with a boat at 700 m in it at
    2–3. *Our choice* (the original draws no moon, `notes/observed/presentation/daylight.md`):
    a clearly visible path that never clips; a low moon's path stays grey, not orange;
  - water body: mostly the water look's light colour, its dark colour mixed in looking
    straight down (mixed by `1 − 0.35 (n·v)²`, `STEEP_DARK`: the original's sea right below
    the camera is grey-teal, not dark), times 0.7–1.3 by the wave faces turned to or from
    the sun (`1 + 2(n·l − l_y)`: soft broad swells), as diffuse reflectance of sun + sky
    irradiance, times 1.6 (`BODY_GAIN`: the light the water scatters back up, the
    subsurface term of the Sea of Thieves talk, Ang, SIGGRAPH 2018, lumped into the body),
    times (1 − F). The look's colours are the colours seen, so the body is lit 80 % by the
    irradiance's luminance and 20 % by its tint (`BODY_NEUTRAL_LIGHT`): lit by the bluish
    overcast sky it turned navy instead of grey-teal. Fitted to screenshots of the original
    stock game under overcast (near water about 0.15 of the horizon sky's linear
    brightness, R:G:B about 0.65:0.9:1; `notes/observed/presentation/wake.md`, "Sea") and
    checked against the agent's daylight series (clear, low sun, night: the sea stays
    teal to dusky blue under an orange sun). At night the body's light takes half the
    outdoor fill's hue (`frame.weather.fill_tint`, the tables' `AmbientLightColor`, blue at
    night; `BODY_NIGHT_HUE` 0.5, blended in as the sun sinks to 12° below): the original's
    night sea is navy (10, 18, 24), the data's teal body colours alone left ours
    green-black (7, 16, 19; now 5, 16, 23; *our fit*); light through thin wave crests (green, 0.3 of
    the earlier guess, stronger above the mean height and looking towards the sun);
  - <a id="whitecaps"></a>**whitecaps** where the Jacobian of all but the smallest cascade is
    below the threshold, the Jacobian read no finer than 4 m texels (`WHITECAP_TEXEL`:
    whitecaps break on the larger waves' crests; read at full resolution they sat in rows
    on every 8–15 m wave's crest). The fold is also read 1.5 mip levels coarser at the same
    point, at weight 0.5 (`WHITECAP_HALO_BIAS`, `WHITECAP_HALO_WEIGHT`), so a breaking
    crest's foam lies in a soft halo round it (read 6 m either side along the waves, a thin
    crest drew two or three parallel dashes from above). The whitecap pattern below moves
    the cover's edge by up to 0.4 of a ramp (`WHITECAP_EDGE_NOISE` 0.8 × (pattern − ½)): the
    edge of a threshold on bilinearly read 4 m texels runs straight across each texel, and
    seen from above at 8 m/s the whitecaps drew as flat white triangles and diamonds. Inside,
    the cover ramps in softly with the fold. The normalised crest height shifts
    intermediate folds toward more cover at the lip and less in troughs, leaving
    zero and full folds unchanged (`smoothstep(0.25, 0.95)`, *our fit*: small soft
    patches on the crests) and is mottled by value noise in cells of about 4.2, 1.6 and
    0.8 m (weights 0.3, 0.3, 0.4). The turned middle octave offsets the finest by up
    to half a metre along the wave axis. Thin gaps retain 12% of the cover even in
    a dense fold. The data's `EnvSim.SeaFoam` (`opensh_world::SeaFoam`, handed over by
    `opensh_app::foam::whitecap` as `WhitecapFoam`, `Renderer::set_whitecap_foam`) shapes
    them: with `UseSlope` the cover is multiplied by a smoothstep of the face's slope angle
    (arc cosine of the normal's y, before the grazing correction) from `IncreaseAngleMin`
    to `IncreaseAngleMax` (radians, Likely), so gentle faces keep none; the data's foam
    frames (the wake foam's) are mixed into the pattern at 0.4 (`WHITECAP_TEXTURE_WEIGHT`,
    *our choice*), one tile per `TextureScale` metres, advancing `AnimationSpeed` frames
    a second (0 in the mod sets: the first frame stays). Without `SeaFoam` (default
    `WhitecapFoam`) the whitecaps are the folds alone.
    <a id="foam-rise-and-fade"></a>**Foam rise and fade**: `IncreaseSpeed` and
    `DecreaseSpeed` (`WhitecapFoam::rise`, `fall`: foam level gained and lost a second;
    stock 1.2 / 0.4, OAE 2.0 / 0.6, GWX 0.9 / 0.6) drive a foam history round the camera
    (`pass::ocean::foam_history`): 512 × 512 texels of 2 m, world-anchored, recentred in
    whole texels when the camera has moved 64 texels. Once a frame after the main view's
    grids are blended (`OceanPass::record_foam`, on the effects clock), a compute step
    (`ocean.wgsl` `foam_history_step`) moves each texel's level towards the folds' foam there
    (`whitecap_folds`, the fold with its halo, 0 … 1) by at most `rise·dt` up and
    `fall·dt` down; texels new to the map, a first step, a step of more than 2 s or a
    backwards clock take the folds' level. The shader adds the difference (`foam_lag`):
    where foam is still building the cover is lower, where a crest has passed it keeps at
    least the level held (stock: a full whitecap is gone about 2.5 s after its crest).
    The difference fades out over the map's outer tenth; beyond the map the foam is the
    folds' alone. Without rates (default `WhitecapFoam`) no history is kept. The picture
    thus depends on the frames before (a headless frame after a fresh start shows the
    folds alone). Above 10 m/s, foam streaks along
    the wind over the wave faces round the whitecaps. High, steep faces also
    shed foam as compression builds. Steepness uses the displaced normal before
    the grazing correction so looking away cannot trigger a breaker. Rough
    troughs lose up to 25% of surface light as a proxy for sky occlusion,
    fading with distance. Windrows thin in troughs, with a filtered 128-cell
    noise layer on the shortest cascade breaking up nearby foam. Streaks
    reach up to three ramps beyond the fold:
    the smallest cascade's noise averaged over 14 m along the axis, cut at 0.58–0.8,
    strength `ocean::foam_streaks` (0 at 10 m/s to 1 at 17 m/s, *our fit*; Beaufort 7–8:
    foam blown in streaks). Where the waves are filtered away, the average cover instead
    (coverage × (1.2 + 2 × streaks): the halo and the streaks add to it). Lit as a diffuse
    surface (albedo 0.8), at most 65 % opaque (`WHITECAP_OPACITY`: the original's whitecaps
    are translucent grey-white, not solid). Cost: eight texture reads per sea fragment (two
    textures of two cascades, here and blurred) and the streak noise above 10 m/s. No foam
    memory over time (ADR 0015 Deferred); the spray off the crests in a storm is drawn
    as particles (`effects/particles.md`, "Storm spray"). The cover is one function,
    `whitecaps`, drawn from above here and from below by `underside` (`under-water.md`,
    "The surface from below");
  - sun shadows from the cascades (`sun_shadow`), on the sun glint, the body and the foam;
    the water body keeps 60 % of the sun's light under a hull's shadow (`BODY_SHADOW_LIGHT`,
    *our choice*: light entering the water round a shadow scatters under it, so a shadow on
    deep water only greys it; fully dark, a tower's shadow read as a black blot beside the
    hull at a low sun);
  - aerial perspective: the sky model integrated along the view ray to the surface (8 steps),
    so the sea fades into the horizon haze of the same sky.
- **Water look** (`WaterLook`, `Renderer::set_water_look`): `light`, `dark` and `haze`
  colours (sRGB `0..1`, display colours as the data has them), `ambient` and `sun` (the
  tables' `AmbientLightColor` and `SunLightColor`: the hue of the outdoor fill and of a low
  sun, `lighting.md` "Fill light"; black for none) and `reflect_min` (the bias added at
  every angle), `reflect_max` (the rise's intensity), `fresnel_power`. The renderer divides the body colours (linear) by the
  haze's luminance (at least 0.008, `HAZE_LUMINANCE_FLOOR`: the night tables' near-black haze
  then leaves the night sea brighter than its sky, as observed) and scales them by `π·L_horizon/E` of the frame's clear-sky light
  (`ocean::body_scale`: the sky 1.5° above the horizon, 4 azimuths, over the sun and sky
  irradiance, both with the weather's direction-less glow added, the night sky and the
  twilight glow, `weather::twilight_glow`; under the overcast deck the scale goes to 1 with
  the deck's share, the deck being the even horizon light; cached per lighting, glow and
  deck), so a body of that reflectance shows the colour's
  brightness relative to the horizon, as the data's colours do, at every sun height and
  exposure. Default: the original's noon sea as observed in screenshots of the original, `notes/observed/presentation/environment.md` (36,55,61 steep, horizon
  165,177,187; dark 18,33,36 a guess), reflectance 0.02 straight down (the bias), intensity 0.9,
  exponent 10 (fitted like the data mapping below).
  - From the data (`opensh_app::sea::WaterTables`, `notes/formats/env.md`): the sea
    region's `EnvColors` table (`WaterLightColor` → `light`, `WaterDarkColor` → `dark`,
    `FogColor` → `haze`, blended by sun altitude; weather type 0 clear, 1 broken cloud, 2
    overcast/storm, our mapping), `EnvData.ReflBias` × `REFLECT_BIAS_SCALE` (0.1, our fit: OAE's 0.5 read as the reflectance itself made the whole sea a pale mirror of the sky; the spec adds `ReflBias` as it stands, its scale against ours unknown) → `reflect_min`, the wind band's
    `ReflIntensity` → `reflect_max`, `EnvData.FresnelCoef` → `fresnel_power` (our reading,
    fitted to observed screenshots of the original above; stock: 0, 0.9, 10).
  - The game sets it every frame in `sky::MissionSky::apply` (region at the mission origin,
    sun elevation, wind); the viewer once from the Atlantic table at the `--sun-*` or
    `--clock` sun.
- <a id="sea-by-position"></a>**Sea by position** (`Renderer::set_sea_scale`,
  `opensh_core::sea_scale`; `simulation/sea.md` "Sea by position"): the weather has no
  fronts, so the scale is 1 everywhere and the block is uniform; where a sea differed from the
  field's, the sea there is the field scaled by `s` in
  height *and* in length. The uniform carries the 12 × 12 corner values of a world lattice
  of 5 km cells round the player's boat (the snapshot's `sea_scale`) and the camera's
  position in it (`f64` on the CPU, so the scale is anchored to the world, never to the
  camera or the render origin); the shader blends the corners bilinearly at each vertex and
  pixel (`sea_scale_at`).
  - *Own wave lengths*: a fully developed sea of another wind is, to a good approximation,
    the same field scaled uniformly (Pierson–Moskowitz: the significant height and the peak
    wave length both go with the wind speed squared), so where the scale is `s` the waves
    are about `s` times longer as well as higher. `opensh_core::sea_scale::length_levels(s)`
    quantises the length to levels 2^(k/4) (`k` −8..8: ¼ to 4 times the field's,
    `LEVEL_RANGE`; beyond, the end level and only the height scales) and returns
    `[(length, amplitude); 2]`: the surface at world `p` is `Σ amplitude × D(p / length)`
    (the field's displacement `D` at the world position divided by the level's length,
    anchored to the world's origin), its slopes and the Jacobian's derivative terms
    `Σ amplitude / length × ∇D`, slope variances by the square. Nearer a level than a
    quarter of the step only that level is drawn (one sample; `LEVEL_BLEND`); between, the
    two levels round `s` are cross-faded by a smoothstep with weights `w`, and the
    amplitudes `s × w × length / √((w₀ length₀)² + (w₁ length₁)²)` keep the RMS height `s`
    (the two fields taken as independent). The first entry carries the larger weight; the
    second's amplitude is 0 where one level is drawn alone. At `s` = 1 (and within about
    ±4 % of it) the field is drawn at its own lengths: near the player's boat nothing
    changes. *Our simplification*: the time stays the field's, so a level's phase speed is
    off by √length (a longer level's waves run too slowly), and a level's foam threshold is
    the field's (the shape is similar, so whitecaps cover about the same share).
  - *Shader*: the uniform's `levels` hold, per level, the camera's texture offset in each
    cascade at `camera / length` and in the turned copy of the smallest cascade (worked out
    in `f64`, so every level is anchored to the world as the field is), and 1 / length. The
    vertex shader, the motion vectors and the foam's Jacobian read each level at its own
    mip (`log2(spacing / length …)`); the pixel shader reads the cascades with explicit
    gradients (`textureSampleGrad`; the level and the texture scale change from pixel to
    pixel) and reads the second level only where it has weight. The CPU's heights follow
    the same levels (`surface_height`, `displacement_at`, the game's
    `SeaGrids::sample_reference` and `displacement_reference`, set from the snapshot through
    `SeaWorker::set_scale` and `SeaUpload::apply`), so markers, spray and hulls agree with
    the drawn sea.
  - *Cost*: one bilinear lookup of the uniform per vertex and per foam or shading sample;
    the cascades are read twice only in the cross-fade bands between levels (no textures,
    no second field). Tests `gpu_ocean_scale_is_drawn_and_anchored_to_the_world` (uniform =
    as before; a rougher lattice changes the picture; the same world point through two
    render origins renders the same), `sea_scale::tests` (the levels' contract),
    `pass::ocean::tests` (level 0 is the field's offsets; each level anchored to the
    world).
- **Sky at the edge**: with the ocean drawn, the sky shader clamps rays below the horizon to
  just above it, so MSAA edge samples at the horizon show horizon sky, not the sky's ground.
- **Boats** intersect the water through the depth test; water inside an open hull is not
  removed (no hull masking yet).
- **Underwater**: see "Under water" below.
- **Quality** (`OceanSettings`): `segments` 256 (cheap) / 512 (default) / 1024; `foam` 0
  turns foam off; `curvature`; no ocean at all = `set_ocean(None)`.
- **Cost of the water look**: one more derivative sample (the turned copy), a
  pair of value noises and a few ALU per pixel, with 8 instead of 12 reflection steps;
  `body_scale` 4 CPU sky evaluations when the lighting changes. Measured on a GPU shared
  with other jobs before the finer noise (no ocean 3.6–9 ms between runs), so only bounds: the sea's share at 512
  segments was 0.9–1.1 ms before and 0.6–1.4 ms after in the same test; no change beyond
  that noise.
- **Cost** (RTX 4090, Vulkan, 1920×1080, MSAA 4x, 10 m/s, eye 10 m; `stress_render_ocean_cost`):
  frame + readback 1.98 ms without the sea; the sea adds 0.16 ms (256 segments, ≈ 0.09 M
  triangles), 0.28 ms (512, ≈ 0.37 M) and 0.42 ms (1024, 1.45 M). Preparing a set
  (`set_ocean`, or `OceanSet::build` on the worker) ≈ 2.3 ms of CPU (mips, variance
  tables, foam quantile, ≈ 8.4 MB of `Rgba32Float` texels incl. mips; 4.2 MB as
  `Rgba16Float`). The CPU FFT itself (`evaluate_into`) is 5–12 ms (`documentation/ocean.md`);
  the window runs both on the sea worker; its render thread's sea stage (handing over the
  blend) is 0.03–0.2 ms a frame, where preparing on the render thread cost 2.4–3.8 ms
  (best of three 1500-frame runs per scene, 1920×1080).
- **Screenshots**: `cargo run --release -p opensh-render --example ocean_shot --
  ../tools/local/ocean` writes 12 PNGs (5/10/15 m/s, noon and 8° sun, eye 10 m and 50 m, a
  67 m box at 150 m). Checked by eye: horizon haze matches the sky, no seams or visible
  tiling at the horizon, glitter path towards a low sun with the box's shadow on the water,
  whitecaps at 15 m/s, almost none at 5 m/s.
- **Wakes** are part of the ocean shading (see "Effects"); a moving hull's lee and its wake damp the short ripples (`WAKE_CALM_DAMP`; `effects/wake-foam-trail.md`, "Calm water beside the hull").
- **Comparison with the original** (`tools/local/render/ocean/cmp_*.jpg`, observed shots
  of the original stock game, beside ours from similar views;
  `crop_side_before_after.jpg` the mid-distance speckle before and after): steep water,
  its gradient to mid distance and the soft wave shading match within a few levels (calm,
  noon: 27,43,52 vs 32,51,58 near, 50,72,90 vs 46,66,76 at mid distance); our sky is a
  deeper blue and the weather haze whiter, so the far sea is brighter and bluer than the
  original's; at 7 m/s our whitecaps still show where the original has none.
- **Not yet**: refraction, wake foam
  persistence (wake foam is analytic, see "Effects"), GPU FFT, shallow water and
  shorelines, aerial perspective on other geometry, ocean on the `Background::Color` path
  reflects the flat `sky_color`.
