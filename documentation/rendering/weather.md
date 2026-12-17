# Rendering: weather and night

## Weather and night

Fog, clouds, rain and snow, and the night sky (`opensh_render::weather`,
`shaders/weather.wgsl`, `shaders/precip.wgsl`, `pass/precip.rs`). Off by default: a frame
without `set_weather` and `set_night_sky` is unchanged.

### Storm lighting

During rain, the drifting cloud map shapes cloud-base shading and distant
rain curtains. Sampling upwind by the estimated fall time tilts the curtains
downwind. Finer variations near the surface suggest blowing sea mist within
900 m. These are lighting approximations. They leave fog extinction and
the configured visibility unchanged.

### API and the game's per-frame call

```rust
// Once per frame, before render_*:
let sky = opensh_core::astro::sky_state(t, &observer, Refraction::Standard);
let lighting = Lighting::daylight(sky.sun.direction(), SkyDesc::default());
renderer.set_weather(Some(&Weather {
    time_s: sim_time_s,            // rain fall and cloud drift
    origin: camera_world_xz,       // f64 world position of the render origin (clouds stay put)
    ..Weather::from_mission(&MissionWeather { fog, clouds, precip, wind_heading_deg,
                                              wind_speed, sea_type, month })
}));
let lst = greenwich_mean_sidereal_time_deg(t) + observer.longitude_deg;
renderer.set_night_sky(Some(&NightSky::new(sky.moon.direction(), latitude_deg, lst)));
// Data cloud textures once after start-up (see below):
renderer.set_cloud_textures(Some(&broken), Some(&overcast))?;
```

- `Weather` (plain data, `Copy`): cloud cover 0..1, `CloudKind` (Broken, Overcast, Storm:
  optical depth 10 / 24 / 60, base 1500 / 700 / 450 m, map tile 7 / 12 / 12 km), cloud base,
  fog visibility (m, Koschmieder 3.912 / V) and fog scale height, `PrecipitationKind` (None,
  Rain, Snow) and intensity 0..1, surface wetness 0..1, wind vector (m/s, towards), time and
  origin. `Weather::preset(WeatherPreset)`: clear, partly, overcast, fog, rain, storm, snow.
  `Weather::effective_visibility_m()` is the sea-level visibility from fog, precipitation and
  spray together, computed by `opensh_core::visibility` (shared with the simulation); the
  game hands it to the simulation's visual sensors (`SensorEnvironment.visibility`,
  `opensh::sky::sensor_visibility`) so detection and picture agree.
- Changing weather: `Weather::cloud_mix` 0..1 blends the deck's optical depth and overcast
  look toward the next heavier `CloudKind` (`CloudKind::heavier`, `Weather::deck_of(deck)`,
  `cloud_optical_depth`, `overcast_blend`), so the deck thickens without a step; the cloud
  map tile stays the lighter kind's until the deck is fully overcast (one change of tile size,
  7 to 12 km, at that point). The game builds the frame's `Weather` from the simulation's
  `WeatherView` every snapshot (`opensh::sky::view_weather`: kind and mix, cloud base, fog
  height 400 to 200 m as the fog thickens from 20 to 5 km, wetness, wind) and blends the
  water looks of the two neighbouring weather types (`sky::weather_index`); the sea's
  spectrum is rebuilt in the simulation's small wind steps (`simulation/sensors-light-weather.md` "Weather").
- `NightSky::new(moon_direction, latitude_deg, local_sidereal_time_deg)`: moon direction
  (engine frame) and the star field's rotation (`weather::celestial_rotation`: celestial
  north pole at the latitude's elevation over north, rotated by the LST). The moon's phase
  is not passed: the disc is shaded from the true sun and moon directions.
- `WeatherSettings` (`set_weather_settings`): clouds, precipitation density 0..1, rain
  ripples, stars, fog patches; `WeatherSettings::LOW` turns the costly parts off (an even
  fog and the light stay).
- `Weather::fog_patches` (`opensh_core::fog_patches::FogPatches`, default `NONE`) and
  `Weather::fog_reference` (world x/z where `visibility_m` is the fog): the fog thickens and
  thins by position ("Fog patches" below).
- `weather_lighting(&Lighting, Option<&Weather>, Option<&NightSky>) -> Lighting`: the
  lighting the renderer uses under the weather (dimmer, greyer sky and ground light under
  a deck, moonlight); for callers that need the same values on the CPU.
- `Renderer::set_cloud_textures(broken, overcast)`: the data's cloud textures for
  weather types 1 and 2 (the sky scene's `Clouds` controller's `CloudTextures` in
  `data/Misc`, `opensh_app::clouds::texture_paths`; `notes/formats/sky-scene.md`);
  without them a procedural 256² map is used. The map packs R = broken-cloud density from
  the first texture's alpha, equalised so that cover c leaves the densest c share of the
  sky clouded; G = overcast detail (luminance, percentile-normalised); B = macro noise;
  A = R² (mips average every channel independently, `mipmap::generate_unweighted`, so a
  mip's `A − R²` is the density's variance inside its texel).
- `Renderer::set_cloud_tile(metres)`: one repeat of the cloud map as the data's cloud dome
  maps its texture (`CloudsTilingFactor` over the dome's planar mapping, a model unit 10 m:
  stock 13.1 km, OAE 62.9 km, GWX 32.5 km); the game sets it with the data sky. Without
  it the deck kinds' own 7 / 12 km (*guess*).

### Clouds from the data

- **The data's cloud layer** (`Renderer::set_cloud_layers`, `opensh_app::clouds::CloudMaps`,
  `weather::cloud_layers`): the sky scene's `CloudTextures[0..3]` (`Senin`, `Nori00`,
  `Nori01`, one per weather type; `notes/formats/sky-scene.md`) as a texture array (binding 9
  of the frame group, `cloud_thin_tex`; resampled to the largest edge, at most 2048; a
  missing or fully clear texture is a clear layer). Under the data's sky it replaces the
  deck (`weather.wgsl` `wx_layer_*`, `WeatherUniforms::layer`), with the flat and the
  volumetric clouds alike:
  - the texture of the weather type in force (`SkyLook::weather_type`, the same continuous
    index as the colour tables: cover from 0.4 → type 1, the overcast deck → type 2), its
    own RGB × the tables' `CloudsColor` shown as the sky picture's colours are
    (`ds_display`), its opacity its alpha as stored; blended to the next type through the
    data's `CloudsTransition` wipe (`wx_wipe_share`, as the deck's change);
  - mapped as the data's cloud dome maps it: the dome mesh's UV radius by elevation
    (`CloudDome::rings` × `CloudsTilingFactor`, a table of 32 elevations, `ds_cloud_ring`)
    along the dome's UV axes over the horizontal direction (`CloudDome::axes`), drifting
    with the wind as the deck; so overhead one repeat spans much of the sky and towards the
    horizon the texture is squeezed into long flat streaks;
  - faded into the band's colour (the tables' `FogColor`) by the data's clouds fog: the
    sky scene's `CloudsRelativeZMin/Max` of the weather's fog level (continuous,
    `opensh_core::visibility::fog_level_of`, the two levels around it blended) as a range
    fog over the cloud dome's own distance by elevation (`CloudDome::distances` over the
    far distance `EnvData.Camera[1]`; `data_sky::cloud_fog_share`, a table of 32
    elevations, `ds_cloud_fog`; *our reading*, `notes/formats/sky-scene.md`, "Fog
    distances"). Stock's dome lies beyond every level's end, so its layer is all fog and an
    opaque overcast becomes the fog's colour, as the original's overcast sky is its
    `FogColor`; GWX's dome lies before every level's start, so its streaks keep their
    contrast even in heavy fog, as in the original; OAE's fogs only in heavy fog. Without
    the data's ends (no dome or no table) the layer is seen through the weather's fog along
    the view instead. The sky picture behind it is not fogged. The volumetric clouds take
    the same fog (`clouds.md`, "The data's cloud layer": by the elevation of each column's
    base, so stock's volume is its `FogColor` too);
  - in front of the sun disc; the cloud banks in front of it.
  The sea reflects it × `CloudsReflection` (`SceneParameters[type][0]`, lerped by weather
  type); the sun's light and the cloud shadows take its opacity towards the sun at
  `p` (`wx_layer_shadow`), scaled so the mean is the deck's mean sun transmittance. The
  volumetric clouds take their coverage and hue from it (`clouds.md`, "The data's cloud
  layer"): a ray meets the volume's clouds where the flat layer draws its clouds; the
  secondary view, the reflection and the shadows read the flat layer under either setting.
  The model sky (no data) keeps the deck. With the clouds off (`CloudQuality::Off`) the
  layer is not drawn at all (`WeatherUniforms::layer` zero): no clouds in the sky, the
  reflection or the shadows.
- **Cloud colour** (`WaterLook::clouds`, the tables' `CloudsColor` by sun height and weather
  type): the light on the deck takes that colour's hue at its own luminance
  (`weather::cloud_hue`, all of the hue, each channel at most 2 × the luminance): white by
  day (no change), pink at sunset (stock 175, 124, 122 at 2°), blue-grey at night.

### Mission keys → `Weather` (`Weather::from_mission`)

| Key (`notes/formats/mis/README.md`) | Level names (menu strings) | Mapping | Confidence |
|---|---|---|---|
| `Fog` 0..3 | None, Light, Medium, Heavy | visibility 20 / 12 / 10 / 2.1 km; level 0 haze scale height 400 m, levels 1..3 sea fog 200 m | names Likely (order of strings); distances **guess** (20 km = the simulation's default visibility; history for thick fog) |
| `Clouds` 0..2 | Clear, Partial, Overcast | cover 0 / 0.5 / 1; 2 → overcast deck | Likely |
| `Precip` 0..2 | None, Medium, Heavy | intensity 0 / 0.5 / 1, rain; any rain raises cover to ≥ 0.85 (overcast deck; heavy → storm deck); rain visibility 12 → 1.5 km, wetness 0.5–1 | names Likely; physics of rain visibility; deck rule **guess** |
| `SeaType` 150 + month not June–Sept. | — | snow instead of rain (visibility 4 → 0.5 km) | **guess** (no snow string or texture in the data) |
| `WindHeading`, `WindSpeed` | — | wind towards the heading (as the game's sea); rain slant, cloud drift, spray haze above 11 m/s (full at 25 m/s, 2.5 km) | towards/from Unknown; spray **guess** |

`FogRand`, `CloudsRand`, `PrecipRand`, `WindRand` and `WeatherRndInterval` (weather changes
during the mission) belong to the simulation; the renderer only draws the current state.

### Shading

- **Fog** (all passes): three exponential height layers (fog/haze, precipitation up to the
  cloud base, wind spray, 25 m) with an analytic optical depth along the ray; in-scattered
  light = sky, ground and the light under the clouds (isotropic) plus a Henyey–Greenstein
  forward lobe around the sun, so fog takes the horizon's colour (observed in screenshots of the original,
  `notes/observed/presentation/storm.md`). Applied to geometry, terrain, the ocean (whose reflected sky is
  already fogged), particles (premultiplied) and the sky (rays out to 200 km).
  The clear day's haze is drawn whole (`HAZE_DRAWN_SHARE` 1, `weather::drawn_fog_extinction`):
  the sky is the data's picture, not fogged, and the original's far sea fades into its band
  (with the model's sky a share below 1 keeps the sky blue down to the band); and the fog
  layer's depth times `d / (d + R)` (`R` in `fog2.w`), so the near view keeps its contrast.
  The clear day's haze has `R` = 0.3 × its visibility (`FOG_NEAR_SHARE`); from fog level 1
  on `R` = 3 × the visibility `V` (`FOG_NEAR_RANGE`) and the extinction is raised by
  (1 + R / V), so a dark object keeps 2 % of its contrast at exactly `V`, the watch's range
  (`weather::drawn_fog`; between the clear day and level 1 log-log in the visibility). One
  table for picture and sensors: `opensh_core::visibility::FOG_LEVEL_VISIBILITY_M`, 20 /
  12 / 10 / 2.1 km; at night × the data set's night fog distance factor (OAE,
  `WeatherView::night`, the watch's too; the fog layer's height follows the fog level
  alone). Level 1 is observed (the original's fog 1 fades the sea to about 2 %
  contrast at 12 km); levels 2 and 3 follow the data's sea fog ends (`EnvSim.FogDistances[]`
  `SeaRelativeZMax`, stock 0.2 / 0.15 / 0.035, `notes/formats/env.md`), level 2 eased from
  9 to 10 km because the original's fog 1 and 2 look alike near the boat. `FOG_NEAR_RANGE`
  is *our fit* to the original's fog-1 profile (the sea's share of fog 0.05 at 1.2 km, 0.73
  at 6.2 km; ours 0.05 and 0.69, a little more in between). The horizon stays a line in
  fog 1 and 2 and the sea keeps its teal near the boat, as observed
  (`notes/observed/presentation/daylight.md`).
- <a id="fog-patches"></a>**Fog patches** (`fog_patch_grid`, `weather.wgsl`
  `wx_patch_*`; `simulation/sensors-light-weather.md`, "Weather"): the fog layer's extinction is
  multiplied by `factor(reference) / factor(p)` of `opensh_core::fog_patches` (the same
  field the lookouts' sighting ranges read), so the fog drawn at `Weather::fog_reference`
  is `visibility_m` and elsewhere `visibility_m × factor(p) / factor(reference)`. The game
  passes the simulation's weather at the player's boat (its fog patch included) as
  `visibility_m`, the snapshot's `WeatherView::fog_patches` and the boat's position as the
  reference (`opensh::sky::view_weather`, `sky::player_xz`); the fronts' own variation of
  the fog between there and elsewhere is not drawn (one fog for the frame, as before). The
  CPU fills a 48 × 48 grid of the patch value on a lattice of 1250 m in the pattern's own
  coordinates (world less its drift) round the camera, in `f64`; it is refilled only when
  the camera is 6 cells from its middle or the scenario's pattern changes (a refill never
  changes a value; a drifting pattern needs none), and the frame uniform carries it with the
  render origin's place in it, the patchiness × ln 3 and the reference's factor (so the
  patches follow the weather every frame). The shader averages the multiplier at four
  points along the view ray (out to 29 km, and on an upward ray to three of the layer's
  scale heights), weighted by the layer's density there, and scales the fog layer's optical
  depth by it: for geometry, terrain, the sea and its reflections, particles and the sky.
  Precipitation and spray stay even. Off (`WeatherSettings::fog_patches` false, `LOW`, or
  flat patches): one fog. Test `gpu_fog_patches_thicken_and_thin_the_fog_by_place` (two
  blocks at 3 km behind thicker and thinner patches fade differently, alike without them;
  the same picture through another render origin), `fog_patch_grid::tests`.
- **Haze colour from the data** (`weather::haze_light`): with a water look set
  (`Renderer::set_water_look`, the game's colour tables by sun height and weather type) the
  isotropic in-scattered light takes 60 % of the hue of the look's `haze` (the tables'
  `FogColor`, `notes/formats/env.md`) and at least the brightness of the clear sky 1.5° above
  the horizon (mean of four azimuths) × the clouds' mean transmittance; in fog (from level 1,
  `weather::fog_share`, log-linear from the clear day's haze) also at most that brightness
  (`HAZE_OVER_HORIZON` 1, *our fit*: the original's fogged sea fades to the horizon sky's
  colour, ours had faded to a brighter white). In fog the share of the hue rises to all
  of it (by `fog_share`, for a colour of luminance 0.03 and up, `HAZE_FULL_HUE_LUMA`; *our
  choice*): the original's heavy fog and storm haze are the tables' `FogColor` as stored
  (`notes/observed/presentation/clouds.md`). The hue is capped at
  1.4 per channel (per unit luminance, `HAZE_HUE_MAX`): the night tables' pure blue drew a
  bright blue band on a night horizon the original shows near black. The original's horizon
  shows that colour (pale blue-grey by day, grey under a deck, blue at dusk; observed by an agent
  playing the original stock game, `notes/observed/presentation/daylight.md`); ours had been grey-white by day and
  darker than the sea at dusk. Without a water look the physical colour stays.
- **Clouds** (the `Flat` setting, and everywhere but the main view's sky with `Volumetric`,
  `clouds.md`; the data's cloud banks on top, `sky-banks.md`): one 2.5D deck on a sphere
  shell at the cloud base, ray-intersected per pixel
  (sky) or per reflection (ocean: averaged over the reflected rays' cone, below). Optical depth from the map ×
  kind; opacity 1 − e^−τ, light under it two-stream diffuse transmittance 1 / (1 + 0.1125 τ)
  of the light on top (sun at the deck, sky, moon), greyed towards the overcast
  tint observed in storm screenshots of the original (sRGB ≈ 80, 85, 97), plus a forward-scattered sun rim on thin
  edges. Far away the deck fades into the sky dimmed by its mean transmittance. Cloud
  shadows: the sun's (and moon's) ray to the deck base, e^−0.6τ, on objects, terrain, the
  sea's glint and body light, and particles. The lighting (`sky_color`, `ground_color`)
  and the mean direct sun are dimmed and greyed by cover × deck on the CPU. At night the
  deck takes only the moonlight away: the night's base glow (twilight and the moonless sky,
  which stand in for the dark-adapted eye) stays, greyed, blended in with the sun's depth
  below the horizon (full at 12°; `weather::night_share`). *Art direction*: the original's
  storm night is as bright as its clear night; the physical deck dimmed it 10–20 ×, beyond
  the exposure limit, and the frame went black. The overcast deck is seen at 1.2 × the
  light it passes down (`OVERCAST_DECK_RADIANCE`, scaled by the overcast texture's share; the
  deck as bright as the horizon under it) and the frame's exposure falls to 0.75 under a full
  overcast deck (`OVERCAST_EXPOSURE`). With the sun high (none below 15°, all from 35°,
  `OVERCAST_SUN`) the sky pass alone (not the reflection, not the light passed down) draws a
  dry overcast sky at 0.45 (`OVERCAST_SKY_SEEN`, in `stars_y.w`; its share falls with the
  precipitation's intensity and with fog, `fog_share`): the original's overcast noon sky is
  84, 97, 107 over a sea like ours, where ours was 130, 141, 150 (*our fit*,
  `notes/observed/presentation/daylight.md`, "Sixth round"). Only with the model's sky: the
  data's sky is shown as stored (its overcast band the tables' `FogColor`, the original's
  sky), so the renderer clears `stars_y.w` there. The object fill under the deck has its
  own scale (`lighting.md`, "Fill light").
- **Haze towards the sun**: the fog's sun forward-scattering (Henyey–Greenstein 0.6) is drawn
  only in fog (times `fog_share`): the clear day's haze is as bright towards the sun as away
  from it, as the original's horizon is (the tables' `FogColor`, 166, 176, 187 both ways at
  08:00 and 16:00; ours was 207 into the sun; *our fit*, daylight comparison), and not
  under the data's sky, whose fog is the tables' colour as stored (the original's heavy
  fog towards the sun is not brighter: `notes/observed/presentation/clouds.md`).
- **Rain and snow**: GPU particles (no buffers; position from a hash of the instance
  index, wrapped in a 24 m (rain) or 16 m (snow) box around the camera, falling at
  5.5–9 m/s or 0.7–1.3 m/s. Snow drifts with 0.7 × the wind. Rain starts with
  wind × |wind| / 45 m/s (`wx_rain_velocity`). From 6 to 15 m/s it blends to
  50–80% of wind speed, fastest-falling drops drifting least. These response
  fractions are visual approximations. Rain: camera-facing streaks the length of 30 ms of motion
  (`STREAK_TIME`), fading in from 1.5 to 4 m from the eye (`RAIN_NEAR`), so they stay short
  (a few per cent of the picture's height), core opacity 0.5 (`RAIN_ALPHA`), radiance 1.6 ×
  the sky's, rising by 16 × at night (`RAIN_NIGHT_GAIN`, full with the sun 12° down: the
  original's night rain is clearly lit). In daylight the data sky's haze band
  sets a minimum glint of 1.45 × its radiance. Drop widths range from 65% to
  135% of the nominal width, with larger drops falling faster.
  Snow: soft flakes with a little sway. At least 1.2 px
  wide with coverage alpha, occluded by the depth buffer, not under water. Up to 80 000 drops
  (many short streaks evenly over the picture, as observed) / 16 000 flakes × intensity ×
  `precipitation_density`. Rain on the sea: animated ring
  ripples in the normal and less glint (anchored to the world: the cells repeat every
  1017.5 m, `RIPPLE_PERIOD_M`, and the frame's `anchor` carries the render origin reduced
  by that period); wet surfaces: darker diffuse, smoother (roughness
  towards 0.12). The mean drop velocity determines which sides get wet in
  wind. Decks retain water even in strong winds and sheltered surfaces keep
  a quarter of the film. On models the film reflects the haze band where
  the reflection faces skyward, strongest at grazing angles.
- **Night**: the moon's light (art-directed: 4·10⁻⁴ of the sun's top-of-atmosphere value ×
  the phase law 10^(−0.4 (0.026|α| + 4·10⁻⁹ α⁴)) × `NightSky::moon_light_scale`, warm tint;
  the scale is 1 except where the data set has a moon light multiplier, OAE's 3.2 × the
  sky's share by cloud cover, from the simulation's `WeatherView::night`,
  `simulation/sensor-factors.md`; the disc keeps its radiance) lights objects, terrain and
  the sea (moon glint) and scatters in the same atmosphere model (8 steps); the disc has
  the real radiance (2.1·10⁻⁶ of the sun), Lommel–Seeliger shading from the true sun
  direction (so the phase is right), a few maria and earthshine. The moonless sky has an
  art-directed glow tuned to the night sky observed in screenshots of the original (`notes/observed/presentation/environment.md`; sRGB ≈ 4, 5, 7 at the exposure
  limit). Stars: a procedural catalogue in a celestial cube map (192 cells per face edge,
  3.2 % filled, about 7 000 stars, magnitudes from N(<m) ∝ 10^(m/2)), splatted as one-pixel
  Gaussians, rotated with latitude and sidereal time, dimmed by the air and hidden by
  clouds. Twilight glow (`weather::twilight_glow`, *art direction*): a direction-less
  radiance added with the night glow (so to the sky, the sea's reflections, the water body's
  scale and the ambient), 1.5·10⁻³ of the sun's top-of-atmosphere value at 4° below the
  horizon, × 1.35 per degree higher, fading out above −2…+2° (the sky model takes over) and
  between −10° and −12.5°, in the hue of the tables' `FogColor`. The clear-sky model gives the
  sky almost nothing below 6° (and, by art direction, nothing once the sun is 3.5° down:
  `sky::twilight_scatter`, `sky.md`); the original's 03:00 (sun 9.5° down at the
  comparison's fitted position) is a blue-grey picture with the sky about 36, 50, 62, its
  22:00 (13° down) night (`notes/observed/presentation/daylight.md`). In the sky itself (the
  dome and its reflection in the sea, not the ambient, the water body or the water under the
  surface) the glow is raised up to 5 × (`twilight_sky_gain`, `TWILIGHT_SKY_GAIN`, full from
  6.5° to 7.7° below, none above 3° or below 10°; packed in `cloud_map2.w`): the original's
  21:00 (sun 6.9° down) has a bright blue-grey sky (86, 108, 120) over a dark near sea and
  a far sea reflecting that sky more brightly still (the sea's share: `ocean.md`, reflected
  sky).
- **Lightning, rain splashes, lens droplets, cloud transition**: `storm.md` (from the
  data's `Flash` controller, droplet map and transition mask).

### Values

| Constant | Value | Source |
|---|---|---|
| `FOG_LEVEL_VISIBILITY_M` | 20 / 12 / 10 / 2.1 km | level 0 guess; 1 observed; 2, 3 data ratios |
| `RAIN_VISIBILITY_M`, `SNOW_VISIBILITY_M` (light → heavy) | 12 → 1.5 km, 4 → 0.5 km | physics (typical ranges) |
| `SPRAY_WIND`, `SPRAY_VISIBILITY_M` | 11 → 25 m/s, 2.5 km | guess |
| Cloud optical depths, bases | 10/24/60, 1500/700/450 m | physics (typical cumulus, stratus, nimbostratus) |
| `OVERCAST_TINT` | 0.88, 1.00, 1.32 (linear) | observed in storm screenshots of the original |
| `MOON_LIGHT_RATIO`, `NIGHT_SKY_RATIO`, `STAR_RATIO` | 4·10⁻⁴; (1.4, 1.6, 2.0)·10⁻⁵; 4·10⁻⁷ | art direction tuned on observed screenshots of the original below at the auto-exposure limit of the time (`max_ev` 8; now 10, `lighting.md`); moon and blue lowered after the daylight comparison and the night bridge (the original shows no moonlit scene, near-grey night skies) |
| `TWILIGHT_AT_4`, `TWILIGHT_FALL_PER_DEG`, `TWILIGHT_END_DEG` | 1.5·10⁻³, 1.35, −12.5…−10° | art direction (daylight comparison) |
| `TWILIGHT_SKY_GAIN` | 5 (sun 6.5–7.7° down) | our fit (daylight comparison, 21:00) |
| `HAZE_DRAWN_SHARE`, `FOG_NEAR_SHARE` | 1, 0.3 | our fits (daylight comparison) |
| `FOG_NEAR_RANGE` | 3 × the visibility | our fit (fog profile) |
| `HAZE_OVER_HORIZON` | 1 | our fit (daylight comparison, fog) |
| `OVERCAST_DECK_RADIANCE`, `OVERCAST_EXPOSURE` | 1.2, 0.75 | art direction (daylight comparison) |
| `OVERCAST_SKY_SEEN`, `OVERCAST_SUN` | 0.45 (model sky only); sun 15° → 35° | our fit (daylight comparison, overcast noon) |
| `MOON_SUN_RATIO` | 2.1·10⁻⁶ | physics |
| `fog_patch_grid::SIDE`, `SPACING_M`, `RECENTRE_TEXELS`; `WX_PATCH_SAMPLES`, `WX_PATCH_REACH` | 48, 1250 m, 6 cells; 4, 29 km | our choice (the grid follows the patches' finer octave within a few per cent) |

### Cost

`cargo test -p opensh-render --release --test stress_weather -- --ignored --nocapture`,
1920×1080 over the sea with MSAA 4×, frame + readback (the readback is ≈ 2 ms of it):
no weather 2.32 ms, night sky 2.31, clear 2.37, partly 2.37, overcast 2.33, fog 2.34,
rain 2.45, storm 2.43, snow 2.46, storm on `WeatherSettings::LOW` 2.31 ms — the weather
costs ≤ 0.15 ms on the development GPU. CPU: `weather_lighting` ≈ 0.16 ms (the renderer
caches the moon's sky irradiance per 0.25° of moon elevation, so per frame it is less), plus
the horizon sky's four evaluations (`horizon_radiance`; 0.57 ms per fresh call in all,
measured on a busy machine; `WeatherState` caches them by sun direction and sky, so they run
only when the lighting changes). The sea's glint adds one GGX lobe per pixel and a soft cap.
The data's layers (`stress_weather_data_layers_cost`, clear weather): a 1024² clear-weather
cloud layer adds ≈ 0.06 ms; the sea's reflection picture costs nothing measurable (it
replaces the atmosphere model's reflected sky by one texture lookup).

### Viewer

`--weather clear|partly|overcast|fog|rain|storm|snow`, `--visibility M` (override),
`--clock HH:MM` (UTC; sun, moon and stars from `--date YYYYMMDD`, default 19410601, and
`--lat`/`--lon`, default 50 N 20 W), `--wind` (default from the preset). The existing
`--time` stays the sea clock in seconds (it also drives the rain and clouds), so the time
of day is `--clock`. `--clouds off|flat|volumetric` picks the clouds setting (`clouds.md`). The data's cloud textures are loaded with `--data`. The view azimuth
is −`--yaw`. Screenshots (`tools/local/weather/`, 1280×720, the 7C unit, ocean):

```
--weather clear --clock 12:00 --yaw 35 --pitch 8                       # noon.png
--weather clear --clock 05:10 --yaw 250 --pitch 8                      # dawn.png (civil twilight)
--weather partly --clock 20:50 --yaw 120 --pitch 8                     # dusk.png
--weather clear --date 19440606 --clock 03:30 --lat 45 --lon -10 --yaw 131 --pitch 4   # moon_low.png
--weather clear --date 19440622 --clock 02:00 --lat 45 --lon -10 --yaw 0 --pitch 3     # stars.png
--weather overcast|storm --clock 19:30 --yaw 35 --pitch 10 --time 10    # overcast.png, storm.png
--weather fog --clock 12:00 --yaw 35 --pitch 8                         # fog500.png
--weather rain --clock 12:00 --yaw 35 --pitch 8 --time 10              # rain.png
--weather snow --date 19420115 --clock 12:00 --lat 60 --yaw 35 --pitch 8 --time 10     # snow.png
```

Compared with the original's storm (observed screenshots, `notes/observed/presentation/storm.md`): flat blue-grey overcast
(ours ≈ 85, 88, 98 at the top), slanted white streaks over the whole view, horizon lost in
grey haze, no glint, no lightning (ours strikes in a full storm only, `storm.md`) — matching. Not matching yet: the original's night sea is
brighter than its sky (sRGB ≈ 9, 17, 24 against 4, 5, 7, `notes/observed/presentation/environment.md`); ours is darker
than the sky.

### Not yet

Cloud tops from above and god rays (the volumetric layer, `clouds.md`, is drawn in the main
view only), snow cover on surfaces, the data's clouds fog on the volumetric clouds (they
fade by the weather's fog, `clouds.md`), the contrast of the original's cloud layer (GWX's streaks and
storm masses are about twice ours, "Clouds from the data"; `missing.md`), the sea's night
colour (above).
