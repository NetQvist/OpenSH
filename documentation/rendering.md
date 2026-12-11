# Rendering

Design of `opensh-render` (library) and `opensh-viewer` (thin executable). Rules:
`instructions/rendering.md`; direction: ADR 0001 (wgpu, Vulkan first), 0006 (headless),
0008 (aspect ratios), 0009 (modern renderer), 0011 (engine frame, dependencies).

Status: **v1** — forward HDR renderer with one sun, hemispheric ambient, MSAA, ACES tonemap,
offscreen readback and window output sharing one drawing path.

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
- `Lighting { direction_to_sun, sun_color, sky_color, ground_color, background, exposure }`.
- `SceneDesc { meshes, textures, materials, instances: Vec<InstanceDesc>, lighting }` with
  `add_*` helpers, `validate()` and `bounds()`.

GPU side (`Renderer`):

| Call | Purpose |
|------|---------|
| `Renderer::new(RendererOptions)` | Context (backend choice + fallback), pipelines, samplers. No window. |
| `add_mesh / add_texture / add_material` → handle | Retained uploads; generational handles (`MeshHandle`, `TextureHandle`, `MaterialHandle`) detect stale use. |
| `remove_*`, `release_scene` | Free resources (slots are reused; textures stay alive while a material uses them). |
| `upload_scene(&SceneDesc)` → `UploadedScene` | Validates and uploads a whole scene; keeps handles, instances, lighting, bounds. |
| `render_image(&FrameDesc, w, h)` → `RgbaImage` | Headless frame + blocking readback (sRGB RGBA8, top-left origin). |
| `create_surface(target, w, h)` → `WindowSurface`; `render_to_surface` | Window output (any `wgpu::SurfaceTarget`, e.g. `Arc<winit::Window>`); same frame code. |
| `last_frame_stats()` | Draw calls, instances, triangles, CPU record time. |

`FrameDesc { camera, lighting, instances: &[DrawInstance] }` is all that varies per frame.
Camera helpers: `Camera::look_at`, `Orbit { target, yaw, pitch, distance, fov_y }` with
`Orbit::frame(bounds, yaw, pitch, fov_y, aspect)` (smallest distance at which all box corners
fit, 5 % margin), `rotate`, `zoom`, `camera(scene_radius)` (near/far from distance and scene
radius). Yaw 0 puts the camera on the +Z side looking towards −Z; positive yaw moves it
towards +X; positive pitch is above the target.

## Frame and passes

```
build_batches (CPU) ─► forward pass ──(MSAA resolve)──► tonemap pass ─► output
                       Rgba16Float ×4 + Depth32F ×4      fullscreen tri    sRGB RGBA8 (offscreen + copy to readback buffer)
                                                                           or swapchain (window)
```

1. **Batching** (`batch.rs`): instances are resolved to pipeline key (pass part, double-sided),
   material and mesh. Opaque, then masked draws sorted by (pipeline, material, mesh), runs of
   equal keys become one instanced draw; blended draws are sorted back to front by origin
   distance and drawn one by one. Per-instance model and normal matrices go to one instance
   vertex buffer (grown to the next power of two).
2. **Forward pass** (`shaders/forward.wgsl`): 6 pipeline variants (opaque/mask/blend ×
   culled/double-sided) selected by WGSL override constants. Bind group 0 = frame uniforms,
   1 = material (uniform, base texture + sampler, light map + sampler; missing textures bind a
   1×1 white texture). Shading: Lambert diffuse + GGX specular (height-correlated Smith,
   Schlick Fresnel, F0 = 0.04 mixed to base colour by metalness) from the sun; hemispheric
   ambient for diffuse (normal-indexed sky/ground blend) and a rough environment estimate for
   specular (reflection-indexed). Light maps (uv1) multiply the diffuse colour.
   - Mask: with MSAA, **alpha-to-coverage** with a screen-space sharpened alpha
     (`(a − cutoff) / fwidth(a) + 0.5`), giving anti-aliased cut-outs; without MSAA, plain
     discard. Asset converters should keep colour in transparent texels (alpha bleed) to avoid
     dark fringes from filtering.
   - Blend (stub): premultiplied "over", no depth write, per-instance back-to-front order;
     no order-independent transparency.
3. **Tonemap pass** (`shaders/tonemap.wgsl`): exposure, ACES filmic fit (S. Hill: input/output
   matrices + RRT/ODT rational fit), written to an sRGB target. One pipeline per output format,
   created on first use.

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
- `tests/gpu_render.rs` (`gpu_render_*`): masked-quad pixels (cut-out shows background, lit
  half red, back face culled), demo determinism, stale handles and bad sizes, the no-adapter
  error. All skip cleanly without an adapter.

## Path to ADR 0009

The v1 structure is meant to grow, not be replaced:

- **Passes**: the frame is already HDR → resolve → tonemap. Next passes slot in between:
  depth pre-pass / shadow cascades before forward; sky/atmosphere as the background instead of
  the clear colour; ocean as its own pass; bloom, auto-exposure (histogram compute) and colour
  grading before/inside tonemapping; TAA/upscaling replacing MSAA resolve. A small frame-graph
  (named transient targets, per-pass bind-group layouts) should replace the hand-written
  `encode_frame` once there are ~4 passes.
- **Materials**: `MaterialDesc` gets normal/roughness/emissive maps and the legacy → PBR
  mapping lives in `opensh-assets`. Light maps stay a multiplier on diffuse.
- **Lighting**: `Lighting` becomes sun + moon from simulation state, sky irradiance from the
  atmosphere model (spherical harmonics or a small cubemap) instead of the two-colour
  hemisphere, plus clustered local lights for interiors.
- **GPU-driven**: instance data is already a flat array of matrices and draws are batched by
  (pipeline, material, mesh); moving it to a storage buffer with compute culling and indirect
  draws keeps the same scene API. Handles are dense indices for that reason.
- **Uploads**: mip generation is on the CPU (deterministic, simple). Block compression and
  streaming will move this to a background job (ADR 0010) or a compute pass.
