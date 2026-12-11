# Rendering

Design of `opensh-render` (library) and `opensh-viewer` (thin executable). Rules:
`instructions/rendering.md`; direction: ADR 0001 (wgpu, Vulkan first), 0006 (headless),
0008 (aspect ratios), 0009 (modern renderer), 0011 (engine frame, dependencies).

Status: **v2** — forward HDR renderer with one sun, cascaded sun shadow maps, a physically
based sky (atmosphere) as background with matching daylight, hemispheric ambient, MSAA,
bloom, ACES tonemap, offscreen readback and window output sharing one drawing path.

## Conventions

| Topic | Convention |
|-------|------------|
| Frame | Engine frame (ADR 0011): right-handed, +Y up, metres. The renderer never sees original conventions; `opensh-assets` converts. |
| Winding | Counter-clockwise front faces; back faces culled unless the material is double-sided (back faces then get a flipped normal). |
| Texture coordinates | (0, 0) is the top-left texel; image rows are stored top to bottom (as `opensh-formats::tga::decode` outputs). |
| Camera | Looks along local −Z, up +Y. `Camera { position, rotation: Quat, fov_y, near, far }`. Vertical FOV fixed, horizontal follows the aspect (Hor+, ADR 0008). |
| Depth | **Reverse-Z**: near → 1, far → 0, `Depth32Float`, compare `Greater`, clear 0. Near precision problems disappear for large view distances (open sea). |
| Colour | All lighting in linear RGB. Colour textures are `Rgba8UnormSrgb` (decoded by the sampler); `ColorSpace::Linear` textures use `Rgba8Unorm`. The HDR target is `Rgba16Float`; the tonemapper writes to an sRGB target (or encodes itself if the target is not sRGB). |
| Units | Lighting is in relative linear units (sun ≈ 3, sky ≈ 0.3–0.5, exposure 1). Physical units (lux, EV100) come with auto-exposure. |
| Determinism | No time-dependent input; batching uses stable sorts. Two renders of the same frame are byte-identical (checked by the viewer and by `gpu_render_demo_deterministic`). |

## Scene API

Plain CPU types (`opensh_render::scene`), no GPU needed to build them:

- `MeshData { positions, normals, uv0, uv1: Option, indices: Vec<u32> }` — triangle list;
  `validate()` checks lengths, index range, finiteness. Missing `uv1` falls back to `uv0`.
- `TextureData { width, height, pixels (RGBA8), color_space }` — full mip chain generated on
  upload (`mipmap::generate`: 2×2 box in linear light for sRGB, alpha-weighted colour).
- `MaterialDesc<T> { base_color_factor, base_color_texture, light_map, alpha_mode, roughness,
  metallic, double_sided }`; texture references are `TextureRef<T> { texture, address:
  Repeat | ClampToEdge }`, where `T` is a scene-local index (`usize`) or a `TextureHandle`.
- `AlphaMode::Opaque | Mask { cutoff } | Blend`.
- `Lighting { direction_to_sun, sun_color, sky_color, ground_color, background, exposure }`;
  `background` is `Background::Color(Vec3)` (cheap path) or `Background::Sky(SkyDesc {
  sun_illuminance, ground_albedo })`. `Lighting::daylight(direction_to_sun, SkyDesc)` derives
  sun colour, ambient and sky from the atmosphere model ("Sky"); `sky::sun_direction(azimuth,
  elevation)` gives the direction from compass degrees (0 = −Z, 90 = +X).
- `SceneDesc { meshes, textures, materials, instances: Vec<InstanceDesc>, lighting }` with
  `add_*` helpers, `validate()` and `bounds()`.

GPU side (`Renderer`):

| Call | Purpose |
|------|---------|
| `Renderer::new(RendererOptions)` | Context (backend choice + fallback), pipelines, samplers, sky tables, shadow map (`RendererOptions::shadows`). No window. |
| `set_shadow_settings(ShadowSettings)` / `shadow_settings()` | Sun shadow quality at run time (reallocates the shadow map when cascades or resolution change). |
| `set_bloom_settings(BloomSettings)` / `bloom_settings()` | Bloom strength and chain length at run time (`RendererOptions::bloom` at start). |
| `add_mesh / add_texture / add_material` → handle | Retained uploads; generational handles (`MeshHandle`, `TextureHandle`, `MaterialHandle`) detect stale use. |
| `remove_*`, `release_scene` | Free resources (slots are reused; textures stay alive while a material uses them). |
| `upload_scene(&SceneDesc)` → `UploadedScene` | Validates and uploads a whole scene; keeps handles, instances, lighting, bounds. |
| `render_image(&FrameDesc, w, h)` → `RgbaImage` | Headless frame + blocking readback (sRGB RGBA8, top-left origin). |
| `create_surface(target, w, h)` → `WindowSurface`; `render_to_surface` | Window output (any `wgpu::SurfaceTarget`, e.g. `Arc<winit::Window>`); same frame code. |
| `last_frame_stats()` | Draw calls, instances, triangles, shadow cascades and shadow draw calls, bloom levels, CPU record time. |

`FrameDesc { camera, lighting, instances: &[DrawInstance] }` is all that varies per frame.
Camera helpers: `Camera::look_at`, `Orbit { target, yaw, pitch, distance, fov_y }` with
`Orbit::frame(bounds, yaw, pitch, fov_y, aspect)` (smallest distance at which all box corners
fit, 5 % margin), `rotate`, `zoom`, `camera(scene_radius)` (near/far from distance and scene
radius). Yaw 0 puts the camera on the +Z side looking towards −Z; positive yaw moves it
towards +X; positive pitch is above the target.

## Frame and passes

Code layout: each pass is a module under `src/pass/` (`shadow`, `forward` with the sky,
`bloom`, `tonemap`) that owns its bind-group layouts and pipelines and records itself from a
`PassContext` (the frame targets, draw batches, mesh and material slots, instance buffer and
frame bind group). The size-dependent transient targets live in `FrameTargets`
(`targets.rs`). `Renderer::encode_frame` first prepares the frame on the CPU (resolve items,
batches, cascades, uniform writes), then calls the passes as an explicit ordered list (the
"frame graph"). wgpu inserts the resource barriers between passes, so there is no dynamic
graph and no target aliasing yet; a new pass is added to that list and to this section.

```
build_batches (CPU) ─► shadow cascades ─► forward pass ──(MSAA resolve)──► bloom chain ─► tonemap pass ─► output
fit_cascades (CPU)     Depth32F array      opaque, mask, sky, blend          down ×N, up ×N−1  bloom mix,     sRGB RGBA8 (offscreen
                       (1 layer each)      Rgba16Float ×4 + Depth32F ×4      Rgba16Float mips  exposure, ACES + readback) or swapchain
```

Group 0 of the forward and sky shaders is the frame (`shaders/frame.wgsl`, prepended to both
because WGSL has no includes): the `Frame` uniform (`gpu::FrameUniforms`, 560 bytes: camera,
sun, ambient, cascade matrices and splits, sky ray matrix, sky inputs), the shadow map
(`texture_depth_2d_array` + comparison sampler) and the two sky tables (+ linear sampler).

1. **Batching** (`batch.rs`): instances are resolved to pipeline key (pass part, double-sided),
   material and mesh. Opaque, then masked draws sorted by (pipeline, material, mesh), runs of
   equal keys become one instanced draw; blended draws are sorted back to front by origin
   distance and drawn one by one. Per-instance model and normal matrices go to one instance
   vertex buffer (grown to the next power of two). The world bounds of all opaque and masked
   instances (mesh bounds kept at upload) are the shadow casters' extent.
2. **Shadow cascades** (`shadow.rs`, `shaders/shadow.wgsl`): see "Shadows". One depth-only
   pass per cascade reuses the batches and the instance buffer; skipped entirely when
   shadows are off, the sun is below the horizon (`sun_color` zero) or nothing casts.
3. **Forward pass** (`shaders/forward.wgsl`): 6 pipeline variants (opaque/mask/blend ×
   culled/double-sided) selected by WGSL override constants. Bind group 0 = frame,
   1 = material (uniform, base texture + sampler, light map + sampler; missing textures bind a
   1×1 white texture). Shading: Lambert diffuse + GGX specular (height-correlated Smith,
   Schlick Fresnel, F0 = 0.04 mixed to base colour by metalness) from the sun, multiplied by
   the shadow term; hemispheric ambient for diffuse (normal-indexed sky/ground blend) and a
   rough environment estimate for specular (reflection-indexed). Light maps (uv1) multiply
   the diffuse colour.
   - Mask: with MSAA, **alpha-to-coverage** with a screen-space sharpened alpha
     (`(a − cutoff) / fwidth(a) + 0.5`), giving anti-aliased cut-outs; without MSAA, plain
     discard. Asset converters should keep colour in transparent texels (alpha bleed) to avoid
     dark fringes from filtering.
   - **Sky** (`shaders/sky.wgsl`, with `Background::Sky`): after opaque and masked draws, a
     full-screen triangle at the far plane (reverse-Z depth 0, test `GreaterEqual`, no depth
     write), so only uncovered pixels are shaded; with `Background::Color` the clear colour
     is used instead.
   - Blend (stub): premultiplied "over", no depth write, per-instance back-to-front order;
     no order-independent transparency. Drawn after the sky, so it blends over it.
4. **Bloom** (`shaders/bloom.wgsl`): see "Bloom".
5. **Tonemap pass** (`shaders/tonemap.wgsl`): bloom mixed in, exposure, ACES filmic fit
   (S. Hill: input/output matrices + RRT/ODT rational fit), written to an sRGB target. One pipeline per output format,
   created on first use.

## Shadows

Cascaded shadow maps for the sun (`opensh_render::shadow`, ADR 0009 "Lighting and shadows").

- **Settings** (`ShadowSettings`): `cascades` (0 = off, at most 4), `resolution` (texels per
  cascade edge, default 2048), `distance` (view depth where shadows end, default 400 m),
  `split_lambda` (0 uniform … 1 logarithmic splits, default 0.75). The covered range is
  `near … min(distance, camera far, farthest caster)`, so a small model gets the full
  resolution.
- **Fit** (`fit_cascades`, CPU): each cascade covers the bounding sphere of its slice of the
  view frustum (closed form, independent of camera rotation, so the texel size never changes
  while turning); the sphere centre is snapped to whole texels in light space (no shimmer
  when moving); the orthographic depth range reaches towards the sun past every caster.
  Standard depth (0 nearest the sun, `Less`), `Depth32Float` array, one layer per cascade.
- **Casters** (`shadow.wgsl`): opaque and masked batches only (blended materials cast no
  shadow); opaque pipelines have no fragment stage, masked ones alpha-test the base
  texture. Cull mode follows the material. Slope-scaled depth bias 1.0. No per-cascade
  culling yet (every caster is drawn into every cascade).
- **Receivers** (`forward.wgsl` `sun_shadow`): cascade chosen by view depth; the position is
  offset along the normal by 0.75–2.25 shadow texels (more at grazing angles) against acne;
  3×3 PCF with a linear-filtering comparison sampler; fade to unshadowed over the last 15 %
  of the range. No blending between cascades yet.
- Cost on the reference machine: 4 cascades × 58 draws for the Type VIIC; frame + readback
  ≈ 1.2 ms at 1280×720.

## Bloom

Camera/eye glare around very bright pixels (the sun disc now; later sun glints on the
water, flashes, lamps at night), after J. Jimenez, "Next Generation Post Processing in Call
of Duty: Advanced Warfare" (SIGGRAPH 2014). Settings: `BloomSettings { strength, levels }`,
default 0.04 and 7 levels; `strength` 0 (`BloomSettings::OFF`) skips every pass.

- **Chain**: one `Rgba16Float` texture with up to `levels` mips, level 0 at half the output
  size; the count is limited so the smallest level stays at least 2 pixels on its short side
  (`bloom::chain_levels`). Rebuilt with the size-dependent targets when the output size or
  the level count changes.
- **Down**: each level from the next larger one with the 13-tap filter (five overlapping 2×2
  boxes, weights 0.5 / 4 × 0.125); the first pass, from the resolved HDR image, weights the
  boxes by 1 / (1 + luma) (Karis average) so single extreme pixels do not flicker.
- **Up**: from the smallest level, a 3×3 tent added onto the next larger level (additive
  blend), so level 0 ends up holding the sum of all levels.
- **Mix** (tonemap): `scene × (1 − s) + (level 0 / levels) × s`, energy-conserving, before
  exposure. The bloom texture is sampled bilinearly at the output pixel.
- Cost: 7 + 6 small full-screen passes; the Type VIIC frame + readback stayed ≈ 1.2 ms at
  1280×720 on the reference GPU.

## Sky

A physically based clear-sky atmosphere (`opensh_render::sky`, `shaders/sky.wgsl`), after
S. Hillaire, "A Scalable and Production Ready Sky and Atmosphere Rendering Technique" (EGSR
2020), with the paper's Earth constants: planet radius 6360 km, atmosphere 100 km, Rayleigh
(scale height 8 km), Mie (1.2 km, Cornette–Shanks phase, g = 0.8), ozone absorption (tent
profile around 25 km).

- **Tables**, built once on the CPU (`sky::luts`, ≈ 55 ms in release) and uploaded as
  `Rgba16Float`; neither depends on the sun:
  - transmittance to the top of the atmosphere, 256×64, Bruneton's (altitude, view angle)
    parameterisation;
  - Hillaire's multiple-scattering term Ψ, 32×32 (sun angle, altitude), 64 directions × 20
    steps per texel, ground albedo 0.3 for the bounce.

  Texel centres sit on the unit coordinates 0 and 1 at the edges, on both sides.
- **Per pixel**: 24 raymarch steps (quadratic spacing) along the view ray: single scattering
  with the phase functions and table transmittance to the sun, plus σ_s · Ψ for multiple
  scattering, each step integrated exactly for a constant source. Rays into the planet end
  on the ground (`SkyDesc::ground_albedo`, a blue-grey sea stand-in until the ocean pass).
  The sun disc (limb darkening) is added through the air. Its apparent radius is
  `SkyDesc::sun_angular_radius`, default 0.55° (`sky::DEFAULT_SUN_RADIUS_DEG`, about twice
  the real 0.27°, so it reads at game fields of view; the original also draws its sun larger
  than life); its radiance is the sun illuminance over the disc's solid angle, so the size
  does not change the light, and is capped at 30 000 (half-float range). The viewpoint altitude is the camera's y, clamped to 1 m–90 km.
- **One model, two copies**: `sky.rs` (CPU) and `sky.wgsl` (GPU) share constants and
  formulas and must be changed together. The CPU copy gives `Lighting::daylight`: sun colour
  = sun illuminance × transmittance at sea level; `sky_color` = sky-dome irradiance / π
  (cosine-weighted integral of the sky radiance over 128 directions); `ground_color` = ground
  albedo × (sun + sky irradiance) / π. Objects and background therefore agree at any sun
  height, including twilight. ≈ 0.15 ms per call once the tables exist.
- **Units**: `SkyDesc::sun_illuminance` defaults to 3.4 (white), which gives a noon sun colour
  close to the v1 default. A clear sky is physically much darker than sunlit surfaces (the
  shaded side of a hull gets ≈ 5–20 % of the sunlit side); until auto-exposure lands the
  viewer has `--exposure`.
- **Not yet**: aerial perspective on geometry, clouds, moon and stars, sun position from
  date/time/latitude (comes from the simulation, ADR 0009), a sky-view table for a cheaper
  per-pixel cost on weak GPUs (the cheap path today is `Background::Color`).

MSAA 4x is used when the adapter supports it for `Rgba16Float` and `Depth32Float`, else 1x
with a warning (`RendererOptions::msaa_samples`). Samplers: trilinear, 16× anisotropic.

## Backends and adapters

`BackendChoice::Auto` uses `WGPU_BACKEND` if set, else Vulkan (ADR 0001); `--backend
vulkan|dx12|gl|metal` overrides. Only the wanted backends are initialised. Adapters are
ranked discrete > integrated > virtual > other > CPU. If the wanted backend has no adapter,
any backend is tried with a logged warning (`ContextOptions::allow_fallback`); with none at
all, `RenderError::NoAdapter` (GPU tests skip on it). Vulkan-only features: none in v1.

## Screenshots (headless)

```
cd src
cargo run -p opensh-viewer -- --demo --screenshot ../tools/local/render/demo.png --width 1280 --height 720
cargo run -p opensh-viewer -- --demo --screenshot ../tools/local/render/demo.jpg --yaw 20 --pitch 28 [--distance 9]
cargo run -p opensh-viewer -- --demo                       # window (F1 lists every control)
cargo run --release -p opensh-viewer -- --data ../assets/stock   # window: demo + model search open
cargo run -p opensh-viewer -- --demo --exit-after-frames 60   # window smoke test
# a unit from data (equipment mounted from its .eqp; --date YYYYMMDD, --loadout NAME):
cargo run --release -p opensh-viewer -- --data ../assets/stock --unit data/Submarine/<unit>/<unit>.dat --date 19410601 --yaw 35 --pitch 12 --screenshot ../tools/local/render/unit.png
```

**Window controls** (full list on F1, source `opensh-viewer/src/ui.rs` `CONTROLS`): orbit
camera (left drag, wheel zoom) and a first-person fly camera (`Tab`/`F`; hold a mouse button
to look, `WASD` move, `E`/`Q` up/down, `Shift`/`Alt` faster/slower, wheel = speed, movement
in m/s independent of frame rate). `Ctrl+F` or `/` opens the model search: every `.dat` in
the data roots, case-insensitive substring match on all typed words, `Enter` swaps the model
in. The load runs on a worker thread (`opensh-viewer/src/worker.rs`, ADR 0010: one owner
thread for the loader and its asset cache, which is reused across loads); the window stays
responsive, the result arrives as a winit user event and is uploaded on the main thread, and
a newer choice supersedes one still loading. `--unit` at start still loads before the window
opens. `--fly` starts in fly mode,
`--show-controls` opens the list (also drawn into `--screenshot` images).

**Light** (viewer `light.rs`): the viewer ignores a scene's own lighting and uses
`Lighting::daylight` for its sun. Flags: `--sun-azimuth` (default 150°) and `--sun-elevation`
(default 40°; negative for twilight), `--sun-radius` (apparent disc radius in degrees),
`--no-sky` (flat background, same daylight), `--exposure`, `--bloom` (strength, 0 = off),
`--shadows N` (cascades, 0 = off), `--shadow-resolution`, `--shadow-distance`. Keys: `[`/`]`
turn the sun by 15°, `-`/`=` lower/raise it by 5°, `B` sky or flat background, `H` shadows
on/off, `G` glare (bloom) on/off; the current state shows in the overlay.

**Overlay:** `opensh_render::overlay::OverlayCanvas` draws panels and 8×8 ASCII text
(`font8x8`, ADR 0011) on the CPU; `Renderer::set_overlay` uploads it once and the tonemap
pass composites it (straight alpha, top-left aligned) until replaced. Tools/debug only; the
game UI will use the original fonts.

Data scenes go through `opensh_render::import::SceneImporter` (the only module that knows
`opensh-assets` types): each part's submesh becomes one compacted `MeshData` (one material
per draw), meshes and textures shared between parts are converted once (`Arc` identity),
textures are sRGB, mask materials are double-sided.

The extension selects PNG (comparison) or JPG (keeping). The headless run prints adapter,
MSAA, timings (scene build, GPU init, upload, first and second frame including readback,
CPU record time) and frame counters, and warns if two renders of the same frame differ.

Demo scene (`demo::demo_scene`): checker ground, 2×5 spheres (back row dielectric red, front
row gold metal, roughness rising left to right), a box with an orientation texture (red
top-left and green top-right marker: detects flipped/mirrored UVs), an alpha-masked quad with
round holes, a light-mapped quad (checker on uv0 ×4, spot light map on uv1), a blended blue
pane.

Reference numbers (RTX 4090, Vulkan, 1280×720, MSAA 4x, demo scene: 15 draws, 22 k
triangles): upload ≈ 3–20 ms, second frame + readback ≈ 2–15 ms, CPU recording ≈ 0.2 ms.

## Tests

- Unit tests (CPU): camera (reverse-Z, orientation, framing at 4:3 / 16:9 / 21:9), bounds,
  mesh/texture/scene validation, mipmaps, primitives' winding, batching, handles, GPU struct
  sizes.
- Unit tests for the sky (sun colour by height, blue sky brighter towards the sun, table
  vs raymarched transmittance, table parameterisation round trip, multiple scattering,
  daylight consistency, half floats) and the shadow fit (splits, sphere contains the slice,
  coverage of receivers and casters, stable size under camera rotation, off/empty).
- `tests/gpu_render.rs` (`gpu_render_*`): masked-quad pixels (cut-out shows background, lit
  half red, back face culled), demo determinism, stale handles and bad sizes, the no-adapter
  error, a box's shadow darkens the ground under it and nothing else, shadow determinism,
  the sky background (blue, a vertical gradient), bloom brightens the sky around the sun
  (and off means no passes; deterministic). The masked-quad test runs with bloom off, as it
  compares exact pixels. All skip cleanly without an adapter.

## Path to ADR 0009

The structure is meant to grow, not be replaced:

- **Passes**: the frame is shadow cascades → forward (with sky) → resolve → bloom →
  tonemap. Next passes slot in between: depth pre-pass before forward; aerial perspective on
  geometry; ocean as its own pass; auto-exposure (histogram compute) and colour grading
  before/inside tonemapping; TAA/upscaling replacing MSAA resolve. A small frame-graph
  (named transient targets, per-pass bind-group layouts) should replace the hand-written
  `encode_frame` with the next pass (there are four now: shadows, forward with sky, bloom,
  tonemap).
- **Materials**: `MaterialDesc` gets normal/roughness/emissive maps and the legacy → PBR
  mapping lives in `opensh-assets`. Light maps stay a multiplier on diffuse.
- **Lighting**: `Lighting` becomes sun + moon from simulation state; the hemisphere colours
  already come from the atmosphere (`Lighting::daylight`), a directional sky irradiance
  (spherical harmonics or a small cubemap) replaces them next, plus clustered local lights
  for interiors.
- **GPU-driven**: instance data is already a flat array of matrices and draws are batched by
  (pipeline, material, mesh); moving it to a storage buffer with compute culling and indirect
  draws keeps the same scene API. Handles are dense indices for that reason.
- **Uploads**: mip generation is on the CPU (deterministic, simple). Block compression and
  streaming will move this to a background job (ADR 0010) or a compute pass.
