# Temporal anti-aliasing, upscaling and motion blur

The renderer's temporal options (`GraphicsSettings::post_aa = PostAa::Taa`,
`GraphicsSettings::upscaling`, `GraphicsSettings::motion_blur`; the game's keys:
`documentation/game/settings.md`, "Graphics"). All off by default: the frame is then drawn
exactly as without them (no motion vectors, no jitter, no extra pass; checked byte for byte
against the renderer before them). Code: `temporal.rs` (jitter, the per-view state, the
instance matching), the previous positions of morphed meshes in `renderer/morph.rs`,
`pass/velocity.rs` + `shaders/velocity.wgsl` (motion vectors),
`pass/taa.rs` + `shaders/taa.wgsl` (the temporal pass), the motion blur in
`shaders/compose.wgsl`.

## Frame

```
3D passes (jittered) ─► tonemap ─► compose source ─┐
depth ─► motion vectors (camera, then moved objects) ─┼─► temporal pass ─► history (output size) ─► compose ─► output
                                  previous history ───┘     (also read by the next frame)          motion blur, sharpening, gamma, interface
```

- Everything temporal runs on the tonemapped, display-encoded image (as the compose pass
  does), after exposure and bloom: the passes before it see a jittered but otherwise
  ordinary frame. Values are perceptual, so the neighbourhood statistics need no
  tonemapped weighting.
- The motion vectors, the temporal pass and the compose pass are timed together in the GPU
  timer's `compose` slot (`gpu.md`).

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
   (`Renderer::set_view_origin`; the game passes its `f64` origin every frame, ADR 0013).
   The sky, sea and terrain move with the camera only.
2. **Moved instances**: an instance whose transform changed in the world (beyond 1 mm or
   1e-5, after the origin's shift) is drawn again with this and the previous frame's
   transform; a fragment is kept only where it is the surface the forward pass kept (its
   depth against the depth buffer, 0.1 % tolerance). Instances carry no identity across
   frames: the n-th instance of a mesh and material this frame is matched with the n-th of
   the previous frame (the game builds its lists in a stable order). The CPU cost is a hash
   lookup per instance, only while motion vectors are on.
3. **Morphed meshes** (flags, deck crew, figures, sails: `animation.md`, "Vertex morphs"):
   the morph pass rewrites a mesh's vertices in place, so at its first blend since the last
   frame it also copies the positions it replaces into a buffer of the mesh's own (16 bytes
   a vertex). Every instance of a mesh blended since the last frame is drawn as in 2 with
   `vs_morph`, which takes each vertex's previous position from that copy (by vertex
   index). A mesh not blended since the last frame has not changed shape and is not drawn.
   Needs storage buffers in vertex shaders (else morphed meshes take the camera's motion).

Not covered: the sea's own wave motion and the particles' own motion (both take the
camera's motion; the history's clipping keeps them from ghosting, at the price of less
smoothing there), and the shadows of moving objects on static ground (they take the
ground's motion: a faint trail).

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

With the bars sliding about a pixel a frame for 24 frames, TAA stays closer to the same
frame drawn still (2.15) than a frame without anti-aliasing does (2.65); the residue is
the bars' shadows on the static ground. Images: `tools/local/gfx/` (local only).

## Cost

GPU time per frame from the pass timer, the demo scene over a 10 m/s wind sea under the
sky (`stress_graphics_temporal_cost`, best of three runs of 60 frames, two sessions, RTX
4090, GPU shared with other work so runs vary by up to 0.5 ms). "Post" is the `tonemap` and `compose` slots
together (tonemap, motion vectors, temporal pass, compose pass):

| Case | 1920×1080 total | Post | 2560×1440 total | Post |
|------|-----------------|----------------|-----------------|----------------|
| MSAA 4×, direct (default) | 0.60–1.16 ms | 0.01–0.02 ms | 0.91 ms | 0.02 ms |
| MSAA 1×, direct | 0.45 ms | 0.01 ms | 0.68 ms | 0.02 ms |
| MSAA 1×, FXAA | 0.47 ms | 0.03 ms | 0.69 ms | 0.04 ms |
| MSAA 1×, TAA | 0.52 ms | 0.08 ms | 0.82 ms | 0.14 ms |
| MSAA 4×, TAA | 0.69 ms | 0.09 ms | 1.00–1.04 ms | 0.14 ms |
| MSAA 1×, motion blur | 0.48 ms | 0.04 ms | 0.74 ms | 0.07 ms |
| Upscaling Quality | 0.34 ms | 0.07 ms | 0.48 ms | 0.12 ms |
| Upscaling Balanced | 0.32 ms | 0.07 ms | 0.45 ms | 0.11 ms |
| Upscaling Performance | 0.28 ms | 0.07 ms | 0.39 ms | 0.11 ms |

The temporal pass and motion vectors cost about 0.07 ms at 1080p and 0.12 ms at 1440p. TAA
with MSAA 1× costs about what MSAA 4× does on this light scene and smooths more (texture
interiors, alpha-tested cut-outs), but softens the picture slightly and relies on clipping
for the sea's own motion; the default stays MSAA 4× without TAA (the current look).

## Credits

- B. Karis, "High Quality Temporal Supersampling", SIGGRAPH 2014 (Advances in Real-Time
  Rendering): jittered projection, neighbourhood clipping in YCoCg, nearest-depth motion.
- M. Salvi, "An Excursion in Temporal Supersampling", GDC 2016: variance clipping.
- J. Jimenez, "Filmic SMAA: Sharp Morphological and Temporal Antialiasing", SIGGRAPH 2016:
  the five-tap Catmull-Rom history filter.
- AMD FidelityFX Super Resolution 2 (MIT licence), its published algorithm description:
  upscaling by accumulating jittered samples in the output's grid, the jitter phase count,
  the texture LOD bias. Our shaders are written from those descriptions, not copied.
