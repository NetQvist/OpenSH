# Display quality: anti-aliasing, render scale, gamma, filtering, HDR output

The renderer's display options (`opensh_render::graphics::GraphicsSettings`,
`Renderer::set_graphics`) and the compose pass. The game's Graphics page and its file keys:
`documentation/game/settings.md`, "Graphics"; the page: `documentation/ui/screens.md`.
Graphics settings are OpenSH's own (the original's video options are not followed), and the
assets always load at full quality: there is no texture-quality option, mip chains are full
and textures are never capped.

## Settings

| Setting | Values | Applies |
|---------|--------|---------|
| Post anti-aliasing (`PostAa`) | `Off`, `Fxaa`, `Taa` (temporal, `temporal.md`) | at once |
| Render scale | 0.5–2.0 of the output per axis (the 3D passes only) | at once (targets resized on the next frame) |
| Upscaling (`Upscaling`) | `Off`, `Quality` (1/1.5 per axis), `Balanced` (1/1.7), `Performance` (1/2): temporal upscaling, replaces the render scale (`temporal.md`) | at once |
| Motion blur | 0–1, from the motion vectors (`temporal.md`) | at once |
| Paper white | 80–500 nits (200): an HDR surface's white ("HDR output") | at once |
| Gamma | 0.5–2.0 on the display-encoded image (`c^(1/gamma)`) | at once |
| Anisotropy | 1, 2, 4, 8, 16 on the material samplers | at once (samplers and every material's bind group remade) |
| Sharpen | 0–1, contrast-adaptive sharpening of the 3D image in the compose pass (`ui-scaling.md`) | at once |
| Surface detail | 0–1, relief from the base texture close up (forward pass, `ui-scaling.md`) | at once |
| Reflections (`Reflections`) | `Off`, `Low` (half size), `High`: hulls and the coast mirrored in the sea (`reflections.md`) | at once (picture made on the next frame) |
| Lingering foam (`lingering_foam`) | on (default), off: foam left on the sea after crests, wakes, splashes and sinkings (ours, beyond the original; `ocean/lingering-foam.md`) | at once (off forgets it; on builds it up again from the next frames) |
| Interface filter (`UiFilter`), crisp text | the 2D layer's magnifying filter and font edges (`ui-scaling.md`) | at once (layer redrawn) |
| MSAA (`RendererOptions::msaa_samples`, `Renderer::set_msaa_samples`) | 1, 2, 4, 8 where the adapter supports the HDR and depth formats | at once (pipelines and targets remade) |
| Shadows (`ShadowSettings`) | cascades, map size, distance | at once (`lighting.md`) |
| Bloom (`BloomSettings`) | strength, levels; `OFF` | at once (`lighting.md`) |
| Vertical sync (`WindowSurface::set_vsync_mode`, `VSync`) | `Off`, `On` (`Fifo`), `Adaptive` (`FifoRelaxed`, else `Fifo`) | at once (surface reconfigured) |
| HDR output (`WindowSurface::set_hdr`) | off, on where the surface offers `Rgba16Float` | at once (surface reconfigured) |

`GraphicsSettings::default()` (no FXAA or TAA, no upscaling or motion blur, scale 1, gamma
1, anisotropy 16, no sharpening or surface detail, no reflections, Catmull-Rom interface,
soft text) draws exactly the frame without the compose pass, so headless and test images
are unchanged; tools and tests never read the user's settings. The terrain and ocean
samplers keep 16× anisotropy.

The device requests `TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES` when the adapter has it: MSAA
2× and 8× need it (WebGPU guarantees only 1× and 4× for `Rgba16Float`).
`Renderer::msaa_supported` lists the usable counts; an unsupported count falls back to the
next lower one with a warning.

**Live MSAA.** `Renderer::set_msaa_samples` remakes the pipelines that draw into or read
the multisampled targets (forward with its six variants and the sky, sea, terrain, the
effects and precipitation, which read the multisampled depth, and the motion vectors) and
drops the frame targets, which the next frame makes anew; the secondary view's targets
are remade at once and the temporal histories start again. The bind-group layouts stay,
so uploaded meshes, textures and materials keep their bind groups
(`gpu_temporal_msaa_switches_live_with_the_secondary_view` switches through every offered
count with the event camera's inset set).

## MSAA, FXAA and TAA

The forward renderer resolves one MSAA HDR target before the effects, exposure and bloom
(`frame.md`), so MSAA fits the passes at little cost: geometric edges of hulls, masts and
the horizon, and alpha-to-coverage on masked foliage and rigging. It does not smooth
texture-interior aliasing or the particles. FXAA is the cheap post path: one pass on the
finished image, no history. TAA (`temporal.md`) smooths everything over frames, textures
and cut-outs included, and is the base of the upscaler; on the moving sea and under
particles it keeps less of the history (their shading changes faster than any motion
vector follows), so it smooths less there. The
default stays MSAA 4× without TAA (the current look; costs in `temporal.md`). SMAA is not
built.

## Compose pass

Runs only when `GraphicsSettings::needs_compose()` (FXAA, TAA, upscaling, motion blur,
scale ≠ 1, sharpening or gamma ≠ 1), for the main view only (secondary views are
unchanged; with TAA the temporal pass writes the inset's picture, `temporal.md`):

```
3D passes at render scale ─► tonemap ─► compose source (Rgba8Unorm, display-encoded) ─► compose ─► output
                              (interface and overlay off)                               FXAA or scaling filter, gamma,
                                                                                        interface layer + overlay at output size, encode
```

- The tonemap writes display-encoded values into the source (its pipeline encodes for a
  non-sRGB target), so FXAA and the scaling filter work on perceptual values.
- Scaling: one bilinear tap; a source larger than the output (scale above 1) takes four taps
  a quarter output pixel apart (a box at 2×).
- Sharpening (after FSR 1 RCAS, `ui-scaling.md`): after FXAA or the scaling, a negative
  lobe on the four cross neighbours one source texel or output pixel apart (whichever is
  wider), limited so the centre stays within the neighbours' range.
- FXAA: edge direction from the luma of the four diagonal neighbours, two or four taps along
  it, the wider blend kept while its luma stays in the neighbourhood's range; low-contrast
  pixels (below 1/32, or 1/8 of the local maximum) are left alone.
- With TAA or upscaling the pass reads the temporal pass's output (already at the output
  size) instead of the source; FXAA is then skipped. Motion blur samples along the motion
  vectors before the sharpening (`temporal.md`).
- The interface layer and the debug overlay are composited here at the output's resolution,
  so the 2D interface stays sharp at any render scale.
- Code: `pass/compose.rs`, `shaders/compose.wgsl`; the renderer side
  `renderer/graphics.rs`. The GPU timer's `compose` slot holds the temporal pass and the
  compose pass; the motion vectors are in the `effects` slot.

## HDR output

`WindowSurface::set_hdr(renderer, true)` reconfigures a window surface to `Rgba16Float`
where the surface offers it (`supports_hdr`); wgpu presents that format as linear scRGB
(extended sRGB: 1.0 = 80 nits; Vulkan `EXTENDED_SRGB_LINEAR`, DXGI scRGB). Where it is not
offered nothing changes (the game's page then says the display offers no HDR). Offscreen
images are always standard range.

- **Tone curve**: the same ACES fit up to an input of 0.8 (the shadows and middle tones look
  as in the standard range), then an exponential shoulder with the fit's slope there that
  rolls off to the peak instead of to white. The peak is 1000 nits over paper white (5×
  paper white at the default 200 nits); displays' own peaks are not queried.
- **Paper white** (`GraphicsSettings::paper_white`, 80–500 nits, default 200): the
  interface and the overlay are composited in paper-white units (≤ 1), and the written
  values are scaled by paper white / 80.
- With the compose pass, its source is `Rgba16Float` holding display-encoded values above 1
  (the sRGB curve continued), so FXAA, TAA, sharpening and gamma work as in the standard
  range; the compose pass decodes, composites and scales. Without it the tonemap writes the
  scRGB values itself.
- Interiors keep the neutral curve (clipped at paper white).
- Not verified on an HDR display yet; the switch and the fallback are.

## Cost

GPU time per frame from the pass timer, 1920×1080, the demo scene over a 10 m/s wind sea
under the sky, best of three runs of 60 frames (`stress_graphics_aa_and_scale_cost`;
run-to-run noise about ±0.15 ms):

| Case | MSAA 1× | MSAA 4× |
|------|---------|---------|
| Direct (no compose) | 0.79 ms | 0.74 ms |
| FXAA | 0.70 ms | 0.86 ms |
| Scale 50 % | 0.25 ms | 0.26 ms |
| Scale 75 % | 0.37 ms | 0.55 ms |
| Scale 150 % | 1.10 ms | 1.30 ms |
| Scale 200 % | 1.97 ms | 2.23 ms |

MSAA 2× 0.67 ms, 8× 0.86 ms (direct). The compose pass itself costs 0.01–0.02 ms (FXAA
included; 0.05–0.11 ms when downsampling from 200 %); the 3D passes scale with the pixel
count.

**Render scale 200 % in a full scene** (`frame_bench.py`, `convoy-night`, stock, 2560×1440
window, so a 5120×2880 picture; the high settings with the anti-aliasing varied; two
interleaved runs each, under the bench lock, RTX 4090; ms, GPU pass timer):

| Anti-aliasing | GPU total | forward | tonemap | compose |
|---|---|---|---|---|
| MSAA 4× | 3.44 / 3.56 | 2.91 / 3.01 | 0.15 | 0.02 |
| MSAA 2× | 2.99 | 2.46 | 0.15 | 0.02 |
| Off | 2.90 / 2.89 | 2.31 / 2.31 | 0.17 | 0.03 |

(One MSAA 2× run is left out: the machine was busy, 8.9 ms with 107 ms spikes.) The
downsample to the window is 0.02–0.03 ms: no cheaper resolve or downsample path is worth
building. What the samples cost on top of the 2 × 2 supersampling is in the forward pass,
about 0.6–0.7 ms of 3 (MSAA 4×) and 0.45 ms (2×); `AntiAliasing=Off` or `FXAA` with
`RenderScale=200` is the cheap path (the supersampling is the anti-aliasing). The frames
were paced at 8.3 ms in every case, not GPU-bound; on a lighter load the GPU clocks down
and the timer reads more for less work (at 1080p the same comparison read Off 5.0 ms,
MSAA 4× 2.9 ms), so only GPU-bound runs compare. On this light scene the MSAA counts differ by less than the noise; their cost grows
with overdraw (ocean, particles, interiors).

## Not built

SMAA; vendor upscalers (DLSS, XeSS, the FSR SDKs: the temporal upscaler is our own,
`temporal.md`). A future option needs a cheap or off path like the ones above
(`instructions/rendering.md`).
