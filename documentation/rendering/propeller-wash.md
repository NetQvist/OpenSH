# Rendering: propeller wash

## Propeller wash

Code: `src/screws.rs` (input types, derivation, unit tests), the particle groups join the
effects pass (`renderer.rs`), the surface boil is a sea patch of `shaders/ocean.wgsl`
(the same `Boil` patch "Sinking ships" uses). Observations: bubbles and turbulence behind
the screw seen from under water (`notes/observed/presentation/environment.md`, `notes/observed/presentation/exterior-rendering.md`; owner's screenshots of the original (2026-12-11));
the particle library's bubble generators (`notes/formats/controllers/README.md`, 10 s lives) name
no propeller effect, so the numbers are ours (*guess*) with the physical trend of
cavitation (strong at the surface and at high tip speed, faint at depth).

```rust
renderer.set_screws(Some(&ScrewsFrame {
    time,                    // f64 s, the same clock as set_effects / set_ships
    screws: &[ScrewVisual { hub, axis, radius, velocity, rpm, load, seed }],
}));
```

- `hub` render-frame metres (waves included if the hull rides them); `axis` unit vector of
  the thrust (forward when going ahead); `radius` blade length; `velocity` the hub's
  velocity (m/s) in the render frame, so the trail stays where the water was left (a frame
  that moves with the ship passes the ship's velocity relative to the water); `rpm` signed
  (negative = backing: the wash goes forward along the axis); `load` 0 to 1 (about 0.3
  steady, towards 1 when accelerating, backing or crash-stopping); `seed` fixed per screw.
  The depth is not an input: the renderer takes the sea's height at the hub (waves
  included, `ocean.surface_height`; level 0 without a sea) so the two cannot disagree.
- Strength (`screws::strength`): cavitation = `smoothstep(3, 12 m/s, tip speed)` × pressure
  `(0.12 + 0.88 e^(−(depth − r)/8r))` × `(0.35 + 0.65 load)`; churn of the surface likewise
  with `e^(−(depth − r)/1.5r)` and tip speed 2 to 7 m/s. Nothing below 0.15 rev/s.
- Bubbles: a spiral of 26/s from three tip strands (radius `0.85 r + 0.3 r √a`, swirl
  `0.35 ω` relaxing over 1 s), pushed aft by the wash (speed `1 + 0.3 v_tip`, at most 7 m/s,
  relaxing over 1.5 s), rising 0.25 m/s, clipped at the surface, 3.5 to 6.5 s life, bigger
  and brighter while young (the cloud at the tips); 12/s milky haze puffs; with churn over
  0.03, spray (14/s) thrown above the sea and a `ScrewWash` patch: a narrow filled ellipse
  of churned water (half length `2.2 r + 0.5 v`, half width `1.5 r`) stretched aft by the
  ship's speed, ragged at its edge, little pale water round it (so the hull wake's own foam
  takes over behind it). It once used the sinking ships' `Boil` disc (radius the half
  length, a ring of foam and a pale haze out to about 9 ring widths): a pale cap with a
  darker smooth middle, wider than the foam band, round the stern (seen by the owner,
  2026-12-13).
- Stateless like the other effect sets: closed form in age and seeded random numbers, same
  input, same bytes (`gpu_screws_deterministic_without_history`); `set_screws(None)`, an
  empty frame, a stopped screw or `EffectsSettings::OFF` leave frames byte-identical
  (`gpu_screws_off_leaves_frames_unchanged`). `particles` gates bubbles and spray, `wakes`
  the boil, `particle_density` scales the counts. At most 16 screws (nearest).
- Seen from below the bubbles use the under-water fog and light of "Under water".

**Game call** (`opensh` crate): each frame, for every screw of every visible ship or
submarine (the model's propeller nodes posed with the hull; the player's and AI units),
`hub` = node position in the render frame, `axis` = hull forward, `radius` from the node's
mesh, `velocity` = the unit's velocity, `rpm` = engine order scaled by the shaft speed
(signed), `load` = `|d(order)/dt|`-style demand (high for the first seconds after an order
change), then `set_screws(Some(..))` with the effects' `time`. Clear with `None` when no unit
is in view.

**Viewer**: `--screws` (two screws at the stern, speed from `--speed`), `--screws-depth <m>`
(lowers the hull: a submerged boat), `--screws-rpm <rpm>` (negative backs), `--screws-load`;
use with `--ocean` and a negative `--pitch` to look from under the sea.
