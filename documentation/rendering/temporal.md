# Temporal anti-aliasing, upscaling and motion blur

The renderer's temporal options (`GraphicsSettings::post_aa = PostAa::Taa`,
`GraphicsSettings::upscaling`, `GraphicsSettings::motion_blur`; the game's keys:
`documentation/game/settings.md`, "Graphics"). All off by default: the frame is then drawn
exactly as without them (no motion vectors, no jitter, no extra pass; checked byte for byte
against the renderer before them). Code: `temporal.rs` (jitter, the per-view state, the
instance matching), the previous positions of morphed meshes in `renderer/morph.rs`,
`pass/velocity.rs` + `shaders/velocity.wgsl` (motion vectors, temporal mask), the sea's
motion in `shaders/ocean.wgsl` (`vs_motion`) with the previous frame's grids in
`pass/ocean/grids.rs`, the particles' own motion and reactive output in `effects.wgsl`
(`vs_motion`, `fs_motion`; their velocities from `effects/particles/`) and the
precipitation's reactive output in `precip.wgsl` (`fs_reactive`),
`pass/taa.rs` + `shaders/taa.wgsl` (the temporal pass), the motion blur in
`shaders/compose.wgsl`.

## Frame

```
forward (jittered) ─► depth ─► motion vectors (camera, sea, moved objects) + temporal mask (shadow change)
                    ─► effects (+ own motion, coverage into the mask), precipitation (+ coverage) ─► … ─► tonemap ─► compose source ─┐
                                    motion vectors, temporal mask, previous history ─────────────────────────────┼─► temporal pass ─► history (output size) ─► compose ─► output
                                                                                                                   (also read by the next frame)          motion blur, sharpening, gamma, interface
```

- Everything temporal runs on the tonemapped, display-encoded image (as the compose pass
  does), after exposure and bloom: the passes before it see a jittered but otherwise
  ordinary frame. Values are perceptual, so the neighbourhood statistics need no
  tonemapped weighting.
- The motion vectors run right after the forward pass (timed in the GPU timer's `effects`
  slot), so the particles can add their own motion and coverage; the temporal pass
  and the compose pass are timed together in the `compose` slot (`gpu.md`).

## Jitter

Halton (2, 3) offsets within the pixel, 8 phases at full resolution and
8 × (output pixels / render pixels) when upscaling (at most 64), as FSR 2 publishes, so
every output pixel gets samples near its centre. The offset is a clip-space shift on the
left of the view-projection, applied to the frame uniforms only (forward, sky, sea,
terrain, depth): the culling, the shadow cascades, the reflection pass and the particles
use the unjittered camera. Without the temporal pass (motion blur alone) there is no jitter.

## Motion vectors

`velocity.wgsl` writes one `Rgba16Float` target at the render size (rg: this frame's
unjittered uv minus the previous frame's, b: depth, a: 1 where an object's own motion was
written):

1. **Camera**, a full-screen triangle: every pixel taken as fixed in the world, from the
   depth buffer (sample 0 under MSAA) through one matrix, this frame's unjittered clip
   space to the previous frame's, made in `f64` on the CPU, with the render origin's move
   (`Renderer::set_view_origin`; the game passes its `f64` origin every frame).
   The sky, sea and terrain move with the camera only.
2. **Moved instances**: an instance whose transform changed in the world (beyond 1 mm or
   1e-5, after the origin's shift) is drawn again with this and the previous frame's
   transform; a fragment is kept only where it is the surface the forward pass kept (its
   depth against the depth buffer, 0.1 % tolerance). Instances carry no identity across
   frames: the n-th instance of a mesh and material this frame is matched with the n-th of
   the previous frame (the game builds its lists in a stable order). While this frame's
   list holds the same meshes and materials as the previous one place by place (the usual
   frame) that is the instance at the same place, with no lookup; from the first place
   they differ, the rest of the previous list is looked up by mesh and material (test
   `instances_match_by_mesh_and_order_when_the_list_changes`). Only while motion vectors
   are on.
3. **Morphed meshes** (flags, deck crew, figures, sails: `animation.md`, "Vertex morphs"):
   the morph pass rewrites a mesh's vertices in place, so at its first blend since the last
   frame it also copies the positions it replaces into a buffer of the mesh's own (16 bytes
   a vertex). Every instance of a mesh blended since the last frame is drawn as in 2 with
   `vs_morph`, which takes each vertex's previous position from that copy (by vertex
   index). A mesh not blended since the last frame has not changed shape and is not drawn.
   Needs storage buffers in vertex shaders (else morphed meshes take the camera's motion).
4. **The sea's waves** (`ocean.wgsl`, `vs_motion`, drawn between 1 and 2 while the waves
   change): each vertex of the sea's grid at this frame's displacement and at the previous
   frame's for the same reference point, so a pixel follows the water seen there (alpha
   0.5 marks it for the temporal pass). The previous frame's displacement is a copy of the
   grids the ocean showed then (`pass/ocean/grids.rs`: every mip level of the displacement
   array is copied before a new blend, only while motion vectors are on; about 1.4 MB per
   256² cascade in `Rgba32Float`). A sea whose blend did not change since the previous
   frame (paused) or was not drawn then has the camera's motion only. The water hardly
   moves, though: its crests and glints run at the waves' phase speeds (about 10 m/s for
   a 10 m/s wind), far faster than the water particles, so no single motion follows them;
   the temporal pass keeps less of the history there (below). A motion that follows the
   crests does not pay (measured, "Quality"): the sky's reflection, the Fresnel gradient
   and the sun's glitter path that carry most of the look are fixed to the camera and the
   sun, only the waves' modulation of them travels, and the waves of a band run at
   different speeds and directions, so the pattern changes more than it moves.
5. **Temporal mask** (`Rg8Unorm`, render size). *r, the shadow change*: the camera draw
   keeps, per pixel, the sun's visibility (the cascade `frame.wgsl` picks, one filtered
   comparison of 2 × 2 texels, offset towards the sun) at the point on the ray through the
   pixel's centre at the depth seen there, with that depth (`Rg32Float`, two textures swapped every frame). The next frame looks the
   point kept at the pixel's previous position up again in its own shadow map: the same
   point in both maps, so the jitter does not change it (the visibility at the jittered
   surface did, at every shadow edge, and rejected the history of still frames); only a
   shadow that moved does. *g, the reactive mask*: the effects pass (below, 6) writes its
   particles' coverage over-blended (`g + dst · (1 − a)`: overlapping faint particles add
   up, a particle owning the pixel replaces what is behind it) whenever motion vectors are
   on; the precipitation pass, which has no motion of its own, its coverage with `max`
   blending under TAA.
6. **Particles** (`effects.wgsl`, `vs_motion`/`fs_motion`, in the effects pass itself: a
   second and third target, no extra pass): each particle carries its velocity (m/s), from
   the same closed-form path of its age that places it (`particles::path_velocity`, a
   central difference over 10 ms; the bursts of `effects/particles/bursts.rs`: water
   columns and curtains, explosions and their burning wreckage, blasts under water,
   domes). Its corners are drawn at this frame's unjittered position and at the previous
   frame's, moved back by the velocity times the time since the view's previous frame (the
   particles' clock, each view its own; none on its first frame, after a gap over 0.25 s
   or while the clock stands still), through `reproject` as in 1. Where its coverage is at
   least 0.5 it owns the pixel: its motion and depth replace the motion vectors there
   (alpha 1, as an object's) and the reactive mask keeps 0.25 (its look still changes as
   it grows, fades and turns). A fainter fragment leaves the motion vectors (it keeps the
   motion of what is behind it) and adds its coverage to the mask. Particles whose
   velocity is not known (`Particle::velocity` `None`: the bursts' flashes, smoke and fire
   emitters, the data's effects, hull spray, the combat's and the sinkings' particles) never own a pixel and
   count by their coverage, as before. The velocity rides in two spare floats of the
   instance (`ParticleRaw`): the vertical one plain, the horizontal two packed to 1/16 m/s
   (±128 m/s) in one float that holds an integer below 2²⁴ (`pack_horizontal`); the
   soft-depth distance that float held is 0.35 × the size in the shader.
   Motion blur streaks a particle within its own outline (the gather of "Motion blur",
   below).

## Temporal pass

`taa.wgsl`, per output pixel, after B. Karis, "High Quality Temporal Supersampling"
(SIGGRAPH 2014):

- **Current frame**: the 3×3 render pixels round the pixel's centre, each sample at its
  jittered position weighted by `exp(−4 d²)` over its distance `d` in output pixels (a
  Gaussian of σ ≈ 0.35 px). Karis's wider Blackman-Harris fit (`exp(−2.29 d²)`) blurred
  texture detail visibly against a supersampled picture.
- **Motion**: of the nearest surface in the 3×3 (dilated motion vectors: the edges of a
  moving object keep its motion).
- **History**: the previous output at the reprojected position through a five-tap
  Catmull-Rom filter (the bilinear reduction of J. Jimenez, "Filmic SMAA", SIGGRAPH 2016).
- **Clipping**: the history clipped towards the 3×3's mean in YCoCg, to a box of 1.5
  standard deviations (variance clipping, M. Salvi, GDC 2016), times the upscaling ratio
  per axis (thin features the coarser image samples only now and then are otherwise
  clipped away and flicker).
- **Blend**: 0.1 × the samples' summed weight (about 1 at full resolution; less where an
  upscaled frame's samples fell far from the pixel), so a new frame counts by how near its
  samples lie. All of it on a cut, off screen, or before any history.
- **Stale history the motion cannot tell**, from the 3×3's mask and the nearest surface's
  motion: where the shadow change exceeds 0.15 (above rounding in the filtered lookup),
  fully from 0.4, the new frame counts fully (history rejection on a shadow change; only
  on surfaces with the camera's motion: still ground under a moving object's shadow);
  where particles cover the pixel, 0.9 × the reactive mask (as AMD FidelityFX Super
  Resolution 2 publishes: their coverage, 0.25 where a particle with its own motion owns
  the pixel); on the moving sea at least 0.35, with the clipping box
  halved. Both sea passes follow the wave tangent at the eye.
- **Reflections.** When a bright highlight disagrees with its history,
  replace up to 35 % of the clipped history with the current neighbourhood
  mean. For low-contrast glints also blend up to 55 % of that mean into
  the new sample, fading the filter on sharp edges or reactive particles.
  This covers a camera pan over a frozen sea, where only camera motion
  is available. The response fades below 1.25 pixels of motion and is gone
  at 0.15 pixels. Below that, surfaces with camera motion alone give the new
  frame up to 15 % more weight to resolve fine stationary edges.

Each view keeps its own history (`TemporalView`): the main view and the secondary view
(the event camera's inset, which writes its picture as a second target of the same pass).
The history starts again (`Renderer::reset_temporal`) when the game's camera mode changes
(station changes), when the camera moves more than 50 m or turns more than 30° in one
frame, on a new render or output size, a new MSAA count, while the world is hidden (the
maps), and when the secondary view is removed.

Sharpening (`GraphicsSettings::sharpen`, RCAS in the compose pass) applies to the temporal
output, so a slight softness can be taken back to taste.

## Upscaling

`Upscaling::Quality`, `Balanced`, `Performance`: the 3D passes draw at 1/1.5, 1/1.7, 1/2 of
the output per axis (replacing the render scale) and the temporal pass reconstructs the
output from the jittered frames, following AMD FidelityFX Super Resolution 2's published
approach (samples accumulated into the output's grid by their jitter, the phase count, the
texture LOD bias); our own implementation, no vendor SDK. The material textures sample
with a LOD bias of `log2(render height / output height)` (`frame.camera_forward.w`, read
by `forward.wgsl`), so their detail matches the output size.

## Motion blur

In the compose pass, from the same motion vectors: eight taps along the pixel's motion
times the strength (1 = a half-frame shutter), centred on the pixel, the streak at most 5 %
of the image; no blur under half a pixel of motion, where sharpening applies instead.
Camera and objects alike (the own boat, which the camera follows, stays sharp while the
world turns past). A moving object's streak stays within its own outline (no tile-based
scatter). Off by default, a taste option.

## Quality

Headless frames, 160×120, MSAA 1 (`gpu_temporal_*`); mean absolute channel difference to a
reference drawn with 4× MSAA at twice the size per axis (16 samples per pixel), on thin
untextured bars over a plain ground:

| Picture | Error |
|---------|-------|
| No anti-aliasing | 2.20 |
| TAA after 32 frames | 1.09 |
| Upscaling, Quality, after 64 frames | 1.85 |

In motion: the last of 24 moving frames under TAA against the same last frame held still
for 24 frames under TAA (what TAA converges to); "camera's motion only" is the same TAA
without the sea's motion, the temporal mask and the sea's weighting:

| Case | TAA | Camera's motion only | No AA |
|------|-----|----------------------|-------|
| Sea at 10 m/s wind, waves running (30 frames/s) | 0.78 | 1.98 | 0.66 |
| Explosion and water column (particles) | 0.13 | 0.48 | 0.46 |
| A block's shadow sliding 2 cm a frame over still ground | 0.13 | 0.82 | 0.20 |
| Thin bars sliding about a pixel a frame (their shadows) | 2.04 | 2.15 | 2.65 |
| Sea at 15 m/s seen downwind, its foam (the brightest tenth) | 0.37 | – | 0.37 |

The particles' row: 0.20 with the reactive mask `max`-blended and no motion of their own,
0.14 with the mask over-blended, 0.13 with their own motion as well (the camera's-motion
column was measured before both). The sea's gain is the waves' larger blend and tighter box; the motion vectors that follow
the water alone change it little (1.98 with them, 1.97 without), as the crests and glints
outrun the water. Motion that follows the crests instead was measured and left out: per
cascade the crests' step between the two frames' grids (a wave h = A cos θ moves the water
by X = −A k̂ sin θ, so h ΔX − Δh X = A² Δθ k̂, and A k = √(|∇h|² + (∇·X)²) from its slopes;
Δθ / k along k̂, which matches the field's own drift, a cross-correlation of its heights)
weighted by each cascade's resolved slope variance, chosen per pixel where the resolved
waves carry most of the slope variance. The sea row: 0.70 with the water's motion, 0.80
with the crests' (1.83 and 1.93 without the sea's weighting in the temporal pass; 1.37 and
1.47 at 640×480); one rigid travelling wave (a single component, which a motion can follow
exactly): 0.71 and 0.78 (1.74 and 1.95); the crests' motion only under the whitecaps: the
foam row 0.366 either way (0.84 and 0.83 without the weighting, at 640×480). Images:
`tools/local/seacrests/`. With TAA off the frames are byte for byte the same as without these
passes (checked against a build without them). Images: `tools/local/mvec/`,
`tools/local/gfx/` (local only).

## Cost

GPU time per frame from the pass timer, the demo scene over a 10 m/s wind sea whose waves
run (a new blend every frame) and an explosion's particles, under the sky
(`stress_graphics_temporal_cost`, best of three runs of 60 frames, RTX 4090, GPU shared
with other work so runs vary by up to 0.5 ms). "Post" is the `effects`, `tonemap` and
`compose` slots together (motion vectors and temporal mask, particles, tonemap, temporal
pass, compose pass):

| Case | 1920×1080 total | Post | 2560×1440 total | Post |
|------|-----------------|------|-----------------|------|
| MSAA 4×, direct (default) | 0.61 ms | 0.02 ms | 0.90 ms | 0.02 ms |
| MSAA 1×, direct | 0.46 ms | 0.02 ms | 0.65 ms | 0.02 ms |
| MSAA 1×, FXAA | 0.47 ms | 0.03 ms | 0.69 ms | 0.05 ms |
| MSAA 1×, TAA | 0.57 ms | 0.13 ms | 0.85 ms | 0.21 ms |
| MSAA 4×, TAA | 0.72 ms | 0.13 ms | 1.07 ms | 0.21 ms |
| MSAA 1×, motion blur | 0.53 ms | 0.08 ms | 0.78 ms | 0.13 ms |
| Upscaling Quality | 0.44 ms | 0.13 ms | 0.61 ms | 0.18 ms |
| Upscaling Balanced | 0.42 ms | 0.12 ms | 0.59 ms | 0.19 ms |
| Upscaling Performance | 0.40 ms | 0.14 ms | 0.56 ms | 0.20 ms |

The motion vectors and the temporal pass cost about 0.11 ms at 1080p and 0.19 ms at 1440p.
The particles' own motion adds no pass: two more targets and a second matrix product per
corner in the effects pass, within the runs' spread (post 0.135 ms with TAA, 0.091 ms with
motion blur at 1080p, MSAA 1×, against the table's 0.13 and 0.08).
Of that, the sea's motion (its grid drawn again, about 0.04 ms whatever the size), the
temporal mask and the shadow change (one filtered shadow lookup each for this frame's
point and the kept one) are about 0.045 ms at 1080p and 0.065 ms at 1440p, measured
against the same frames without them. The copy of the previous frame's sea (about 4 MB for
three cascades) runs before the timed passes. TAA with MSAA 1× costs a little less than MSAA 4× does on this
light scene and smooths more (texture interiors, alpha-tested cut-outs), but softens the
picture slightly and keeps less history on the moving sea and particles; the default
stays MSAA 4× without TAA (the current look).

## Credits

- B. Karis, "High Quality Temporal Supersampling", SIGGRAPH 2014 (Advances in Real-Time
  Rendering): jittered projection, neighbourhood clipping in YCoCg, nearest-depth motion.
- M. Salvi, "An Excursion in Temporal Supersampling", GDC 2016: variance clipping.
- J. Jimenez, "Filmic SMAA: Sharp Morphological and Temporal Antialiasing", SIGGRAPH 2016:
  the five-tap Catmull-Rom history filter.
- AMD FidelityFX Super Resolution 2 (MIT licence), its published algorithm description:
  upscaling by accumulating jittered samples in the output's grid, the jitter phase count,
  the texture LOD bias, the reactive mask (particles and other surfaces without motion
  vectors lower the history's weight). Our shaders are written from those descriptions, not copied.
