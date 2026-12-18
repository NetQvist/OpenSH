# Rendering: ocean water look

Part of `rendering/ocean/README.md`.

- **Water look** (`WaterLook`, `Renderer::set_water_look`): `light`, `dark` and `haze`
  colours (sRGB `0..1`, display colours as the data has them), `ambient` and `sun` (the
  tables' `AmbientLightColor` and `SunLightColor`: the hue of the outdoor fill and of a low
  sun, `rendering/lighting.md` "Fill light"; black for none) and `reflect_min` (the bias added at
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
