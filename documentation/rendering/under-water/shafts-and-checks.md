# Rendering: under water, shafts, view-angle circles and checks

- **Sun shafts** (`pass/sun_shafts.rs`, `sun_shafts.wgsl`; OpenSH's own look: no set's
  data has shafts or a value for them): while the
  camera is under water in daylight a full-screen pass, after the forward pass and before
  the particles, marches each under-water pixel's view ray (`SunShaftSettings::steps`: 0
  off, 6 cheap, 12 default, 24 high) at the midpoints of the sample intervals up to
  what it hits, the surface or
  `SHAFT_RANGE` 60 m (faded over its last third). Each sample is traced up the refracted
  sun direction to the mean surface; there a light pattern says how much more or less than
  the mean the waves let through: two layers of a tileable ridged noise (128², made once;
  thin bright lines round dim cells) with tiles of 27.5 and 18.5 m (whole fractions of the
  frame anchor's 1017.5 m period, so they run on when the render origin moves), drifting
  across each other, multiplied and divided by the mean squared, minus 1. Only that
  difference is added, the single scattering of the sun's share of the water's glow
  (`water_inscatter`: the same light, phase towards the refracted sun and albedo hue) times
  `SHAFT_CONTRAST` 0.72. A quadratic remapping concentrates samples at the brighter
  end of the ray according to attenuation and viewing direction. Each sample is
  weighted by the local spacing to preserve the integral at the same sample count.
  Along the ray the light falls off with depth and
  the extinction as the glow does (no brighter than 12 m over the eye, "Light from
  above"), and the columns blur into the even glow with depth
  (`SHAFT_BLUR_DEPTH` 18 m, e-folding). None at night (no sun above the horizon: no pass),
  little under a cloud deck (its mean sun transmittance), none above the water or for
  pixels above the waterline when the camera crosses it. The data's caustics picture is not
  used: it is a stack of bands that fade down a hull, not a tile of the surface. Cost
  (RTX 4090, 1920×1080, looking up towards the sun, medians of 40 frames on the GPU timer's
  "effects" slot): 0.045 ms cheap, 0.07 ms default, 0.11 ms high; nothing when not under
  water. Sheets (viewer headless, the VIIC diving, off | on, local):
  `tools/local/underwater/sheet.jpg` (looking up towards the sun), `sheet_periscope.jpg`
  (about periscope depth, sun 25° up). Test: `gpu_under_water_sun_shafts_by_day_only`
  (lit columns and dim gaps by day, the mean kept within 10 %; byte for byte the same
  frame at night and above the water); `gpu_under_water_exposure_follows_the_depth`
  (looking down from 5 m and, a sixtieth of a second later, from 150 m: the same
  brightness, the exposure up by the daylight's fade between).
  `gpu_under_water_window_and_shaft_stability` checks the concentrated sun at 6 m
  and its attenuation at 130 m. With a fixed camera and waves it advances the
  effects clock for twelve frames at 60 Hz. The mean absolute luminance residual
  against the average of each frame's two neighbours dropped from 0.218 to
  0.009 on an 8-bit scale when the sample positions stopped changing each tick.
  The two world-space pattern layers still drift. With an 80 % black tint
  the same test checks both the sun's peak and a 0.001° camera turn.
- **Foam from below, tests** (`gpu_wake_hull`): `gpu_whitecaps_show_pale_from_below` (a
  15 m/s sea 4 m down, looking at the surface 10 m off: 2881 of 24 576 pixels outside the
  window brighter with foam than without, none darker; a subtle mottle, at most 2 % brighter
  there, as sparse as the whitecaps above), `gpu_wake_foam_from_below_fogs_with_distance`
  (6 m down along a trail, at the under-water exposure: the foam's contrast against the
  surface beside it about 3.5 grey levels overhead, 1.2 some 50 m off, 0.3 at the far end,
  though the trail is densest there). Cost of the whitecaps from below: about 0.2 ms at 1920×1080 looking up at the
  surface (2.33–2.39 against 2.15–2.16 ms, best of 30 headless frames, GPU shared with other
  work); none above the water (the frames byte for byte the same).
- <a id="circles-round-the-camera"></a>**Circles round the camera** (what to check when a
  term depends on the view angle alone): a term that switches at a fixed angle from the
  vertical draws a circle on the sea that follows the camera and grows with its height or
  depth. Two did:
  - *From below*: only the window's light was dimmed with the way down (`exp(−K_d·d)`),
    the mirror round it kept the glow of the water just under the surface. The data's view
    extinction (0.0121 /m) is a ninth of the daylight's falloff (0.11 /m), so from some
    15 m down (away from the sun; at night from shallower still) the mirror outshone the window: a
    dark disc 97° wide overhead, with the waves' ragged rim, in a lighter, textured
    surface. Now both fade alike ("The surface from below"); the price is a dimmer mirror
    under 10 m too (0.37 of its glow at 6 m, 0.22 at 9 m: the surface's streaks seen along
    the water are fainter), the wake's and the whitecaps' foam kept as bright as before.
  - *From above*: the sea's reflection ended at 20° over the facet (`rendering/ocean/shading.md` "Shading",
    the low angles' curve), so a calm sea showed a dark disc 2.75 camera heights in radius
    under the camera, the pale reflected sky beginning at its edge. The curve now has no
    end.
  - Stills before | after (game headless, stock slice, local):
    `tools/local/game/watercircle/pair_*.jpg` (looking up from 49 m, `up_*`, from 6, 13
    and 26 m, `sh*`, under the own wake, `wake*`, and at night; a calm sea from 40–70 m
    up, `above_c`, `camp`, `low19`).
  - *Looking down from depth*: not a term of the view angle but the frame targets' range
    ("Pre-exposure"): the glow is darkest straight down, so a channel fell out of the
    16-bit floats' normal range inside an oval round the view's centre.
- **At depth, checked** (game headless, campaign patrol at 23.4° N in June, the sun
  overhead, clear; stock, OAE and GWX; pairs before | after, local,
  `tools/local/game/look/pair_*.jpg`): straight down at the boat 45 m below from 44 and
  86 m (stock before: an oval of another hue, then black; GWX: black), level with the
  boat at 5, 52 and 130 m, straight up from 35 and 96 m, at dusk and at midnight. What to
  check when a water term changes: the same views, in the three sets.
- **Fade and tint, checked** (game headless, the slice at noon, the VIIC dived at standard,
  the external camera 40 m off; stock and GWX; camera 20 m and 75 m down looking level and
  45° down; pairs before | after, local, `tools/local/game/look/r6water/pair_*.jpg`, sheets
  `sheet_stock.jpg`, `sheet_gwx.jpg`; sRGB box means of the water near the picture's top and
  bottom): stock level from 20 m 74,107,126 over 64,93,111 (before 79,116,134 over 23,42,51),
  from 75 m 67,98,118 over 38,59,76 (before 127,164,181 over 18,34,42), looking down from
  20 m 59,86,105 over 32,53,70, from 75 m 20,39,54 (the down colour); GWX level from 20 m
  16,29,37 over 16,24,31, looking down from 75 m 3,7,10.
- **Not yet**: the waterline meniscus, a band of dark specks along the
  waterline.
- **The dived boat close up** (`tools/local/uwhull/`, game headless, the VIIC at periscope
  depth at slow, the external camera 24 m out and 14° below; sheets before | after with
  numbers; sRGB box means; before the fade and the tint): at 08:00 the upper hull
  114,137,141 (target 92,101,104), the lower hull 40,67,78
  (target 46,60,63), saturation 0.19 / 0.49 (target 0.12 / 0.27).
  Rain, heavy rain, storm and overcast at noon and dusk keep the hull's texture
  (`gpu_render_underwater_hull_keeps_texture_in_rain`).
- **Academy start** (`tools/local/underwater-compare/academy_after.png`, game headless,
  stock navigation course, `--ticks 2 --yaw 0 --pitch -8 --distance 70`): the whole hull and
  the floor 20 m down; far water 63,87,97 against the target 15,24,29. The open-Atlantic views and
  this one disagree by about 2 stops; which table or depth makes the academy's water dark
  is open (`open-values.md`), so the academy is now much too bright and its floor pale.
- **Cost** of the exposure, caustics and underside changes: a few dozen ALU and eight hashes
  per under-water fragment of forward geometry, a mix per surface pixel seen from below; no
  pass, target or texture. 1920×1080 under water beside the boat, best of eight runs on a
  GPU shared with other work: 3.6 ms with the caustics, 3.2 ms without (within the run-to-run
  spread of 1-20 ms).
- **Cost** of the height probe: copies the displacement grids once per `set_ocean` (12 bytes
  per cell, ≈ 3 MB for 4 × 256²; the game's headless `set_ocean` measured 2.4 ms against
  2.3 ms before); the camera height search is 5 bilinear lookups per cascade; shading adds
  a few ALU per pixel; no new pass or target.
