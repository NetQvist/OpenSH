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

## Sky from the data

With the data's pictures set (`Renderer::set_sky_images`, `opensh_render::data_sky`; the
game: `opensh_app::sky_data`, `MissionSky` in `opensh::sky`) the sky pass draws the data
set's sky instead of the model's sky radiance (`notes/formats/sky-scene.md`):

- **Picture**: the sea region's sky dome picture (`SkyColors_*.dat`), two tiles blended by
  the sun's altitude through the sky scene's `EnvSim.Sky[]` keys (keys without a tile are
  passed over), mapped as the dome's fisheye (its ring table: elevation → distance from
  the tile's middle) and turned so the tiles' sun-side lobe faces the sun's azimuth. Its
  alpha lets the stars and moon through (the night tile is 0.21 opaque).
- **The moon**: the sky scene's `Moon` quad (half edge over `SkyObjRadius.MoonRadius` gives its
  angular size, 1.4° half-size in stock) with its 4 × 4 phase atlas (new moon first, full at
  tile 8; `SkyImages::moon`, an atlas layer like the sun's). The tile follows the moon's
  place in its cycle (`data_sky::moon_tile`, `NightSky::moon_cycle`); the picture's opacity
  follows the sun: none at 10° above the horizon, half at the horizon, full from 10° below, a
  straight line between (`moon_opacity`; twoteam/behaviour_spec_two_team.md 5.5 (A)); the sun's
  height is its only input, weather, cloud cover and fog do not change the disc's opacity (the
  cloud layer is drawn over it like over the rest of the sky; whether fog tints it is not
  settled, 5.5 (A?), so it is not), "up" towards the zenith,
  its radiance the old disc's. It lights nothing (`weather.md`, "Night"). Without the data's
  sky the model's shaded disc is drawn.
- **Haze band**: the sky scene's `fog` mesh and texture give the band's opacity by
  elevation (stock opaque at the horizon, 0.43 at 0.6°, gone at 2.6°), drawn in the colour
  tables' `FogColor` by sun height and weather type.
- **Brightness**: the data's colours are display colours; the band is drawn at the
  luminance of the haze the sea fades into at the horizon (the fog's light, `weather.rs`
  `sky_horizon`; with no weather the clear sky 1.5° up and the night glows) and the
  picture in proportion
  (`data_sky::horizon_scale`; the band colour's luminance floored at 2·10⁻³ for the night
  tables' near-black). So fog and the sea's reflection keep their calibration. The frame
  is then exposed to show the band as stored (`lighting.md`, "Exposure", display
  exposure), and the picture goes through the inverse of the tone curve
  (`frame.wgsl` `ds_tone_inverse`, scaled so the band's luminance is unchanged): every
  texel of the picture premultiplied by its alpha over black comes out on the screen as
  stored. That is the original's sky at every observed hour, its horizon band the tables'
  `FogColor` (`notes/observed/presentation/daylight.md`).
- **Sun**: the sky scene's `Sun` quad and texture (`sun_b.tga`'s alpha) at
  `atan(half edge × SunRelativeSize / SunRadius)` by sun altitude (stock 1.42° half-size by
  day, 2.37° at 4°; OAE 0.34° by day, 0.92° at the horizon; GWX 0.83°), in `SunColor` at
  `SUN_DISC_GAIN` 12 × the horizon (*our choice*: clipped white, as observed). The model's
  disc is not drawn.
- **Low sun** (`atmosphere.wgsl`, `ds_low_sun`): the dome and the sea's
  reflection both add forward scattering before the clouds. For this
  approximation the sun path starts one aerosol scale height above the sea.
  The existing transmittance table reddens the data's sunlight and the Mie
  phase function sets the angular spread. The effect fades with cloud cover,
  below the horizon and as the sun climbs above about 14°.
- **Halo and glare** (`pass/glare.rs`, `shaders/glare.wgsl`): `data/Misc/sunhalo.tga` as a
  sprite round the sun (half-size `HALO_SIZE` 6.5 sun quads, *fit to the observation*: disc
  about 80 px, halo 400–600 px at 1920 px) in `SunHaloColor` as stored × the data's halo fade (full at the sun's 0°, gone at −1°) ×
  the sun's transmittance (the data's cloud layer's opacity at the sun when it is drawn,
  else the deck's mean; none with the clouds off), added in display colours: the halo's sRGB value is added to the
  sRGB value of the sky behind it (the sky picture and band at the pixel, `ds_dome_stored`)
  and the pass adds the radiance that takes the pixel there (*our reading*: the original's
  halo brightens a sunset's sky as a screen-colour addition, a soft glow that runs into
  white near the sun; added as radiance the stored colours vanished in a bright sky). Drawn
  after the particles. The vertex shader reads the scene depth at 13 points over the sun's
  disc: the halo shows by the share nothing covers, so a hull, mast or the sea's horizon in
  front of the sun takes it away whole; the disc itself is hidden per pixel.
- **The sea's reflection** (`SkyImages::reflection`, the dome material's `specular` map
  `reflex_*`, `notes/formats/env.md`): the sea's reflected sky (`ocean.wgsl`
  `data_sky_reflected`) is that picture along the ray flattened as for the model's sky
  (`REFLECTION_FLATTEN` 0.5: the original's sea brightens towards the horizon), mapped
  over the dome as the sky picture is (same tiles by sun height, same turn to the sun,
  same brightness scale, the same inverse tone curve with its display value capped at
  0.6, `DS_REFLECTION_TOP`, so the painted glitter is not lifted far above the sky), its
  alpha over the
  night sky's glow, with the haze band, the cloud deck and the fog as the sky pass draws
  them; the water's own reflectance and the sun's glint stay (`ocean/README.md`). The picture is
  dark looking straight up and carries painted sun glitter on its sun side, so the sea
  near the sun's bearing glitters and the far sea away from it is darker than the sky.
  Without it (the viewer without data, a picture of another size) the sea reflects the
  model's sky.
- **Atlas**: the sky picture, the reflection picture and the sun texture (resampled into
  one tile) share one texture of the frame group (`data_sky::atlas`, layers of the
  picture's size stacked from the top; the layer indices ride in the uniforms' spare `w`s).
- **Clouds, fog**: with the flat clouds the data's cloud layer is drawn over the picture
  (each weather type's texture mapped as the data's cloud dome maps it, `weather.md`
  "Clouds from the data"), seen through the fog along the view (the data's clouds fog ends
  lie inside the cloud dome), in front of the sun disc; with the volumetric clouds the
  deck fades into the fog towards the horizon by its cover. The sea reflects the layer (or
  the volume's panorama, `clouds.md`) by `CloudsReflection` and its glint takes the tables' `SunReflectColor` (`ocean/README.md`). The
  picture itself is not fogged (the data's sky fog ends
  lie beyond the far distance) but in rain or snow, veiled towards the band's colour by
  the precipitation's own mist along the view (a drizzle a little, a storm wholly: the
  original's storm sky is the tables' `FogColor`, `notes/observed/presentation/clouds.md`).
  In fog the data's cloud banks over it fade into that colour (`sky-banks.md`). Under the
  deck the sun disc is drawn after the clouds and the precipitation's veil: a small crisp
  disc through heavy fog, as the original shows it.
- Below the horizon without an ocean the model's ground stays; under water nothing changes.

Without the pictures (the viewer without data, tests) the model's sky is drawn.

MSAA 4x is used when the adapter supports it for `Rgba16Float` and `Depth32Float`, else 1x
with a warning (`RendererOptions::msaa_samples`). Samplers: trilinear, 16× anisotropic.

## Stars

The night sky (`shaders/sky_stars.wgsl`, prepended to the sky pass only, its group 3) is
drawn behind the clouds, the haze band and the fog, under the data's sky picture where it
lets the night through (the picture's alpha) and over the model's night glow without it.
Graphics are our own choice here (the observer's rule): the aim is a clear night at sea as
the eye sees it. Its pieces:

- **The stars**: `opensh_core::stars::night_sky_stars` (`NIGHT_SKY_STARS`), the 5 044 real
  stars down to magnitude 6 (`FAINT_LIMIT_MAG`, the naked eye's limit on a dark night):
  right ascension and declination J2000 in degrees, visual magnitude, B-V colour index (0.6
  where the list has none). Source: the public star list `stars.6.json` of the d3-celestial
  project (BSD-3-Clause licence, Olaf Frohn), which carries the Hipparcos catalogue's data
  (ESA, free to use with credit); the file header carries the licence's full text, and so does
  `THIRD-PARTY-NOTICES.md` at the repository root. The table is generated from
  the list, not edited by hand.
- **Binning** (`weather::stars`, `star_grid`, made once into two read-only storage buffers by
  `pass::forward`): the sky is a cube of 6 × 32² cells of about 2.8° (arc-tangent mapped,
  `star_cell` and the shader's `sky_star_cell` share the arithmetic); every star goes into
  each cell within 0.5° of it (2.5° for the stars with a glow), so a pixel tests only the
  stars of its own cell (about 1.5 on average, a few more in the Milky Way). A test,
  `star_grid_finds_every_star_near_it`, checks that a point within the reach finds its star.
- **Each star** where `NightSky::celestial_to_world` puts it: `NightSky::at_epoch` carries
  the J2000 places to the mean equator and equinox of the date
  (`stars::precession_from_j2000`, the IAU 1976 angles, Meeus 21; about 0.8° along the
  ecliptic between 1941 and 2000), then `celestial_rotation` turns them by the latitude and
  the local sidereal time (the mean Greenwich sidereal time of the UTC clock + east
  longitude, `opensh::sky::SunClock`, at the mission frame's origin). A GPU test,
  `gpu_weather_named_stars_stand_where_the_textbook_puts_them`, aims a 4° camera at the
  textbook altitude and azimuth of named bright stars (Ursa Major from 47.5° N in October,
  Orion in December, the Southern Cross from 30° S) and finds each star within 0.25° of the
  centre; in the game's own stills every star to magnitude 4.5 stands within 2 pixels of its
  computed place (the bridge camera's field is the data's, about 60° high).
- **Brightness by magnitude**: a Gaussian 0.55 pixel wide (sub-pixel placement,
  anti-aliased) whose peak follows the physical 2.512 × per magnitude (`SKY_STAR_GAMMA` 1),
  set in units of the night sky's glow (`luminance(SKY_AIRGLOW)` × the star brightness, so the
  stars keep their place against the sky at the metered exposure): 6 × at magnitude 6
  (`SKY_STAR_FAINT_PEAK`, just over the sky). The peak is capped softly at 90 × (a short
  knee, `SKY_STAR_PEAK`, near display white at the moonless exposure, reached about
  magnitude 3): a brighter star keeps its light by a wider core instead, its area growing with
  the light over the cap, up to 4 × the width (`SKY_STAR_GROW_MAX`, Sirius). No point goes far
  over display white, so the bloom (no threshold) never spreads a star into a disc
  (`mistakes.md`). On a moonless bridge still the peaks read about 45 (magnitude 5-6), 105
  (4-5), 180 (3-4) and 200+ (brighter) of 255 over a sky of 13, the brightest several pixels
  wide; the stars to magnitude 2 carry 3-5 × the light of a magnitude-3 star on the screen
  (the tone curve's shoulder takes the rest). The brightest (below magnitude 1.5) have a
  faint glow, 6 % of the drawn core's light, 3 pixels wide.
  No crosses or spikes (the naked eye sees none). Colour from B-V (blue-white, white,
  yellowish, orange, red-orange), subtle and only on the bright stars (faint light is seen
  without colour; none from magnitude 4).
- **Shimmer** (twoteam/behaviour_spec_two_team.md 5.4 (A)): every frame each star has a one in
  five chance (a hash of the star's catalogue index and the frame's animation clock,
  `wx_hash`) of being drawn smaller, at a random 60-100 % of its size; while the game clock
  stands still the shimmer stands still too.
- **How dark the sky is** (`weather::dark_sky_visibility`, in `stars_z.w`): 1 on a moonless
  night after astronomical twilight; twilight raises the limiting magnitude half a magnitude
  per degree the sun is above 18° down, and a moon up raises the sky's brightness for the
  eye 1 + 11 × its phase brightness × its height (full up to 25°). The limiting magnitude is
  6 + 1.25 log10 of it (about 4.6 under a high full moon, 3 at the end of nautical twilight):
  fainter stars fade out, and the Milky Way fades by it. The moon still lights nothing in
  stock and GWX (5.5 (A), `weather.md`), so the moonlit sky's own brightening is not drawn;
  only what it washes out.
- **The Milky Way** (`sky_milky_way`): procedural in galactic coordinates
  (`stars::EQUATORIAL_TO_GALACTIC`, J2000): a band along the galactic plane, wider and
  brighter towards the galactic centre in Sagittarius with its bulge, brighter again in
  Cygnus and Aquila, faint towards the anticentre, mottled by value noise; dust: the Great
  Rift from Cygnus to Ophiuchus just north of the plane, the Ophiuchus clouds, the Coal Sack
  and patchy lanes along the plane. Grey (no colour at that light), its brightest parts 1.8 ×
  the airglow's luminance (`SKY_MILKY_WAY`) × how dark the sky is.
- **Airglow** (`sky_airglow`): the night sky's own faint light, `NIGHT_SKY_RATIO` (in the
  shader per unit of `STAR_RATIO`, `SKY_AIRGLOW`, kept equal by the test) × 0.5 at the zenith
  (`SKY_AIRGLOW_GAIN`) rising to 2.3 × that at the horizon (the glowing layer seen edge-on):
  a dark grey-blue, not black. Over the model's sky only the part above its flat night glow
  is added.
- **Twilight arch** (`sky_twilight`): a glow low over the horizon at the sun's azimuth from a
  sun 6° down to the end of astronomical twilight (gone by 19.8° down), 0.8 airglow
  luminances at the horizon with the sun 18° down, × 1.7 per degree higher, rising higher as
  the sun comes up, warm low and blue-grey above. It adds to the data's twilight picture and
  the direction-less twilight glow (`weather.md`).
- **Extinction**: the stars and the Milky Way are seen through the air's transmittance along
  the view (the transmittance table): dimmer towards the horizon, the stars a little redder
  (half the table's reddening), the Milky Way without colour.

Times: the campaign clock is UTC (`documentation/campaign/layers.md`, `CampaignTime`; the sun
and moon from `astro` in UTC). On 1941-06-01 at 23:30 UTC off Brest (48.4° N, 4.6° W) the sun
is 18.8° below the horizon at azimuth 349°: astronomical night only just (at that latitude
the sun never goes lower than about 19.6° in early June, 18.2° at the solstice), so the arch
is a faint glow low in the north; at 22:00 (13.3° down, azimuth 328°) it is a clear
brightening of the north-western horizon.

Cost: a pixel tests about one or two stars and, near the galactic plane, eight octaves of
value noise; at 1280×720 (`--time-frames`, the bridge at night, the sky over half the view)
the whole frame takes 4.0–4.2 ms with the land, 2.7–3.0 ms without, on the development GPU.
