# Rendering: ocean

The sea surface (ADR 0009 "Ocean", first version) from the spectral wave model of ADR 0015
(`opensh-ocean`, `documentation/ocean.md`). The renderer takes only plain grids
(`opensh_render::ocean`, `src/pass/ocean.rs`, `shaders/ocean.wgsl`); it does not depend on
`opensh-ocean` (only its tests and example do), so the wave model can change or run on the
GPU later without touching the render API.

**Per frame**, the caller (the game) does:

```rust
let grids = field.evaluate(time, threads);            // opensh_ocean::WaveField (renderer copy, ADR 0015)
let ocean = OceanFrame {
    cascades: grids.cascades.iter().map(|c| OceanCascade {
        patch_size: c.patch_size, resolution: c.resolution as u32,
        displacement: &c.displacement, derivatives: &c.derivatives,
    }).collect(),
    origin,            // DVec2: world (x, z) of the render frame's local origin (ADR 0014)
    sea_level: 0.0,    // local y of the mean surface
    wind_speed,        // U10 m/s: sub-grid ripples (Cox–Munk) and whitecap coverage
};
renderer.set_ocean(Some(&ocean))?;   // validates, prepares at once (mips, tables); None = no sea
renderer.render_to_surface(&mut surface, &frame)?;
```

The window does the preparation off the render thread instead (`grids.md`, "Upload"):
`OceanSet::build(&frame, &renderer.ocean_uploader(), prev)` on the sea worker for each grid
set, and per frame
`renderer.set_ocean_blend(Some(OceanBlend { a, b, w, origin, sea_level }))` with the two sets
around the shown time. Either call keeps its state until called again, like the overlay. 1–4 cascades of equal
power-of-two resolution; texel layouts as `FieldGrids` (`documentation/ocean.md`). The
camera's world position is `origin + camera.xz`, reduced modulo each patch size in `f64` on
the CPU (`ocean::cascade_offset`), so the shader's `f32` texture coordinates are
camera-relative and exact anywhere in the world (tested 2,500 km from the origin).

| File | What it covers | Read when… |
|------|----------------|------------|
| `grids.md` | The grids' preparation and upload, the blend of two sets, the polar grid geometry. | changing how the wave grids reach the GPU or the sea's mesh. |
| `shading.md` | The sea's shading per pixel: normals, reflection, sun glitter, body colour, whitecaps and their foam rise and fade. | changing how the water looks lit. |
| `water-look.md` | The data's water look (colours, haze) and the sea by position. | changing the sea's colours or a sea that differs by place. |
| `lingering-foam.md` | The lingering foam (ours, beyond the original): foam left after crests, wakes, splashes and sinkings, fading and drifting; its setting, sources, values and cost. | changing foam that stays on the water, or the foam history's map. |

## Other parts

- **Sky at the edge**: with the ocean drawn, the sky shader clamps rays below the horizon to
  just above it, so MSAA edge samples at the horizon show horizon sky, not the sky's ground.
- **Boats** intersect the water through the depth test; water inside an open hull is not
  removed (no hull masking yet).
- **Underwater**: `rendering/under-water.md`.
- **Quality** (`OceanSettings`): `segments` 256 (cheap) / 512 (default) / 1024; `foam` 0
  turns foam off; `curvature`; no ocean at all = `set_ocean(None)`; the lingering foam
  (`GraphicsSettings::lingering_foam`, `lingering-foam.md`); the hull maps' count
  (`GraphicsSettings::hull_maps`, `rendering/hulls-in-water.md`, "More than one map").
- **Cost of the water look**: one more derivative sample (the turned copy), a
  pair of value noises and a few ALU per pixel, with 8 instead of 12 reflection steps;
  `body_scale` 4 CPU sky evaluations when the lighting changes. Measured on a GPU shared
  with other jobs before the finer noise (no ocean 3.6–9 ms between runs), so only bounds: the sea's share at 512
  segments was 0.9–1.1 ms before and 0.6–1.4 ms after in the same test; no change beyond
  that noise.
- **Cost** (RTX 4090, Vulkan, 1920×1080, MSAA 4x, 10 m/s, eye 10 m; `stress_render_ocean_cost`):
  frame + readback 1.98 ms without the sea; the sea adds 0.16 ms (256 segments, ≈ 0.09 M
  triangles), 0.28 ms (512, ≈ 0.37 M) and 0.42 ms (1024, 1.45 M). Preparing a set
  (`set_ocean`, or `OceanSet::build` on the worker) ≈ 2.3 ms of CPU (mips, variance
  tables, foam quantile, ≈ 8.4 MB of `Rgba32Float` texels incl. mips; 4.2 MB as
  `Rgba16Float`). The CPU FFT itself (`evaluate_into`) is 5–12 ms (`documentation/ocean.md`);
  the window runs both on the sea worker; its render thread's sea stage (handing over the
  blend) is 0.03–0.2 ms a frame, where preparing on the render thread cost 2.4–3.8 ms
  (best of three 1500-frame runs per scene, 1920×1080).
- **Screenshots**: `cargo run --release -p opensh-render --example ocean_shot --
  ../tools/local/ocean` writes 12 PNGs (5/10/15 m/s, noon and 8° sun, eye 10 m and 50 m, a
  67 m box at 150 m). Checked by eye: horizon haze matches the sky, no seams or visible
  tiling at the horizon, glitter path towards a low sun with the box's shadow on the water,
  whitecaps at 15 m/s, almost none at 5 m/s.
- **Wakes** are part of the ocean shading (`rendering/effects/README.md`); a moving hull's lee and its wake damp the short ripples (`WAKE_CALM_DAMP`; `rendering/effects/wake-foam-trail.md`, "Calm water beside the hull").
- **Comparison with the original** (`tools/local/render/ocean/cmp_*.jpg`, observed shots
  of the original stock game, beside ours from similar views;
  `crop_side_before_after.jpg` the mid-distance speckle before and after): steep water,
  its gradient to mid distance and the soft wave shading match within a few levels (calm,
  noon: 27,43,52 vs 32,51,58 near, 50,72,90 vs 46,66,76 at mid distance); our sky is a
  deeper blue and the weather haze whiter, so the far sea is brighter and bluer than the
  original's; at 7 m/s our whitecaps still show where the original has none.
- **Not yet**: refraction, GPU FFT, shallow water and
  shorelines, aerial perspective on other geometry, ocean on the `Background::Color` path
  reflects the flat `sky_color`.
