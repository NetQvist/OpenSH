# Rendering: propeller wash

## Propeller wash

Code: `src/screws.rs` (input types, derivation; unit tests in `src/screws/tests.rs`), the particle groups join the
effects pass (`renderer/prepare/groups.rs`), the surface boil is a sea patch of `shaders/ocean.wgsl`
(the same `Boil` patch "Sinking ships" uses); the data's generator is read by
`opensh_fxdata::prop_wash`. Observations: the cloud of fine bubbles round the screws of a dived
boat (`notes/observed/presentation/underwater.md`, "Propeller wash of the dived boat"),
bubbles and turbulence behind the screw (`notes/observed/presentation/environment.md`,
`notes/observed/presentation/exterior-rendering.md`). The bubbles under water come from the
particle library's propeller wash generator (`#Propeller_wake`,
`notes/formats/controllers/dat-particle-generator.md`); the surface's churn, boil and
spray, and the bubbles of a data set without the generator, are ours (*guess*) with the
physical trend of cavitation (strong at the surface and at high tip speed, faint at depth).

```rust
renderer.set_screws(Some(&ScrewsFrame {
    time,                    // f64 s, the same clock as set_effects / set_ships
    screws: &[ScrewVisual { hub, axis, radius, velocity, rpm, load, throttle, seed }],
}));
renderer.set_propeller_wash(Some(wash));    // once: the data's generator (PropWash)
renderer.set_effect_sprite(EffectSprite::Wash(i), Some((&texture, SpriteAlpha::Alpha)));
```

- `hub` render-frame metres (waves included if the hull rides them); `axis` unit vector of
  the thrust (forward when going ahead); `radius` blade length; `velocity` the hub's
  velocity (m/s) in the render frame, so the trail stays where the water was left (a frame
  that moves with the ship passes the ship's velocity relative to the water); `rpm` signed
  (negative = backing: the wash goes forward along the axis); `load` 0 to 1 (about 0.3
  steady, towards 1 when accelerating, backing or crash-stopping); `throttle` the share of
  the plant's rated revolutions, 0 to 1 (`UnitView::shaft_share`); `seed` fixed per screw.
  The depth is not an input: the renderer takes the sea's height at the hub (waves
  included, `ocean.surface_height`; level 0 without a sea) so the two cannot disagree.
- Strength (`screws::strength`): cavitation = `smoothstep(3, 12 m/s, tip speed)` × pressure
  `(0.12 + 0.88 e^(−(depth − r)/8r))` × `(0.35 + 0.65 load)`; churn of the surface likewise
  with `e^(−(depth − r)/1.5r)` and tip speed 2 to 7 m/s. Nothing below 0.15 rev/s.
- Data bubbles (`PropWash`, with the generator handed over; all three sets have it): each
  bitmap (at most three, sprites `EffectSprite::Wash(0 … 2)` = the bitmaps' textures, alpha
  blended) emits at its rate (`Rate × DensityScale`: 10, 17.5 and 5 a second) at every depth,
  each birth kept with the probability `throttle × particle_density` (the lattice of births
  stays put while the throttle changes; none at all stop or below 0.15 rev/s), and in the
  packs × the camera-distance fall (full within `GlobalScale.Distance` 10, linearly to the
  far `DensityScale` 0 at `GlobalScaleFar.Distance` 35, in the data's length unit of 10 m:
  100 m and 350 m, *Likely*; read as metres the cloud was gone at 35 m, where it is seen). A particle lives `Life × LifeScale`
  (2.1 s ± its variation), is born anywhere on the disc (radius from the node's mesh) and
  left in the water (`hub − velocity·a`, the data's `InertiaCoef` 0), swirled round the axis
  (the jet's widening `0.3 r √a` and the swirl of the procedural bubbles below: ours),
  carried aft by the slipstream at 1.5 × the boat's speed relaxing over 1.5 s
  (`WASH_DATA_PUSH`, *our fit*: none at rest, at flank the cloud reaches about twice as far
  behind the screws as the boat's speed over the life alone; the procedural jet's push by
  the tip speed streamed the sprites out into a long, sparse cone of single "snowflakes"),
  rising by 0.35 (`WASH_DATA_RISE`, *our fit*: as given the cloud stood up from the screws
  at flank) of its `Velocity` (in the data's 10 m unit: 2 m/s up) and `Weight` (−0.1 × 9.81
  m/s²); its width is `Size × SizeScale` (± variation) × the size curve in the same unit
  (2.7 m growing to 6.75 m: at 8 kn dived the cloud reaches 15–20 m aft and a few metres
  up, as observed), its opacity `Opacity` (± variation) × the opacity curve × 0.12
  (`WASH_DATA_OPACITY`, *our fit*: drawn as given the overlapping metre-wide sprites were a
  white blob, the observed cloud a soft veil), its albedo the first
  `Color` key (linear) × `GlobalColorScale`, its rotation ± `Spin.Variation`; gone within
  0.15 m of the surface. Each particle is drawn as `WASH_SPLIT` (3) sprites: born three
  times as often at a third of the opacity (*our choice*; the mean cover kept). One sprite
  each left the bitmaps' cluster textures (`cloud_w_small_spots` a swirl, `bubbles_01` a
  ring of bubbles round a hole) legible as single rings, plainest while young (the opacity
  curve starts at 2.5 × its value at 0.3 of the life); split, the cloud is an even field of
  fine bubbles as observed (two still showed faint swirls; sprite widths of 1 and 1.4 ×
  `Size` instead of 2 × left the rings apart, sharper). About 200 sprites a screw at full
  throttle (about 0.5 ms at 1080p with the cloud over a fifth of the view).
- Procedural bubbles (no generator in the data): a spiral of 26/s from three tip strands (radius `0.85 r + 0.3 r √a`, swirl
  `0.35 ω` relaxing over 1 s), pushed aft by the wash (speed `1 + 0.3 v_tip`, at most 7 m/s,
  relaxing over 1.5 s), rising 0.25 m/s, clipped at the surface, 3.5 to 6.5 s life, bigger
  and brighter while young (the cloud at the tips); 12/s milky haze puffs; with churn over
  0.03, spray (14/s) thrown above the sea and a `ScrewWash` patch: a narrow filled ellipse
  of churned water (half length `2.2 r + 0.5 v`, half width `1.5 r`) stretched aft by the
  ship's speed, ragged at its edge, little pale water round it (so the hull wake's own foam
  takes over behind it). It once used the sinking ships' `Boil` disc (radius the half
  length, a ring of foam and a pale haze out to about 9 ring widths): a pale cap with a
  darker smooth middle, wider than the foam band, round the stern (observed).
- Stateless like the other effect sets: closed form in age and seeded random numbers, same
  input, same bytes (`gpu_screws_deterministic_without_history`); `set_screws(None)`, an
  empty frame, a stopped screw or `EffectsSettings::OFF` leave frames byte-identical
  (`gpu_screws_off_leaves_frames_unchanged`). `particles` gates bubbles and spray, `wakes`
  the boil, `particle_density` scales the counts. At most 16 screws (nearest).
- Sprites: the bitmaps' textures are white with the coverage in their alpha (stock means
  21, 22 and 13 of 255, most texels clear; the packs' first 53 at 256²), read as alpha
  sprites (`Blending` 0): the texture's colour is never coverage, a clear texel draws
  nothing (premultiplied, discarded at zero), so no quad shows over the hull
  (`gpu_wash_sprite_never_darkens_a_bright_hull_outside_its_alpha`, the real-data
  `real_prop_wash` checks the alpha). The dark rectangle at the stern in close side views
  is the rudder, not a sprite (the original's view shows the same slab).
- Seen from below the bubbles use the under-water light, fog and near veil of "Under water"
  (`water_veil`, as the hulls and the sea bed: with the fog alone near bubbles kept their
  full daylight and read white against the veiled hull).
- The torpedoes' own bubbles: `moving-parts.md`, "Torpedo launches".

**Hull bubbles** (`opensh_fxdata::hull_bubbles`, `opensh_render::effects::hull_bubbles`):
strings of single small bubbles rising off a dived boat's casing, tower and fore deck.
- **Data**: every boat's model carries 15–17 nodes along its casing, tower rails and fore
  deck with a `ParticleGenerator` seen under water (`VisibleUnderWater` `Under`; the node
  names start `@Secondary_bubbles_`; format: `notes/formats/controllers/dat-trail-particles.md`,
  "Torpedo bubbles", "Hull"). Read per boat class when its first unit is seen, the nodes'
  places in the model (the waterline lift taken off) and their generators registered with
  the classes' hull sprays (`HullSprayBook::add_set`, sprites resolved as the sprays'),
  equal generators once.
- **When**: the generators run all along (`RunMode` 1; the data gives no speed, depth or
  height window): a node under the sea shows its string, one above it nothing; so they
  show while the boat is dived or awash, at any speed (*our reading*).
- **Drawn**: each node emits continuously on a lattice of the simulation time (the shared
  `data_effect::emit_along`, as the torpedoes' trails): at most `MaxParticles` alive, each
  bubble starting where its node was at its birth (`InertiaCoef` 0: left in the water as
  the boat moves on, the string leaning aft under way), rising by the data's speed and
  weight, gone within a metre below the surface. The data's speed is read in m/s (as the
  torpedo trails'), sizes in the data's 10 m unit (0.1 m bubbles). A seeded drift
  spreads the string by up to `0.19 √age` metres. For hull and torpedo trail bubbles
  with a known surface height, diameter scales with the cube root of the pressure
  ratio from release to current depth (constant temperature, 10.1 m of sea water
  per atmosphere). For single hull bubbles (`light.z = −1`), `effects.wgsl` masks the
  bitmap to a disc, lets the background show through the centre and reflects more
  light where the rim faces the overhead window. The transition at radius `1/1.34`
  follows the critical angle for water to air. Small sprites blend towards the
  average rim area `1 − 1/1.34²`. A pixel floor (1.5 px, evaluated at
  each bubble, fainter as it widens) keeps far bubbles from flickering. Nodes beyond 250 m and more
  than 6 000 bubbles a frame are not drawn (ours, `documentation/open-values.md`).
- **Game call**: `opensh_present` pushes each dived boat's nodes (place, turn, velocity)
  into `EffectsBuffers::bubbles`; the game hands them to `Renderer::set_hull_bubbles`
  every frame next to the hull streams (window and museum).
- **Checked**: unit tests of the reader (units in metres) and of the drawing (capped,
  under the sea, left behind under way, same input same bubbles); stills of a dived Type
  VII from beside and from behind (`tools/local/effects5/bubbles-*.png`, local) against
  the observed picture of the original (`notes/observed/presentation/underwater.md`).

**Game call** (`opensh` crate): each frame, for every screw of every visible ship or
submarine (the model's propeller nodes posed with the hull; the player's and AI units),
`hub` = node position in the render frame, `axis` = hull forward, `radius` from the node's
mesh, `velocity` = the unit's velocity, `rpm` = engine order scaled by the shaft speed
(signed), `load` = `|d(order)/dt|`-style demand (high for the first seconds after an order
change), `throttle` = the unit's `shaft_share`, then `set_screws(Some(..))` with the
effects' `time`. At start-up `opensh_fxdata::prop_wash::apply` hands over the generator and the
data sprites (`opensh_fxdata::sinking::SPRITES`) its three textures. Clear with `None` when no unit
is in view.

**Viewer**: `--screws` (two screws at the stern, speed from `--speed`), `--screws-depth <m>`
(lowers the hull: a submerged boat), `--screws-rpm <rpm>` (negative backs), `--screws-load`;
use with `--ocean` and a negative `--pitch` to look from under the sea.
