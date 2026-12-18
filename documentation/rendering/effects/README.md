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
  plus `strip: Option<WakeStrip { half_width, time, opacity }>`: the white surface strip
  of a steam torpedo, from its model's wake strip in the data (stock 5 s, OAE 7 s, GWX
  30 s, half width 0.15 in the data's 10 m units, 1.5 m; laid while the torpedo runs
  within the strip's height band, 0 to 100 m deep, so at any running depth; electric
  types have none, `notes/content/units/weapon-models.md`). The strip is packed as its own
  wake entry (kind 3) along the young part of the same curve, half width constant,
  intensity `laid·(1 − a/time)^1.3` (`laid` fading in between the data's opacity speeds,
  `GlobalTransparency` 0.2 and 5 in 10 m/s: a torpedo at 30–44 kn lays a third to half
  of full white, a faint line; a spent, stopped torpedo lays none); the
  shader widens a line thinner than 0.6 pixel footprints to that and dims it by as much
  (no flicker, no gaps).
  `heading` is compass radians (0 = −Z = north, ADR 0014). `trail` = recent hull-centre
  positions with ages, newest first (empty: a straight track along the heading; for
  `Bubbles` none: a torpedo's track starts at its launch). A spent torpedo's trail is given
  with `speed` 0 at the point where it ended (see the game mapping in [quality-cost.md](quality-cost.md)).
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

**Determinism**: nothing accumulates between frames (the sea's lingering foam aside: it is
kept in the ocean pass's foam history, `rendering/ocean/lingering-foam.md`, and fed from the
wakes and splashes handed over here). Every particle is a closed-form function
of its age and seeded random numbers (`rand3(seed, particle, attribute)`, integer hashes);
continuous sources number their puffs by emission slot `⌊time / interval⌋ − i`, so a puff
keeps its randomness for its life. Same input → same bytes, after any history and on a
fresh renderer (`gpu_effects_deterministic_without_history`).


Parts of this topic (all under `rendering/effects/`):

- `wakes.md`: wakes (Hull, Submerged, Bubbles), Kelvin waves, the data's wake strips, hull foam.
- `wake-foam-trail.md`: the foam as drawn (soft lace, foam from below, shadow), the calm water beside the hull, the trail and its curve.
- `wake-wash-and-cost.md`: mast feathers, the hull wash particles, the cost per sea pixel, real-data tests.
- `wake-physics.md`: the real physics of ship and submarine wakes (Kelvin pattern, bow and stern waves, foam and calm-band widths and lifetimes, turning, published real-time techniques) with sources, and what it means for our wake model; read before changing the wake model.
- `particles.md`: particles (water columns, explosions, smoke, fire, storm spray) and their drawing.
- `quality-cost.md`: quality settings, cost, screenshots, the suggested game mapping, what is not done yet.
