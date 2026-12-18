# Rendering: effects, wake foam and trail

Part of [effects](README.md); the waves, strips and hull foam of a wake are in [wakes.md](wakes.md).

- *Bow particle shape.* Class emitters stretch bow sprites along their velocity
  relative to the stem (60 ms of travel, capped at 45% of sprite size for the
  half-length). Downward stretch stops at the sea. The texture and emission
  curves still come from the active data.
- *Thin foam.* As wash density falls below the dense core, the shader increases
  contrast in the sheet's normalised grain by up to 65%. It still fades to
  the mean cover when individual strands become too small to resolve.
- *Soft foam* (every wake's foam on the sea, the hull map's and the sinking patches'; `wake_lace`
  and `fs_main` in `ocean.wgsl`): the data's animated foam (`Renderer::set_wake_foam_frames`: the twelve
  frames `foam01..12` the wake strips name, one array texture; else one procedural frame)
  in four world-anchored layers as the data's wake strip has them (`notes/formats/val/ship-wake.md`,
  `ShipWake`; `WakeFoamLayers`, `Renderer::set_wake_foam_layers`, from the strip whose
  frames the game loads, `opensh_app::foam`; one set for every wake, the foam being one
  field): tiles of 9 m for the first layer (`WAKE_FOAM_TILE`, *our choice*: at 6 m the stock
  frames' own structure repeated as a visible grid along the trail) and the others in the
  ratio of the layer sizes (stock 2.0, 2.5, 1.5, 3.0: 9, 11.25, 6.75 and 13.5 m),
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
  the view from below; the drifted layers make the lace (two more texture reads where
  there is wake foam). *Layers drawn*: each strip's
  `DisplayLayer1..4` (`StripFoam::shown`, a bit mask per wake in `WakeUniforms::reach.w`;
  stock: the hulls draw all four, the periscope feathers and other small strips only the
  first two), weighted by the wakes' foam at the pixel; the hidden layers' weights go to
  the others. Mixed 0.45/0.25/0.15/0.15 over the drawn layers into the foam pattern `p`,
  drawn as a *soft lace*: the pattern's deviation from its frames' own mean in their own
  standard deviations, `z = (p − μ)/σ` (`wake::foam_frame_stats`, from the frames when they
  are set: stock μ 0.44, σ 0.25 in linear light; the mods' 512² frames are much darker,
  and stretched so every set gives the same cover; `WakeUniforms::foam[5].w`, `[0].x`),
  sets the grain `g = clamp(0.4 + 0.35 z)` (a soft grey speckle, not hard white cells) (`WAKE_LACE_MEAN`, `WAKE_LACE_CONTRAST`), and
  foam of density `f` (`wake.foam × (0.85 + 0.3 n_L)`) covers
  `min(f·mix(0.15 + 0.75 g, 1, smoothstep(0.95, 1.45, f)), 1)` of the pixel
  (`WAKE_LACE_THIN`, `WAKE_LACE_CORE`). Linear in the pattern, so a continuous range of
  greys with the water showing through (foam of density 1 covers 0.15 to 0.9, on average
  about 0.45) and the texture's mips and the far mean agree; only dense foam closes into
  solid white (against the hull at the waterline, right behind the stern at flank). *Our
  fit* to observed external views of the original (`notes/observed/presentation/wake.md`,
  "External views at flank and a slow convoy": a fine-grained, semi-transparent lace, white
  only in its core, edges feathering out). Where the grain (a sixteenth of the 9 m tile) is
  below the pixel (far off, grazing views) `g` fades into its mean 0.4 (no shimmer).
  *Fading with distance*: the density of the wakes' foam loses up to 0.7 from 200 to
  1600 m from the camera (`max(f − 0.7·smoothstep(200, 1600, d), 0)`, `WAKE_FADE_RANGE`,
  `WAKE_FADE_DEPTH`; *our fit*: the data's wake strips carry no distance or detail value
  in any set; in the original's views over a convoy the trails get fainter and shorter as
  the camera draws away and are gone on the farthest ships), so thin foam goes first, a
  slow merchant's trail is gone by about 1.5 km and the boat's flank trail shortens
  smoothly. Two texture reads per sea pixel (the first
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
  the stock foam frames' mean grey being 0.62), where our lit foam went darker than the water. The hull wash's spray takes the
  same hue (the generators' `UseShipWakeColor`), never brighter than white.
- *Foam from below* (`underside` in `ocean.wgsl`): with the eye under water the wake's foam
  (its lace in the still pattern, at 0.6 of the cover seen from above, `UNDERSIDE_FOAM_COVER`,
  *our fit* to observed views of the original from under a boat and a ship at speed:
  a subtle grey mottle a little brighter than the surface round it) also picks up
  light from bubbles below the gaps. The additional cover is the uncovered
  fraction times `1 − exp(−0.9 · aerated)`. The shader uses the
  environment's `ShipWakeUnderWaterColor` for the sun's height and weather
  (`WaterLook::wake_under`, linear in `WakeUniforms::foam[5]`; stock by day a pale
  grey-blue), lit by the diffuse light on the surface (`sun · max(sun height, 0) + π sky`,
  / π, × `UNDERSIDE_FOAM_GAIN` 1, *our fit*) and faded by the water between it and the eye
  like the window's light: brighter than the water beside it, a shadow where it hides the
  bright window. Observed in the original stock game: the wake overhead a pale grey-blue,
  about 1.6 times as bright as the water beside it (`notes/observed/presentation/environment.md`,
  "Wakes, spray and particles"; ours at most 1.6, `UNDERSIDE_FOAM_OVER_WATER`, where the
  lace is thick, a level or two of 255 over most of it; `gpu_wake_foam_shows_pale_from_below`).
- *Calm water beside the hull* (`slick`): out to about a beam and a half past the band
  (`1 − smoothstep(H + 0.5 beam, H + 1.5 beam + 4 m, |y|)`, from the stem to 1.3 L,
  from 0.5 to 3 m/s) and along the trail (`min(4 × intensity, 1)`) the short ripples are
  damped: `WAKE_CALM_DAMP` 0.7 of the smallest cascade's slopes and slope variance (the
  long waves unchanged) and 0.6 of the micro roughness, so the water there is smoother and
  mirrors the sky more evenly (observed in the original stock game at 16–17 kn, overcast:
  the water beside the hull silvery with the reflected sky; *our fit*). The hull itself is
  not reflected (no object reflections yet, `ocean.md`). Past the foam a surface hull's
  trail goes on as the *calm band* (`wake::CalmBand`, `WakeUniforms::calm`), damped the
  same way: an enhancement beyond the original drawn with the lingering foam setting,
  `ocean/lingering-foam.md`, "The calm band".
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
  turns at flank"). A surface hull's strip lasts its data's `TotalWakeTime` where the hull
  has its strip (`wake::hull_strip_time`: stock the boats 30 s, destroyers 60 s, merchants
  120 s; the GWX Type VIIC 70 s); without one about two and a half hull lengths of run,
  `T = 2.5 L / U` of the speed `U` the point was laid at (2–180 s, `wake::strip_time`:
  the white water lasts two to three ship lengths at any speed, `wake-physics.md`,
  section 3 and "What this means for OpenSH", 4), so its length is speed × T. Half
  width `min(H(U)·(1 + x/L)^0.2, max(H(U), 2 beams))` (`wake::trail_half_width`; `H` the
  strip's width at the speed there, above, `x = U·a` the run its water has lain astern:
  the band along the hull runs on at its width and widens slowly as the turbulent wake
  does, about 1.3 times three lengths astern, never past two beams each side unless the
  data's strip starts wider: `WAKE_GROWTH`, `WAKE_WIDEST_BEAMS`, `wake-physics.md`,
  section 3; within 2.5 beams over the first five lengths, `trail_widens_and_fades`), a
  laid point's width fixed by its own age and speed; in a turn the after body's swept
  width is added on the inside of the stern's path (*Trail curve* below), within three
  beams each side (`the_pale_band_stays_a_few_beams_wide`: the wakes' bounds grow with
  it and every sea pixel inside them runs the trail loops);
  history samples not astern of the hull's centre now (a frame between two simulation steps
  given the newer position) are skipped, so the strip never starts beside the hull or ahead
  of the bow (`trail_never_starts_ahead_of_the_stern`). The strip has soft
  edges as the band along the hull (`1 − smoothstep(0.45, 1, r)` of the relative distance
  `r`, which is scaled by `1 + 0.25 (s − ½) + 0.05 (texture − ½) + 0.1 (patches − ½) + 0.2
  (n_L − ½)`: the streaks, the foam pattern and large patches along the trail, cells ≈ 32 m
  × 6 m). The large patches bend the streaks sideways by up to 0.9 m and the
  water's world-anchored patch noise by another metre to break up parallel lines.
  Streak cells run about 18 m × 1.6 m along the curve with a finer octave.
  The streaks' coordinate along the curve is the way the stern had run at each point
  (the stern's `wake::run_coordinate` less the point's distance along the curve), so a
  parcel of water keeps its streaks whatever the hull does next. (As the time the water
  was laid times the speed there, the whole trail's pattern jumped whenever the track's
  speed estimate changed.)
  Within 0.15 hull lengths of the stern the trail uses the displaced water position,
  matching the wash along the hull. It blends smoothly to the water's reference
  coordinates by one hull length. Both segment searches and their bounds use
  this same point. Other wake kinds keep their reference coordinates.
  The concentrated screw wash decays over half a hull length measured along the track.
  Streaks spread from 42% towards 64% of the local half width on each side as
  the wash ages. The nearest segment supplies width and cross-track distance
  so the pattern follows a turn. These terms modulate the strip before the
  `WAKE_TRAIL_GAIN` of 0.7. From 0.65 to 1.15 deposited intensity, breakup falls to 80%
  of its strength. This leaves fresh wash bright while the thinner edges and
  fading arcs separate into strands. Breakup combines centred streak contrast
  (weight 1.04) and large patches (0.94), fading to zero over pixel footprints
  of 0.5–2 m and 2–7 m respectively, with filtered world-anchored noise (0.62).
  The underlying foam layers still come
  from the active data. The deposited strength is
  intensity `opacity·(0.7 + 0.3 smoothstep(1, 8 m/s, U))·max(white(a/T), 0.25·share(κ)·(1
  − smoothstep(0.8T, T_end, a)))`, `T_end = max(min(6T, 60 s), 1.25 T)` (`wake::hull_lifetime`: a
  turn's pale arc is gone within about a minute; at three minutes a turn at flank left
  kilometres of band) with `white(f) = 1 − smoothstep(0.3, 0.8, f)` (`wake::white_strip`,
  `trail_speed_share`): full over the first 0.3 of the strip time, half gone by 0.55, gone by
  0.8 (*our fit*: the boat at flank leaves an even band about 0.6 of the strip time long,
  fading softly over its last part, about 5–6 hull lengths with the GWX set's 70 s; the
  data's wake texture is likewise full over its first part and faded by about 0.9 of its
  length; a slow convoy's trails a soft grey speckle where the boat's at flank is a bright
  band, though the merchants' data opacity is full from 2.7 m/s: the speed share), then a
  pale band (sub-grid ripple variance × (1 − 0.6 slick), so the sun glitter shows it) that
  fades from the white's end and is gone by `T_end` (*our fit* to the observed old arcs).
  `share(κ) = 0.2 + 0.8 smoothstep(0.0008, 0.0033, κ)` of the path's curvature κ (rad/m,
  mean over a hull
  length): a turn's band is broad and plain, a straight run's faint (*guess*). No round
  cap past the strip's old end: beyond its last point it ends within a third of its half
  width (a distance to a polyline is a capsule there; the cap at the stern stays, under
  the hull and its band). Submerged hulls without wake strips in their data keep the older model (with strips
  none is laid, above): a pale turquoise aerated band (albedo (0.025,
  0.075, 0.08)) for minutes, white only where strong, and only from a hull within a few
  metres of the surface: full with its reference point 3 m down, gone by 6 m
  (`wake::submerged_share`; a boat at periscope depth makes no surface wake of its own,
  only its masts' feathers do: `wake-physics.md`, section 4 and "What this means for
  OpenSH", 5). Edges and foam are broken up by a
  world-anchored foam pattern (procedural bubble cells and streaks, tiling ≈ 9 m with the
  smallest wave patch; replaced by the data's foam frames with `set_wake_foam_frames`,
  which the game and the viewer do with the frames a wake strip names (the viewer the
  unit's own strip's; `set_wake_foam_texture` sets one still frame) and by large ≈ 25 m
  patches. Foam is lit like the whitecaps.
- *Trail curve* (`wake::curve_trail`, every wake kind: ships, the boat, submerged hulls,
  torpedo tracks). The game samples each unit's position every 5 s of simulation time and,
  while it turns, whenever its heading has changed by 6° (at most every 0.25 s;
  `opensh_present::effects`, `TRAIL_TURN_STEP`), so a hard-over boat gets a sample every 2 s and a
  torpedo's gyro turn one every 6° of its arc; up to 128 samples a unit reach the renderer,
  each with the heading the hull had there (`TrailPoint::heading`). The stern point of a
  sample lies half a length astern of it along that heading, as the stern now lies along
  the heading now (`stern_trail`): the rigid hull's own stern, so a laid point stays where it
  was laid, whatever samples come after it, and a hull sliding sideways in a turn has its
  stern where it was. (Taken along the chord to the next newer sample, the stern points moved
  with each new sample and lay off the stern now by half a length times the drift angle:
  the curve kinked behind the stern, its sweep jumped from frame to frame and the band
  flashed out by up to 15 m in one frame, a round patch beside the stern;
  `a_turning_trail_stays_where_it_was_laid_and_widens_smoothly`.)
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
  2. *Sweep* (`wake::swept_width`): the stern, two thirds of a length behind the turn's
     pivot point (`PIVOT_TO_STERN`, `x_s`), runs outside the pivot's circle, and the after
     body between them sweeps the water inside the stern's path: `Δ = R − √(R² − x_s²)`
     (about `x_s² κ / 2`; `R = 1/κ` the stern path's radius, `κ` its curvature over half
     a length, from the samples' headings interpolated along the curve: fixed once laid; at
     most `x_s`; `wake-physics.md`, section 5 and "What this means for OpenSH", 2). Each
     point carries the width swept on each side of the curve (`CurvePoint::swept`): its
     bend's inside, the largest over the after body's length of younger path (the water
     the after body swept as the stern came on), so where the rudder goes over the
     widening starts just before the bend and where it is reversed both sides are swept
     for an after body's length, the kick's patch (`reversing_the_rudder_lays_a_hook`). For
     the boat on 117 m about 1.4 beams, a gentle turn a fraction of a beam
     (`a_circular_stern_path_gives_a_round_arc`). None for torpedoes.
  3. *Resampling*: by arc length, a point every `step` metres, every 6° of turning
     (`MAX_STEP_TURN`) or every 0.01 hull lengths of change in the swept width
     (`MAX_STEP_WIDEN`: the widening is drawn as the curve has it; points 30 m apart slid
     along the trail with the stern and caught or missed its peak from frame to frame),
     whichever comes first, `step = max(length/63, length/16)`, all grown ×1.3 until the
     points fit the 64 of a wake: the same curve for fast and slow, long and short trails,
     an arc kept round, a straight trail in about 17 points. With the calm band drawn the
     trail past the foam's life is resampled apart, coarser (6–20 points, steps twice as
     long, the spline 10 m apart there): the foam keeps its points. Age, speed and distance
     are carried along. Packing (`write_trail`), a surface or submerged hull's band moves
     in by half the swept width and its half width grows by as much, grown in over the
     first quarter length behind the stern (the swept water there lies under the hull's
     own band): its edge outside the stern's path stays, so seen from the hull's own track
     (the pivot's) the inner edge is where a straight band's is and the outer one is `Δ`
     further out (`a_turn_sweeps_the_band_outward_from_the_hulls_track`). The stern stays
     fixed.
  4. *Drawing*: the shader takes the distance to the nearest segment of the polyline
     (equivalent to a triangle strip with round joins, and it cannot fold on the inside of a
     tight curl, where a strip's inner edge would cross itself) and the half width and
     intensity interpolated along it. The streaks follow the curve: per point a world-fixed
     coordinate along the trail, `u = (t_laid mod 3600 s)·U` (`t_laid` = time − age, `U` the
     speed there; `WakeUniforms::along`), interpolated on the nearest segment, and the signed
     distance across it give the streak noise's (along, across) frame, so the streaks run
     along an arc and stay with the water as the hull runs on (laid along the hull's heading,
     they ran across an arc and swam as the hull turned).
