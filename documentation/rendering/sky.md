# Rendering: sky

## Sky

A physically based clear-sky atmosphere (`opensh_render::sky`, `shaders/atmosphere.wgsl`,
`shaders/sky.wgsl`), after
S. Hillaire, "A Scalable and Production Ready Sky and Atmosphere Rendering Technique" (EGSR
2020), with the paper's Earth constants: planet radius 6360 km, atmosphere 100 km, Rayleigh
(scale height 8 km), Mie (1.2 km, Cornette–Shanks phase, g = 0.8), ozone absorption (tent
profile around 25 km).

- **Tables**, built once on the CPU (`sky::luts`, ≈ 55 ms in release) and uploaded as
  `Rgba16Float`; neither depends on the sun:
  - transmittance to the top of the atmosphere, 256×64, Bruneton's (altitude, view angle)
    parameterisation;
  - Hillaire's multiple-scattering term Ψ, 32×32 (sun angle, altitude), 64 directions × 20
    steps per texel, ground albedo 0.3 for the bounce.

  Texel centres sit on the unit coordinates 0 and 1 at the edges, on both sides.
- **Per pixel**: 24 raymarch steps (quadratic spacing) along the view ray: single scattering
  with the phase functions and table transmittance to the sun, plus σ_s · Ψ for multiple
  scattering, each step integrated exactly for a constant source. Rays into the planet end
  on the ground (`SkyDesc::ground_albedo`, a blue-grey sea stand-in where no ocean is drawn;
  with the ocean they are clamped to the horizon, see "Ocean").
  The sun disc (limb darkening) is added through the air. Its apparent radius is
  `SkyDesc::sun_angular_radius`, default 0.55° (`sky::DEFAULT_SUN_RADIUS_DEG`, about twice
  the real 0.27°, so it reads at game fields of view; our inference: the original also draws
  its sun larger than life, from a disc about 80 px across at 1920 px in the observed
  screenshots of the original, `notes/observed/presentation/environment.md`, field of view
  not known); its radiance is the sun illuminance over the disc's solid angle, so the size
  does not change the light, and is capped at 30 000 (half-float range). The viewpoint altitude is the camera's y, clamped to 1 m–90 km.
- **One model, two copies**: `sky.rs` (CPU) and `atmosphere.wgsl` (GPU, shared by the sky
  and the ocean through `integrate_scattering`) share constants and
  formulas and must be changed together. The CPU copy gives `Lighting::daylight`: sun colour
  = sun illuminance × transmittance at sea level; `sky_color` = sky-dome irradiance / π
  (cosine-weighted integral of the sky radiance over 128 directions); `ground_color` = ground
  albedo × (sun + sky irradiance) / π. Objects and background therefore agree at any sun
  height, including twilight. ≈ 0.15 ms per call once the tables exist.
- **After sunset** (`sky::twilight_scatter`, *art direction*): the model's scattered sunlight
  (sky, aerial perspective, the sky's ambient; the GPU through `frame.sun_illuminance`, the
  CPU in `radiance` and `aerial`) fades out as the sun sinks from the horizon to 3.5° below
  it (`TWILIGHT_SCATTER_DEG`). Once the sun is down the original's sky is the same
  blue-grey all round, where the model kept a pink glow over the set sun
  (`notes/observed/presentation/daylight.md`); the weather's twilight glow lights the sky
  from there on (`weather.md`).
- **Units**: `SkyDesc::sun_illuminance` defaults to 3.4 (white), which gives a noon sun colour
  close to the v1 default. A clear sky is physically much darker than sunlit surfaces (the
  shaded side of a hull gets ≈ 5–20 % of the sunlit side); auto-exposure ("Exposure")
  brightens such views, `--exposure` in the viewer multiplies on top.
- **Not yet**: aerial perspective on geometry in clear weather (the weather's haze stands in),
  a sky-view table for a cheaper per-pixel cost on weak GPUs (the cheap path today is
  `Background::Color`). Clouds, fog, moon and stars: "Weather and night". The sun position
  from date, time and place comes from `opensh-core::astro` (the viewer's `--clock`; the
  game from the simulation, ADR 0009).

MSAA 4x is used when the adapter supports it for `Rgba16Float` and `Depth32Float`, else 1x
with a warning (`RendererOptions::msaa_samples`). Samplers: trilinear, 16× anisotropic.
