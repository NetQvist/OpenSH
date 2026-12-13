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
renderer.set_ocean(Some(&ocean))?;   // validates, builds mips, uploads; None = no sea
renderer.render_to_surface(&mut surface, &frame)?;
```

`set_ocean` keeps its state until called again, like the overlay. 1–4 cascades of equal
power-of-two resolution; texel layouts as `FieldGrids` (`documentation/ocean.md`). The
camera's world position is `origin + camera.xz`, reduced modulo each patch size in `f64` on
the CPU (`ocean::cascade_offset`), so the shader's `f32` texture coordinates are
camera-relative and exact anywhere in the world (tested 2,500 km from the origin).

- **Upload** (`PreparedCascade`): each grid gets a full mip chain (2×2 box, CPU) and a
  table of the slope variance each mip level no longer resolves (mean `h_x² + h_z²` of level
  0 minus that of the level). Two `texture_2d_array`s (layer = cascade), `Repeat` sampling,
  trilinear + 16× anisotropic. Format `Rgba32Float` when the adapter offers
  `FLOAT32_FILTERABLE` (requested if available), else `Rgba16Float` (converted on the CPU).
  A foam threshold is set on the CPU too: the Jacobian quantile (4096 fixed points, all but
  the smallest cascade) at the whitecap coverage of Monahan & O'Muircheartaigh (1980),
  `3.84·10⁻⁶ U^3.41` (≈ 0.1 % at 5 m/s, 1 % at 10, 4 % at 15), faded in between 3 and 4 m/s
  (no breaking below the onset wind of about 3 m/s; `ocean::WHITECAP_ONSET`, history). The
  foam ramps in over a Jacobian range around the threshold of at most 0.12, narrowed to
  the standard deviation of the sampled Jacobians: on a calm sea the Jacobian hardly
  varies, and a fixed 0.12 ramp put lacy foam on most of the surface at 1–2 m/s. Winds of
  10 and 15 m/s render as before (their spread exceeds 0.12).
- **Geometry**: a camera-centred polar grid (`ocean::polar_grid`): a centre vertex and rings
  of `segments` vertices, radius growing geometrically from 0.25 m to `max_distance`
  (100 km), radial step 3× the angular one (grazing views foreshorten it). One mesh, no
  seams or T-junctions; it does not rotate with the view. The vertex shader adds the summed
  cascade displacements, each sampled at the mip level of the local vertex spacing, so the
  mesh never aliases short waves; far away the mips reach the mean and the sea becomes a flat
  plane. Then `y −= d²/2R` on the map sphere (ADR 0014, `R` = 6,875 km, setting
  `curvature`), so the sea ends at the true horizon. Vertices beyond the camera's far plane
  are clamped just in front of it (reverse-Z), so a short `far` does not cut the sea.
- **Shading** (per pixel, all in the renderer's linear units, consistent with the sky):
  - normal `normalize(T_z × T_x)` and the Jacobian from the filtered grids (Tessendorf,
    "Simulating Ocean Water", 2001);
  - shading normal from the grids read one mip level coarser than the pixel footprint
    (`NORMAL_BIAS`; the slopes it drops count as unresolved), the smallest cascade's slopes
    at weight 0.55 and the middle one's at 0.7 (`ocean::DETAIL_WEIGHT`, `MID_WEIGHT`; the
    rest of their variance widens the glint). The smallest cascade is read twice, the second
    copy turned by 1.1 rad and scaled by 0.77, blended by a 50 m value noise with weights
    `a² + b² = 1` (slope statistics kept), so its 37.5 m patch does not repeat visibly.
    Together these replace the fine, high-contrast pattern of dashes and the bright/dark
    pixel speckle the full-resolution slopes drew at mid distance with soft, broad waves;
  - sky reflection by the water look's Fresnel curve `min + (max − min)(1 − cos θ)^p`,
    with the exponent widened by the unresolved slopes (`p·e^{−2.69σ}`, the exponent of
    Bruneton et al. 2010, eq. 15; their overall damping factor is left out, it made bridge
    views far too dark), times the sky radiance along the reflected ray from the atmosphere
    model (`atmosphere.wgsl`, 8 steps) with its elevation scaled by 0.5
    (`REFLECTION_FLATTEN`): the original's sea carries its pale horizon colour, not the
    deep blue of the upper sky (observed in screenshots of the original, `notes/observed/presentation/environment.md`, "Sea surface"; the flattening is our fit). No reflections of objects yet;
  - the reflected sky is averaged over a cone around the reflected ray, half-angle
    `√2·α` (`REFLECTION_CONE`: slope s.d. `α/√2` of the glint's roughness, doubled by the
    reflection) plus twice the turn of the shading normal across the pixel (its screen
    derivatives): the cloud deck is read at the mip of the cone's footprint on the deck,
    and the broken clouds' edge is widened by the density's spread inside that footprint
    (`wx_cloud_level_filtered`: edge `√(0.3² + (2.5σ)²)`, σ from the map's R² channel),
    so the result is the share of the footprint under cloud, not a threshold of its mean.
    The reflected sky also passes the weather's fog out to 200 km as the sky pass draws
    it, so rays near the horizon carry the visible horizon's colour. Before (observed screenshots under broken cloud): one sharp ray per pixel through the
    rippled normals turned the sea into a pixel-sharp mask of flat grey (cloud) and dark
    navy (gap) blotches at every distance, and dotted white lines at grazing views; the
    unfogged far deck behind the horizon drew thin dark lines on wave faces turned away
    from a low eye. Stills before/after in `tools/local/game/water/`
    (`before_*`/`after_*`, viewer `--demo --ocean --weather partly|overcast|storm`);
    `gpu_render_ocean_cloud_reflection_has_no_hard_split` (640×360, broken cloud, 5/8/12
    m/s, looking 30° down from 12 m and 3° down from 3 m: neighbours jumping by more than
    8 sRGB levels were 4.4–8.2 % of the sea before, 0–0.3 % after; limit 1.5 %);
  - sun glint: GGX with `α²` = unresolved slope variance of the pixel footprint (table above,
    by the footprint's mip level per cascade) + sub-grid ripples (Cox & Munk 1954 total
    `0.003 + 5.12·10⁻³ U` minus what the grids hold, at least 0.002) + the sun disc. Distant
    and small-scale waves therefore widen the glitter path instead of flickering (after
    Bruneton, Neyret & Holzschuch, "Real-time Realistic Ocean Lighting using Seamless
    Transitions from Geometry to BRDF", 2010);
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
    teal to dusky blue under an orange sun); light through thin wave crests (green, 0.3 of
    the earlier guess, stronger above the mean height and looking towards the sun);
  - whitecaps where the Jacobian is below the threshold, broken up by three octaves of
    tiling value noise (faded to their mean where a pixel covers their cells; even a
    whitecap's core stays lacy, and far away about half covered, so no solid white sheets);
    where the waves are filtered away, their average coverage instead; lit as a diffuse
    surface (albedo 0.8), at most 75 % opaque. No foam memory over time yet (ADR 0015
    Deferred);
  - sun shadows from the cascades (`sun_shadow`), on the sun glint, the body and the foam;
    the water body keeps 60 % of the sun's light under a hull's shadow (`BODY_SHADOW_LIGHT`,
    *our choice*: light entering the water round a shadow scatters under it, so a shadow on
    deep water only greys it; fully dark, a tower's shadow read as a black blot beside the
    hull at a low sun);
  - sea haze: the colour fades into the reflected (flattened) sky with distance,
    `1 − e^{−d/15 km}` (`SEA_HAZE_DISTANCE`, fitted), so the sea meets the sky without a
    seam even without weather fog;
  - aerial perspective: the sky model integrated along the view ray to the surface (8 steps),
    so the sea fades into the horizon haze of the same sky.
- **Water look** (`WaterLook`, `Renderer::set_water_look`): `light`, `dark` and `haze`
  colours (sRGB `0..1`, display colours as the data has them) and `reflect_min`,
  `reflect_max`, `fresnel_power`. The renderer divides the body colours (linear) by the
  haze's luminance and scales them by `π·L_horizon/E` of the frame's clear-sky light
  (`ocean::body_scale`: the sky 1.5° above the horizon, 4 azimuths, over the sun and sky
  irradiance; cached per lighting), so a body of that reflectance shows the colour's
  brightness relative to the horizon, as the data's colours do, at every sun height and
  exposure. Default: the original's noon sea as observed in screenshots of the original, `notes/observed/presentation/environment.md` (36,55,61 steep, horizon
  165,177,187; dark 18,33,36 a guess), reflectance 0.02 straight down, 0.9 at grazing,
  exponent 10 (fitted like the data mapping below).
  - From the data (`opensh_app::sea::WaterTables`, `notes/formats/env.md`): the sea
    region's `EnvColors` table (`WaterLightColor` → `light`, `WaterDarkColor` → `dark`,
    `FogColor` → `haze`, blended by sun altitude; weather type 0 clear, 1 broken cloud, 2
    overcast/storm, our mapping), `EnvData.ReflBias` → `reflect_min`, the wind band's
    `ReflIntensity` → `reflect_max`, `EnvData.FresnelCoef` → `fresnel_power` (our reading,
    fitted to observed screenshots of the original above; stock: 0, 0.9, 10).
  - The game sets it every frame in `sky::MissionSky::apply` (region at the mission origin,
    sun elevation, wind); the viewer once from the Atlantic table at the `--sun-*` or
    `--clock` sun.
- **Sky at the edge**: with the ocean drawn, the sky shader clamps rays below the horizon to
  just above it, so MSAA edge samples at the horizon show horizon sky, not the sky's ground.
- **Boats** intersect the water through the depth test; water inside an open hull is not
  removed (no hull masking yet).
- **Underwater**: see "Under water" below.
- **Quality** (`OceanSettings`): `segments` 256 (cheap) / 512 (default) / 1024; `foam` 0
  turns foam off; `curvature`; no ocean at all = `set_ocean(None)`.
- **Cost of the water look**: one more derivative sample (the turned copy), a
  value noise and a few ALU per pixel, paid for by 8 instead of 12 reflection steps;
  `body_scale` 4 CPU sky evaluations when the lighting changes. Measured on a GPU shared
  with other jobs (no ocean 3.6–9 ms between runs), so only bounds: the sea's share at 512
  segments was 0.9–1.1 ms before and 0.6–1.4 ms after in the same test; no change beyond
  that noise.
- **Cost** (RTX 4090, Vulkan, 1920×1080, MSAA 4x, 10 m/s, eye 10 m; `stress_render_ocean_cost`):
  frame + readback 1.98 ms without the sea; the sea adds 0.16 ms (256 segments, ≈ 0.09 M
  triangles), 0.28 ms (512, ≈ 0.37 M) and 0.42 ms (1024, 1.45 M). `set_ocean` ≈ 2.3 ms on
  the CPU per frame (mips, variance tables, foam quantile, ≈ 8.4 MB of `Rgba32Float` texels
  incl. mips; 4.2 MB as `Rgba16Float`). The CPU FFT itself (`evaluate_into`) is 5–12 ms
  (`documentation/ocean.md`), so the game should run it off the render thread.
- **Screenshots**: `cargo run --release -p opensh-render --example ocean_shot --
  ../tools/local/ocean` writes 12 PNGs (5/10/15 m/s, noon and 8° sun, eye 10 m and 50 m, a
  67 m box at 150 m). Checked by eye: horizon haze matches the sky, no seams or visible
  tiling at the horizon, glitter path towards a low sun with the box's shadow on the water,
  whitecaps at 15 m/s, almost none at 5 m/s.
- **Wakes** are part of the ocean shading (see "Effects").
- **Comparison with the original** (`tools/local/render/ocean/cmp_*.jpg`, observed shots
  of the original stock game, beside ours from similar views;
  `crop_side_before_after.jpg` the mid-distance speckle before and after): steep water,
  its gradient to mid distance and the soft wave shading match within a few levels (calm,
  noon: 27,43,52 vs 32,51,58 near, 50,72,90 vs 46,66,76 at mid distance); our sky is a
  deeper blue and the weather haze whiter, so the far sea is brighter and bluer than the
  original's; at 7 m/s our whitecaps still show where the original has none.
- **Not yet**: reflections of boats and the coast (screen-space/planar), refraction, foam
  persistence (wake foam is analytic, see "Effects"), GPU FFT and GPU mips, shallow water and
  shorelines, aerial perspective on other geometry, ocean on the `Background::Color` path
  reflects the flat `sky_color`.
