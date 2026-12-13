# Rendering: effects (wakes, particles)

## Effects

Wakes, torpedo tracks, explosions, water columns, funnel smoke and fire (ADR 0009 "Ocean":
foam from wakes, Kelvin wakes, spray; "Weather": wind-driven smoke). Code:
`opensh_render::effects` (input types, `wake.rs`, `particles.rs`, `sprites.rs`),
`src/pass/effects.rs`, `shaders/effects.wgsl`, the wake part of `shaders/ocean.wgsl`.
Observations of the original used for art direction only: `notes/observed/presentation/environment.md`
and `notes/observed/presentation/exterior-rendering.md` (owner's screenshots of the original (2026-12-11); white bow wash and stern foam bed at 13 kn, a long narrow pale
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
  `Explosion` (flash, fireball, black smoke); `strength` 1 = a torpedo warhead; `age` in
  seconds; `duration()` says when it is over. Water effects start at `position.y` (the
  caller puts it on the sea surface).
- `SmokeKind`: `Funnel` (grey, drifts), `Fire` (flames + black column); `velocity` is the
  ship's, so the plume trails behind a moving ship in the relative wind.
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
original's wakes at 5, 11 and 15 kn and its warships' (observed by an agent playing the original stock game (2026-12-12), `notes/observed/presentation/wake.md`) and the
data's wake strips (`notes/formats/val.md`, `ShipWake`); the numbers are ours where the data
has none:
- *Kelvin waves*: analytic stationary-phase pattern behind the bow — the transverse and
  divergent systems with wave angle `tan θ = (1 ∓ √(1 − 8 tan²α)) / (4 tan α)` inside the
  19.47° wedge and phase `k₀ r cos(θ − α) / cos²θ`, `k₀ = g/U²` (Lamb, *Hydrodynamics*
  §256; Lighthill, *Waves in Fluids*, 1978). Added as a slope (normal perturbation) to the
  wave grids' slopes; amplitude `0.04 U²/g · √(beam/8)` (low: no wave pattern shows beside
  the wakes observed in that agent play in a moderate sea) decaying as `√(L/(L+r))`, range 15 L (≤ 800 m), an
  Airy-like fade outside the cusp line, waves shorter than the pixel's long footprint axis
  faded out (no moiré at grazing views).
- *Hull frame on the displaced sea*: the bow wave, the side wash and the trail's gate are
  laid out on the displaced surface point (`in.rel.xz`), the trail itself on the
  undisplaced one (its foam moves with the water). Laid on the undisplaced grid, the band
  slid by the waves' horizontal displacement, opening strips of open water between hull and
  foam and pushing foam ahead of the stem (`gpu_hull_wash_hugs_the_hull_in_a_choppy_sea`,
  2026-12-12).
- *Patch edges fade*: the bow wave and side wash fade in over the stem (`−0.01 L … max(0.02 L, 0.8 m)`, and the side wash's
  0.3 m base margin grows in with the entry, so a short hull, the periscope's feather, starts
  as a V at its stem rather than a square-fronted strip) and
  out past the stern (`1.0 L … 1.3 L`), the trail is gated to zero ahead of the bow
  (`gate` in `sample_wakes`), and the lacy part of whitecaps and wake foam is multiplied by
  a smoothstep of its own strength (wake foam also gets fainter, not only lacier, as it
  thins), so no straight patch edge and no stray white cracks where the foam strength is
  about zero (`gpu_wake_leaves_the_sea_ahead_of_the_stem_untouched`).
- *Foam opacity vs speed* (`wake::foam_opacity`): linear from rest to full at 4.6 m/s (9 kn),
  up to 1.25 at 7.6 m/s (the data's strips fade in linearly with speed, in a unit we cannot
  tell; fitted to the 5/11/15 kn wakes observed in that agent play: faint and short, white, brighter).
- *Bow wave and side wash*: a low white curl at the stem (`e^(−x/0.05 L)`), a short weak
  crest spreading at `|y| ≈ half breadth + 0.15 x` (decaying over 0.2 L), and a band of
  white water hugging both sides, `min(beam, 9 m)·(0.45 + 0.4 x/L)·entry·(0.4 + 0.6
  opacity) + 0.3 m` wide outside the waterline half breadth (about half a beam each side
  amidships at standard speed, as observed in the same agent play; a fine entry over 0.15 L, narrower at the
  stern; `entry = 0.25 + 0.75 smoothstep(0, 0.15 L, x)` keeps it narrow at the stem). At
  flank (`flank = smoothstep(1.1, 1.25, opacity)`) the band is a collar round the whole
  outline from the stem, about the same width along the hull (entry from 0.7 over 0.06 L,
  `0.45 + 0.15 x/L`), hardly broken and drawn as soft foam (the owner's screenshots of the
  original at flank, 2026-12-13). The
  band is foam from the centre line out (the hull hides the inside), so no strip of open
  water opens between hull and foam whatever the model's exact waterline: a solid white rim
  over the inner 30 %, then broken into patches and lace by the foam pattern and
  world-anchored streak noise (value noise stretched along the heading, cells ≈ 7 m × 1.6 m
  plus a finer octave; `wake_streaks`), with a ragged outer edge; brightest at the bow
  shoulders (≈ 0.15 L), running into the trail. No tall bow sheet: the bow waves observed in that agent play
  stay low.
- *Foam in shadow*: wake foam gets at least 55 % of the sun where a hull shadows it (a thick
  scattering layer lit through the bright water round it); fully shadowed, the hull's
  shadow read as a band of dark water between hull and foam (observed in the same agent play: the foam along the
  hull stays white).
- *Trail*: a smooth curve through the stern's positions (the given track shifted by half a
  length; see *Trail curve* below) with, per point, age `a`, distance and the speed the hull
  had there (from the track: distance over time between points, so after a speed change the
  stern shows the speed of the last stretch and the older trail keeps the old look; a
  straight track uses the current speed). The trail is laid where the stern was and stays
  there on the sea: in a turn it leaves the stern at an angle and runs off in an arc, after
  the rudder is reversed it is a hook, and the old arcs lie beside it as broad pale bands
  (observed by an agent playing the original stock game (2026-12-13), `notes/observed/presentation/wake.md`, "Hard
  turns at flank"). A surface hull's white strip lasts `T = 30 s·(L/67 m)^1.3` (15–180 s;
  through the data's strip times 30 s for the 67 m boat, 60 s for a 115 m destroyer, 120 s
  for a 190 m battleship), so its length is speed × T: about one hull length at 5 kn, three
  at 15 kn. Half width `0.5 beam + min(beam, 9 m)·(0.25 + 0.35 (1 − e^(−a/0.5T)) + 0.6
  max(a/T − 1, 0)) + w_sweep` (about one and a half beams at the stern, barely spreading
  while white: observed at flank on a straight run, the trail is about the hull's beam; the
  pale band spreading by 0.6 beam each side per strip time; `w_sweep` below);
  history samples not astern of the hull's centre now (a frame between two simulation steps
  given the newer position) are skipped, so the strip never starts beside the hull or ahead
  of the bow (`trail_never_starts_ahead_of_the_stern`); a band with soft edges
  (`1 − smoothstep(0.3, 1.2, r)` of the relative distance `r`), a thinner middle (× 0.75 on
  the centre line, the rims of hull foam brighter), edges and density broken by the streak
  noise and the patches; foam `0.85·intensity·mix(0.55 + 0.5 s, 0.45 + 0.65 s,
  smoothstep(0.35, 0.8, intensity))` with `s` the streak noise stretched along the trail
  (cells ≈ 16 m × 1.6 m), drawn as a soft sheet (`WakeSample::streaky`: cover = the foam
  strength shaded by the pattern and patches, not the foam pattern's lace threshold:
  observed, the trail is smooth and streaky, not patches of white); intensity
  `opacity·max((1 − a/T)^2.5, 0.5·share(κ)·(1 − smoothstep(2T, 6T, a)))`: white and
  brightest at the stern, most of the white gone by `T/2` (1.5–2 hull lengths at flank, the
  owner's screenshots, 2026-12-13), then a pale band (sub-grid ripple variance × (1 − 0.6
  slick), so the sun glitter shows it) that holds for about a minute and is gone by `6T`
  (3 min for the boat; *our fit* to the observed old arcs). `share(κ) = 0.2 + 0.8
  smoothstep(0.0008, 0.0033, κ)` of the path's curvature κ (rad/m, mean over a hull
  length): a turn's band is broad and plain, a straight run's faint (*guess*). No round
  cap past the strip's old end: beyond its last point it ends within a third of its half
  width (a distance to a polyline is a capsule there; the cap at the stern stays, under
  the hull and its band). Submerged hulls keep the older model: a pale turquoise aerated band (albedo (0.025,
  0.075, 0.08)) for minutes, white only where strong. Edges and foam are broken up by a
  world-anchored foam pattern (procedural bubble cells and streaks, tiling ≈ 9 m with the
  smallest wave patch; replaced by the data's foam frame with `set_wake_foam_texture`, which
  the viewer does with the first frame the unit's wake strip names) and by large ≈ 25 m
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
     chord; densified to about 1 m. Where a sparse straight run meets a densely sampled turn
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
  nearest surface hulls within 1.5 km faster than 1 m/s): white water heaped against both
  sides, rising with speed to `H = 1.2 U²/2g` (the flow's stagnation height plus spray;
  0.4 m at 5 kn, 2.0 m at 11 kn, 3.6 m at 15 kn, at most half the beam), highest at
  the stem, lower amidships, up again at the stern quarter. Every heap and puff is a sheet
  **fixed in the world** (`Particle::sheet`), spanned by its length along the hull and a
  direction leaning outboard from its base on the waterline, so nothing about it moves or
  turns when only the camera does. Per side a lane of heaps of white water (the procedural
  foam sprite, dense along the base with a ragged crest; leaning 80° from the horizontal,
  as tall as 1.5× the water's rise plus the 0.3 m its base reaches under the sea, at least
  1.2× as long as the tallest heap, opacity 0.8, base on the waterline; heights 0.35–1 ×
  the local rise and a whole spacing of jitter in place, so side-on they merge into a
  ragged bank; they settle into the trail's flat foam 0.95–1.3 L behind the stem) and one
  lane of low puffs lying on the inner half of the foam band (leaning about 17°, base just
  under the sea, denser and more opaque near the hull; the band itself is the sea's foam:
  two wide lanes of grey sheets floating over it once read as paper strips beside the hull),
  spaced `max(0.2 beam, 1.2 m)`, every puff's front edge behind the stem
  (`wash_hugs_the_hull_and_stays_behind_the_stem`), moving aft with the water for `1.6 L/U` (fading out
  `1.0 … 1.6 L` behind the stem, so the white water runs on into the trail) and sitting
  on the sea surface at their position (`ocean.surface_height`), plus a little spray at the
  stem. *Bow bursts* (`wake::bow_bursts`): when the bow drives into a crest a cloud of
  clumpy white spray is thrown up 2–4 m around the stem, wider than the hull, left behind
  as the hull runs on and gone in 2 s (the data's bow spray generators: `Life` 2 s, emitting
  only within a height window of the sea, `FastGenHeightControl`; the owner's screenshots,
  2026-12-13). Each puff is gated by the sea's rise, now, where the stem was when it was
  thrown, above the hull's mean waterline (the sea at −L/4, 0, L/4): `smoothstep(0.25,
  0.7 m)` × `smoothstep(2, 7 m/s, U)` (*guess*; in an 8 m/s wind at flank about one moment
  in four), opacity 0.65 × gate, 40/s. So a low casing goes awash from about standard speed and a high freeboard does not
  (observed by an agent playing the original stock game (2026-12-12), `notes/observed/presentation/wake.md`: the boat's deck dry at 5 kn, awash at 11 kn, in white water at 15 kn).
  **The wash stays put in the world while the hull slides through it**, straight or
  turning, at any speed: the slot clock is fixed (as fine as a hull at 12 m/s needs,
  `WASH_SLOT_SPEED`) and a slower hull keeps an evenly spread share `U / 12 m/s` of the
  slots (a golden-ratio rank, so a higher share keeps a superset); a puff's distance from
  the stem is the water's travel over its age (the present speed, then the track's
  speeds), so a change of speed moves no puff that is out (a clock of `spacing / U`
  renumbered every puff on the slightest change of speed, and late in a run they raced
  along the hull, forward in a turn as the speed dropped). Behind the stern the puffs
  follow the stern's path, the circle through the hull's centre and its two newest track
  samples, not the present heading (`wash_stays_put_in_the_world_straight_and_turning`:
  8 and 16 kn, straight and turning 2.5°/s, frames 1/20 s and 0.4 s apart: no puff moves
  forward faster than 0.1 U, none behind the stern faster than 0.1 U;
  `wash_does_not_jump_when_the_speed_changes`).
  Stateless (emission slots), about 360 particles for the boat at 15 kn near the camera;
  the same particles for any camera within full detail (`wash_sheets_are_fixed_in_the_world`).
  *Level of detail* (`wake::wash_detail`): full count within 180 m of the hull, then
  `180 m / distance` of it (at least 20 %): emission does not change, a hash per puff
  thins them out (fading over the cut) and the kept ones grow longer along the hull, both
  continuously with distance (`wash_thins_out_with_distance`). A sheet fades as the view
  turns edge-on to it (edge-on fade 0.6 heaps / 0.8 puffs): heaps seen from nearly
  overhead on their own side, puffs from near the water; the sea's foam band carries the
  wash there. Seen broadside from the waterline it is a bank, not a row of upright streaks
  (`gpu_wash_seen_broadside_is_no_picket_fence`: per screen column the rows the wash
  brightens above the waterline band, no column far taller than its neighbours). Seen
  from a camera orbiting the hull it stays on the waterline
  (`gpu_wash_stays_on_the_waterline_as_the_camera_orbits`: yaws ±40°, pitches 3–80°, a
  dark box for the hull; white just outboard of the waterline, little on the sea 1.2–2 m
  beyond it, nothing over the deck from above, nothing 14 m out). History: once every
  stretched quad came out shorter than it was wide (its on-screen axis pointed
  backwards), and side-on the wash was a picket fence of thin grey stakes 2–5 m tall;
  then the heaps were quads facing the camera about an axis through a centre lifted above
  the water, so they swung with the view: from above they lay out on the sea beside the
  hull (13–23 of the orbit test's 24 sea points, now 0–6) and their dense edge flipped
  sides.
- *Real data* (`opensh-viewer` `tests/it/real_wake.rs`, `real_wake_strips`, `#[ignore]`):
  wake strips in stock 97 (70 `.val`, strip times 5–120 s, median 30 s), OAE 304 (2–400 s,
  median 60 s), GWX 270 (2–120 s, median 60 s); every strip names foam frames; `foam01`
  decodes (128² stock, 512² in both mods).
- *Not drawn by the renderer*: the lag of the wash after a speed change comes from the
  inputs: the speed the game passes (the simulation's, which itself rises slowly) and the
  trail history it passes (see above).

**Particles** (CPU-built billboards, `effects` pass after the forward pass, before exposure
and bloom; at most 16,384, nearest kept; sorted back to front):
- Water column: ballistic spray (heights 0.3–1 × H, slower fall for drag), mist from the
  collapsing column drifting with the wind, a base-surge ring. Explosion: a 0.25 s additive
  flash (radiance 400), a fireball cooling from white-yellow to dark red (radiance ≈ 80 → 0)
  and rising black smoke lit from below while young; strength ≥ 0.5 also throws 5 × ∛strength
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
  Funnel: puffs every 0.35 s rising with
  decaying buoyancy, relaxing from the ship's velocity to the wind
  (`x = x_e + w a + (v − w) τ (1 − e^(−a/τ))`, τ = 3 s), √age spread, 45 s life. Fire:
  additive flame tongues living 0.9 + 0.08 × size s and rising at 5 + 0.9 × size m/s (a
  big fire's about 3 × its size tall: 20 m for an 8 m hold fire, *our fit* to the observed
  burning C2) and a black column (60 s): puffs shoot up (4–6 m/s, decaying over 8 s), then
  keep climbing at 2 m/s (`COLUMN_CLIMB`, *guess*: a buoyant plume; it used to level off
  near 60 m and swell into one opaque ball), widen to about 7 × the fire's size, drift with
  the wind and thin out (`e^(−a/18 s)`, gone over the last quarter of their life).
- Lighting: sprite alpha = coverage, sprite grey = density detail; a sphere normal across
  the billboard (wrapped Lambert) for volume; forward scattering (Henyey–Greenstein,
  g = 0.6) for thin spray and mist; per-group **self-shadow**: the coverage of up to 64
  puffs between each puff and the sun (and above it, for the sky) gives a transmittance
  (after "Opacity shadow maps", Kim and Neumann 2001; white spray shadows weakly, black
  smoke strongly); **aerial perspective** per group from the CPU atmosphere model
  (`sky::aerial`, same as the ocean's 8 steps). HDR emission makes bloom and the
  auto-exposure react to fire and flashes.
- **Soft particles** (T. Lorach, "Soft Particles", NVIDIA 2007): no depth attachment; each
  fragment reads the forward pass's depth (sample 0 with MSAA; stored only when particles
  are drawn), rebuilds the scene distance and fades over 0.35 × size; also fades near the
  camera. Premultiplied alpha with an occlusion share (1 = "over", 0 = additive).
- **World-fixed sheets** (hull wash): a quad spanned by `streak` (half-length, `v`) and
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
- Sprites: six procedural 128² layers (puff, spray, flame, bubbles, glow, foam) with mips,
  made at start-up; the first five can be replaced by data textures
  (`set_effect_sprite`, e.g. the data's shell splash for spray), each drawn by its
  generator's `Blending` (`opensh_app::sinking::data_sprites`: 0 → `SpriteAlpha::Alpha`,
  the texture's alpha is the coverage; 1 → `SpriteAlpha::Luminance`, additive, brightness
  is the coverage; `notes/formats/controllers/README.md`). The bubble sprite (propeller wash,
  blasts, torpedo and sinking bubbles) is the particle library's bubble texture; a 32-bit
  TGA keeps its fourth byte as alpha even when its header declares none
  (`notes/formats/tga.md`, "Alpha bits"; one mod pack's bubble texture is such a file and
  drew as squares before). The foam heap is never replaced:
  the hull wash keeps its own shape whatever replaces the spray (a splash column stretched
  along the hull would stand up as a column).

**Quality** (`EffectsSettings`): `wakes`, `kelvin_waves`, `particles`,
`particle_density` (0.1–1, scales every particle count and emission rate, like the
original's particle density slider, `notes/observed/ui/front-end-menus.md`).

**Cost** (RTX 4090, Vulkan, 1920×1080, MSAA 4x; 10 wakes, 2 water columns + 1 explosion,
3 funnels + 2 fires = 1,095 particles; `stress_render_effects_cost` and `effects_shot`):
frame + readback 2.44 ms without effects, +0.25 ms with the wakes, +0.89 ms with
everything (quiet machine; with other GPU work running, +0.6 and +1.1–1.4 ms). CPU record
time with effects ≈ 0.6 ms (particle generation, self-shadow capped at 64 occluders per
group, aerial perspective per group, sort); without ≈ 0.03 ms. With the broader hull wash (2026-12-12,
second pass; the 8 nearest of the 10 wakes add about 3,900 particles, 5,024 in all): +0.5 ms
with the wakes, +5.0 ms with everything, CPU record 4.3 ms (the wash is by far the largest
particle set of the frame). With the narrower wash and its level of detail (2026-12-12,
third pass; `stress_render_effects_cost`, same machine): before 2.87 / 3.41 / 7.27 ms
(off / wakes / all), CPU record 3.76 ms, 5,024 particles; after 2.60 / 3.19 / 4.38 ms, CPU
record 1.19 ms, 1,943 particles.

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

**Not yet**: original effect textures for the explosion masks, the animated foam frames and
the wake streak textures (`notes/content/world/missions-and-misc.md`; one foam frame and the four
particle sprites can be passed in, the viewer passes the foam frame, "Sinking ships" the
smoke, flame and bubbles; the streak textures' shape is followed analytically), per-class
strip widths from the data's wake strips (the renderer derives them from beam and length), lighting by flashes (fires light
the scene, "Sinking ships"),
shadows of ships on smoke and of smoke on the sea, foam memory when a wake's trail is not
supplied (a straight track is drawn), wake foam seen from below, rain/snow particles, bioluminescent or night-lit wakes (the original's wakes are brighter than the boat and
the sea at night: observed in the owner's screenshots of the original, 2026-12-11,
`notes/observed/presentation/environment.md`) and GPU-side particle generation.
