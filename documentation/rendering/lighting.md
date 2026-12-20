# Rendering: shadows, bloom, exposure, point lights

## Shadows

Cascaded shadow maps for the sun (`opensh_render::shadow`).

- **Settings** (`ShadowSettings`): `cascades` (0 = off, at most 4), `resolution` (texels per
  cascade edge, default 2048), `distance` (view depth where shadows end, default 400 m),
  `split_lambda` (0 uniform … 1 logarithmic splits, default 0.75). The covered range is
  `near … min(distance, camera far, farthest caster)`, so a small model gets the full
  resolution.
- **Fit** (`fit_cascades`, CPU): each cascade covers the bounding sphere of its slice of the
  view frustum (closed form, independent of camera rotation, so the texel size never changes
  while turning); the sphere centre is snapped to whole texels in light space (no shimmer
  when moving); the orthographic depth range reaches towards the sun past every caster.
  Standard depth (0 nearest the sun, `Less`), `Depth32Float` array, one layer per cascade.
- **Casters** (`shadow.wgsl`): opaque and masked batches only (blended materials cast no
  shadow); opaque pipelines have no fragment stage, masked ones alpha-test the base
  texture. Cull mode follows the material. Slope-scaled depth bias 1.0. Each cascade draws
  only the casters whose world box meets its volume, including casters out of the camera's
  view that shade it (`culling.md`).
- **Receivers** (`forward.wgsl` `sun_shadow`): cascade chosen by view depth; the position is
  offset along the normal by 0.75–2.25 shadow texels (more at grazing angles) against acne;
  3×3 PCF with a linear-filtering comparison sampler. For close details such as
  cap brims, the tap spacing and offset scale together from 55% at 2 m to
  full size at 8 m. The mesh normal drives the offset independently of
  texture relief. Shadows fade to unshadowed over the last 15 %
  of the range. No blending between cascades yet. Under TAA the motion vectors pass keeps
  each pixel's visibility and looks the same point up in the next frame's map, so the
  history is rejected where a shadow moved (`temporal.md`, "Motion vectors").
- Cost on the reference machine: 4 cascades × 58 draws for the Type VIIC; frame + readback
  ≈ 1.2 ms at 1280×720.

**Contact shadows and ambient occlusion** (`contact.wgsl`). With three or more cascades
the main outdoor camera samples nearby opaque and masked models in screen space.
Ten directions with five depths each estimate the horizon within 85 cm for diffuse
fill and rough reflections. Twelve steps over 55 cm towards the sun only reduce
direct visibility where the cascade leaves light. Both fade from 45 to 75 m and
miss hidden or offscreen blockers. See `frame.md` and `stress_contact_cost`.

## Bloom

Camera/eye glare around very bright pixels (the sun disc now; later sun glints on the
water, flashes, lamps at night), after J. Jimenez, "Next Generation Post Processing in Call
of Duty: Advanced Warfare" (SIGGRAPH 2014). Settings: `BloomSettings { strength, levels }`,
default 0.04 and 7 levels; `strength` 0 (`BloomSettings::OFF`) skips every pass.

- **Chain**: one `Rgba16Float` texture with up to `levels` mips, level 0 at half the output
  size; the count is limited so the smallest level stays at least 2 pixels on its short side
  (`bloom::chain_levels`). Rebuilt with the size-dependent targets when the output size or
  the level count changes.
- **Down**: each level from the next larger one with the 13-tap filter (five overlapping 2×2
  boxes, weights 0.5 / 4 × 0.125); the first pass, from the resolved HDR image, weights the
  boxes by 1 / (1 + luma) (Karis average) so single extreme pixels do not flicker.
- **Up**: from the smallest level, a 3×3 tent added onto the next larger level (additive
  blend), so level 0 ends up holding the sum of all levels.
- **Mix** (tonemap): `scene × (1 − s) + (level 0 / levels) × s`, energy-conserving, before
  exposure. The bloom texture is sampled bilinearly at the output pixel.
- Cost: 7 + 6 small full-screen passes; the Type VIIC frame + readback stayed ≈ 1.2 ms at
  1280×720 on the reference GPU.

## Exposure

Physically based auto-exposure, as a camera or the eye does it: meter the
frame's luminance, expose it towards mid-grey, adapt over time (`opensh_render::exposure`,
`src/pass/exposure.rs`, `shaders/exposure.wgsl`). No CPU readback in the frame path: the
result stays in a 16-byte GPU buffer that the tonemap pass reads as a uniform.

- **Histogram** (compute, 16×16 threads, one pixel each): luminance (Rec. 709) of the
  resolved HDR image, before bloom, into 256 bins: bin 0 for everything below 2^−20 (black,
  NaN), bins 1–255 evenly over log2 luminance −20 … +16 (`HISTOGRAM_MIN_LOG2`,
  `HISTOGRAM_RANGE_LOG2`: a moonless night to above the capped sun disc on the renderer's
  scale, 0.14 EV per bin). Each workgroup counts into shared-memory atomics, then adds its
  non-zero bins to the global histogram. **Centre-weighted** metering: a pixel counts
  2 + round(2 × `center_weight` × (1 − r²)) (r = distance from the centre over the inscribed
  ellipse), so the centre counts up to 1 + `center_weight` times the edges; integer weights
  keep the sums exact and independent of thread order (`center_weight` ≤ 3 keeps a 16384²
  image below 2^32).
- **Sky weighted down** (`sky_weight`, default 0.35, `SKY_WEIGHT`, *our choice*): a pixel
  whose ray looks above the horizon counts that share of its weight (rounded, at least 1),
  blended over the first 2° of elevation (`SKY_FADE_SIN`), as a camera's matrix metering
  does: a view half sky, half sea meters mostly on the sea. The ray's elevation comes from
  the camera (`exposure::MeterView`: the world height of its axes and its field of view,
  linear in the pixel's position), so no depth buffer is read. None under water or indoors.
- **Flashes clipped** (`flash_clip_ev`, default 4 EV, `FLASH_CLIP_EV`, *our choice*): once
  an exposure has been applied, a pixel counts as no brighter than 4 EV over mid-grey at
  that exposure (about 1.5 EV past the tone curve's white; `clip_luminance`): a flash, the
  sun disc or a lamp pulls the meter no more than a white wall would. A frame that really
  got brighter still meters brighter frame by frame, as the clip follows the exposure.
- **Reduce** (one workgroup): the bins go to shared memory, then one thread walks them in
  order: the weighted average of log2 luminance between the `low_percentile` and
  `high_percentile` pixel shares (`trimmed_mean_log2`; drops black sea and the sun disc).
  **Anchored** (`anchor_share`, default 0.3, `ANCHOR_SHARE`, *our choice*): with the sky
  just above the horizon known (the game's weather; not in the viewer's flat background),
  that share of the metered average is the expected level of an outdoor view, 1.85 EV
  below the horizon sky (`ANCHOR_BELOW_HORIZON_EV`: a view of the sea away from the sun
  meters 1.7–2.1 below it, see the ceiling), so a view filled by the sky or by the glitter
  moves the exposure about a third less (`anchored`); a normal sea view is unchanged.
  Target exposure in EV: `clamp(adaptation_strength × (log2 0.18 − metered) +
  compensation_ev, min_ev, max_ev)`. With `adaptation_strength` < 1 only part of a
  brightness change is made up, so dusk and night stay darker than day (as the eye sees
  them) instead of all scenes ending at the same grey.
- **Ceiling into the sun** (`horizon_ceiling_ev`, default −1.5, `HORIZON_CEILING_EV`): the
  metered average is at most log2 of the luminance of the sky just above the horizon (the
  mean over four azimuths, `weather::horizon_radiance` with the glow and clouds, the same
  value as the sea glint's soft cap) plus the ceiling, raised by up to 3 EV
  (`CEILING_FADE_EV`) as the sun's glitter fades (`glitter_weight`: the sun's height,
  smooth from 2° to 12°, times the clouds' mean sun transmittance; none with no glitter
  weight, under water or indoors). A view of the sea away from the sun meters 1.7–2.1 EV
  below the horizon sky and is untouched; one into the sun (its glitter on the sea and the
  bright sky round it) meters only 0.1–0.6 below and darkened the whole picture by about
  1.1 EV, where the intended picture keeps one brightness both ways. *Our fit* to the
  daylight comparison: the hull's tower looking into the sun at 08, 16 and 18 h within
  about 10 levels of the target (−1.85, the away views' level, overshot by up to 20). Computed on the CPU
  (`meter_ceiling_log2`) and applied in the reduction (`min`).
- **Adaptation**: with `FrameDesc::delta_time` = Some(dt), `ev += (target − ev) × (1 −
  e^(−dt × speed))` in EV, `brighten_speed` (1/s) when the exposure rises (into the dark:
  slow, like the eye), `darken_speed` when it falls (into the light: fast). With `None`, at
  the first auto frame and after `reset_exposure` or a mode change, the exposure snaps to
  the target. **Held by a flash**: while a flash fills the view (the white-out below) the
  step's time is cut by its share (`MeterFrame::hold`, the overexposure over its 2.8 stop
  limit), so the exposure does not pump with the flash and is where it was when it fades.
- **Determinism**: integer atomics and a fixed-order serial walk; the same frame gives the
  same exposure and byte-identical images run to run (`gpu_render_demo_deterministic`).
- **CPU copies** of the math in `exposure.rs` and `exposure/scene.rs` (`histogram_bin`,
  `bin_log2`, `pixel_weight`, `MeterView::sky_share`, `clip_luminance`, `trimmed_mean_log2`,
  `anchored`, `target_ev`, `adapt`) are what the unit tests check and what the GPU tests
  compare the readback with; change them together with the shader.
- **Scene kinds** (`exposure::ExposureScene`, `ExposureScene::settings`): the meter's
  settings follow where the camera is, all derived from the outdoor settings in one place.
  The limits as the EV at ISO 100 of the scene a mid-grey shows ("Light units"; the
  renderer's EV is 15.84 − EV100):

  | Scene | When | Limits (EV100) | Changes from outdoors |
  |---|---|---|---|
  | Outside | above water, sun above −6° | 5.8 … 19.8 | — |
  | Night | above water, sun below −6° (`NIGHT_SUN_SIN`) | 5.8 … 19.8 | brightens at half the speed (`NIGHT_BRIGHTEN_SHARE`, *our choice*: the eye adapts to the dark slower still); dimmed by the night exposure below |
  | Under water | camera below the surface | 3.3 … 19.8 at the surface, the lower end falling with the eye's depth | as "Under water" below; no sky weighting, no anchor |
  | Interior | a room without a fixed exposure | 5.8 … 19.8 | its compensation (`InteriorLook::exposure_compensation_ev`); no ceiling, no sky weighting, no anchor |

  Above water under the data's sky the display exposure replaces the scene's target
  (`exposure::scene::display_settings`); rooms with a fixed exposure run no meter.
- **Manual mode** (`ExposureSettings::MANUAL`) records no exposure passes; the tonemap uses
  `Lighting::exposure` alone, exactly as before auto-exposure
  (`gpu_render_exposure_manual_is_plain_multiplier`). In auto mode `Lighting::exposure` is an extra multiplier on top
  (the viewer's `--exposure`, the weather's overcast dimming `OVERCAST_EXPOSURE`, `weather.md`,
  and the game's night exposure: `sky::night_exposure`, 1 down to 0.8 as the sun sinks from
  10.5° to 12.5° below the horizon, *art direction*: the meter alone lifted the night to the
  exposure limit, and the intended night is a dark picture, its bridge near black even
  at full moon).
- **Display exposure under the data's sky**: while the data's sky pictures are drawn
  (`sky.md`, "Sky from the data") outdoors and above the water, the exposure is fixed so the
  haze band (the tables' `FogColor`) supplies the exposure reference.
  `E = tone⁻¹(target) / radiance(band)` (`DataSkyState::display_exposure`,
  `exposure::display_exposure`, `tone_curve`, `tone_curve_inverse`; the tonemap's fitted
  curve without the constant). The meter still runs but with adaptation strength 0, the
  compensation `log2 E` and no ceiling, and `Lighting::exposure` (night exposure, overcast
  dimming) is 1: the data's colours are display colours, and the sky at every hour is the
  data's picture as stored.
  The target normally equals the stored band's linear luminance. Under full
  daytime overcast, highlights above 0.18 roll off toward 0.31 to keep a
  pale horizon from washing out the sea. The reduction scales with cloud
  cover, overcast blend and sun elevation (smoothly from sine 0.08 to 0.45).
  This display fit leaves fog extinction, weather transitions and the
  simulation's visibility untouched.
  The target follows the sky, not the view: a jump over `DISPLAY_SNAP_EV` (0.5 EV, *our
  choice*) between frames (a clock step) snaps instead of adapting, else dusk to night left
  the picture near black for seconds; the sky's drift still adapts, and so does a flash
  (`exposure::scene::display_snaps`).
  The object and sea fits (`sky::OBJECT_SUN`, `OUTDOOR_FILL`, the fill floors and overcast
  scale, `weather.md`) are fitted under it. Indoors, under water and with the model sky the
  meter works as above.
- **Flash overexposure**: a flash in the effects (`PointEffectKind::Flash`) raises the
  tonemap's exposure by up to 2.8 stops on top of the meter, as far as it fills the view
  (`TonemapUniforms::post` z; `effects/particles.md`, "White-out"): an optic trained on a ship
  blowing up turns white; none indoors or with particles off.
- **Interiors**: while a room is set (`Renderer::set_interior`) with a fixed exposure
  (`InteriorFrame::exposure`, `InteriorLook::exposure`, 0.85) the meter does not run and
  the tonemap multiplies by that exposure: a room shows its baked light as stored, with no
  eye adaptation (`interiors.md`, "Light").
- **Fallback**: an adapter without compute shaders (`DownlevelFlags::COMPUTE_SHADERS`) runs
  manual with a logged warning when auto is requested.
- **Defaults** (`ExposureSettings::AUTO`): compensation +0.25 EV, EV range −4 … +10 (the upper limit raised from +8 so an overcast night at sea reads as dark blue with pale crests instead of black; a clear moonless night meters just above +8 and barely changes),
  percentiles 0.15 / 0.98, centre weight 2, adaptation strength 0.75, brighten 1/s,
  darken 3/s, ceiling −1.5 EV under the horizon sky. Tuned on game screenshots over the real ocean (`documentation/game/README.md`, 50° N
  in June, 1280×720, headless, so snapped). The earlier defaults (−1 EV, strength 0.6,
  tuned over the dark stand-in sea) left noon views dim, because open water reflects little
  at a high sun and a sea-filled frame meters about 1–2 EV below mid-grey. Exposure in EV
  before → after; the meter reads the HDR image before exposure, so "before" follows from
  the same reading (metered log2 luminance in brackets):

  | View | Sun | Before | After |
  |------|-----|-------:|------:|
  | external, 160 m, 5 m/s | 58° | −0.30 (−3.64) | +1.13 |
  | bridge, abeam, 5 m/s | 58° | −0.71 (−2.95) | +0.61 |
  | periscope, 5 m/s | 58° | −0.89 (−2.65) | +0.38 |
  | external, 15 m/s | 58° | −0.62 (−3.11) | +0.73 |
  | bridge, into the sun | 6° | +0.25 (−4.56) | +1.82 |
  | bridge, into the afterglow | −6° | +5.05 (−12.56) | +7.82 |
  | external | −14° | +8.00 (−19.86) | +8.00 (limit) |

  Noon over the sea now reads as bright daylight with an unclipped hull; the shown
  brightness (metered + exposure) is −2.5 at noon, −2.7 at a 6° sun, −4.7 in the afterglow
  and −11.9 at night, so dusk and night stay darker than day. With the strength at 0.75 a
  scene 4 EV darker gets 3 EV more exposure (the GPU tests check the formula, not the
  numbers).
- **Under water** the main view's meter uses adaptation strength 1, the far water's own
  display brightness as its key (`UnderwaterLook::key_ev`) plus `UNDERWATER_EXPOSURE_EV`
  (0.25) and the upper limit raised by `UNDERWATER_MAX_EV_RAISE` (2.5) while the camera is
  below the surface, so the water shows its fog colour at every time of day
  (`under-water/exposure-and-tint.md`, "Exposure"); the depth's darkening is the tint laid after the tone
  curve, which the meter does not see (`under-water/exposure-and-tint.md`, "Tint"). The frame is stored pre-exposed by the daylight's fade
  to the eye's depth: the meter's state counts from the frame as stored (and is carried
  over when a dim water's lift changes, `ExposureReading::rebased`), the limits count from the
  eye's depth, and `read_exposure` reports the scene's own values (`under-water/exposure-and-tint.md`,
  "Pre-exposure").
- **Not reported** in `FrameStats` (that would need a readback); `FrameStats::auto_exposure`
  only says the passes ran. `read_exposure()` reads the state (applied EV, metered log2
  luminance, target EV) for tests and tools.
- Cost: two dispatches (8 100 + 1 workgroups at 1920×1080) and a buffer clear; within
  measurement noise (≤ 0.25 ms) on the reference GPU (`stress_render_exposure_cost`).
- **Not yet**: full exposure fusion (several exposures blended per region), metering that
  ignores the 2D overlay areas, a debug histogram view; the night sources are boosted over
  their physical levels by different factors ("Light units").

## Local tone

A mild local exposure in the tonemap pass (`exposure::LocalTone`, `tonemap.wgsl`
`local_tone`), so the sunlit sea and a hull in shadow both keep their detail under one
global exposure. The neighbourhood's level is the bloom chain's level 0 divided by the
level count (the mean of the chain's blurs, from half the picture's size down to a few
pixels: several scales at once, as exposure fusion's pyramids), times the exposure; the
frame's own level is the metered average at the exposure applied (`exposure_state.y`;
mid-grey with the meter off). Where the neighbourhood lies more than `dark_dead_ev`
(1.5 EV) below or `bright_dead_ev` (2.5 EV) above the frame's level, the pixel is pulled
back by `strength` (0.35) of the excess, at most `max_ev` (1 EV; `local_tone_ev`): the
sky round a low sun and a bright glitter are held down by up to half a stop, a hull or a
bridge rail in deep shadow lifted as much, while the frame's brightness stays the global
exposure's (a night stays as dark as the display exposure and the night fits make it) and
its mid-tones are left as they were. The bright dead zone is the wider one because the
sky of a sea view meters 1.5–2 EV over the frame's level and is the data's sky shown as
stored ("Display exposure under the data's sky"). *Our choice*: the defaults keep the
halo round a bright sky over a dark hull within a few levels.

- On the scene before the bloom is mixed in (the glare is laid over unchanged, so the sun
  keeps its halo while the sky round it is held down), judged at the exposure applied
  (with the flash's overexposure); on the main view only, outdoors and under water; not in rooms (their baked light is shown as stored, under
  the neutral curve), not in secondary views (they have no bloom chain).
- Needs the bloom chain: with bloom off (`BloomSettings::OFF`, strength 0) there is no
  local tone step. `Renderer::set_local_tone` (`LocalTone::OFF` turns it off).
- Cost: one luminance, a log and an exp per pixel on a texture the pass samples already.

## Light units

One scale for every light (`exposure::units`): an irradiance of 1 is the sun's at the top
of the atmosphere, 128 klx (the solar constant at about 94 lm/W; the game's weather sets
the sun's illuminance to 1), and a radiance of 1 is a white diffuse surface under it,
40 744 cd/m² (`LUX_PER_UNIT`, `NITS_PER_UNIT`). `units::ev100` gives a scene's EV at ISO
100 (`log2(L × 100 / 12.5)`, ISO 2720), `exposure_of_ev100` and `ev100_of_exposure`
convert between it and the renderer's exposure (EV100 = 15.84 − EV). The data and our
look choices set each source's level on this scale:

| Source | Level on the scale | Physical | Note |
|---|---|---|---|
| Sun (top of the atmosphere) | 1 | 128 klx | the atmosphere model and the clouds dim it from there |
| Sky, sea, land by day | from the sky model | the model's own | physical |
| Full moon on the scene | 4 × 10⁻⁴ (`MOON_LIGHT_RATIO`) | 51 lx (real 0.25 lx) | about 190× the real moon: *art direction* for the dark-adapted eye; its disc keeps the real ratio (`MOON_SUN_RATIO`) |
| Moonless night sky | 1.4–2.0 × 10⁻⁵ radiance (`NIGHT_SKY_RATIO`) | 0.6–0.8 cd/m² (real about 2 × 10⁻⁴) | *art direction*, fitted to the target night sky |
| Stars | by catalogue magnitude, 2.512 × per magnitude to a soft cap, wider above it (`sky_stars.wgsl` `SKY_STAR_GAMMA`, `SKY_STAR_PEAK`) | — | *art direction* |
| Fires | 5 × flame size² intensity (`FIRE_LIGHT`) | a 5 m fire 1.6 × 10⁷ cd | *our fit* to the target glitter |
| Star shell | 8000 intensity (`STAR_LIGHT`) | 1.0 × 10⁹ cd (real about 10⁶) | *our choice* |
| A room's lamps | room colour × 0.35 (`InteriorLook::lamp`) | — | rooms are shown at their own fixed exposure (`interiors.md`) |

The night's sources sit two to three orders of magnitude above their physical levels, so a
night scene meters within the exposure's limits and reads dark but not black; by day the
scale is physical.

## Fill light

Outdoor models get an art-directed light: less of the direct sun and a fill on top of the
physical hemisphere ambient (`Lighting::object_sun`, `Lighting::ambient_fill`,
`weather::object_fill`, `forward.wgsl`), because the intended light on models is flat: a
sunlit hull shows about the paint's own colour at every hour of the day (sRGB about 115–126
from 05 to 19 h) and a hull turned away from the sun is almost as bright (101–115 at 08:00).
With the physical sun, exposed for the same sky and sea, a lit hull came out about 1.4 ×
too bright in sRGB (twice in linear light) and its shaded side at about a third of it.

- **Object sun** `object_sun` (1 = physical, the default; the game: `sky::object_sun`, 0.5
  of the sun with it 15° or more up, `OBJECT_SUN`, rising smoothly to 1.6 at 10° and below,
  `LOW_SUN_OBJECT_SUN`; fitted under the display exposure, "Exposure"): the share of the sun's direct light (diffuse and highlight) on
  models outdoors above water, packed into `sun_color.w`. The sky, the sea, the land, the
  particles and everything under water keep the full sun; interiors are not affected. *Our
  fit* to the daylight comparison; near the horizon the fill is at its floor, so the
  target lit hull at 05:00 and 19:00 needs more of the sun (the data's tables, too, keep
  the sunlight bright down to 2° while their ambient light falls).
- **Share** `ambient_fill` (the game: `sky::OUTDOOR_FILL` 0.4; 0 = physical, the default):
  the ambient on a vertical surface, `π (sky + ground) / 2`, is raised to at least that share
  of the direct sun's irradiance after the clouds' mean transmittance. The renderer turns the
  share into a multiplier `m` per frame (`object_fill`, after the weather's lighting) and
  packs it into `sky_color.w`; the shader adds `m` × the hemisphere ambient, 65 % of it made
  grey (a blue sky fill would tint the paint). At night (blended in as the sun sinks to 12°
  below the horizon) the fill takes the night's blue instead (`NIGHT_FILL_TINT` in
  `forward.wgsl`, linear 0.55, 1.07, 1.61 at luminance 1: the white paint of the target
  night bridge, sRGB about 14, 23, 30), so faces, hands and paint read blue-grey by night,
  not in their daylight colours. With a water look set (the game's colour tables) the fill
  instead takes the hue of the tables' `AmbientLightColor` by sun height and weather
  (`weather::fill_hue`, 0.6 of its hue, no channel above 2 per unit luminance, in
  `fill_tint`): neutral to slightly green by day, warm brown from 2° above to 2° below the
  horizon, grey at 9° below and blue at night (stock Atlantic 70, 85, 84 / 56, 29, 14 /
  32, 32, 32 / 13, 19, 30), as the intended hulls are (warm brown at 04:00, grey at
  03:00, blue-grey at night).
- **Directional fill**: the extra daytime fill varies from 55% on downward-facing
  surfaces to 117% on upward-facing surfaces. This approximates the difference
  in sky exposure between a lookout's shoulders and the underside of his cap.
  At low sun angles the shaded side takes up to 55% of its fill colour from
  the sky and sea hemisphere. Both adjustments fade out at night.
- **Low sun** (`weather::low_sun_hue`): as the sun sinks below 20° (`SUN_HUE_FROM_DEG`) its
  colour takes the hue of the tables' `SunLightColor` (a cool white at 15°, warm orange at
  2°: 221, 171, 130), all of it from 4° down (`SUN_HUE` 1), luminance kept: the
  atmosphere model's low sun is a deep red that lit cream and brown hulls at
  sunrise and sunset orange-red (*our fit*, daylight comparison: the lit hull at 05:00
  132, 109, 88 against the target 117, 97, 78, at 20:00 36, 22, 16 against 35, 24, 16).
- **Floor** (per unit of share): `m` is at least share × 1.4 (`FILL_FLOOR`: an overcast
  hull at about twice our physical ambient, *tuning*), rising by share × 3.5 as the sun
  sinks to 12° below the horizon (`NIGHT_FILL_FLOOR`: the night hull just readable above the sea, and
  near objects no brighter than the target night bridge; the target 21:00 and 03:00 hull
  9–10), by share × 3 just below the
  horizon (`DAWN_FILL_FLOOR`, `dawn_share`: full from 3° to 1° below, none above the horizon
  or from 5.5° below; *our fit*: the target hull at 04:00, sun 2.4° down, is a readable
  warm brown 31, 22, 15 where ours was near black, while at 20:00 and 21:00 ours already
  matched) and by share × 2.1 under a full cloud cover (`OVERCAST_FILL_FLOOR`),
  and at least share × 0.525 × the horizon sky's radiance over the vertical ambient
  (`HORIZON_FILL`: a hull against a bright twilight or dawn horizon reads grey, not as a
  black cut-out; *our fit* to the daylight comparison).
- **Overcast** (`weather::overcast_fill_scale`): under a full overcast deck with the sun high
  (none below 15°, all from 35°) `m` is scaled by 2 with or without precipitation
  (`OVERCAST_FILL_SCALE`). *Our fit* to the daylight comparison under the display exposure:
  the target dry overcast noon hull is 74–82, ours 37 unscaled and 53 at 2.
- Not indoors (the room's light maps) and not under water (fades with the under-water weight).
- Cost: one multiply-add per pixel and a few CPU operations per frame.

## Light on submarine paint

With wakes on, `HullField::paint_films` uses spare wet boxes after damaged ships for
the two nearest mapped hulls with towers. Spray and time since the deck crossed the
sea raise a wash line at twelve points. The sheen outlasts the draining sheet without
renderer history. `boat_paint` interpolates within a soft box up to the tower, fading
over 150–300 m. Other geometry inside may share the effect, except crew and translucent
materials. Wet paint retains more colour than rain-wet surfaces and has a broader
highlight. Texture brightness varies roughness.

At 32 model stations, `FrameUniforms.waterlines` gives paint and ocean the half breadth,
exposed share and displaced sea height including hull waves on each side. From above,
side paint picks up reflected water light within 42 cm of the surface. The band fades
as the casing dives or narrows to a point. It skips generic wakes, deck tops and the
mirrored view (`hulls-in-water.md`, "Contact shading").

By day the data sky lights the upper surfaces, with a darker reflection
from the sea below. The sky's display scale bounds the diffuse fill in
clear weather so a dark fog band can coexist with a sunlit deck. The
extra fill fades in fog and overcast. Upward reflections in the film
sample the sky atlas and, when available, the filtered cloud panorama.
The same lighting applies to the mirrored hull. The daylight term fades
at sunset, and submerged paint returns to the underwater light model.

## Point lights

Fires, gun flashes, flak, burning aircraft, star shells, searchlight spots and a room's lamps
are point lights without shadows (irradiance `I / max(d², 1 m²)`): diffuse and GGX on
surfaces (`forward.wgsl` `fire_light`, soot round fires `fire_soot`) and a GGX glint plus
the water's body light on the sea (`ocean.wgsl` `fire_glint`).

- **Cap**: the 64 nearest the camera (`sinking::MAX_SHIP_LIGHTS`, shared by the ships'
  fires, the burning oil on the sea, the combat lights and the rooms' lamps,
  `interior::MAX_INTERIOR_LAMPS`), in the frame block (`sinking::LightUniforms`, `frame.wgsl`
  `PointLights`): a uniform, so every adapter runs it (no storage buffer needed).
- **Reach**: outdoors each light reaches where its irradiance (brightest channel) falls to
  `LIGHT_CUT` (a thousandth) of the frame's light on a level surface, the sun through the
  clouds' mean transmittance plus π × the sky's ambient (`FrameUniforms::light_level`), at
  least `LIGHT_FLOOR` 0.009 (the dark-adapted night): by day a 5 m fire reaches about 200
  m, at night some 4 km. On the sea its glints reach `GLINT_REACH` 10 times as far (the
  sea's specular peak gains up to about a hundred times the irradiance). The light is
  windowed to nothing at its reach, `(1 − (d/r)⁴)²`, so no edge shows (at half the reach
  it keeps 88 % of a light already below a quarter percent of the frame's). *Our choice*.
- **Selection**: two grids of 16 × 16 cells over the sea plane (world x, z), one per reach,
  each spanning the bounding box of its reach discs, list per cell the lights whose disc
  touches it (two 32-bit masks); a fragment walks only the set bits of its cell
  (`frame.wgsl` `pl_mask`, `pl_next`, `pl_window`). Points outside a grid get no light. The
  grids are world-space, so the mirrored reflection view and the secondary views use them
  as they are. Rooms take every lamp everywhere, unwindowed (no grid; rooms are small).
- **Cost** (`stress_render_many_lights_cost`: the 48-ship convoy on the sea at 1920 × 1080,
  forward pass, least of interleaved rounds on the reference GPU): no fires 0.68 ms, 8
  fires 0.70 ms (what 8 lights cost with a plain loop over them), 24 fires 0.76 ms, 64
  fires 0.95 ms at night, where every light reaches the whole convoy; by day 0.90 ms with
  the grids against 0.98 ms looping over all 64. Building the grids on the CPU: at most
  64 × 256 cell tests per grid.
- Tests: `gpu_effects_twenty_lights_all_light_the_scene`,
  `gpu_effects_forty_lamps_all_light_a_room`; unit tests in `sinking/light_grid.rs`.
