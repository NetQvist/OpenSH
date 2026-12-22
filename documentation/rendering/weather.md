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
the configured visibility unchanged. The sky and the sea take one value along
a bearing (`wx_air_light`), so no line shows at the horizon. The shafts, the
overcast colours in rain and the distant rain: `storm.md`.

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
  Rain, Snow; the game's weather never chooses snow, the kind is kept for tools) and intensity 0..1, surface wetness 0..1, wind vector (m/s, towards), time and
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
  north pole at the latitude's elevation over north, rotated by the LST);
  `NightSky::at_epoch(…, time)` also precesses the J2000 stars to the date (the game and the
  viewer use it, `sky.md` "Stars"). The moon's place
  in its cycle is `NightSky::moon_cycle` (0.5 full by default; the game sets it from
  `astro::MoonPhase::cycle`): it picks the data's phase tile.
- `WeatherSettings` (`set_weather_settings`): clouds, precipitation density 0..1, rain
  ripples, stars; `WeatherSettings::LOW` turns the costly parts off (the fog and the light
  stay). The fog is one everywhere (no patches).
- `weather_lighting(&Lighting, Option<&Weather>, Option<&NightSky>) -> Lighting`: the
  lighting the renderer uses under the weather (dimmer, greyer sky and ground light under
  a deck, moonlight); for callers that need the same values on the CPU.
- `Renderer::set_cloud_textures(broken, overcast)`: the data's cloud textures for
  weather types 1 and 2 (the sky scene's `Clouds` controller's `CloudTextures` in
  `data/Misc`, `opensh_app::clouds::texture_paths`);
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
  `Nori01`, one per weather type) as a texture array (binding 9
  of the frame group, `cloud_thin_tex`; resampled to the largest edge, at most 2048; a
  missing or fully clear texture is a clear layer). Under the data's sky it replaces the
  deck (`weather.wgsl` `wx_layer_*`, `WeatherUniforms::layer`), with the flat and the
  volumetric clouds alike:
  - the texture of the weather type in force (`SkyLook::weather_type`, the same continuous
    index as the colour tables: cover from 0.4 → type 1, the overcast deck → type 2), its
    own RGB × the tables' `CloudsColor` shown as the sky picture's colours are
    (`ds_display`), its opacity its alpha as stored; blended to the next type through the
    data's `CloudsTransition` wipe (`wx_wipe_share`, as the deck's change);
  - in volumetric mode, sampled at the drifting world coordinates of the
    volume's noise using the data's tile length (`clouds.md`). In flat mode,
    mapped by the dome mesh's UV radius by elevation
    (`CloudDome::rings` × `CloudsTilingFactor`, a table of 32 elevations, `ds_cloud_ring`)
    along the dome's UV axes over the horizontal direction (`CloudDome::axes`), drifting
    with the wind as the deck; so overhead one repeat spans much of the sky and towards the
    horizon the texture is squeezed into long flat streaks;
  - faded into the band's colour (the tables' `FogColor`) by the data's clouds fog: the
    sky scene's `CloudsRelativeZMin/Max` of the weather's fog level (continuous,
    `opensh_core::visibility::fog_level_of`, the two levels around it blended) as a range
    fog over the cloud dome's own distance by elevation (`CloudDome::distances` over the
    far distance `EnvData.Camera[1]`; `data_sky::cloud_fog_share`, a table of 32
    elevations, `ds_cloud_fog`; *our reading*). Stock's dome lies beyond every level's end,
    so its layer is all fog and an opaque overcast becomes the fog's colour, so the overcast
    sky is its `FogColor`; GWX's dome lies before every level's start, so its streaks keep
    their contrast even in heavy fog; OAE's fogs only in heavy fog. Without
    the data's ends (no dome or no table) the layer is seen through the weather's fog along
    the view instead. The sky picture behind it is not fogged. The volumetric clouds take
    the same fog (`clouds.md`, "The data's cloud layer": by the elevation of each column's
    base, so stock's volume is its `FogColor` too);
  - in front of the sun disc; the cloud banks in front of it.
  The sea reflects it × `CloudsReflection` (`SceneParameters[type][0]`, lerped by weather
  type); the sun's light and the cloud shadows take its opacity towards the sun at
  `p` (`wx_layer_shadow`), scaled so the mean is the deck's mean sun transmittance. The
  volumetric clouds take their coverage and hue from it (`clouds.md`, "The data's cloud
  layer"): a ray meets the volume's clouds where the flat layer draws its clouds; with them
  the secondary view draws the volume too, the sea reflects it and the shadows come from
  its own shadow map (`clouds.md`, "Reflection", "Shadows and light shafts").
  The model sky (no data) keeps the deck. With the clouds off (`CloudQuality::Off`) the
  layer is not drawn at all (`WeatherUniforms::layer` zero): no clouds in the sky, the
  reflection or the shadows.
- **Cloud colour** (`WaterLook::clouds`, the tables' `CloudsColor` by sun height and weather
  type): the light on the deck takes that colour's hue at its own luminance
  (`weather::cloud_hue`, all of the hue, each channel at most 2 × the luminance): white by
  day (no change), pink at sunset (stock 175, 124, 122 at 2°), blue-grey at night.

### Mission keys → `Weather` (`Weather::from_mission`)

| Key | Level names (menu strings) | Mapping | Confidence |
|---|---|---|---|
| `Fog` 0..3 | None, Light, Medium, Heavy | visibility 20 / 12 / 10 / 2.1 km; level 0 haze scale height 400 m, levels 1..3 sea fog 200 m | names Likely (order of strings); distances **guess** (20 km = the simulation's default visibility; history for thick fog) |
| `Clouds` 0..2 | Clear, Partial, Overcast | cover 0 / 0.5 / 1; 2 → overcast deck | Likely |
| `Precip` 0..2 | None, Medium, Heavy | intensity 0 / 0.5 / 1, rain; any rain raises cover to ≥ 0.85 (overcast deck; heavy → storm deck); rain visibility 12 → 1.5 km, wetness 0.5–1 | names Likely; physics of rain visibility; deck rule **guess** |
| `SeaType` 150 (Arctic) | — | its own colour tables; the same rain as elsewhere, never snow in any month | the data has no snow string, texture or effect |
| `WindHeading`, `WindSpeed` | — | wind from the heading (as the game's sea); rain slant, cloud drift, spray haze above 11 m/s (full at 25 m/s, 2.5 km) | from: *data* (the weather report's German line); spray **guess** |

`FogRand`, `CloudsRand`, `PrecipRand`, `WindRand` and `WeatherRndInterval` (weather changes
during the mission) belong to the simulation; the renderer only draws the current state.

### Shading

- **Fog** (all passes): three exponential height layers (fog/haze, precipitation up to the
  cloud base, wind spray, 25 m) with an analytic optical depth along the ray; in-scattered
  light = sky, ground and the light under the clouds (isotropic) plus a Henyey–Greenstein
  forward lobe around the sun, so fog takes the horizon's colour. Applied to geometry, terrain, the ocean (whose reflected sky is
  already fogged), particles (premultiplied) and the sky (rays out to 200 km).
  The clear day's haze is drawn whole (`HAZE_DRAWN_SHARE` 1, `weather::drawn_fog_extinction`):
  the sky is the data's picture, not fogged, and the far sea fades into its band
  (with the model's sky a share below 1 keeps the sky blue down to the band); and the fog
  layer's depth times `d / (d + R)` (`R` in `fog2.w`), so the near view keeps its contrast.
  The clear day's haze has `R` = 0.3 × its visibility (`FOG_NEAR_SHARE`); from fog level 1
  on `R` = 3 × the visibility `V` (`FOG_NEAR_RANGE`) and the extinction is raised by
  (1 + R / V), so a dark object keeps 2 % of its contrast at exactly `V`, the watch's range
  (`weather::drawn_fog`; between the clear day and level 1 log-log in the visibility). One
  table for picture and sensors: `opensh_core::visibility::FOG_LEVEL_VISIBILITY_M`, 20 /
  12 / 10 / 2.1 km; at night × the data set's night fog distance factor (OAE,
  `WeatherView::night`, the watch's too; the fog layer's height follows the fog level
  alone). Level 1 is *tuning* (fog 1 fades the sea to about 2 %
  contrast at 12 km); levels 2 and 3 follow the data's sea fog ends (`EnvSim.FogDistances[]`
  `SeaRelativeZMax`, stock 0.2 / 0.15 / 0.035), level 2 eased from
  9 to 10 km so that fog 1 and 2 look alike near the boat. `FOG_NEAR_RANGE`
  is *our fit* to the target fog-1 profile (the sea's share of fog 0.05 at 1.2 km, 0.73
  at 6.2 km; ours 0.05 and 0.69, a little more in between). The horizon stays a line in
  fog 1 and 2 and the sea keeps its teal near the boat.
- **Haze colour from the data** (`weather::haze_light`): with a water look set
  (`Renderer::set_water_look`, the game's colour tables by sun height and weather type) the
  isotropic in-scattered light takes 60 % of the hue of the look's `haze` (the tables'
  `FogColor`) and at least the brightness of the clear sky 1.5° above
  the horizon (mean of four azimuths) × the clouds' mean transmittance; in fog (from level 1,
  `weather::fog_share`, log-linear from the clear day's haze) also at most that brightness
  (`HAZE_OVER_HORIZON` 1, *our fit*: the fogged sea fades to the horizon sky's
  colour, ours had faded to a brighter white); not with the data's sky
  (`WeatherState::data_sky`), whose brightness and exposure hang on the haze: a cap there
  brightened the whole picture by a stop as fog came in. In fog the share of the hue rises to all
  of it (by `fog_share`, for a colour of luminance 0.03 and up, `HAZE_FULL_HUE_LUMA`; *our
  choice*): heavy fog and storm haze are the tables' `FogColor` as stored. The hue is capped at
  1.4 per channel (per unit luminance, `HAZE_HUE_MAX`): the night tables' pure blue drew a
  bright blue band on a night horizon that should be near black. The intended horizon
  shows that colour (pale blue-grey by day, grey under a deck, blue at dusk); ours had been grey-white by day and
  darker than the sea at dusk. Without a water look the physical colour stays.
- **Fog and the sky** (`weather.wgsl` `wx_sky_fog`, `sky.wgsl` and the sea's reflected sky):
  in fog (`fog_share`) the data's sky, clouds and banks are seen through the same fog layer
  as the sea, opaque at the horizon and thin overhead: fog 1 and 2 soften the horizon, fog 3
  hides the clouds, and the sea meets the sky in one colour. The clear day's haze leaves the
  sky as stored; in rain the rain's own veil does it. A fog bank's light loses 0.3 of its
  tint at fog level 1 and 0.7 at level 3 (`fog_grey`, `FOG_GREY`), as droplets scatter
  every colour alike, towards a grey slightly to the blue (`FOG_TINT`); the sun's glitter on the sea is dimmed by 2.5 × the fog layer's depth
  (`FOG_GLITTER_LOSS`). *Our choice*. `tools/frame_review.py --scenes fog-grid` draws every
  fog level under every sky.
- **Fog banks** (`weather.wgsl` `wx_fog_bank`, *our choice*): in fog (by `fog_share`) the
  layer is not even: low billows a few hundred metres across drift with the wind, up to 0.8
  thicker, the gaps 0.35 thinner, their light ± 0.1. Read from the cloud map at two places
  along the ray (repeat about 4.6 km), so banks pass each other as the view moves; none
  within 60 m of the eye. The visibility the sensors use is the level's. Heavy fog costs
  about 0.25 ms more than a clear day (2560×1440, RTX 4090). `Clouds` Off draws even fog.
- **Heights** (fog layers, cloud deck, air) are measured from the sea (`frame.wgsl`
  `eye_height`, `sea_height`; `anchor.y`), not from the render origin, which moves with the
  view and is the eye itself in the free camera.
- **Clouds** (the `Flat` setting, and everywhere but the main view's sky with `Volumetric`,
  `clouds.md`; the data's cloud banks on top, `sky-banks.md`): one 2.5D deck on a sphere
  shell at the cloud base, ray-intersected per pixel
  (sky) or per reflection (ocean: averaged over the reflected rays' cone, below). Optical depth from the map ×
  kind; opacity 1 − e^−τ, light under it two-stream diffuse transmittance 1 / (1 + 0.1125 τ)
  of the light on top (sun at the deck, sky, moon), greyed towards the overcast
  tint (*tuning*, sRGB ≈ 80, 85, 97), plus a forward-scattered sun rim on thin
  edges. Far away the deck fades into the sky dimmed by its mean transmittance. Cloud
  shadows: the sun's (and moon's) ray to the deck base, e^−0.6τ, on objects, terrain, the
  sea's glint and body light, and particles. The lighting (`sky_color`, `ground_color`)
  and the mean direct sun are dimmed and greyed by cover × deck on the CPU. At night the
  deck takes only the moonlight away: the night's base glow (twilight and the moonless sky,
  which stand in for the dark-adapted eye) stays, greyed, blended in with the sun's depth
  below the horizon (full at 12°; `weather::night_share`). *Art direction*: the
  storm night is as bright as the clear night; the physical deck dimmed it 10–20 ×, beyond
  the exposure limit, and the frame went black. The overcast deck is seen at 1.2 × the
  light it passes down (`OVERCAST_DECK_RADIANCE`, scaled by the overcast texture's share; the
  deck as bright as the horizon under it) and the frame's exposure falls to 0.75 under a full
  overcast deck (`OVERCAST_EXPOSURE`). With the sun high (none below 15°, all from 35°,
  `OVERCAST_SUN`) the sky pass alone (not the reflection, not the light passed down) draws a
  dry overcast sky at 0.45 (`OVERCAST_SKY_SEEN`, in `stars_y.w`; its share falls with the
  precipitation's intensity and with fog, `fog_share`): the target overcast noon sky is
  84, 97, 107 over our sea, where ours was 130, 141, 150 (*our fit*). Only with the model's
  sky: the data's sky is shown as stored (its overcast band the tables' `FogColor`), so the
  renderer clears `stars_y.w` there. The object fill under the deck has its
  own scale (`lighting.md`, "Fill light").
- **Haze towards the sun**: the fog's sun forward-scattering (Henyey–Greenstein 0.6) is drawn
  only in fog (times `fog_share`): the clear day's haze is as bright towards the sun as away
  from it, as the intended horizon is (the tables' `FogColor`, 166, 176, 187 both ways at
  08:00 and 16:00; ours was 207 into the sun; *our fit*, daylight comparison), and not
  under the data's sky, whose fog is the tables' colour as stored (heavy fog towards the
  sun is not brighter).
- **Rain and snow** (snow only for tools: the game's weather never chooses it): GPU particles (no buffers; position from a hash of the instance
  index, wrapped in a 24 m (rain) or 16 m (snow) box that wraps round the camera at world positions (`storm.md`, "Rain in the world"), falling at
  5.5–9 m/s or 0.7–1.3 m/s. Snow drifts with 0.7 × the wind. Rain starts with
  wind × |wind| / 45 m/s (`wx_rain_velocity`). From 6 to 15 m/s it blends to
  50–80% of wind speed, fastest-falling drops drifting least. These response
  fractions are visual approximations. Rain: camera-facing streaks the length of 30 ms of motion
  (`STREAK_TIME`), fading in from 1.5 to 4 m from the eye (`RAIN_NEAR`), so they stay short
  (a few per cent of the picture's height), core opacity 0.5 (`RAIN_ALPHA`), radiance 1.6 ×
  the sky's, rising by 16 × at night (`RAIN_NIGHT_GAIN`, full with the sun 12° down: night
  rain is clearly lit). In daylight the data sky's haze band
  sets a minimum glint of 1.45 × its radiance. Drop widths range from 65% to
  135% of the nominal width, with larger drops falling faster.
  Snow: soft flakes with a little sway. At least 1.2 px
  wide with coverage alpha, occluded by the depth buffer, not under water. Rain drops
  (`Weather::rain_drops_drawn`): the sky scene's `Rain` `DropsNumber` (*data*, 2000 in every
  set; `Weather::rain_drops`, set by `opensh::sky::MissionSky` and by the viewer with data
  roots from `opensh_world::storm::RainData`; a controller without the key reads as absent)
  × the drawn rain strength × `precipitation_density`, at
  most `MAX_RAIN_DROPS` 8000 (a performance cap, *ours*; also the full-strength count
  without the data): a count as large as the data may hold only meets the cap. Snow:
  16 000 flakes × intensity × `precipitation_density`. Rain on the sea: animated ring
  ripples in the normal and less glint (anchored to the world: the cells repeat every
  1017.5 m, `RIPPLE_PERIOD_M`, and the frame's `anchor` carries the render origin reduced
  by that period); wet surfaces: darker diffuse, smoother (roughness
  towards 0.12). The mean drop velocity determines which sides get wet in
  wind. Decks retain water even in strong winds and sheltered surfaces keep
  a quarter of the film. On models the film reflects the haze band where
  the reflection faces skyward, strongest at grazing angles.
- **Night**: the moon is a picture and lights nothing in stock and GWX. The moon's light
  (art-directed: 4·10⁻⁴ of the sun's top-of-atmosphere value × the phase law
  10^(−0.4 (0.026|α| + 4·10⁻⁹ α⁴)) × `NightSky::moon_light_scale`, warm tint) is on only
  where the data set has a moon light multiplier (OAE's 3.2 × the sky's share by cloud cover,
  from the simulation's `WeatherView::night`; the scale is 0 otherwise, so no light on
  objects, terrain or sea, no moon glint, no moonlit sky); with it it lights objects, terrain
  and the sea (moon glint) and scatters in the same atmosphere model (8 steps). The moon
  drawn under the data's sky is its picture (`sky.md`, "The moon"): the data's 4 × 4 phase
  atlas, the tile by the moon's place in its cycle (`NightSky::moon_cycle`), faded in as the
  sun sinks more than 10° below the horizon; without the data's sky the model's shaded disc
  (the real radiance 2.1·10⁻⁶ of the sun, Lommel–Seeliger shading from the true sun
  direction, a few maria and earthshine). The moonless sky has an
  art-directed glow tuned to a target night sky (sRGB ≈ 4, 5, 7 at the exposure
  limit). Stars, Milky Way, airglow and the twilight arch: the 5 044 real stars down
  to magnitude 6, binned by cell, rotated with latitude and sidereal
  time, dimmed by the air and hidden by clouds, the faint ones and the Milky Way washed out
  by moonlight and twilight (`weather::dark_sky_visibility`); each frame each star has a one in five chance of being drawn at a random 60-100 % of its size (the sky shimmers at the frame rate); all in `sky.md`, "Stars". Twilight glow (`weather::twilight_glow`, *art direction*): a direction-less
  radiance added with the night glow (so to the sky, the sea's reflections, the water body's
  scale and the ambient), 1.5·10⁻³ of the sun's top-of-atmosphere value at 4° below the
  horizon, × 1.35 per degree higher, fading out above −2…+2° (the sky model takes over) and
  between −10° and −12.5°, in the hue of the tables' `FogColor`. The clear-sky model gives the
  sky almost nothing below 6° (and, by art direction, nothing once the sun is 3.5° down:
  `sky::twilight_scatter`, `sky.md`); the target 03:00 (sun 9.5° down at the
  comparison's fitted position) is a blue-grey picture with the sky about 36, 50, 62, its
  22:00 (13° down) night. In the sky itself (the
  dome and its reflection in the sea, not the ambient, the water body or the water under the
  surface) the glow is raised up to 5 × (`twilight_sky_gain`, `TWILIGHT_SKY_GAIN`, full from
  6.5° to 7.7° below, none above 3° or below 10°; packed in `cloud_map2.w`): the target
  21:00 (sun 6.9° down) has a bright blue-grey sky (86, 108, 120) over a dark near sea and
  a far sea reflecting that sky more brightly still (the sea's share: `ocean/README.md`, reflected
  sky).
- **Lightning, rain splashes, lens droplets, cloud transition**: `storm.md` (from the
  data's `Flash` controller, droplet map and transition mask).

### Values

| Constant | Value | Source |
|---|---|---|
| `FOG_LEVEL_VISIBILITY_M` | 20 / 12 / 10 / 2.1 km | level 0 guess; 1 tuning; 2, 3 data ratios |
| `RAIN_VISIBILITY_M`, `SNOW_VISIBILITY_M` (light → heavy) | 12 → 1.5 km, 4 → 0.5 km | physics (typical ranges) |
| `SPRAY_WIND`, `SPRAY_VISIBILITY_M` | 11 → 25 m/s, 2.5 km | guess |
| Rain drops at full strength | `Rain` `DropsNumber` (2000) | data (sky scene) |
| `MAX_RAIN_DROPS` | 8000 drops | ours (performance cap) |
| Cloud optical depths, bases | 10/24/60, 1500/700/450 m | physics (typical cumulus, stratus, nimbostratus) |
| `OVERCAST_TINT` | 0.88, 1.00, 1.32 (linear) | tuning (storm look) |
| `MOON_LIGHT_RATIO`, `NIGHT_SKY_RATIO`, `STAR_RATIO` | 4·10⁻⁴; (1.4, 1.6, 2.0)·10⁻⁵; 4·10⁻⁷ (a magnitude-0 star; the night sky's own values, `sky.md` "Stars") | art direction tuned at the auto-exposure limit of the time (`max_ev` 8; now 10, `lighting.md`); moon and blue lowered after the daylight comparison and the night bridge (no moonlit scene, near-grey night skies) |
| `TWILIGHT_AT_4`, `TWILIGHT_FALL_PER_DEG`, `TWILIGHT_END_DEG` | 1.5·10⁻³, 1.35, −12.5…−10° | art direction (daylight comparison) |
| `TWILIGHT_SKY_GAIN` | 5 (sun 6.5–7.7° down) | our fit (daylight comparison, 21:00) |
| `HAZE_DRAWN_SHARE`, `FOG_NEAR_SHARE` | 1, 0.3 | our fits (daylight comparison) |
| `FOG_NEAR_RANGE` | 3 × the visibility | our fit (fog profile) |
| `HAZE_OVER_HORIZON` | 1 (model sky only) | our fit (daylight comparison, fog) |
| `FOG_GREY`, `FOG_TINT`, `FOG_GLITTER_LOSS` | 0.3 → 0.7 (fog 1 → 3); 0.90, 1.0, 1.10; 2.5 | our choice |
| `WX_BANK_TILE`, `WX_BANK_REACH`, `WX_BANK_THICK`, `WX_BANK_THIN`, `WX_BANK_LIGHT` | 4600 m, 1500 m, 0.8, 0.35, 0.10 | our choice |
| `OVERCAST_DECK_RADIANCE`, `OVERCAST_EXPOSURE` | 1.2, 0.75 | art direction (daylight comparison) |
| `OVERCAST_SKY_SEEN`, `OVERCAST_SUN` | 0.45 (model sky only); sun 15° → 35° | our fit (daylight comparison, overcast noon) |
| `MOON_SUN_RATIO` | 2.1·10⁻⁶ | physics |
| `MOON_FADE_START_DEG`, `MOON_FADE_END_DEG` | +10°, −10° (`data_sky.rs`) | none from 10° above, half at sunset, full from 10° below, a straight line between |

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

The intended storm look: flat blue-grey overcast
(ours ≈ 85, 88, 98 at the top), slanted white streaks over the whole view, horizon lost in
grey haze, no glint, no lightning (ours strikes only under a full overcast from April to early October, `storm.md`) — reached. Not reached yet: the night sea should be
brighter than its sky (target sRGB ≈ 9, 17, 24 against 4, 5, 7); ours is darker
than the sky.

### Not yet

Cloud tops from above and god rays (the volumetric layer, `clouds.md`, is drawn in the main
view only), snow cover on surfaces, the data's clouds fog on the volumetric clouds (they
fade by the weather's fog, `clouds.md`), the target contrast of the cloud layer (GWX's streaks and
storm masses should be about twice ours, "Clouds from the data"; `missing.md`), the sea's night
colour (above).
