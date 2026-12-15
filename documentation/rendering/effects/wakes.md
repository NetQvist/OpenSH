# Rendering: effects, wakes

Part of [effects](README.md) (input types, determinism).

**Wakes** (ocean pass; drawn only with a sea; at most 32 wakes, 1024 trail points (64 a wake), nearest
first; positions relative to the camera, exact far from the origin). The look follows the
original's wakes at 5, 11 and 15 kn and its warships' (observed in the original stock game, `notes/observed/presentation/wake.md`) and the
data's wake strips (`notes/formats/val.md`, `ShipWake`); the numbers are ours where the data
has none:
- *Kelvin waves*: analytic stationary-phase pattern behind the bow — the transverse and
  divergent systems with wave angle `tan θ = (1 ∓ √(1 − 8 tan²α)) / (4 tan α)` inside the
  19.47° wedge and phase `k₀ r cos(θ − α) / cos²θ`, `k₀ = g/U²` (Lamb, *Hydrodynamics*
  §256; Lighthill, *Waves in Fluids*, 1978). Added as a slope (normal perturbation) to the
  wave grids' slopes; amplitude `0.04 U²/g · √(beam/8)` (low: no wave pattern shows beside
  the wakes observed in play in a moderate sea) decaying as `√(L/(L+r))`, range 15 L (≤ 800 m), an
  Airy-like fade outside the cusp line, waves shorter than the pixel's long footprint axis
  faded out (no moiré at grazing views).
- *Hull frame on the displaced sea*: the bow wave, the side wash and the trail's gate are
  laid out on the displaced surface point (`in.rel.xz`), the trail itself on the
  undisplaced one (its foam moves with the water). Laid on the undisplaced grid, the band
  slid by the waves' horizontal displacement, opening strips of open water between hull and
  foam and pushing foam ahead of the stem (`gpu_hull_wash_hugs_the_hull_in_a_choppy_sea`).
- *Patch edges fade*: the bow wave and side wash fade in over the stem (`−0.01 L … max(0.02 L, 0.8 m)`, and the side wash's
  0.3 m base margin grows in with the entry, so a short hull, the periscope's feather, starts
  as a V at its stem rather than a square-fronted strip) and
  out past the stern (`1.0 L … 1.3 L`), the trail is gated to zero ahead of the bow
  (`gate` in `sample_wakes`), and the lacy part of whitecaps and wake foam is multiplied by
  a smoothstep of its own strength (wake foam also gets fainter, not only lacier, as it
  thins), so no straight patch edge and no stray white cracks where the foam strength is
  about zero (`gpu_wake_leaves_the_sea_ahead_of_the_stem_untouched`).
- *The wake strips from the data* (`Wake::hull_strip`, `HullStrip`; the game reads every
  `ShipWake` of a ship or boat class from its model's `.val` and the `.val` of the parts its
  `.eqp` mounts from `data/Objects`, a boat's conning tower, `opensh_app::wake_strip::read_unit`,
  `opensh_present::effects::HullStrips`: the classes with units at the start while loading, any
  other class once, when its first unit is seen, `EffectsTracker::stream_hull_strips`;
  `None`: the size rules below). The data's widths and speeds are in units of 10 m and
  10 m/s (`opensh_core::units::WAKE_DATA_UNIT`; our reading, `notes/formats/val.md`,
  "Units"); `HullStrip` holds metres and m/s. Each strip has a role by its height band
  (`Height`, the depth of its node below the sea; `effects::ClassStrips`):
  - the *hull's* (laid with its waterline node at the sea): the surfaced trail. Its strip
    time (`TotalWakeTime`: stock merchants 120 s, destroyers 60 s, the boats 30 s), start
    half width (`StartParameters`: 9 m for the Type VIIC, 17–21 m for destroyers, 25–28 m
    for merchants, 42 m for battleships) and opacity speeds (`GlobalTransparency`);
  - the tower's *awash* strip (a boat's, laid only 1.9–5.6 m down: the hull under, the
    tower cutting the water; stock Type VIIC 10 s, ±6 m): the wake of the tower alone;
  - a *mast's* (on a periscope or snorkel node, laid 1–5 m down: a raised mast at depth;
    5 s, ±1 m): each feather's.

  With strips in the data a boat whose hull and tower are under lays no foam trail (the
  bands end above periscope depth); the fade times of the hull's strip
  (`1 / FadeInSpeed`, `1 / FadeOutSpeed`) set how fast the boat's exposure wake grows and
  goes (`documentation/game/rendering.md`). The viewer (`--wake`) passes the model's first
  strip.
- *Foam opacity vs speed* (`wake::hull_opacity`): with the data, linear between the
  strip's `MinOpacitySpeed` and `FullOpacitySpeed` (10 m/s units: the Type VIIC full from
  5 m/s, 9.7 kn, where the observed wakes at 5, 11 and 15 kn put it; a merchant from
  2.7 m/s, a destroyer from 6 m/s), up to a quarter more at twice the full speed; else
  `wake::foam_opacity`: linear from rest to full at 4.6 m/s (9 kn), up to 1.25 at 7.6 m/s
  (fitted to the 5/11/15 kn wakes observed in play: faint and short, white, brighter).
- *The band's width per ship* (`wake::skirt_width`, `WakeUniforms::skirt`): metres out
  from the waterline at full width, `0.6 · s₀ · (0.2 + 0.8 r²)` with `s₀` the strip's start
  half width in metres (without data `1.82 beam^0.877`, the power law through the Type VIIC
  and the battleships) and `r` the opacity (at most 1): 5.4 m (0.87 beam) for the boat at flank,
  15 m (0.77 beam) for the merchant at 8 kn, 12.6 m (1.1 beam) for the destroyer at 25 kn,
  a smaller share of the beam on big ships, a thin rim at 5 kn (*our fit*, `SKIRT_PER_START`:
  observed in the original stock game in a calm sea at noon, the boat at 17 kn, a merchant
  at 8 kn and a destroyer at 25 kn, a dense white band beside the whole hull from the stem
  and a broad white trail; `notes/observed/presentation/wake.md`, "Calm sea at noon").
- *Hull foam* (bow wave, side band, stern; `sample_wakes`): a foam density in the hull's
  frame (`x` behind the stem, `y` across, `hb(x)` the waterline half breadth: a fine entry
  over 0.15 L, narrower at the stern), scaled by the foam opacity and by the speed share
  `s = smoothstep(1, 8 m/s, U)` (about 0.1 at 5 kn, 0.6 at 10 kn, 1 at flank: a thin wash
  and a short trail at slow speed, the full pattern at flank). Nothing ahead of the stem (it
  fades in over `−0.01 L … max(0.02 L, 0.8 m)`, out over `1.0 … 1.3 L`). Its parts:
  - a thin wash line at the waterline (`|y| − hb` within `0.3 + 0.4 s` m), broken a little
    by the streaks, and a short white wash round the stem (`e^(−x/0.04 L)`);
  - the bow wave's two arms: crests leaving the stem and opening outward at about the
    Kelvin angle (`|y| = 0.1 beam + tan α·x`, `tan α` 0.42 at slow speed to 0.36 at flank,
    19.8°; Lamb, *Hydrodynamics* §256), white on the crest (`e^(−o²)`, width `0.35 +
    0.06 x` m), breaking into a wider tail of patches inside it, decaying over
    `(0.05 + 0.4 s) L`: a V of broken foam opening behind the bow at flank, as real ships
    show (photographs of ships under way; the arms' form after Kelvin), short at slow speed;
  - the band hugging the sides (the skirt), `(w_s·g·(1 + 0.15 shoulder + 0.1 quarter) +
    0.3 m)·(0.75 + 0.5 n_L)` wide (`w_s` the band's width per ship above, `g = 0.15 + 0.85
    smoothstep(0, 0.35 L, x)`: narrow at the stem, full from about a third of the length,
    as the data's wake texture `siaj_nave` is a plume pointed at the bow; `shoulder` a bump
    at 0.12 L, `quarter` rising from 0.55 to 0.85 L, `n_L` the large patches below), its
    density `1 − smoothstep(0.3, 1, r)` of the relative distance `r` (0.75 at the hull, a
    little more at the shoulders and the quarter), its width wandering with the patches and
    its edge ragged with the streaks and the foam texture; dense against the hull (only
    modulated by the streaks), its outer part (`r` from 0.45) and the inside of the
    waterline (where a model narrower than the given beam shows the water) cut into
    patches;
  - the stern's churn: the trail (below) from the stern on.

  The breakup is world-anchored noise in the flow's frame at three scales: large patches
  (value noise, cells about 26 m along × 7 m across), streaks along the flow (7 m × 1.6 m
  and 2.5 m × 0.6 m, `wake_flow_streaks`) and the data's foam texture. The noise repeats
  every 910 m along and 168 m across (`wake::FLOW_PERIOD`, whole cells of every octave),
  and the CPU hands the shader each bow's world coordinates in that frame reduced by the
  period in `f64` (`wake::flow_offset`), so the pattern is a function of the world point
  only: it neither slides with the render origin (the focused unit, the free camera) nor
  jumps when the focus changes (`hull_foam_breakup_is_anchored_to_the_world`,
  `gpu_sea_and_wake_do_not_move_with_the_render_origin`); outward the density is
  multiplied by `1.5 smoothstep(0.28, 0.72, b)·(0.6 + 0.8 n_L)` (`b` the mixed breakup), so
  whole patches drop out and the foam thins into streaks and islands with distance from the
  hull. Drawn as cut foam (below). The earlier band, a white collar of near-constant width
  round the whole outline from the stem (a solid rim over its inner 30 %), read from above
  as a rectangle round the boat and was replaced (the observer's view of our build, top-down
  at flank). The white on the water the hull map heaps along the fore body is cut the same
  way (`hulls-in-water.md`; drawn as a soft lace it read as a grey translucent halo).
  Observed in the original stock game at 16–17 kn: dense white against the hull, breaking
  outward into crisp-edged patches, narrow at the stem, wider aft
  (`notes/observed/presentation/wake.md`); the bow wave stays low (no tall sheet).
- *Cut foam* (a surface hull's band and trail, `WakeSample::streaky`; `fs_main` in
  `ocean.wgsl`): the data's animated foam (`Renderer::set_wake_foam_frames`: the twelve
  frames `foam01..12` the wake strips name, one array texture; else one procedural frame)
  in four world-anchored layers as the data's wake strip has them (`notes/formats/val.md`,
  `ShipWake`; `WakeFoamLayers`, `Renderer::set_wake_foam_layers`, from the strip whose
  frames the game loads, `opensh_app::foam`; one set for every wake, the foam being one
  field): tiles of 9 m for the first layer and the others in the ratio of the layer sizes
  (stock 2.0, 2.5, 1.5, 3.0: 9, 11.25, 6.75 and 13.5 m),
  each playing its frames at the data's rates (stock hull strips 12, 9, 10 and 11 frames
  a second), crossfaded from
  one frame into the next (neighbouring frames correlate at 0.95), turned or mirrored by a
  lattice symmetry and shifted so the layers do not line
  up, with a whole number of tiles per wave patch each (no seam where the cascade offset
  wraps). *Drift per wake*: each layer drifts along the data's texture scroll at full speed
  × 0.35 (read as tiles a second in world axes, *our choice*), for as long as the foam
  there has been on the water, at the share of the scroll its strip's `Speed[]` table
  gives at the speed the hull had when it laid it (`StripFoam::scroll_share`: the rows'
  four layer speeds summed over the fastest row's; stock VIIC 0 at rest, 0.67 from
  0.5 m/s, 1 at 15 m/s; `wake::drift_at`, per trail point in `WakeUniforms::drift`). A
  stopped ship's new foam stays put while its older trail keeps drifting; the band along
  the hull (just laid) does not drift; the drift grows smoothly along a trail (no seam),
  and where wakes overlap the pixel takes their drifts weighted by their foam. Strips
  without the table drift at the full scroll. The still first layer shapes the edges and
  the hull map's and the sinking patches' foam; the drifted layers make the cut sheet (two
  more texture reads where there is wake foam). *Layers drawn*: each strip's
  `DisplayLayer1..4` (`StripFoam::shown`, a bit mask per wake in `WakeUniforms::reach.w`;
  stock: the hulls draw all four, the periscope feathers and other small strips only the
  first two), weighted by the wakes' foam at the pixel; the hidden layers' weights go to
  the others. Mixed 0.45/0.25/0.15/0.15 over the drawn layers (contrast ×1.3 back to about one layer's) and cut at a threshold `1.05 − 0.95 f` that falls
  as the foam strength `f` (× 0.8 … 1.2 by the large patches) rises: dense white where the
  foam is strong (against the hull, behind the stern), crisp-edged patches with dark holes
  of open water where it thins (outward, aft, as the trail ages), as observed in the
  original stock game (`notes/observed/presentation/wake.md`, 16–17 kn). The cut is
  smoothed over `0.04 + 0.75 fwidth` (no stair-stepping); the texture's mips soften it with
  distance, and where its patches (a sixteenth of the 9 m tile) are below the pixel (far
  off, grazing views) it fades into the mean cover
  `1.6 (1 − threshold) − 0.1` (no shimmer). Two texture reads per sea pixel (the first
  layer's two frames) and six more only where there is wake foam (explicit gradients, so
  inside the branch). Towards grazing views wake foam is at least 1.25 × as bright as the
  sky it hides (`WAKE_FOAM_OVER_SKY` × the reflected sky × `smoothstep(0, 0.6, 1 − n·v)`):
  the bare sea mirrors the bright horizon about as brightly as diffuse foam is lit, and
  the band along a hull vanished seen from near the water (observed in the original stock
  game at 16–17 kn, the white beside the hull reads brighter than the silvery water,
  `notes/observed/presentation/wake.md`).
  Wake foam takes 0.75 of the direct sun (`WAKE_FOAM_SUN`) and its sky light and that
  grazing floor are 70 % made grey (`WAKE_FOAM_NEUTRAL`): the original's foam is a soft
  neutral white, about 210–220 at its brightest in the noon sun and grey-white under a grey
  sky, where ours was a stark 220 beside the hull at noon and blue-white (124, 130, 144)
  under overcast; now 211 and neutral (*our fit*, `notes/observed/presentation/wake.md`,
  "Foam colour"). *Foam colour from the data*: the lit foam's luminance takes the hue of
  the environment's `ShipWakeAboveWaterColor` for the sun's height and weather
  (`WaterLook::wake`, `wake_chroma`: the colour in linear light over its luminance;
  stock: neutral white by day, warm at sunset, blue at night), as observed in the original
  at night: a pale blue-white wake, about 0.6 of the table's night colour
  (`notes/observed/presentation/environment.md`). Its brightness is the light on it, but at
  least the lit water body's times the data's wake colour over its water colour
  (`wake_over_body`: the luminances of `ShipWakeAboveWaterColor` and `WaterLightColor` in
  linear light, stock about 23 by day and 10 at night) times the foam texture there: the
  original draws its foam in the table's colour, so at night its wake stays brighter than
  the sea (observed 29, 46, 62 on a 9, 17, 24 sea, about 0.6 of the table's 50, 75, 101,
  the foam frames' mean grey being 0.62), where our lit foam went darker than the water. The hull wash's spray takes the
  same hue (the generators' `UseShipWakeColor`), never brighter than white.
- *Foam from below* (`underside` in `ocean.wgsl`): with the eye under water the wake's foam
  (its cover, broken by the still foam pattern) is a pale sheet over the surface in the
  environment's `ShipWakeUnderWaterColor` for the sun's height and weather
  (`WaterLook::wake_under`, linear in `WakeUniforms::foam[5]`; stock by day a pale
  grey-blue), lit by the diffuse light on the surface (`sun · max(sun height, 0) + π sky`,
  / π, × `UNDERSIDE_FOAM_GAIN` 1, *our fit*) and faded by the water between it and the eye
  like the window's light: brighter than the water beside it, a shadow where it hides the
  bright window. Observed in the original stock game: the wake overhead a pale grey-blue,
  about 1.6 times as bright as the water beside it (`notes/observed/presentation/environment.md`,
  "Wakes, spray and particles"; ours about 1.7).
- *Calm water beside the hull* (`slick`): out to about a beam and a half past the band
  (`1 − smoothstep(w_s + 0.5 beam, w_s + 1.5 beam + 4 m, off)`, from the stem to 1.3 L,
  from 0.5 to 3 m/s) and along the trail (`min(4 × intensity, 1)`) the short ripples are
  damped: `WAKE_CALM_DAMP` 0.7 of the smallest cascade's slopes and slope variance (the
  long waves unchanged) and 0.6 of the micro roughness, so the water there is smoother and
  mirrors the sky more evenly (observed in the original stock game at 16–17 kn, overcast:
  the water beside the hull silvery with the reflected sky; *our fit*). The hull itself is
  not reflected (no object reflections yet, `ocean.md`).
- *Foam in shadow*: wake foam gets at least 55 % of the sun where a hull shadows it (a thick
  scattering layer lit through the bright water round it); fully shadowed, the hull's
  shadow read as a band of dark water between hull and foam (observed in the same play: the foam along the
  hull stays white).
- *Trail*: a smooth curve through the stern's positions (the given track shifted by half a
  length; see *Trail curve* below) with, per point, age `a`, distance and the speed the hull
  had there (from the track: distance over time between points, so after a speed change the
  stern shows the speed of the last stretch and the older trail keeps the old look; a
  straight track uses the current speed). The trail is laid where the stern was and stays
  there on the sea: in a turn it leaves the stern at an angle and runs off in an arc, after
  the rudder is reversed it is a hook, and the old arcs lie beside it as broad pale bands
  (observed in the original stock game, `notes/observed/presentation/wake.md`, "Hard
  turns at flank"). A surface hull's white strip lasts `T = 30 s·(L/67 m)^1.3` (15–180 s;
  through the data's strip times 30 s for the 67 m boat, 60 s for a 115 m destroyer, 120 s
  for a 190 m battleship; the data's own time where the hull has its strip,
  `wake::hull_strip_time`), so its length is speed × T: about one hull length at 5 kn,
  three at 15 kn for the boat, four for a merchant at 8 kn. Half width `(0.5 beam +
  w_s·k(U))·(1 + 0.3 (1 − e^(−a/0.5T))) + 0.3 s₀ max(a/T − 1, 0) + w_sweep`
  (`wake::trail_half_width`; `w_s` the band's width at the speed there, `k(U) = (U / 4.1
  m/s)^0.45` within 0.7 … 1.8, `wake::trail_spread`: as wide as the band at the stern at
  8 kn, about 1.4 times as wide for the boat at 17 kn and 1.7 for the destroyer at 25 kn,
  *our fit* to the calm-sea views of the original measured beside our renders; widening by
  30 % over its white life; the pale band spreading 0.3 start widths (`s₀` in the data's
  10 m units, `wake::PALE_SPREAD_PER_START`) each side per strip time, so the trail stays
  within five beams each side over its life (`the_pale_band_stays_a_few_beams_wide`: the
  wakes' bounds grow with it and every sea pixel inside them runs the trail loops);
  `w_sweep` below);
  history samples not astern of the hull's centre now (a frame between two simulation steps
  given the newer position) are skipped, so the strip never starts beside the hull or ahead
  of the bow (`trail_never_starts_ahead_of_the_stern`); the turbulent wake, densest along
  its middle (the screws' churn) with soft edges (`1 − smoothstep(0.2, 1.1, r)` of the
  relative distance `r`, which is scaled by a ragged edge from the streaks, the foam
  pattern and large patches along the trail, cells ≈ 32 m × 6 m), its outer part
  (`smoothstep(0.15, 0.75, r)`) dropping out in patches and between streaks (`1.4
  smoothstep(0.25, 0.7, 0.6 n_L + 0.4 s)`); foam `min(intensity·mix((0.3 + 0.8 s)(0.35 +
  1.2 n_L), 1, smoothstep(1.0, 1.4, intensity)), 1.2)·0.85` with `s` the streak noise stretched
  along the trail (cells ≈ 16 m × 1.6 m) and `n_L` the large patches: solid only right
  behind the stern at flank, thicker and thinner in places beyond; drawn as cut foam (`WakeSample::streaky`, below); intensity
  `opacity·max(1 − smoothstep(0.15 T, 0.85 T, a), 0.5·share(κ)·(1 − smoothstep(2T, 6T,
  a)))`: full over the first sixth of the strip time, half gone by `T/2`, nearly all by
  `0.85 T` (the data's wake texture: full alpha over its first part, fading over the rest;
  observed in a calm sea, the trail solid near the ship, grey and broken far back;
  `(1 − a/T)^1.5` thinned it within a hull length), then a pale band (sub-grid ripple variance × (1 − 0.6
  slick), so the sun glitter shows it) that holds for about a minute and is gone by `6T`
  (3 min for the boat; *our fit* to the observed old arcs). `share(κ) = 0.2 + 0.8
  smoothstep(0.0008, 0.0033, κ)` of the path's curvature κ (rad/m, mean over a hull
  length): a turn's band is broad and plain, a straight run's faint (*guess*). No round
  cap past the strip's old end: beyond its last point it ends within a third of its half
  width (a distance to a polyline is a capsule there; the cap at the stern stays, under
  the hull and its band). Submerged hulls without wake strips in their data keep the older model (with strips
  none is laid, above): a pale turquoise aerated band (albedo (0.025,
  0.075, 0.08)) for minutes, white only where strong. Edges and foam are broken up by a
  world-anchored foam pattern (procedural bubble cells and streaks, tiling ≈ 9 m with the
  smallest wave patch; replaced by the data's foam frames with `set_wake_foam_frames`,
  which the game and the viewer do with the frames a wake strip names (the viewer the
  unit's own strip's; `set_wake_foam_texture` sets one still frame) and by large ≈ 25 m
  patches. Foam is lit like the whitecaps.
- *Trail curve* (`wake::curve_trail`, every wake kind: ships, the boat, submerged hulls,
  torpedo tracks). The game samples each unit's position every 5 s of simulation time and,
  while it turns, whenever its heading has changed by 6° (at most every 0.25 s;
  `opensh_present::effects`, `TRAIL_TURN_STEP`), so a hard-over boat gets a sample every 2 s and a
  torpedo's gyro turn one every 6° of its arc; up to 128 samples a unit reach the renderer.
  1. *Spline*: a cubic Hermite curve through the stern points `P_i` with Bessel tangents
     `m_i = normalize((d_i·c_(i−1) + d_(i−1)·c_i) / (d_(i−1) + d_i))` (`c` the unit chords,
     `d` their lengths: the slope of the parabola through three points parameterised by
     chord length, so the nearer neighbour counts more), the end tangents reflected about the
     end chord, `P(t) = h00 P_i + h10 ℓ m_i + h01 P_(i+1) + h11 ℓ m_(i+1)` with `ℓ` the
     chord; densified to about 1 m (worked relative to the stern, so the curve and its
     resampling do not depend on where the render origin puts the track:
     `packed_wakes_do_not_depend_on_the_render_origin`). Where a sparse straight run meets a densely sampled turn
     the straight stays straight (a Catmull–Rom spline, even centripetal, bulged it by
     1.4 m at a torpedo's gyro turn) and a circle sampled every 35 m stays within 0.3 m of
     it (`a_circular_stern_path_gives_a_round_arc`, `a_torpedo_gyro_turn_keeps_its_short_arc`).
  2. *Sweep*: with `κ₁`, `κ₂` the mean curvatures (turning over arc length) over half a hull
     length before and after a point, `x = |κ₁ − κ₂|·L/2`, `sin β = x/√(1 + x²)`: where the
     turn changes the after body swings across its own path (the yaw rate the stern has to
     catch up, `Δω·(L/2)/U`); in a steady turn or straight it follows the path. The band
     there is wider by `w_sweep = 0.5·(0.5 L)·sin β` (the after body, half the length,
     swept sideways; none for torpedoes): most where the rudder is reversed (`κ₁ = −κ₂`),
     the broad smeared patch behind the stern observed (`reversing_the_rudder_lays_a_hook`).
  3. *Resampling*: by arc length, a point every `step` metres or every 6° of turning
     (`MAX_STEP_TURN`), whichever comes first, `step = max(length/63, length/16)`, both
     grown ×1.3 until the points fit the 64 of a wake: the same curve for fast and slow,
     long and short trails, an arc kept round, a straight trail in about 17 points. Age,
     speed and distance are carried along.
  4. *Drawing*: the shader takes the distance to the nearest segment of the polyline
     (equivalent to a triangle strip with round joins, and it cannot fold on the inside of a
     tight curl, where a strip's inner edge would cross itself) and the half width and
     intensity interpolated along it. The streaks follow the curve: per point a world-fixed
     coordinate along the trail, `u = (t_laid mod 3600 s)·U` (`t_laid` = time − age, `U` the
     speed there; `WakeUniforms::along`), interpolated on the nearest segment, and the signed
     distance across it give the streak noise's (along, across) frame, so the streaks run
     along an arc and stay with the water as the hull runs on (laid along the hull's heading,
     they ran across an arc and swam as the hull turned).
- *Mast feathers* (`opensh_present::effects`, `mast_heads`; `opensh_assets::masts::waterline_masts`,
  kept in `HullShape::masts`): every mast of a boat's model that can cut the water leaves
  its own feather while its head is above the sea and the hull (tower included) is under:
  a narrow hull wake 2 m long whose stem is 0.1 m behind the head, as wide as the mast's own
  geometry (its node's parts across the beam) but at least 0.4 m (`FEATHER_BEAM`; the
  periscopes' tubes are 0.15–0.2 m), with the data's mast strip of its class where there
  is one (the stock Type VIIC's periscopes: 5 s, ±1 m, full white from 5 m/s). The masts are the model's `obj_Extensible` /
  `obj_Snorkel` parts: the attack and observation periscopes, each at its drawn head
  raised by its own share (`UnitView::periscopes`, the share the world draws the mast
  with), and the other masts (aerial and radar masts, a snorkel) where the model draws
  them (they do not rise in OpenSH). Every boat, not only the player's, and independent of
  the camera and the station (the feather was once tied to the periscope looked through:
  the other scope, raised beside it, left none). A model without masts (a placeholder)
  leaves one feather at the player's periscope height over the watch point. The Type VIIC
  as assembled has no snorkel among its extensible parts in any set (the XXI's tower has
  one, `notes/formats/sim/objects.md`, `obj_Snorkel`); the data's spray generators
  are all at the stem and the stern (`notes/formats/val.md`, "Spray generators"), so a mast
  has no spray data of its own: each feather is the same narrow hull, and its stem spray
  is the hull wash's below.
- *Hull wash* (particles, `wake::wash`; with `particles` and `wakes` on and a sea; the 8
  nearest surface hulls within 1.5 km faster than 1 m/s): only the spray at the stem.
  The white water along the hull is the sea's own cut foam (above) lying on the water the
  hull heaps up (`documentation/rendering/hulls-in-water.md`), not particles: observed in
  the original stock game at 16–17 kn, nothing stands up from the foam along the sides
  (`notes/observed/presentation/wake.md`). (Upright sheets of foam sprites heaped along
  the waterline drew a misty grey bank beside the hull and were removed.) Drops thrown up
  and out at the stem (the bursts' stem point, below; up to `0.3` of `1.2 U²/2g`, gone in 1 s; small dense drops,
  `(0.25 + 0.18 h)` m at opacity 0.6: larger, thinner puffs read from above as grey discs) and *bow bursts*
  (`wake::bow_bursts`): when the bow slams into a crest, a fast sheet of water is thrown up
  and outward from the stem, breaking into streaks of droplets, 2–4 m up, wider than the
  hull, falling back within about 1–2 s and left behind as the hull runs on (observed
  screenshots; the data's bow spray generators: `Life` 0.75–4 s, `Size` 0.2–0.4 m growing
  to 1.5 ×, rates 250–1000 a second each, white and opaque early in life, emitting only within
  a height window of the sea, `FastGenHeightControl`). Each particle flies ballistically:
  thrown up at `(5 + 4 r)·h` m/s and out to its side at `(1.5 + 3 r)·h` m/s (`h = 0.6 +
  0.5 slam`), a little forward with the bow, slowed by air drag (0.6/s), gone where it
  meets the sea. The bow generators' speed window sets when they throw
  (`FastGenSpeedControl` `Min`, `Max` in 10 m/s: the Type VIIC's 2–5 m/s, destroyers'
  2.5–10, merchants' 1.5–4): none below `Min`, at `Min` the opacity, life and size scaled
  by its `MinParameters` (the VIIC's opacity 0.2), growing linearly to full at `Max`
  (`BowSpray::speeds`, `low`); without data `smoothstep(2, 7 m/s, U)` (*guess*). It is gated where the stem was when it was thrown, from the sea now:
  the slam, `smoothstep(0.25, 1.2 m/s, U × slope)` with `slope` the sea's slope along the
  heading there (the water climbing the stem as the bow drives into a front face; none on
  a back face), × the sea's rise there above the hull's mean waterline (the sea at −L/4,
  0, L/4), `smoothstep(0, 0.4 m)` (*guesses*), × the speed window above: bursts
  come with the sea, not on a timer. Each class's bow spray generators set the burst
  (`opensh_app::ship_spray::bow_spray`, read at load with the wake strip, the game's
  `effects::HullStrips` and the viewer's `--wake`; `Wake::bow_spray`; the rule and the
  values per class: `notes/formats/val.md`, "Spray generators"): the stem point (the
  foremost generators, 0–4 m inside the hull's foremost point, 6–11 m on raked battleship
  and carrier stems; at most half the length ahead of the centre), the particles' longest
  life (their `Life`: 1 s destroyers, escorts and light cruisers, 2 s the boats and
  battleships, up to 4 s merchants), and the rate: 500/s × the generators' thrown rate over
  1000/s (`BURST_RATE_REF`, the Type VII's pair, on which the look was fitted; destroyers
  and battleships 2000, merchants 250–500). A hull without generators keeps half its
  length, 2 s (`BURST_LIFE`) and 500/s. The particle type (`splash_vert01` warships,
  `splash_vert` merchants, `bubble01_alpha` boats) does not change the look: the boat's
  observed bursts are of white spray although its data's are bubbles. The stern's
  generator (low churn, `twirl_soft`) is left to the trail's white wash: nothing stands up
  from the water there in the observations. The gate reads the sea along the stem's track every
  0.1 m and interpolates (`wake::SeaTrack`; the slots are 1–3 cm apart, and reading the sea
  three times per slot was most of the wash's cost): within 3 mm of the sea on metre-long
  ripples (`the_sea_along_the_track_is_the_sea`), the gate within 1 % of reading every
  slot. Three kinds (*our choice*): 76 % streaks of droplets
  (0.3–0.6 m wide, drawn stretched along their velocity over 0.07 s of flight, the
  droplet-streak sprite, opacity 0.95 × gate), 18 % fans of water (0.9–1.6 m wide spray
  sprites stretched over 0.12 s of flight, opacity 0.75, breaking up by 0.7 of the life)
  and 6 % a thin veil (puffs at opacity 0.12, gone within 0.9 s). No round puffs: clumps
  and mist puffs of 0.25–2 m (the earlier burst) read as cotton balls hanging over the
  casing and a grey haze drifting aft (the observer on our build). Extinction 0.02 (white
  water scatters on, it hardly shadows the rest of the burst). The spray and droplet
  sprite layers take the sky's light from all round (`effects.wgsl`: not the sphere
  normal's upper share, which left a camera-facing burst at 65 % of the sky light, grey
  beside the foam on the sea). Stateless (emission slots): a few hundred particles for the
  boat during a slam at 16 kn, none between. Not yet: the spray landing as foam on the
  deck and the sea (no state between frames).
- *Cost per sea pixel* (`sample_wakes`; `WakeUniforms::reach`, `WakeUniforms::chunks`):
  a wake's bounding circle spans its whole trail, so it can be hundreds of metres to
  kilometres across, and round a convoy every sea pixel lies inside many of them. Inside
  that circle the hull's own terms (the Kelvin waves, the hull foam and its flow noise)
  run only within the circle round the bow that holds them (`reach.x`; none for a
  torpedo's strip). The trail is cut into chunks of `wake::CHUNK_SEGMENTS` (8) segments,
  each with the bounding circle of its points and their largest half width. The trail is
  skipped when no chunk is within the foam's reach: past 1.1 (a hull's trail) or 2 (the
  other kinds) of distance × ragged / half width there is nothing to draw, and `ragged` is
  bounded below before the trail's noises are known. The nearest-segment search skips any
  chunk no nearer than the best so far, and the foam loop skips chunks out of reach at
  the pixel's own `ragged`. The picture is the same to the bit
  (`trail_chunks_bound_their_segments`; headless stills of the fleet mission before and
  after), at a fraction of the cost (`../frame-cost.md`, "Wake trails").
- *Real data* (`opensh-viewer` `tests/it/real_wake.rs`, `real_wake_strips`, `#[ignore]`):
  wake strips in stock 97 (70 `.val`, strip times 5–120 s, median 30 s), OAE 304 (2–400 s,
  median 60 s), GWX 270 (2–120 s, median 60 s); every strip names foam frames; `foam01`
  decodes (128² stock, 512² in both mods).
- *Not drawn by the renderer*: the lag of the wash after a speed change comes from the
  inputs: the speed the game passes (the simulation's, which itself rises slowly) and the
  trail history it passes (see [effects](README.md), Input).

