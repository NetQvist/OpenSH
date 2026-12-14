# Rendering: effects (wakes, particles)

## Effects

Wakes, torpedo tracks, explosions, water columns, funnel smoke and fire (ADR 0009 "Ocean":
foam from wakes, Kelvin wakes, spray; "Weather": wind-driven smoke). Code:
`opensh_render::effects` (input types, `wake.rs`, `particles.rs`, `sprites.rs`),
`src/pass/effects.rs`, `shaders/effects.wgsl`, the wake part of `shaders/ocean.wgsl`.
Observations of the original used for art direction only: `notes/observed/presentation/environment.md`
and `notes/observed/presentation/exterior-rendering.md` (observed screenshots of the original; white bow wash and stern foam bed at 13 kn, a long narrow pale
wake, a torpedo's bubble trail, smoke puffs on ships), `notes/observed/presentation/wake.md` (the boat's wake, bow wave
and deck wash at 5, 11 and 15 kn, warships' wakes).

**Input** (engine-neutral, render frame, metres; no simulation types). Each frame:

```rust
renderer.set_effects(Some(&EffectsFrame {
    time,                 // f64 s on a fixed clock (sim time): smoke emission, flicker
    wind,                 // Vec3 m/s (x, z used): smoke drift
    wakes: &[Wake { position, heading, speed, beam, length, kind, trail }],
    points: &[PointEffect { kind, position, age, strength, seed }],
    smoke: &[SmokeEmitter { position, velocity, size, density, kind, seed }],
}));
```

- `Wake::kind`: `Hull` (surface: Kelvin waves, bow wave, side wash, foam trail),
  `Submerged { depth }` (no bow wave; waves decay as `e^(−k·depth)`, a fainter band),
  `Bubbles { visibility }` (torpedo: a white line appearing ≈ 4 s behind the source and
  widening with age and fading from its oldest end: brightness `e^(−a/25 s)`, smoothly to
  zero between 58 and 90 s, points older than 90 s dropped (`BUBBLE_LIFETIME`,
  `BUBBLE_DECAY`, *open values*; were 180 s and 45 s: the track stood for minutes in play);
  the game gives every torpedo 0.2 (the data's bubble emitter is the same for all types),
  plus `strip: Option<WakeStrip { half_width, time }>`: the thin white surface strip of a
  steam torpedo, from its model's wake strip in the data (stock 5 s, OAE 7 s, GWX 30 s,
  half width 0.15 m; electric types have none, `notes/content/units/weapon-models.md`). The strip
  is packed as its own wake entry (kind 3) along the young part of the same curve, half
  width constant, intensity `laid·(1 − a/time)^1.3` (`laid` fading in between 0.2 and 5 m/s,
  the data's `GlobalTransparency` read as m/s, so a spent, stopped torpedo lays none); the
  shader widens a line thinner than 0.6 pixel footprints to that and dims it by as much
  (no flicker, no gaps).
  `heading` is compass radians (0 = −Z = north, ADR 0014). `trail` = recent hull-centre
  positions with ages, newest first (empty: a straight track along the heading; for
  `Bubbles` none: a torpedo's track starts at its launch). A spent torpedo's trail is given
  with `speed` 0 at the point where it ended (see the game mapping below).
- `PointEffectKind`: `WaterColumn` (≈ 45 m × strength^(1/3)), `ShellSplash` (≈ 18 m),
  `Explosion` (flash, fireball, black smoke), `UnderwaterBlast`, `Dome`, `Flash` (no
  particles: the white-out, below); `strength` 1 = a torpedo warhead; `age` in
  seconds; `duration()` says when it is over. Water effects start at `position.y` (the
  caller puts it on the sea surface).
- `SmokeKind`: `Funnel` (a thin dark wisp, drifts), `Fire` (flames + black column); `velocity`
  is the ship's, so the plume trails behind a moving ship in the relative wind.
  `Renderer::set_funnel_smoke(FunnelSmokeLook)` sets the funnel smoke's life, opacity, colour
  and curves from the data (kept until changed; the game sets it at start-up).
- `set_effects(None)` or `EffectsSettings::OFF` draw frames byte-identical to frames
  without effects (`gpu_effects_off_leaves_frames_unchanged`); the ocean shots of
  `ocean_shot` were byte-identical before and after this feature.

**Determinism**: nothing accumulates between frames. Every particle is a closed-form function
of its age and seeded random numbers (`rand3(seed, particle, attribute)`, integer hashes);
continuous sources number their puffs by emission slot `⌊time / interval⌋ − i`, so a puff
keeps its randomness for its life. Same input → same bytes, after any history and on a
fresh renderer (`gpu_effects_deterministic_without_history`).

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
- *The hull's wake strip from the data* (`Wake::hull_strip`, `HullStrip`; the game reads
  it per ship and boat class from the model's `.val`, `ShipWake`, `opensh_app::wake_strip`,
  `opensh::effects::hull_strips`, for the classes with units at the start; `None`: the
  size rules below): its strip time (`TotalWakeTime`: stock merchants 120 s, destroyers
  60 s, the boats 30 s), its start half width (`StartParameters`: 0.9 m for the Type VIIC,
  1.7–2.1 m for destroyers, 2.5 m for a medium merchant, 4.2 m for battleships) and its
  opacity speeds (`GlobalTransparency`) with the class's flank speed. A tower alone or a
  periscope's feather does not take the boat's strip. The viewer passes none (the size
  rules).
- *Foam opacity vs speed* (`wake::hull_opacity`): with the data, linear between the
  strip's `MinOpacitySpeed` and `FullOpacitySpeed` read as shares of the class's flank
  speed (merchants full from 0.27, warships from 0.6, the boats from 0.5; our reading,
  Likely: for the Type VIIC that is 4.4 m/s, where our fit to the observed wakes had put
  full opacity), a quarter more towards flank; else `wake::foam_opacity`: linear from rest
  to full at 4.6 m/s (9 kn), up to 1.25 at 7.6 m/s (fitted to the 5/11/15 kn wakes
  observed in play: faint and short, white, brighter).
- *The band's width per ship* (`wake::skirt_width`, `WakeUniforms::skirt`): metres out
  from the waterline at full width, `6 · s₀ · (0.2 + 0.8 r²)` with `s₀` the strip's start
  half width (without data `0.182 beam^0.877`, the power law through the Type VIIC and the
  battleships) and `r` the opacity (at most 1): 5.4 m (0.87 beam) for the boat at flank,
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
  as a rectangle round the boat and was replaced (the owner's view of our build, top-down
  at flank). The white on the water the hull map heaps along the fore body is cut the same
  way (`hulls-in-water.md`; drawn as a soft lace it read as a grey translucent halo).
  Observed in the original stock game at 16–17 kn: dense white against the hull, breaking
  outward into crisp-edged patches, narrow at the stem, wider aft
  (`notes/observed/presentation/wake.md`); the bow wave stays low (no tall sheet).
- *Cut foam* (a surface hull's band and trail, `WakeSample::streaky`; `fs_main` in
  `ocean.wgsl`): the data's animated foam (`Renderer::set_wake_foam_frames`: the twelve
  frames `foam01..12` the wake strips name, one array texture; else one procedural frame)
  in four world-anchored layers as the data's wake strip has them (`notes/formats/val.md`,
  `ShipWake`): tiles of 9, 11.25, 6.75 and 13.5 m (the layer sizes 2.0, 2.5, 1.5, 3.0),
  each playing its frames at the data's 12, 9, 10 and 11 frames a second, crossfaded from
  one frame into the next (neighbouring frames correlate at 0.95), each drifting slowly
  (0.35 of the data's texture scroll at full speed, read as tiles a second in world axes,
  *our choice*; rounded so the hour-long clock `WakeUniforms::params.w` wraps without a
  jump), turned or mirrored by a lattice symmetry and shifted so the layers do not line
  up, with a whole number of tiles per wave patch each (no seam where the cascade offset
  wraps). Mixed 0.45/0.25/0.15/0.15 (contrast ×1.3 back to about one layer's) and cut at a threshold `1.05 − 0.95 f` that falls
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
  w_s·k(U))·(1 + 0.3 (1 − e^(−a/0.5T))) + 3 s₀ max(a/T − 1, 0) + w_sweep`
  (`wake::trail_half_width`; `w_s` the band's width at the speed there, `k(U) = (U / 4.1
  m/s)^0.45` within 0.7 … 1.8, `wake::trail_spread`: as wide as the band at the stern at
  8 kn, about 1.4 times as wide for the boat at 17 kn and 1.7 for the destroyer at 25 kn,
  *our fit* to the calm-sea views of the original measured beside our renders; widening by
  30 % over its white life; the pale band spreading three start widths each side per strip
  time; `w_sweep` below);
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
  the hull and its band). Submerged hulls keep the older model: a pale turquoise aerated band (albedo (0.025,
  0.075, 0.08)) for minutes, white only where strong. Edges and foam are broken up by a
  world-anchored foam pattern (procedural bubble cells and streaks, tiling ≈ 9 m with the
  smallest wave patch; replaced by the data's foam frames with `set_wake_foam_frames`,
  which the game does with `foam01..12` and the viewer with the frames the unit's wake
  strip names; `set_wake_foam_texture` sets one still frame) and by large ≈ 25 m
  patches. Foam is lit like the whitecaps.
- *Trail curve* (`wake::curve_trail`, every wake kind: ships, the boat, submerged hulls,
  torpedo tracks). The game samples each unit's position every 5 s of simulation time and,
  while it turns, whenever its heading has changed by 6° (at most every 0.25 s;
  `opensh::effects`, `TRAIL_TURN_STEP`), so a hard-over boat gets a sample every 2 s and a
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
- *Hull wash* (particles, `wake::wash`; with `particles` and `wakes` on and a sea; the 8
  nearest surface hulls within 1.5 km faster than 1 m/s): only the spray at the stem.
  The white water along the hull is the sea's own cut foam (above) lying on the water the
  hull heaps up (`documentation/rendering/hulls-in-water.md`), not particles: observed in
  the original stock game at 16–17 kn, nothing stands up from the foam along the sides
  (`notes/observed/presentation/wake.md`). (Upright sheets of foam sprites heaped along
  the waterline drew a misty grey bank beside the hull and were removed.) Drops thrown up
  and out at the stem (up to `0.3` of `1.2 U²/2g`, gone in 1 s; small dense drops,
  `(0.25 + 0.18 h)` m at opacity 0.6: larger, thinner puffs read from above as grey discs) and *bow bursts*
  (`wake::bow_bursts`): when the bow slams into a crest, a fast sheet of water is thrown up
  and outward from the stem, breaking into streaks of droplets, 2–4 m up, wider than the
  hull, falling back within about 1–2 s and left behind as the hull runs on (observed
  screenshots; the data's bow spray generators: `Life` 1.5–2 s, `Size` 0.2–0.3 m growing
  to 1.5 ×, rates 500–2000 a second, white and opaque early in life, emitting only within
  a height window of the sea, `FastGenHeightControl`). Each particle flies ballistically:
  thrown up at `(5 + 4 r)·h` m/s and out to its side at `(1.5 + 3 r)·h` m/s (`h = 0.6 +
  0.5 slam`), a little forward with the bow, slowed by air drag (0.6/s), gone where it
  meets the sea. It is gated where the stem was when it was thrown, from the sea now:
  the slam, `smoothstep(0.25, 1.2 m/s, U × slope)` with `slope` the sea's slope along the
  heading there (the water climbing the stem as the bow drives into a front face; none on
  a back face), × the sea's rise there above the hull's mean waterline (the sea at −L/4,
  0, L/4), `smoothstep(0, 0.4 m)`, × `smoothstep(2, 7 m/s, U)` (*guesses*), 500/s: bursts
  come with the sea, not on a timer. The gate reads the sea along the stem's track every
  0.1 m and interpolates (`wake::SeaTrack`; the slots are 1–3 cm apart, and reading the sea
  three times per slot was most of the wash's cost): within 3 mm of the sea on metre-long
  ripples (`the_sea_along_the_track_is_the_sea`), the gate within 1 % of reading every
  slot. Three kinds (*our choice*): 76 % streaks of droplets
  (0.3–0.6 m wide, drawn stretched along their velocity over 0.07 s of flight, the
  droplet-streak sprite, opacity 0.95 × gate), 18 % fans of water (0.9–1.6 m wide spray
  sprites stretched over 0.12 s of flight, opacity 0.75, breaking up by 0.7 of the life)
  and 6 % a thin veil (puffs at opacity 0.12, gone within 0.9 s). No round puffs: clumps
  and mist puffs of 0.25–2 m (the earlier burst) read as cotton balls hanging over the
  casing and a grey haze drifting aft (the owner on our build). Extinction 0.02 (white
  water scatters on, it hardly shadows the rest of the burst). The spray and droplet
  sprite layers take the sky's light from all round (`effects.wgsl`: not the sphere
  normal's upper share, which left a camera-facing burst at 65 % of the sky light, grey
  beside the foam on the sea). Stateless (emission slots): a few hundred particles for the
  boat during a slam at 16 kn, none between. Not yet: the spray landing as foam on the
  deck and the sea (no state between frames).
- *Real data* (`opensh-viewer` `tests/it/real_wake.rs`, `real_wake_strips`, `#[ignore]`):
  wake strips in stock 97 (70 `.val`, strip times 5–120 s, median 30 s), OAE 304 (2–400 s,
  median 60 s), GWX 270 (2–120 s, median 60 s); every strip names foam frames; `foam01`
  decodes (128² stock, 512² in both mods).
- *Not drawn by the renderer*: the lag of the wash after a speed change comes from the
  inputs: the speed the game passes (the simulation's, which itself rises slowly) and the
  trail history it passes (see above).

**Particles** (CPU-built billboards, `effects` pass after the forward pass, before exposure
and bloom; at most 16,384, nearest kept; sorted back to front):
- Water column (below strength 1: shells, charges, crashes): ballistic spray (heights
  0.3–1 × H, slower fall for drag; opaque and the white of the data's torpedo explosion
  spray, 226, 233, 233), mist from the collapsing column drifting with the wind, a
  base-surge ring.
- *White curtain* (a torpedo's column, strength ≥ 1; `particles::curtain`): a wall of
  white water standing from the sea to its top as one sheet, 80 × strength^0.66 puffs, half
  a solid white body in the lower 55 % (soft puffs) and half streaks of falling water over
  the whole height (droplet streaks stretched along the fall line). Each puff has its place
  in the wall (a height share and a side offset growing with the height: a fan flaring to
  `CURTAIN_FLARE` 0.22 × H each side at the top) and rises to it as
  `1 − e^(−t/(0.4 s·(0.5 + 0.7 u)))`; the wall stands until `CURTAIN_HOLD` 1.7 s (+0–0.4 s),
  then sags (0.45 g) and thins out by `CURTAIN_GONE` 3.2 s (+0–0.3 s), and its mist comes
  as it falls (from 1.7 s, low, drifting, about 10 s). Lit as a wall of white water, from
  all round: albedo 1.55–1.6 (`CURTAIN_WHITE`), no self-shadow. A white additive flash at
  its foot for 0.8 s (the data's `$Splash_water` life; brightness 30, 0.35 H wide). *Our
  fit* to the hits observed in the original stock game (`notes/observed/combat/sinking.md`,
  "White curtain"): low at the hit, a fan above the masts 2 s later, a white wall about
  60 m wide hiding the hull's side at 560 m (233 in sRGB, about the data's spray colour),
  gone 3–4 s after the hit with a low grey haze left. The game's hit is three curtains
  along the hull (`IMPACT_COLUMN` 2.5, about 61 m, and two of 1.5 at ±14 m). Was a
  ballistic column (the drops reaching 61 m in 3.5 s and falling until 8 s), which read
  as grey cloud puffs with the hull showing through.
- Explosion: a 0.25 s additive flash (radiance 400); the *orange ball*: 24 puffs over
  `FIREBALL_RADIUS` 6 m × ∛strength, a white core cooling within 0.15 s, then orange
  (heat `0.5 e^(−t/1.8 s) + 0.5 e^(−t/0.15 s)`, `particles::fireball_heat`, glow 12 ×
  heat^1.5), dark red by 3–4 s, gone by 4–5.5 s; *our fit* to the ship broken by a torpedo
  observed in the original stock game ("Orange balls"): orange balls a few metres to a deck
  house across with yellow cores among grey smoke at the break and along the hull, for
  seconds (was 9 m, glow 80 and cooling within a second: a white-yellow ball filling the
  optic); then rising black smoke lit from below while young; strength ≥ 0.5 also throws 5 × ∛strength
  burning fragments on ballistic arcs (35–75°, 14–26 m/s × ∛strength), each a flame
  trailing black puffs, burning 4–10 s where it falls (`particles::fragments`, *our fit* to
  the observed C2 break). Underwater blast (`particles::underwater_blast`, at the given
  point, never moved to the surface): a 0.3 s muffled glow (2 × the bubble wide, radiance 12; 120 and 3 × read as a sun under water in the escort stills, under water its
  own light is not dimmed as daylight is: `effects.wgsl` splits lit and glow), a gas
  bubble of 4.5 m × ∛strength pulsing with a 0.6 s × ∛strength period and rising
  1.5 m/s for 2.5 periods, then 48 bubble puffs rising 0.6–1.8 m/s and spreading, bursting
  at the sea level (`build_with`'s `sea_level`, the ocean's); over a blast shallower than
  60 m a flat glowing sheet on the sea (half-width (bubble + 1.2 × depth) / 2, radiance
  25 × e^(−depth / 12 m), 0.4 s): the flash seen from above (*guesses*). Dome
  (`particles::dome`): a mound of spray 10 m × ∛strength high and 15 m wide rising in
  0.5 s and slumping by 2.8 s, then white water spreading and fading (e^(−t/5 s)).
  Funnel smoke: a thin wisp after the data's generator (`FunnelSmokeLook`, read by
  `opensh_app::funnel_smoke` from the particle library's `#funnel_smoke`; the default is the
  stock generator's): puffs every 0.12 s (`FUNNEL_INTERVAL`, ours) living the data's life
  (stock 12 s × 0.7 = 8.4 s, ±10 %), born the funnel's width and growing along the data's size
  curve (to about 2.4 ×), their opacity the data's (rate-weighted, × its opacity scale: stock
  0.12) × 2.5 (`FUNNEL_OPACITY_GAIN`: we draw about a tenth of the data's 90 particles a
  second) × the data's opacity curve (peak at 40 % of the life); colour the texture's mean ×
  the colour key at that peak × the colour scale (stock: dark brown, linear 0.042, 0.022,
  0.016). They climb 2.5–3.5 m/s (*fit to the observed wisps*), spread with √age and relax
  from the ship's velocity to the wind in 0.6 s (`FUNNEL_INERTIA_S`; the data's inertia 0),
  `x = x_e + w a + (v − w) τ (1 − e^(−a/τ))`. Fire:
  additive flame tongues living 0.9 + 0.08 × size s and rising at 5 + 0.9 × size m/s (a
  big fire's about 3 × its size tall: 20 m for an 8 m hold fire, *our fit* to the observed
  burning C2), yellow-white over most of their life and orange only at the tip (glow 22,
  `FLAME_GLOW`, *our fit* to the observed yellow-white cores), and a black column
  (`FIRE_SMOKE_LIFE`, 60 s): puffs shoot up (4–6 m/s, decaying over 8 s), then
  keep climbing at 2 m/s (`COLUMN_CLIMB`, *guess*: a buoyant plume; it used to level off
  near 60 m and swell into one opaque ball), widen to about 7 × the fire's size, drift with
  the wind and thin out (`e^(−a/18 s)`, gone over the last quarter of their life). A
  source that went out (`SmokeEmitter::out_for` > 0) makes no new flames or puffs; the
  column already in the air drifts off over its life, thinning `e^(−out/25 s)`. Fires among the effects' smoke
  sources (burning oil on the sea) cast the same point light as a ship's fire
  (`sinking::smoke_lights`, `rendering/sinking.md`) while particles are on (with their
  flames drawn; `EffectsSettings::OFF` leaves the frame unchanged).
- *White-out* (`PointEffectKind::Flash`, `particles::flash_overexposure`): a flash
  overexposes the view by up to `FLASH_EV` 2.8 stops (the tonemap pass's exposure, after
  the auto-exposure) as far as it fills it: the square of the share of the view's height a
  disc of `FLASH_REACH` 45 m × ∛strength round it covers, fading as it leaves the view
  (a wide screen's corner), saturating (`1 − e^(−6 Σ)`); full from 0.2 s to `FLASH_HOLD`
  4 s, gone by `FLASH_GONE` 8 s. A camera, not the world: the binoculars or a periscope
  trained on the flash 560 m off turn white (about 2.8 stops), the bridge's wide view
  hardly changes (about 0.1), another camera looking away not at all; indoors none. The
  game starts one with the last secondary blast of a break (`opensh::effects`,
  `BREAK_FLASH`: 3.2 s after the break, about 5 s after the hit). *Our fit* to the hit
  observed in the original stock game ("White-out"): 5 to 10 s after the impact the
  binocular view was overexposed (the sea 96 → 228 in sRGB, the hull's paint 70 → 155, the
  clear sky near white, the black smoke still dark: about 2.5 stops), not at the impact or
  the break, normal again by 18 s; its cause is not known.
- *Storm spray* (`effects::spray`; with `particles` and a sea): above `SPRAY_ONSET`
  11 m/s (full at `SPRAY_FULL` 18 m/s; 0.63 at the original's storm, 15 m/s) the wind tears
  white spray off the highest crests within `SPRAY_RANGE` 200 m of the camera and carries
  it downwind: puffs of 0.8–2 m growing to about twice that, thrown up 1.5–3.5 m/s and
  falling back (0.45 g), carried from the crest's speed to 0.55–0.8 of the wind (relaxing
  over 0.4 s), stretched along their flight, opacity 0.6 × crest × strength, gone within
  `SPRAY_LIFE` 1.8 s. A crest throws from 1.3 standard deviations of the sea's height up,
  fully from 2.1 (about the highest 5 %). Stateless and anchored to the world: the sea is
  cut into 12 m cells on a world lattice (the render origin's world position from the
  ocean, in `f64`), each cell throwing at its own seeded slots every 0.7 s (÷ particle
  density); a slot throws when a crest stood at the cell's point then, read from the sea
  now where that crest has travelled since (downwind at the peak's phase speed,
  `√(g λ/2π)` with λ = 76 σ, the observed sea's 19 `H_s`), so a puff fades in and out
  with its crest and never pops (`a_puff_fades_in_and_out_and_flies_downwind`); the
  camera only picks the cells near enough (`spray_is_anchored_to_the_world_not_the_camera`).
  One read of the sea's displacement per slot (`OceanPass::displacement_at`, no height
  search); shaded in blocks of 4 × 4 cells. *Our fit*: Beaufort 7–8 ("foam blown in
  streaks", "edges of crests break into spindrift", 14–20 m/s, WMO sea-state code); the
  original's storm at 15 m/s shows soft white over breaking crests, none is seen at
  10 m/s (`notes/observed/presentation/sea-state.md`, `storm.md`). Cost: within the
  frame-time noise (the storm mission from 40 m at 1920×1080, 3.4–3.5 ms with and
  without). Not yet: foam lingering on the sea after a crest has passed (the sea's
  whitecaps have no memory; ADR 0015 Deferred).
- Lighting: sprite alpha = coverage, sprite grey = density detail; a sphere normal across
  the billboard (wrapped Lambert) for volume; forward scattering (Henyey–Greenstein,
  g = 0.6) for thin spray and mist; per-group **self-shadow**: the coverage of up to 64
  puffs between each puff and the sun (and above it, for the sky) gives a transmittance
  (after "Opacity shadow maps", Kim and Neumann 2001; white spray shadows weakly, black
  smoke strongly; the sums run for eight puffs side by side, each in the same order as
  one at a time, so the compiler vectorises them and the result is the same to the bit);
  **aerial perspective** per group from the CPU atmosphere model
  (`sky::aerial`, same as the ocean's 8 steps). HDR emission makes bloom and the
  auto-exposure react to fire and flashes.
- **Soft particles** (T. Lorach, "Soft Particles", NVIDIA 2007): no depth attachment; each
  fragment reads the forward pass's depth (sample 0 with MSAA; stored only when particles
  are drawn), rebuilds the scene distance and fades over 0.35 × size; also fades near the
  camera. Premultiplied alpha with an occlusion share (1 = "over", 0 = additive).
- **World-fixed sheets** (`Particle::sheet`; no effect uses them at present): a quad spanned by `streak` (half-length, `v`) and
  `sheet` (half-height, `u` from the base at `−sheet`), not turned towards the camera at
  all; it fades as the view turns edge-on to it (`edge_fade`, `|n·view|` from 0.4 down to
  0.08).
- **Stretched billboards** (tracers, falling stores, propeller wedges): the quad
  runs along the particle's half-length axis and faces the camera around it, `size` wide;
  on screen it is at least as long as it is wide (`max(|axis| sin θ, size/2)` each way, θ
  between the axis and the line of sight; end-on a round dot). The sprite's `u` runs up
  across the quad, `v` along it. An optional edge-on fade (`Particle::edge_fade`, the
  instance's `streak.w`) lowers the opacity as θ falls below about 35° (not used by
  tracers).
- Sprites: six procedural 128² layers (puff, spray, flame, bubbles, glow, droplet streak: thin opaque filaments and fine drops in a slim ellipse, drawn stretched along a velocity) with mips,
  made at start-up; each can be replaced by data textures
  (`set_effect_sprite`, e.g. the data's shell splash for spray), each drawn by its
  generator's `Blending` (`opensh_app::sinking::data_sprites`: 0 → `SpriteAlpha::Alpha`,
  the texture's alpha is the coverage; 1 → `SpriteAlpha::Luminance`, additive, brightness
  is the coverage; `notes/formats/controllers/README.md`). The bubble sprite (propeller wash,
  blasts, torpedo and sinking bubbles) is the particle library's bubble texture; a 32-bit
  TGA keeps its fourth byte as alpha even when its header declares none
  (`notes/formats/tga.md`, "Alpha bits"; one mod pack's bubble texture is such a file and
  drew as squares before).

**Quality** (`EffectsSettings`): `wakes`, `kelvin_waves`, `particles`,
`particle_density` (0.1–1, scales every particle count and emission rate, like the
original's particle density slider, `notes/observed/ui/front-end-menus.md`).

**Cost** (RTX 4090, Vulkan, 1920×1080, MSAA 4x; 10 wakes, 2 water columns + 1 explosion,
3 funnels + 2 fires = 1,095 particles; `stress_render_effects_cost` and `effects_shot`):
frame + readback 2.44 ms without effects, +0.25 ms with the wakes, +0.89 ms with
everything (quiet machine; with other GPU work running, +0.6 and +1.1–1.4 ms). CPU record
time with effects ≈ 0.6 ms (particle generation, self-shadow capped at 64 occluders per
group, aerial perspective per group, sort); without ≈ 0.03 ms. With the broader hull wash (second pass; the 8 nearest of the 10 wakes add about 3,900 particles, 5,024 in all): +0.5 ms
with the wakes, +5.0 ms with everything, CPU record 4.3 ms (the wash is by far the largest
particle set of the frame). With the narrower wash and its level of detail (third pass; `stress_render_effects_cost`, same machine): before 2.87 / 3.41 / 7.27 ms
(off / wakes / all), CPU record 3.76 ms, 5,024 particles; after 2.60 / 3.19 / 4.38 ms, CPU
record 1.19 ms, 1,943 particles. With the hull wash reduced to the stem spray and the
cut foam on the sea (`effects_shot`, best of six runs each, same machine with other GPU
work running): before 2.63 / 3.83 / 5.43 ms (off / wakes / all), CPU record 1.84 ms,
2,004 particles; after 2.73 / 3.97 / 5.03 ms, CPU record 1.08 ms, 1,273 particles (the
cut foam's two texture reads are within the noise; the boat alone at 16 kn draws about 60
particles instead of about 360). The animated foam's four layers add six texture reads in
wake-foam pixels only (two per sea pixel as before); not yet measured apart: with other
work on the shared GPU the same frame took 10–45 ms between runs. The hull foam's density
field (a third noise scale, the bow arms) and the trail's large patches: the viewer's VIIC
at 17 kn from the quarter, 1920×1080, second frame with readback, best of four, before /
after 3.9 / 4.7 ms (the GPU about 15 % busy with other work; within its noise, at most
about 0.8 ms).

In the game (stock, the convoy mission at 17:00 from the bridge and in a storm, 1920×1080,
about 3,250 particles, release, CPU ms per frame, best of three runs of 1,200 frames each
on a machine shared with other work): the hull map 1.0–1.4 → 0.02 (built on the GPU,
`hulls-in-water.md`, "On the GPU"), the hull wash and draining decks 1.2–1.6 → 0.09
(`SeaTrack`), the particle build and upload 0.9–1.2 → 0.45 (self-shadow in lanes,
the draw order sorted as distance and index instead of whole particles, the ready-made
groups and working lists kept between frames: `ParticleGroups`, `WashScratch`,
`ParticleBuffers`); the renderer's encode stage 5.9 → 1.9 ms at the bridge and 5.0 → 1.7 ms
in the storm, the main thread's allocations 3,100–3,250 → 2,500–2,650 a frame (the render
stage's 1,570 → 1,040; 5.1 → 2.7 MB a frame). The frame then waits about 4 ms in the
present for the display's 120 Hz. Pictures of the wakes, the bow from close by, a deck
just surfaced and diving, smoke and a sinking ship in a calm sea and a storm were
byte-identical before and after.

**Screenshots**: `cargo run --release -p opensh-render --example effects_shot --
../tools/local/effects` writes wakes (high, low, sunset, bow, stern views, each also
without effects), torpedo tracks (steam vs electric), a hit (water column + explosion) at
0.05–15 s at noon and low sun, smoke (funnel and burning ship) and the busy 1080p frame, and
prints the cost. Checked by eye: white stern wash breaking into patches and a turquoise band
behind it, bow-wave whiskers and side wash, Kelvin waves faint in a 6 m/s sea (no moiré),
the steam torpedo's line visible and the electric one not, a white spray column with an
orange fireball and black smoke, plumes drifting downwind and reddened at a low sun.

**Suggested game mapping** (`opensh` crate, not done here): per `UnitView` of kind `Ship` →
`Wake { kind: Hull, heading, speed, beam/length from the unit's class or model bounds }`;
the player's or an AI `Submarine` → `Hull` when surfaced, else `Submerged { depth: keel
depth }`; `Torpedo` → `Bubbles { visibility: 0.2, strip }` with the class's surface strip
from the data (`EffectsTracker::set_torpedo_classes`, steam types only). Trails from a per-unit ring buffer of positions sampled every ≈ 5 s (ages from sim
time); a stopped unit or one no longer reported frees its trail; a spent torpedo's
(hit, ran out, sank) is kept as a `Bubbles` wake with speed 0 at its end point, fading,
and freed `TORPEDO_TRAIL_LIFETIME` (90 s, *open value*) after the end
(`opensh::effects`, `a_spent_torpedo_trail_fades_and_is_freed`). `SimEventKind::TorpedoHit` → `WaterColumn` at the hit position (on the surface) plus
an `Explosion` a few metres up; `Explosion { strength }` → `Explosion` (or `WaterColumn` when
below the surface), strength normalised to a torpedo warhead; the effect is kept with its
start tick and `age = (now − start)` until `duration()`. Funnel `SmokeEmitter`s per ship with
a funnel (position from the model's funnel node or above the hull centre, density from the
engine order), `Fire` while a unit is damaged below about 50 % integrity or sinking. `wind`
from the weather, `time` = sim time in seconds.

**Not yet**: a
simulated world-space foam field that persists and spreads (the frame is stateless),
original effect textures for the explosion masks and the wake streak textures (`notes/content/world/missions-and-misc.md`; one foam frame and the four
particle sprites can be passed in, the viewer passes the foam frame, "Sinking ships" the
smoke, flame and bubbles; the streak textures' shape is followed analytically), per-class
strip widths from the data's wake strips (the renderer derives them from beam and length), lighting by flashes (fires light
the scene, "Sinking ships"),
shadows of ships on smoke and of smoke on the sea, foam memory when a wake's trail is not
supplied (a straight track is drawn), wake foam seen from below, rain/snow particles, bioluminescent or night-lit wakes (the original's wakes are brighter than the boat and
the sea at night: observed in screenshots of the original,
`notes/observed/presentation/environment.md`) and GPU-side particle generation.
