# Rendering

Design of `opensh-render` (library) and `opensh-viewer` (thin executable). Rules:
`instructions/rendering.md`; direction: ADR 0001 (wgpu, Vulkan first), 0006 (headless),
0008 (aspect ratios), 0009 (modern renderer), 0011 (engine frame, dependencies).

Status: **v2** — forward HDR renderer with one sun, cascaded sun shadow maps, a physically
based sky (atmosphere) as background with matching daylight, a spectral ocean surface with
wakes, effect particles (explosions, water columns, smoke, fire), hemispheric ambient, MSAA,
bloom, histogram auto-exposure, ACES tonemap, offscreen readback and window output sharing one drawing path.

## Conventions

| Topic | Convention |
|-------|------------|
| Frame | Engine frame (ADR 0011): right-handed, +Y up, metres. The renderer never sees original conventions; `opensh-assets` converts. |
| Winding | Counter-clockwise front faces; back faces culled unless the material is double-sided (back faces then get a flipped normal). |
| Texture coordinates | (0, 0) is the top-left texel; image rows are stored top to bottom (as `opensh-formats::tga::decode` outputs). |
| Camera | Looks along local −Z, up +Y. `Camera { position, rotation: Quat, fov_y, near, far }`. Vertical FOV fixed, horizontal follows the aspect (Hor+, ADR 0008). |
| Depth | **Reverse-Z**: near → 1, far → 0, `Depth32Float`, compare `Greater`, clear 0. Near precision problems disappear for large view distances (open sea). |
| Colour | All lighting in linear RGB. Colour textures are `Rgba8UnormSrgb` (decoded by the sampler); `ColorSpace::Linear` textures use `Rgba8Unorm`. The HDR target is `Rgba16Float`; the tonemapper writes to an sRGB target (or encodes itself if the target is not sRGB). |
| Units | Lighting is in relative linear units (sun ≈ 3, sky ≈ 0.3–0.5). Exposure values are EV = log2 of the multiplier before tonemapping, on top of `Lighting::exposure` ("Exposure"); physical units (lux, EV100) are not used yet. |
| Determinism | No time-dependent input unless the frame carries a delta time (auto-exposure adaptation); batching uses stable sorts; the exposure histogram uses integer atomics. Two renders of the same frame are byte-identical (checked by the viewer and by `gpu_render_demo_deterministic`). |

## Scene API

Plain CPU types (`opensh_render::scene`), no GPU needed to build them:

- `MeshData { positions, normals, uv0, uv1: Option, indices: Vec<u32> }` — triangle list;
  `validate()` checks lengths, index range, finiteness. Missing `uv1` falls back to `uv0`.
- `TextureData { width, height, pixels (RGBA8), color_space }` — full mip chain generated on
  upload (`mipmap::generate_with`: 2×2 box, colour averaged in linear light for sRGB,
  decoded and encoded through tables that give exactly the `powf` formulas' codes). The
  filter follows what the alpha means (`mipmap::AlphaUse`):
  - `Coverage` (default; `mipmap::generate`): colour weighted by alpha, so transparent
    texels lend no colour and cut-out edges keep their colour; alpha a plain average, so
    alpha-tested railings, masts and nets keep their mean coverage.
  - `Independent` (`generate_unweighted` for linear data such as the cloud map): every
    channel a plain average of its own; the mean colour is the same at every level.
  - Scene uploads (`upload_scene`, `SceneUpload::prepare`) take it from the materials,
    `SceneDesc::texture_alpha_uses`: coverage when a masked or blended material uses the
    texture as base colour (or no material uses it), otherwise independent (base colour of
    opaque materials only, light maps). Model materials are opaque when their texture's
    alpha is a gloss mask (`dat.md`, texture flag bit 15), so ship paint is no longer
    weighted by its gloss: before (2026-12-12) glossy light patches outweighed dull dark
    ones and distant camouflage came out 10–20 % lighter. `Renderer::add_texture` keeps
    coverage; `add_texture_as` takes the choice.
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
| `set_exposure_settings(ExposureSettings)` / `exposure_settings()` | Manual or auto exposure and its tuning ("Exposure"); default `ExposureSettings::AUTO`. |
| `reset_exposure()` / `read_exposure()` | Forget the adapted exposure (next frame snaps, e.g. after a cut); blocking readback of the exposure state (tests, tools; not per frame). |
| `add_mesh / add_texture / add_material` → handle | Retained uploads; generational handles (`MeshHandle`, `TextureHandle`, `MaterialHandle`) detect stale use. |
| `write_mesh(handle, &MeshData)` → bool | Rewrites an uploaded mesh's vertices (same vertex count; animated crew bodies and faces). |
| `remove_*`, `release_scene` | Free resources (slots are reused; textures stay alive while a material uses them). |
| `upload_scene(&SceneDesc)` → `UploadedScene` | Validates and uploads a whole scene; keeps handles, instances, lighting, bounds. |
| `SceneUpload::prepare(SceneDesc)` (worker, no GPU) → `step_scene_upload(&mut up, budget)` → `(Option<UploadedScene>, UploadStep)`; `cancel_scene_upload` | Budgeted upload: `prepare` does the CPU work (validation, mip chains, vertex interleave); each render-thread step creates whole resources (texture, mesh, material) until the time budget is spent (at least one), and returns the scene (instances) only when complete. `upload_scene` stays as the one-shot path. Measured on a harbour-sized synthetic scene (4000 instances, 300 meshes, 120 textures at 256/512, 200 materials; optimized dev profile): one-shot `upload_scene` 437 ms, of which about 93 % is CPU mip generation (452 ms in `prepare` on a worker); the GPU copies are 31 ms in total, done in 14 steps of at most 2.8 ms at a 2 ms budget. A step's worst case is a new GPU memory block: the first allocation costs about 0.1 ms per MB, so with 32–64 MB blocks (`MemoryHints::MemoryUsage`) steps stalled 3–6 ms (stress test worst step median 5.4 ms over 12 runs, none under 4 ms); with 8–16 MB blocks (`context.rs`) 2.0–3.4 ms, mean step 1.7–2.0 ms at a 1.5 ms budget (2026-12-13, release). Submitting each step's copies at once made it worse (the submit took the stall). |
| `render_image(&FrameDesc, w, h)` → `RgbaImage` | Headless frame + blocking readback (sRGB RGBA8, top-left origin). |
| `create_surface(target, w, h)` → `WindowSurface`; `render_to_surface` | Window output (any `wgpu::SurfaceTarget`, e.g. `Arc<winit::Window>`); same frame code. |
| `set_ocean(Option<&OceanFrame>)` | Uploads the sea surface's wave grids for the following frames (call every frame with that frame's grids), or removes the sea ("Ocean"). |
| `set_ocean_settings(OceanSettings)` / `ocean_settings()` / `ocean_texture_format()` | Ocean quality (grid segments, radius, curvature, foam); GPU format of the grids. |
| `set_water_look(WaterLook)` / `water_look()` | The sea's colours and reflectance (from the data's environment tables; "Water look"). |
| `set_effects(Option<&EffectsFrame>)` | Wakes, explosions, water columns, smoke and fire for the following frames (call every frame; "Effects"). |
| `set_effects_settings(EffectsSettings)` / `effects_settings()` / `set_wake_foam_texture(Option<&TextureData>)` | Effects quality (wakes, Kelvin waves, particles, particle density); the wake foam pattern (procedural by default). |
| `set_ships(Option<&ShipsFrame>)` | Damaged and sinking ships for the following frames (call every frame): waterline foam, bubbles, fires lighting the scene, smoke, oil slicks, wet hulls ("Sinking ships"). |
| `set_screws(Option<&ScrewsFrame>)` | Propeller wash for the following frames (call every frame): cavitation bubbles, spiral trail, haze, foam boil and spray ("Propeller wash"). |
| `set_interior(Option<&InteriorFrame>)` | Interior mode for the following frames: only the instances, lit by the room's lamps, with glow tint and room fog; no sky, sea, terrain, weather, shadows or outdoor effects ("Interiors"). |
| `set_effect_sprite(EffectSprite, Option<(&TextureData, SpriteAlpha)>)` | Replaces a particle sprite (smoke, spray, flame, bubbles) with a data texture, `None` restores the procedural one. |
| `set_secondary_view(Option<SecondaryView>)` → `Option<UiTextureHandle>`; `secondary_view_texture()`, `last_secondary_stats()`, `read_secondary_view()` | A second small camera drawn before every main frame into its own persistent targets, shown by the 2D interface as a texture ("Secondary view"); stats of its last frame; blocking readback for tests and tools. |
| `last_frame_stats()` | Draw calls, instances, triangles (ocean triangles separately too), shadow cascades and shadow draw calls, bloom levels, whether auto-exposure ran, CPU record time. |

`FrameDesc { camera, lighting, instances: &[DrawInstance], delta_time: Option<f32> }` is all
that varies per frame; `UploadedScene::frame` sets `delta_time: None` (the exposure snaps to
the frame's target, so headless frames are deterministic). A window loop passes the seconds
since its previous frame for eye-like adaptation.
Camera helpers: `Camera::look_at`, `Orbit { target, yaw, pitch, distance, fov_y }` with
`Orbit::frame(bounds, yaw, pitch, fov_y, aspect)` (smallest distance at which all box corners
fit, 5 % margin), `rotate`, `zoom`, `camera(scene_radius)` (near/far from distance and scene
radius). Yaw 0 puts the camera on the +Z side looking towards −Z; positive yaw moves it
towards +X; positive pitch is above the target.

## Frame and passes

Code layout: each pass is a module under `src/pass/` (`shadow`, `forward` with the sky,
`ocean` and `terrain` (recorded inside the forward pass), `effects`, `exposure`, `bloom`, `ui2d`, `tonemap`) that owns its bind-group layouts and pipelines and records itself from a
`PassContext` (the frame targets, draw batches, mesh and material slots, instance buffer and
frame bind group). The size-dependent transient targets live in `FrameTargets`
(`targets.rs`). `Renderer::encode_frame` first prepares the frame on the CPU (resolve items,
batches, cascades, uniform writes), then calls the passes as an explicit ordered list (the
"frame graph"). wgpu inserts the resource barriers between passes, so there is no dynamic
graph and no target aliasing yet; a new pass is added to that list and to this section.

```
build_batches (CPU) ─► shadow cascades ─► forward pass ──(MSAA resolve)──► effects ─► precipitation ─► exposure ─► bloom chain ─► tonemap pass ─► output
fit_cascades (CPU)     Depth32F array      opaque, mask, terrain, ocean, sky, blend particles  rain/snow       histogram,  down ×N,      bloom mix,     sRGB RGBA8 (offscreen
effects (CPU)          (1 layer each)      Rgba16Float ×4 + Depth32F ×4      (reads     (reads depth)   reduce      up ×N−1       exposure, ACES + readback) or swapchain
weather (CPU)                                                                depth)                     (compute)   Rgba16Float
set_ui (CPU) ─► ui2d layer (redrawn only after set_ui; Rgba16Float, premultiplied) ──────────► composited by the tonemap pass
```

With a secondary view ("Secondary view") the same sequence first runs for its camera into
its own targets (no shadows, exposure, bloom or ui2d) in a command buffer submitted before
this one; the ui2d layer then samples its picture.

Group 0 of the forward, sky and ocean shaders is the frame (`shaders/frame.wgsl`, prepended
to each because WGSL has no includes; it also holds the `sun_shadow` lookup; the sky and
ocean shaders also get `shaders/atmosphere.wgsl`, the GPU copy of the atmosphere model;
every pass shader also gets `shaders/weather.wgsl`, see "Weather and night"): the `Frame`
uniform (`gpu::FrameUniforms`, 1792 bytes: camera, sun, ambient, cascade matrices and splits,
sky ray matrix, sky inputs, water, weather block of 17 vec4, up to 8 fire lights and 8 wet
hull boxes, "Sinking ships"), the shadow map
(`texture_depth_2d_array` + comparison sampler), the two sky tables (+ linear sampler) and
the cloud map (bindings 6, 7: RGBA8 with mips + repeat sampler).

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
   1 = material (uniform, base texture + sampler, light map + sampler; a material without a
   texture binds a 1×1 white texture, so its base colour factor alone counts).
   - **Missing textures** (`opensh_assets::model`, `MISSING_TEXTURE_GREY`): a model material
     whose named texture, paint-scheme slot or equipment slot (`dat.md`) does not resolve
     gets a neutral mid-grey base colour (sRGB 128) and a warning naming the file, never the
     stored diffuse (a slot's grey code near white). Survey `real_units_materials_resolve`:
     stock 0 misses in 356 used unit materials, OAE 1 in 1900, GWX 7 in 2448 (files absent
     from the mod data: the test fails on a miss whose file is in the set); no unit material
     is emissive or blank white in any set. Each unit's hull (the material over most of its
     triangles) is textured, and no alpha-tested hull is cut out over half its texels, except
     OAE 1 and GWX 3 hulls whose faces index past a multi-material node's list (unknown
     slot, `dat.md`, "Face material indices out of range"; drawn in the neutral grey). Shading: Lambert diffuse + GGX specular (height-correlated Smith,
   Schlick Fresnel, F0 = 0.04 mixed to base colour by metalness) from the sun, multiplied by
   the shadow term; hemispheric ambient for diffuse (normal-indexed sky/ground blend) and a
   rough environment estimate for specular (reflection-indexed). Light maps (uv1) multiply
   the diffuse colour.
   - Mask: with MSAA, **alpha-to-coverage** with a screen-space sharpened alpha
     (`(a − cutoff) / fwidth(a) + 0.5`), giving anti-aliased cut-outs; without MSAA, plain
     discard. Asset converters should keep colour in transparent texels (alpha bleed) to avoid
     dark fringes from filtering.
   - **Terrain** (`shaders/terrain.wgsl`, after `Renderer::set_terrain`): after opaque and
     masked draws and before the ocean, one draw per visible tile; see "Terrain".
   - **Ocean** (`shaders/ocean.wgsl`, after `Renderer::set_ocean`): after opaque and masked
     draws, one indexed draw of the camera-centred grid, depth-tested and depth-writing
     like opaque geometry, same MSAA; see "Ocean".
   - **Sky** (`shaders/sky.wgsl`, with `Background::Sky`): after opaque, masked and ocean draws, a
     full-screen triangle at the far plane (reverse-Z depth 0, test `GreaterEqual`, no depth
     write), so only uncovered pixels are shaded; with `Background::Color` the clear colour
     is used instead.
   - Blend (stub): premultiplied "over", no depth write, per-instance back-to-front order;
     no order-independent transparency. Drawn after the sky, so it blends over it.
4. **Effects** (`shaders/effects.wgsl`): billboard particles over the resolved HDR image,
   soft against the forward pass's depth (kept only when particles or precipitation are
   drawn); see "Effects". Skipped when there are no particles.
4b. **Precipitation** (`shaders/precip.wgsl`, `pass/precip.rs`): rain streaks or snow flakes
   around the camera, generated on the GPU from the instance index; see "Weather and
   night". Skipped without precipitation.
5. **Exposure** (`shaders/exposure.wgsl`, compute): see "Exposure". Skipped in manual mode.
6. **Bloom** (`shaders/bloom.wgsl`): see "Bloom".
7. **2D interface** (`shaders/ui2d.wgsl`): redraws the interface layer when `set_ui` changed
   it; see "2D interface". Skipped otherwise.
8. **Tonemap pass** (`shaders/tonemap.wgsl`): bloom mixed in, exposure (`Lighting::exposure`
   × the auto-exposure state in auto mode), ACES filmic fit
   (S. Hill: input/output matrices + RRT/ODT rational fit), written to an sRGB target. One pipeline per output format,
   created on first use. After the tone curve it composites the 2D interface layer
   (premultiplied "over", see "2D interface"), then the debug overlay.

## Secondary view

A second camera on the same world, drawn small before every main frame: the game's event
camera following a torpedo (`documentation/game.md`, "Event camera"). Code:
`src/renderer/secondary.rs`.

- **API.** `Renderer::set_secondary_view(Some(SecondaryView { camera, width, height,
  world }))` each frame; `None` removes it. The targets (HDR, MSAA HDR, depth, an
  `Rgba8UnormSrgb` picture) are created when the size changes and kept otherwise. The
  picture is registered as a 2D interface texture (`UiTextureHandle`, returned and
  `secondary_view_texture()`, stable while the size stays): the caller draws it with a
  `UiCommand::Image` in its `UiFrame` wherever it likes (under a border, over the HUD). The
  interface layer is redrawn every frame while a view is set, so it shows the new picture
  without a new `set_ui`. No CPU readback (`read_secondary_view()` is for tests).
- **What it draws.** The main frame's instances and lighting (or, with `world:
  Some(SecondaryWorld { lighting, instances })`, an outdoor world given by the caller — for
  an interior main frame or a hidden own boat), with sky, sea and its wakes, terrain,
  weather, precipitation, ship effects, combat and particles, all derived for its own
  camera (the nearest wakes and particles around it). Always outdoors (interior mode is
  ignored). Cheaper than the main frame: no sun shadows (0 cascades), no bloom, no
  exposure metering — it is tonemapped with the main view's auto-exposure state (manual
  exposure when the world is given, as the main view's is then the room's), no overlay or
  interface. MSAA is the renderer's (the pipelines are shared). Its picture format
  needs a tonemap pipeline variant of its own; `prepare_secondary_view()` makes it ahead
  (the game calls it behind the loading screen), so the first view builds no pipeline.
- **Frame.** The passes share their per-frame buffers (frame uniforms, ocean and wake
  uniforms, particles, tonemap uniforms) with the main frame, so the secondary frame is
  recorded by `encode_frame` with its own targets into its own command buffer and
  submitted just before the main frame's, in the same `render_to_surface` /
  `render_image` call: the queue applies each buffer write before the next submission, so
  each frame reads its own values and the main frame is byte for byte as without the view.
  The main frame's stats stay `last_frame_stats()`.
- **Cost** (RTX 4090, Vulkan, 1920×1080 main frame with the sea and the demo scene, frame
  plus readback, 2026-12-12, GPU shared with other work so runs vary): a 321×211 view (the
  event camera at 1080 lines) +0.2 ms in the quietest run, without the sea ±0; CPU record
  30–90 µs for the view (`stress_secondary_cost`).

## Ocean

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
renderer.set_ocean(Some(&ocean))?;   // validates, builds mips, uploads; None = no sea
renderer.render_to_surface(&mut surface, &frame)?;
```

`set_ocean` keeps its state until called again, like the overlay. 1–4 cascades of equal
power-of-two resolution; texel layouts as `FieldGrids` (`documentation/ocean.md`). The
camera's world position is `origin + camera.xz`, reduced modulo each patch size in `f64` on
the CPU (`ocean::cascade_offset`), so the shader's `f32` texture coordinates are
camera-relative and exact anywhere in the world (tested 2,500 km from the origin).

- **Upload** (`PreparedCascade`): each grid gets a full mip chain (2×2 box, CPU) and a
  table of the slope variance each mip level no longer resolves (mean `h_x² + h_z²` of level
  0 minus that of the level). Two `texture_2d_array`s (layer = cascade), `Repeat` sampling,
  trilinear + 16× anisotropic. Format `Rgba32Float` when the adapter offers
  `FLOAT32_FILTERABLE` (requested if available), else `Rgba16Float` (converted on the CPU).
  A foam threshold is set on the CPU too: the Jacobian quantile (4096 fixed points, all but
  the smallest cascade) at the whitecap coverage of Monahan & O'Muircheartaigh (1980),
  `3.84·10⁻⁶ U^3.41` (≈ 0.1 % at 5 m/s, 1 % at 10, 4 % at 15), faded in between 3 and 4 m/s
  (no breaking below the onset wind of about 3 m/s; `ocean::WHITECAP_ONSET`, history). The
  foam ramps in over a Jacobian range around the threshold of at most 0.12, narrowed to
  the standard deviation of the sampled Jacobians: on a calm sea the Jacobian hardly
  varies, and a fixed 0.12 ramp put lacy foam on most of the surface at 1–2 m/s. Winds of
  10 and 15 m/s render as before (their spread exceeds 0.12).
- **Geometry**: a camera-centred polar grid (`ocean::polar_grid`): a centre vertex and rings
  of `segments` vertices, radius growing geometrically from 0.25 m to `max_distance`
  (100 km), radial step 3× the angular one (grazing views foreshorten it). One mesh, no
  seams or T-junctions; it does not rotate with the view. The vertex shader adds the summed
  cascade displacements, each sampled at the mip level of the local vertex spacing, so the
  mesh never aliases short waves; far away the mips reach the mean and the sea becomes a flat
  plane. Then `y −= d²/2R` on the map sphere (ADR 0014, `R` = 6,875 km, setting
  `curvature`), so the sea ends at the true horizon. Vertices beyond the camera's far plane
  are clamped just in front of it (reverse-Z), so a short `far` does not cut the sea.
- **Shading** (per pixel, all in the renderer's linear units, consistent with the sky):
  - normal `normalize(T_z × T_x)` and the Jacobian from the filtered grids (Tessendorf,
    "Simulating Ocean Water", 2001);
  - shading normal from the grids read one mip level coarser than the pixel footprint
    (`NORMAL_BIAS`; the slopes it drops count as unresolved), the smallest cascade's slopes
    at weight 0.55 and the middle one's at 0.7 (`ocean::DETAIL_WEIGHT`, `MID_WEIGHT`; the
    rest of their variance widens the glint). The smallest cascade is read twice, the second
    copy turned by 1.1 rad and scaled by 0.77, blended by a 50 m value noise with weights
    `a² + b² = 1` (slope statistics kept), so its 37.5 m patch does not repeat visibly.
    Together these replace the fine, high-contrast pattern of dashes and the bright/dark
    pixel speckle the full-resolution slopes drew at mid distance with soft, broad waves;
  - sky reflection by the water look's Fresnel curve `min + (max − min)(1 − cos θ)^p`,
    with the exponent widened by the unresolved slopes (`p·e^{−2.69σ}`, the exponent of
    Bruneton et al. 2010, eq. 15; their overall damping factor is left out, it made bridge
    views far too dark), times the sky radiance along the reflected ray from the atmosphere
    model (`atmosphere.wgsl`, 8 steps) with its elevation scaled by 0.5
    (`REFLECTION_FLATTEN`): the original's sea carries its pale horizon colour, not the
    deep blue of the upper sky (observed in the owner's screenshots of the original,
    2026-12-11, `notes/observed/environment.md`, "Sea surface"; the flattening is our fit). No reflections of objects yet;
  - the reflected sky is averaged over a cone around the reflected ray, half-angle
    `√2·α` (`REFLECTION_CONE`: slope s.d. `α/√2` of the glint's roughness, doubled by the
    reflection) plus twice the turn of the shading normal across the pixel (its screen
    derivatives): the cloud deck is read at the mip of the cone's footprint on the deck,
    and the broken clouds' edge is widened by the density's spread inside that footprint
    (`wx_cloud_level_filtered`: edge `√(0.3² + (2.5σ)²)`, σ from the map's R² channel),
    so the result is the share of the footprint under cloud, not a threshold of its mean.
    The reflected sky also passes the weather's fog out to 200 km as the sky pass draws
    it, so rays near the horizon carry the visible horizon's colour. Before (2026-12-12,
    the owner's screenshots under broken cloud): one sharp ray per pixel through the
    rippled normals turned the sea into a pixel-sharp mask of flat grey (cloud) and dark
    navy (gap) blotches at every distance, and dotted white lines at grazing views; the
    unfogged far deck behind the horizon drew thin dark lines on wave faces turned away
    from a low eye. Stills before/after in `tools/local/game/water/`
    (`before_*`/`after_*`, viewer `--demo --ocean --weather partly|overcast|storm`);
    `gpu_render_ocean_cloud_reflection_has_no_hard_split` (640×360, broken cloud, 5/8/12
    m/s, looking 30° down from 12 m and 3° down from 3 m: neighbours jumping by more than
    8 sRGB levels were 4.4–8.2 % of the sea before, 0–0.3 % after; limit 1.5 %);
  - sun glint: GGX with `α²` = unresolved slope variance of the pixel footprint (table above,
    by the footprint's mip level per cascade) + sub-grid ripples (Cox & Munk 1954 total
    `0.003 + 5.12·10⁻³ U` minus what the grids hold, at least 0.002) + the sun disc. Distant
    and small-scale waves therefore widen the glitter path instead of flickering (after
    Bruneton, Neyret & Holzschuch, "Real-time Realistic Ocean Lighting using Seamless
    Transitions from Geometry to BRDF", 2010);
  - water body: the water look's dark colour looking straight down, its light colour
    towards grazing views (mixed by `1 − (n·v)²`), times 0.7–1.3 by the wave faces turned
    to or from the sun (`1 + 2(n·l − l_y)`: soft broad swells), as diffuse reflectance of
    sun + sky irradiance, times (1 − F); light through thin wave crests (green, 0.3 of the
    earlier guess, stronger above the mean height and looking towards the sun);
  - whitecaps where the Jacobian is below the threshold, broken up by three octaves of
    tiling value noise (faded to their mean where a pixel covers their cells; even a
    whitecap's core stays lacy, and far away about half covered, so no solid white sheets);
    where the waves are filtered away, their average coverage instead; lit as a diffuse
    surface (albedo 0.8), at most 75 % opaque. No foam memory over time yet (ADR 0015
    Deferred);
  - sun shadows from the cascades (`sun_shadow`), on the sun glint, the body and the foam;
  - sea haze: the colour fades into the reflected (flattened) sky with distance,
    `1 − e^{−d/15 km}` (`SEA_HAZE_DISTANCE`, fitted), so the sea meets the sky without a
    seam even without weather fog;
  - aerial perspective: the sky model integrated along the view ray to the surface (8 steps),
    so the sea fades into the horizon haze of the same sky.
- **Water look** (`WaterLook`, `Renderer::set_water_look`): `light`, `dark` and `haze`
  colours (sRGB `0..1`, display colours as the data has them) and `reflect_min`,
  `reflect_max`, `fresnel_power`. The renderer divides the body colours (linear) by the
  haze's luminance and scales them by `π·L_horizon/E` of the frame's clear-sky light
  (`ocean::body_scale`: the sky 1.5° above the horizon, 4 azimuths, over the sun and sky
  irradiance; cached per lighting), so a body of that reflectance shows the colour's
  brightness relative to the horizon, as the data's colours do, at every sun height and
  exposure. Default: the original's noon sea as observed in the owner's screenshots of the original (2026-12-11), `notes/observed/environment.md` (36,55,61 steep, horizon
  165,177,187; dark 18,33,36 a guess), reflectance 0.02 straight down, 0.9 at grazing,
  exponent 10 (fitted like the data mapping below).
  - From the data (`opensh_app::sea::WaterTables`, `notes/formats/env.md`): the sea
    region's `EnvColors` table (`WaterLightColor` → `light`, `WaterDarkColor` → `dark`,
    `FogColor` → `haze`, blended by sun altitude; weather type 0 clear, 1 broken cloud, 2
    overcast/storm, our mapping), `EnvData.ReflBias` → `reflect_min`, the wind band's
    `ReflIntensity` → `reflect_max`, `EnvData.FresnelCoef` → `fresnel_power` (our reading,
    fitted to the owner's screenshots of the original above; stock: 0, 0.9, 10).
  - The game sets it every frame in `sky::MissionSky::apply` (region at the mission origin,
    sun elevation, wind); the viewer once from the Atlantic table at the `--sun-*` or
    `--clock` sun.
- **Sky at the edge**: with the ocean drawn, the sky shader clamps rays below the horizon to
  just above it, so MSAA edge samples at the horizon show horizon sky, not the sky's ground.
- **Boats** intersect the water through the depth test; water inside an open hull is not
  removed (no hull masking yet).
- **Underwater**: see "Under water" below.
- **Quality** (`OceanSettings`): `segments` 256 (cheap) / 512 (default) / 1024; `foam` 0
  turns foam off; `curvature`; no ocean at all = `set_ocean(None)`.
- **Cost of the water look** (2026-12-12): one more derivative sample (the turned copy), a
  value noise and a few ALU per pixel, paid for by 8 instead of 12 reflection steps;
  `body_scale` 4 CPU sky evaluations when the lighting changes. Measured on a GPU shared
  with other jobs (no ocean 3.6–9 ms between runs), so only bounds: the sea's share at 512
  segments was 0.9–1.1 ms before and 0.6–1.4 ms after in the same test; no change beyond
  that noise.
- **Cost** (RTX 4090, Vulkan, 1920×1080, MSAA 4x, 10 m/s, eye 10 m; `stress_render_ocean_cost`):
  frame + readback 1.98 ms without the sea; the sea adds 0.16 ms (256 segments, ≈ 0.09 M
  triangles), 0.28 ms (512, ≈ 0.37 M) and 0.42 ms (1024, 1.45 M). `set_ocean` ≈ 2.3 ms on
  the CPU per frame (mips, variance tables, foam quantile, ≈ 8.4 MB of `Rgba32Float` texels
  incl. mips; 4.2 MB as `Rgba16Float`). The CPU FFT itself (`evaluate_into`) is 5–12 ms
  (`documentation/ocean.md`), so the game should run it off the render thread.
- **Screenshots**: `cargo run --release -p opensh-render --example ocean_shot --
  ../tools/local/ocean` writes 12 PNGs (5/10/15 m/s, noon and 8° sun, eye 10 m and 50 m, a
  67 m box at 150 m). Checked by eye: horizon haze matches the sky, no seams or visible
  tiling at the horizon, glitter path towards a low sun with the box's shadow on the water,
  whitecaps at 15 m/s, almost none at 5 m/s.
- **Wakes** are part of the ocean shading (see "Effects").
- **Comparison with the original** (`tools/local/render/ocean/cmp_*.jpg`, observed shots
  of an agent playing the original stock game, 2026-12-12, beside ours from similar views;
  `crop_side_before_after.jpg` the mid-distance speckle before and after): steep water,
  its gradient to mid distance and the soft wave shading match within a few levels (calm,
  noon: 27,43,52 vs 32,51,58 near, 50,72,90 vs 46,66,76 at mid distance); our sky is a
  deeper blue and the weather haze whiter, so the far sea is brighter and bluer than the
  original's; at 7 m/s our whitecaps still show where the original has none.
- **Not yet**: reflections of boats and the coast (screen-space/planar), refraction, foam
  persistence (wake foam is analytic, see "Effects"), GPU FFT and GPU mips, shallow water and
  shorelines, aerial perspective on other geometry, ocean on the `Background::Color` path
  reflects the flat `sky_color`.

## Terrain
The land (`src/terrain.rs` API, `src/pass/terrain.rs`, `shaders/terrain.wgsl`), fed with
tiles from `opensh_world::TerrainStreamer` (`documentation/world.md`, "Terrain tiles" and
"Using the terrain in a frame"; the viewer's `coast` module is the reference client).

| Call | Use |
|------|-----|
| `add_terrain_tile(&TerrainTileDesc)` | upload a tile (id, f64 origin, spacing, side, heights, coarse heights, normals, `[blend, coverage, -, -]` attributes, its two terrain types, morph range); replaces the same id |
| `remove_terrain_tile(id)`, `clear_terrain_tiles()`, `terrain_tile_count()` | free tiles |
| `set_terrain(Option<&TerrainFrame { origin, tiles }>)` | each frame: the world position of the frame's origin (f64) and the ids to draw; `None` hides the terrain |
| `set_terrain_look(&TerrainLook)` | ground texture layers (resampled into one 2D array, up to 64 layers of ≤ 1024²) and per terrain type the low, plain and slope layers with tints, the detail layer, and the `Terrain.cfg` rules |
| `terrain_settings()`, `set_terrain_settings(TerrainSettings)` | curvature on/off, morph on/off, skirt depth, micro detail |

- **f64-safe origin**: tiles keep their world origin in f64; each frame the pass computes the
  tile offset from the frame's origin in f64 and sends it as f32 (ADR 0013). Vertex
  positions are tile-local (≤ 3.2 km at level 0), so precision stays at millimetres anywhere
  on the map.
- **Vertices**: 36 bytes (tile-local x, height, z, coarse height; normal and skirt flag;
  packed attributes). One shared index buffer per tile side (grid plus a skirt ring that
  hides cracks between levels). Per-tile instance data: offset, spacing, morph range, two
  terrain types, texture phase (keeps the ground texture continuous across tiles in f64).
- **Vertex shader**: morphs to the parent grid (`coarse`) over the tile's morph range by 3D
  distance, lowers skirts, applies the curvature drop `d²/2R` (the ocean does the same), and
  clamps far vertices onto the far plane.
- **Culling**: per tile against the frustum with its height range (lowered by the curvature).
- **Fragment shader**: per terrain type, the low layer below `LowMaxHeight` (1 m blend), the
  slope layer between `SlopeStart` and `SlopeEnd` (sine of the slope); two types blended by
  the per-vertex land-cover weight; large-scale variation from the plain layer at 1/8
  frequency; the detail layer at the detail factor (normalised by its mean); micro detail up
  close (fades by 400 m); wet darkening below 1 m. Lighting: Lambert sun with the cascaded
  shadow map, hemisphere ambient; under the waterline the water light and fog of the ocean;
  aerial perspective from the atmosphere model (8 steps), so distant mountains fade into haze.
- **Cost** (RTX 4090, 1920 × 1080, 4× MSAA, headless frame plus readback, 2026-12-12): a
  coastal view at 120 km range draws 64–101 tiles, 0.56–0.88 M terrain triangles, and the
  frame with terrain, harbours (2,800–7,400 instances) and sea takes 3.5–6 ms (the
  numbers with and without terrain differ by less than the run-to-run noise when other GPU
  work shares the card). Tile build 0.6–0.9 ms on 8 workers (300–370 tiles in 30–160 ms),
  upload 25–130 ms for a full view, about 50 MB of vertex data.

## Under water

With a sea set, the space below it is a water volume (`frame.wgsl`, "Water"; uniforms
`Frame.water` and `Frame.water_optics`). Its optics are `WaterLook::underwater`
(`UnderwaterLook`: extinction `c`, albedo `b/c`, daylight falloff `K_d`, per channel). The
default is clear open-ocean (Atlantic, oceanic) water, the values below; the game sets them
from the data ("From the data").

- **Camera below the surface**: `OceanPass` keeps a CPU copy of the cascades' displacement
  (`ocean::HeightProbe`) and finds the wavy surface height above the camera (fixed-point
  search for the reference point displaced onto the camera's `(x, z)`, 4 iterations). Per
  pixel, `eye_underwater(dir)` compares the pixel's point on the near plane with that
  height, so the screen splits along the waterline while the camera passes through it and
  switches cleanly otherwise (no blend over time). The periscope stations use this as is:
  their camera sits at the periscope's drawn head on the model (`game.md` Cameras), so a
  head under the water
  (scope rising, a wave over it, the boat below periscope depth) shows the under-water look
  and a head at the surface the split waterline; the own boat is drawn in every optic.
- **From the data** (`UnderwaterLook::from_fog`, called by `opensh_app::sea::WaterTables`):
  - extinction `c` = `EnvData.Underwater.Fog`'s third value read as 1/m (0.0121 in all
    sets, **Low**, `notes/formats/env.md`), the same in every channel: half the contrast is
    gone at 57 m, 1 % is left at 380 m;
  - albedo: the colour set's `UnderwaterFogColor` (by sun altitude and weather) as the far
    water's colour: its luminance in linear light over the haze's, times
    `UNDERWATER_FOG_GAIN` 0.3, in the hue of its display values (`UNDERWATER_HUE_GAMMA`
    1.0); the in-scattered light counts the downwelling light by its luminance, so the far
    water shows the data's hue;
  - daylight falloff `K_d = 0.1 + 0.02 · ln(max/channel)` of the fog colour in linear light
    (`UNDERWATER_KD_BASE`, `UNDERWATER_KD_HUE`; stock noon: 0.13, 0.11, 0.10 /m): lit
    surfaces dim and take the fog's hue with depth; the water's own glow fades by the
    falloff's luminance;
  - the gain, hue exponent and falloff are fitted by rendering the academy navigation start
    (`tools/local/game/seafloor/`) against the owner's side-by-side screenshot of the
    original stock game (2026-12-12): far water 15,24,29, the floor 20 m down at about
    32,40,43, the hull and the floor in view, dark and grey-blue (guesses, `open-values.md`).
  - The sea floor (terrain below 1 m under sea level) fades to grey silt (`SEABED_GREY`
    0.8 of the ground colour replaced by its luminance over 5 m, `terrain.wgsl`; OpenSH
    choice: the land's sand and grass textures are all the data has).
- **Clear-ocean default** (per channel R, G, B ≈ 620, 530, 490 nm; the display blue lies towards violet,
  where sea water is no clearer): absorption `a` = (0.29, 0.048, 0.018) /m (pure water,
  history: Pope & Fry 1997, plus a little chlorophyll, guess), scattering `b` = (0.025,
  0.032, 0.036) /m (history: Petzold's clear ocean ≈ 0.04 /m at 530 nm; spectral slope a
  guess), beam attenuation `c = a + b`, diffuse attenuation of daylight `K_d` = (0.30,
  0.052, 0.026) /m (history: Jerlov oceanic types I–IA). A dark hull fades out at about
  4.8 / c ≈ 60 m (green).
- **Light falloff** (Beer–Lambert): any lit point below the mean sea level is multiplied by
  `exp(−K_d·depth)` (forward pass), so hulls darken and turn blue-green with depth.
- **Surfaces under water** (`forward.wgsl`, `underwater_weight`, `water_environment`,
  `water_hemisphere`): below the mean sea level (blended in over the first 0.6 m) a
  surface's surroundings are the water, not the above-water sky and sea. Ambient light by
  the normal (`water_hemisphere`): Snell's window carries the whole sky's light, so a
  surface facing up gets the sky's ambient; the window's share of other orientations is
  the irradiance of a uniform cone (half-angle 48.2°) on a tilted surface
  (`window_share`, the horizon-clipped sphere-light form, Snyder 1996, history): about a
  fifth of the upward value facing sideways, none facing more than 138° from the zenith;
  the rest of the sphere is the water's glow (`water_inscatter` looking down). Before
  (2026-12-12) a linear blend by the normal gave a vertical side half the sky's light,
  and the GWX boats' hulls (one light-grey paint texture, sRGB mean about 130, over the
  whole hull and saddle tanks) came out pale blue-white from below, brighter than
  the water around them, while the stock boats' dark-green bottoms hid it; the side now
  takes the water's dim blue and only the deck facing the window stays light
  (`tools/local/game/gwxhull/`). The reflection is the sky inside
  the window (`cos θ > 0.666`, IOR 1.34, edge smoothed ±0.06) and the water's glow outside
  it (total internal reflection of the water below). Paint meets water, not air: its
  normal-incidence reflectance drops from 4 % to 0.3 % (`(1.5 − 1.34)² / (1.5 + 1.34)²`,
  history). Before (2026-12-12), a wet, glossy hull bottom seen from below at a grazing
  angle reflected the above-water sky at full Fresnel and showed as a smooth, pale
  blue-white shape (the owner's screenshot of the stock academy navigation course, the
  destroyer's hull near the surface beside the darker, deeper boat); the hull now shows
  its red bottom paint, dark (`tools/local/game/hullmat/`).
- **Fog along the view ray**: `color·exp(−c·d) + L_in`, with `L_in` the single scattering of
  the downwelling light (sun and sky just below the surface, ≈ 3 % reflected) along the
  ray, integrated analytically because the light at depth `z − s·dir.y` is
  `exp(−K̄·depth)`: `L_in = b/4π · lum(E₀ · phase) · exp(−K̄·z_cam) · (1 − e^{−k·d}) / k`,
  `k = c − K̄·dir.y`, with `K̄` the luminance of `K_d` and the light counted by its
  luminance, so the water's glow keeps the albedo's hue. The phase is boosted towards the refracted sun (water scatters
  strongly forwards). Applied to forward geometry, the ocean seen from below, and the sky
  pass (rays that hit nothing: `d` → ∞).
- **The surface from below** (`ocean.wgsl`, `underside`): the wave normal (from the same
  filtered grids) turned to the water side; inside Snell's window (refraction from
  IOR 1.34) the sky along the refracted ray and the sun as a lobe of the pixel's slope
  variance, times `(1 − F)·n²` (radiance gains n² entering the denser medium); outside it
  total internal reflection of the water below (its in-scattered light); Fresnel by Schlick
  on the air-side angle. Then the water between camera and surface. Waves break the window's
  edge into the familiar bright patches.
- Particles below the surface are dimmed by the water above them and, seen from below,
  fogged by the water between them and the eye (no weather fog there).
- **Not yet**: sun shafts (god rays), caustics on hulls, wakes fogged under water, the
  waterline meniscus, the underside of whitecaps and wake foam.
- **Academy start** (`tools/local/game/seafloor/academy_start_after.png`, game headless,
  stock navigation course, `--ticks 2 --yaw 0 --pitch -8 --distance 70`): the whole hull and
  the grey floor 20 m down in dark grey-blue water; far water 14,25,30 against the original's
  15,24,29. Still brighter than the original: the hull's underside and the floor (auto
  exposure +5.4 EV lifts the dark scene; the original's hull is near black).
- **Screenshots** (`tools/local/render/under/`, viewer `--ocean` with negative `--pitch`):
  5, 20 and 70 m below a Type VIIC and the camera crossing the surface; the game's external
  camera at the same depths.
- **Cost**: the height probe copies the displacement grids once per `set_ocean` (12 bytes
  per cell, ≈ 3 MB for 4 × 256²; the game's headless `set_ocean` measured 2.4 ms against
  2.3 ms before); the camera height search is 5 bilinear lookups per cascade; shading adds
  a few ALU per pixel; no new pass or target.

## Effects

Wakes, torpedo tracks, explosions, water columns, funnel smoke and fire (ADR 0009 "Ocean":
foam from wakes, Kelvin wakes, spray; "Weather": wind-driven smoke). Code:
`opensh_render::effects` (input types, `wake.rs`, `particles.rs`, `sprites.rs`),
`src/pass/effects.rs`, `shaders/effects.wgsl`, the wake part of `shaders/ocean.wgsl`.
Observations of the original used for art direction only: `notes/observed/environment.md`
and `exterior-rendering.md` (owner's screenshots of the original (2026-12-11); white bow wash and stern foam bed at 13 kn, a long narrow pale
wake, a torpedo's bubble trail, smoke puffs on ships), `wake.md` (the boat's wake, bow wave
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
  half width 0.15 m; electric types have none, `notes/content/weapon-models.md`). The strip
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
original's wakes at 5, 11 and 15 kn and its warships' (observed by an agent playing the original stock game (2026-12-12), `notes/observed/wake.md`) and the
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
  (observed by an agent playing the original stock game (2026-12-13), `wake.md`, "Hard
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
  (observed by an agent playing the original stock game (2026-12-12), `wake.md`: the boat's deck dry at 5 kn, awash at 11 kn, in white water at 15 kn).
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
  is the coverage; `notes/formats/controllers.md`). The bubble sprite (propeller wash,
  blasts, torpedo and sinking bubbles) is the particle library's bubble texture; a 32-bit
  TGA keeps its fourth byte as alpha even when its header declares none
  (`notes/formats/tga.md`, "Alpha bits"; one mod pack's bubble texture is such a file and
  drew as squares before). The foam heap is never replaced:
  the hull wash keeps its own shape whatever replaces the spray (a splash column stretched
  along the hull would stand up as a column).

**Quality** (`EffectsSettings`): `wakes`, `kelvin_waves`, `particles`,
`particle_density` (0.1–1, scales every particle count and emission rate, like the
original's particle density slider, `notes/observed/front-end-menus.md`).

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
the wake streak textures (`notes/content/missions-and-misc.md`; one foam frame and the four
particle sprites can be passed in, the viewer passes the foam frame, "Sinking ships" the
smoke, flame and bubbles; the streak textures' shape is followed analytically), per-class
strip widths from the data's wake strips (the renderer derives them from beam and length), lighting by flashes (fires light
the scene, "Sinking ships"),
shadows of ships on smoke and of smoke on the sea, foam memory when a wake's trail is not
supplied (a straight track is drawn), wake foam seen from below, rain/snow particles, bioluminescent or night-lit wakes (the original's wakes are brighter than the boat and
the sea at night: observed in the owner's screenshots of the original, 2026-12-11,
`notes/observed/environment.md`) and GPU-side particle generation.

## Hulls in the water

The sea deforms round the hulls instead of being cut flat by them. Code: `src/hullwater.rs`
(input types, the footprint, the map, the draining particles, unit tests), the map's
texture and uniforms in `src/pass/ocean.rs` (bindings 6 and 7), the sampling in
`shaders/ocean.wgsl` (`hull_map_at`), the call `Renderer::set_hull_water` (a separate
per-frame call; the effects, draw and frame inputs are unchanged). Observations used:
the low bow wave and foam hugging the hull (`notes/observed/wake.md`) and the pale patch of
white water over a boat going under and the boat awash for 10–15 s in a crash dive
(`notes/observed/diving.md`), observed by an agent playing the original stock game
(2026-12-12); the rise and sink rates (about 1.2 m/s) from the same note.

- **Input.** Per hull: centre at the waterline, heading, speed, length, beam, the deck's
  height above the sea level (negative: under water), the vertical speed, seconds since
  the deck last crossed the sea level (infinite: long ago), the tower's offset and height
  and a seed. Stateless: the caller times the crossing, so a frame renders the same after
  any history. Up to 16 hulls within 900 m, nearest first.
- **The map.** 256² texels of height, foam and aerated water (`Rgba16Float`), centred on
  the hull nearest the camera, `clamp(3.2 L, 160, 420)` m across, snapped to whole texels
  so it does not swim, faded to zero over its outer eighth. Built on the CPU each frame
  (only the hulls' bounding boxes are rasterised) and uploaded once; no hulls, or no sea,
  or `EffectsSettings::wakes` off: the shader skips it (frames are byte-identical to frames
  without the call, `tests/it/gpu_hull_water.rs`).
- **Under way** (damped as the deck goes under): a crest beside the stem of height `A`, a
  trough along the sides (−0.6 `A`), the stern wave (0.5 `A`, its crest one crest length
  behind the stern so it rises from the transom) and diverging crests from
  the shoulders (0.44 and 0.32 `A`) at the Kelvin slope; the map holds nothing more than
  2 % of the length ahead of the stem beyond the bow wave's own rise (unit test). The
  height `A` (`hullwater::bow_wave_height`) is a share (0.33, *guess*) of the highest bow
  wave on the stem, `2.2 tan α · U²/g / (1 + F_D)` (Noblesse, Hendrix, Faul and Slutsky,
  J. Ship Research 50, 2006; `α` the waterline's half entrance angle, `beam / (0.6 L)`,
  `F_D = U / √(g D)` the draught Froude number with the draught estimated as 0.45 beam,
  0.8 … 9 m), divided past hull speed by `1 + ((F_L − 0.5) / 0.4)²` (`F_L = U / √(g L)`:
  a light fast craft rides over its waves). It was `0.5 · U²/2g` times a size factor,
  which heaped a 33 m motor boat at 35 kn into a 9 m mound. Results: 33 m craft at 35 kn
  about 0.5 m, destroyer at 30 kn about 1 m, merchant at 10 kn and a 67 m boat at 17 kn
  about 0.3 m. Bounds (unit test `bow_wave_height_stays_within_its_froude_bounds`): the
  highest and lowest water round a hull stay within 0.6 m below `F_L` 0.3, 1.2 m up to
  0.55 and 0.7 m beyond. Crests along the hull are at least 4 m long (`MIN_FEATURE`) and
  the diverging crests at least 2 m wide, so the 0.6 … 1.6 m texels of the map and the
  ocean's mesh hold them. The foam
  and spray of the bow band and the stern trail stay with the wake (Effects).
- **Surfacing.** While the boat rises within 6 m of the surface the water wells up over the
  hull (up to 0.6 m at 1 m/s rise) and turns pale, the first foam showing as the casing
  nears the top. After the deck breaks the surface: a sheet of water over the casing
  draining within about 3 s (drawn as the sea surface over the deck, white), foam round the
  hull fading over about 4 s, aerated water over 8 s, rings spreading at 2.2 m/s and gone
  by 40 s (`SETTLE_TIME`), and particles pouring off the deck edges for 10 s.
- **Diving.** White water washing over the deck as it goes under, a shallow depression over
  the hull, the sea closing behind the tower with a swirl of foam and an inward ring; gone
  once the deck is about 6 m down.
- **Ocean shader.** The map carries a full mip chain (2×2 box means, built on the CPU).
  The vertex stage adds the map's height at the displaced point from the mip level of the
  grid's spacing there (`log2(radial spacing / texel) − 1`, the radial spacing being three
  angular ones; `hullwater::mesh_lod`): far from the camera the coarse mesh draws the hull's waves
  low-passed instead of catching a crest on one vertex and missing it on the next (sharp
  spikes whose size changed with the camera distance). The map itself does not depend
  on the camera (for one hull; its texel follows the hull nearest the camera). Unit test
  `hull_water_height_is_the_same_from_any_camera_distance` draws fixed points through the
  real grid's triangles from 20, 80 and 300 m: never beyond the water's own extremes, and
  within 1.5 mm per metre of camera distance (about a pixel and a half on a 1080-line
  screen at 60°) plus 2 % of the peak of the water's height. The fragment stage adds
  the slopes of the same level (central differences over one of its texels) to the
  normal, and its foam (full detail, broken by the foam pattern) and aerated water to the
  wake's. The wake's particles sit on the full-detail height.
- **Particles over the deformed sea.** The hull wash, the propeller wash and the draining
  water sit on the sea plus the map's height.
- **Game.** `opensh/src/effects.rs` (`EffectsTracker`): every live ship (deck 4 m, never
  crossing) and every boat with its reference point less than 15 m down; the deck is
  0.3 × beam above the reference point (*our choice*, the models carry no deck node); the
  vertical speed is smoothed over about 2 s and the crossing is timed from the snapshots.
  The viewer: `--surfacing <s>` and `--diving <s>` (seconds since the deck crossed;
  negative: before) with `--ocean`; `--no-hull-water` leaves the sea flat for comparisons.
- **Cost.** The footprint is evaluated on every second texel and interpolated, and each
  term only where it is not negligible (the steady waves inside the Kelvin wedge, a
  crossing within its rings). One boat under way: about 0.7 ms of CPU (release); ten
  large ships within the map, one surfacing: about 1.8 ms. Uploaded as 683 KiB of
  `Rgba16Float` (with the mips); the shader adds five texture reads per sea fragment inside the map and
  one per vertex. Stress frame (`tests/it/stress_render.rs`, 1920×1080, ten hulls): all
  effects 7.3 ms (1.7 ms CPU record) without, 12.9 ms (4.6 ms) with the hulls in the
  water on the test machine (whose timings varied by about 2 ms between runs).
- **Not yet.** Hull shapes from the model's waterline (the footprint is a fixed boat-like
  plan), more than one map (only the nearest hull's surroundings), the sea level on the
  hull's own deck seen from the bridge, and wave reflection off a stopped hull.

## Propeller wash

Code: `src/screws.rs` (input types, derivation, unit tests), the particle groups join the
effects pass (`renderer.rs`), the surface boil is a sea patch of `shaders/ocean.wgsl`
(the same `Boil` patch "Sinking ships" uses). Observations: bubbles and turbulence behind
the screw seen from under water (`notes/observed/environment.md`, `exterior-rendering.md`; owner's screenshots of the original (2026-12-11));
the particle library's bubble generators (`notes/formats/controllers.md`, 10 s lives) name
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

## Interiors

Code: `opensh-assets/src/interior.rs` (loading a room, dials, pendulums, eyes; unit tests),
`opensh-render/src/interior.rs` (`InteriorView`, `InteriorCamera`, `InteriorFrame`), the
interior branch of `encode_frame` and `forward.wgsl` (emissive, room fog, darker indoor
reflections). Data: `notes/formats/interior.md`. A room is its own scene with its own
camera; the game shows it instead of the outdoor scene.

```rust
// Once per room (boat type and room from the player's boat and station):
let room = Interior::load(&vfs, &mut cache, "7", Room::Command)?;
let (mut view, scene) = InteriorView::new(room);
let uploaded = renderer.upload_scene(&scene)?;
let mut instances = uploaded.instances.clone();
let mut cam = InteriorCamera::new(view.interior().default_eye().unwrap_or(0));
// Every frame:
cam.look(-dx * sens, -dy * sens, &view.interior().eyes[cam.eye]);   // mouse look
cam.zoom_by(wheel_factor);
let p = view.prepare(&InteriorInput { state: &gauges, hull: HullAttitude { roll, pitch },
    camera: &cam, night, dt, light_level: 1.0 }, &mut instances);
renderer.set_interior(Some(&p.frame()));
renderer.render(&FrameDesc { camera: p.camera, lighting: p.lighting,
    instances: &instances, delta_time: Some(dt) }, ...);
// Leaving the interior: renderer.set_interior(None) and the outdoor frame again.
```

- `InteriorState`: depth, speed, revolutions, rudder, planes, course, telegraphs (the data's
  steps 0..10), battery, air, CO2, fuel, water under the keel, clock, tube switches; `by_type`
  and `by_name` set any other dial (torpedo computer). `Dial::display_for` maps a value as
  the data says (clamped, or wrapped for full-turn dials).
- Hull: the room turns about the eye with roll (positive heels to starboard) and pitch
  (positive bow up); `InteriorCamera::hull_follow` (0.3) is how much the head follows, so
  the room sways on screen. Hanging items swing as damped pendulums towards gravity.
- Eyes: `Interior::eyes` with the library camera's field of view (75° read as horizontal at
  4:3, about 60° vertical), yaw and pitch limits and links; `switch_to(eye)` moves between
  them (`eye_by_camera(3)` is the forward command room view). Near plane 0.05 m.
- Light: ambient = the room's day or night colour × intensity × `InteriorLook::ambient`
  (2.2; the baked light maps carry the lamps); the lamps' positions are point lights
  (nearest 8, `InteriorLook::lamp`); lamp glass and glows are emissive, tinted by the room
  colour; room fog linear from the data's near to far distance, at most 35 %.
- Light maps need the mesh's light-map UVs (the renderer otherwise samples them with uv0,
  which smears the atlas over the part). `ModelBuilder` gives a mesh without the map's UV
  channel a variant of each light-mapped material: no light map, the base colour scaled by
  the map's mean level where the file's other meshes place it (`notes/formats/interior.md`,
  "Materials"; regression test `real_interior_light_map_uvs`).
  `PreparedInterior::exposure_compensation_ev` (−1 EV) is the auto-exposure compensation to
  use indoors (the viewer applies it).
- Night: the stock night colour is red; the whole room turns red (auto-exposure keeps it
  readable).

Cost (RTX 4090, 1024×768, 4× MSAA): stock type-7 command room 233 draw calls, 262k triangles,
about 2–10 ms per frame with readback, CPU record 0.3–1 ms, `prepare` under 0.05 ms; the mods'
merged command rooms 730 draw calls, 550k–620k triangles, 2 ms per frame. Loading a room
0.3–1.6 s (the textures), upload 0.1–0.5 s.

Viewer: `--interior <type> [--room cr|ct|rr] [--night] [--eye <index or name>]
[--look-yaw deg] [--look-pitch deg] [--zoom f] [--roll deg] [--hull-pitch deg] [--depth m]
--screenshot <file>` (headless only).

Crew: `InteriorView::with_crew(room, crew)` (a `CrewSet` from
`CrewKit::crew_for(vfs, cache, &room.model, &roster, |s| s.station.interior())`) puts a
figure at every station socket of the room; after the upload `view.bind_crew(&uploaded)`.
`set_crew_cues(cues)` gives what the crew reacts to (`CrewCues`: the boat's state, orders,
shocks, who speaks); `prepare` advances the crew's state graphs by `dt` and hides the figures
whose socket the current eye's camera lists in the room's `HideObj` (the player's own place);
`flush_crew(renderer)` after `prepare` writes the posed bodies and faces. Instancing:
`opensh-render::import::CrewInstances` adds each figure's parts as instances and gives every
figure its own body mesh and face mesh (`SceneImporter::add_mesh_unshared`, meshes only);
each frame `update` writes the figure's transforms and points the body and head instances at
those meshes (no new `DrawInstance` fields; hidden figures are scaled to nothing), `flush`
rewrites them when the pose (baked frame, cross-fade weight) or the face changed
(`Renderer::write_mesh`: same vertex count, `queue.write_buffer`, bounds updated; vertex
buffers carry `COPY_DST`). Figures of the same look share the other meshes and textures (the
`CrewKit` caches) (`documentation/animation.md`, "Crew figures"). Viewer:
`--interior 7 --crew [--crew-time s] [--crew-cue alarm|shake|order|speak|fire]`.
Outdoors the game draws the player boat's bridge watch and gun crews the same way
(`opensh/src/world/crew.rs`, `Crews::draw_player` after the world's draw list in the window
and the headless still); viewer `--unit <boat> --crew`.

Not yet: the halo glow sprites (`RayTracedHalo`), flicker on damage (`Interior::flicker_level`
gives the level; pass it as `light_level`), cracked glass (`TextureChanger`), clickable
instruments, the free cameras' movement, the camera sway.

## Sinking ships

Module `sinking` (`opensh-render/src/sinking.rs`): a damaged or sinking ship as the renderer
sees it, and what follows from it each frame. Stateless like "Effects": the same
`ShipsFrame` gives the same frame. The hull meshes stay the caller's (it poses them with the
helpers below); the renderer adds the rest.

```rust
let ships = [ShipVisual {
    pose,                       // model → render, the simulation's posture (pitch/roll incl.)
    hull: HullBox { centre, length, beam, draught, freeboard },   // model space, waterplane centre
    velocity,                   // m/s, render frame
    loss: Some(ShipLoss::PlungeBow),   // None while afloat; Founder/PlungeBow/PlungeStern/Capsize/BreakInTwo
    since_loss: 42.0,           // s since the loss began
    damaged_for: 300.0,         // s since the first damage (oil and fires grow with it)
    break_z: -1.9,              // model z where the halves meet
    fires: &[FireSpot { position, size, intensity }],   // model space, ≤ 6 used
    oil: 0.3,                   // 0 none … 1 a tanker
    seed,
}];
renderer.set_ships(Some(&ShipsFrame { time: sim_seconds, wind, ships: &ships }));
```

What it draws:

| Part | How |
|------|-----|
| Waterline foam | The hull box cut by the sea plane at its pose gives a waterplane footprint (a superellipse: full amidships, pointed ends); the ocean shader draws a foam band along its edge and pale aerated water around it (sea patches in the wake uniform, 24 at most). Strength `0.6 + 0.4·e^(−t/120)` while sinking. The tails end at 4 widths (foam) and 9 (aerated water): any foam, however faint, lets the pattern's brightest bits through, which once covered the whole sea in white cracks. |
| Boil | Once the hull is under: a disc of aerated water above it, strength `e^(−depth/15)`. |
| Bubbles | Streams rising (0.6–1.1 m/s) from five points along the submerged side or deck edge, life = depth / 0.8 m/s (1–40 s); bubble sprite. |
| Burst | Spray puffs on the footprint rim and low foam mist: 8 m puffs, opacity 0.29, life 20 s, growing to 1.8× (the particle library's sinking foam). |
| Fire | Per fire above the water (on a sinking hull also one just under it, down to 3 m, which burns on at the waterline beside the hull: `FIRE_AT_WATERLINE`, *guess* after the observed C2's fire on the water by her overturned half; was 6 m, which kept a settling hull's fires burning for minutes after they went under): a `SmokeKind::Fire` column (flames and long smoke drifting with the wind) and a point light (colour (1, 0.42, 0.12), intensity `3.5·size²·intensity·flicker`) that lights hulls (diffuse + GGX) and puts a glint on the sea; soot darkens the hull within 1.2 × size. Up to 8 lights, nearest the camera first. |
| Oil | A slick radius `(0.5·beam + 2.5·√t)·oil^(1/3)` m (≤ 500 m), drifting at 1.5 % of the wind, 1.4× long; darkens the sea, removes its glint, reflection and foam. Oil ≥ 0.5 on a burning ship burns: flames over the slick, smoke and a light, only while one of her fires is still drawn above the water (a hull gone under feeds no flames there; the simulation's burning oil on the sea is drawn on its own, "Effects"). |
| Wet hull | Up to 8 world-space hull boxes in the frame uniform; inside one, surfaces below the deck line or below sea level + 1.2 m are wet (darker, glossier; the weather's wetness model). |
| Debris | `ShipVisual::debris(&DebrisSetup { kinds, count, wind, time, sea_level, hit_pose, loss_pose })` → `DebrisPiece { kind, transform }`; `sea_level` is mean sea level in the render frame (−origin height: the origin can be a free camera's eye, and pieces once placed at render y = 0 hung in a row on the horizon at the camera's height). A quarter of the pieces are thrown at the first damage from the deck of the middle third, a quarter by a break from the break (within 0.5 s): ballistic arcs at 50–80°, 9–21 m/s, tumbling, landing on the sea and settling flat within 2 s. The rest surface beside the hull over 120 s of the loss. Afloat: spreading at 0.2–0.6 m/s (decaying over 60 s), leeway 3 % of the wind, bobbing; waterlogged after 10–20 min they sink at 5 cm/s and are dropped 3 m down. Pieces leave the ship where it was at their release: `hit_pose`/`loss_pose` (the game's `SinkTracker` notes the ship's pose in the first snapshot after the damage and after the loss began), else the pose now less the velocity times their age (a damaged ship steaming on or circling does not drag them along). All *guesses* (the data's debris controller has no properties). The caller draws its debris models there, lifted onto the waves (the game's world samples the shared wave field at each piece). |

Hull halves: `is_broken()`, `half_poses()` → `HalfPoses { fore, aft }`,
`half_motion(half)` → `HalfMotion { pitch, roll, offset }`, `capsizing_half()` (seeded),
`part_pose(model_z)` for a part by where it is. The break-up follows the C2 observed by an
agent playing the original stock game (2026-12-12, `notes/observed/sinking.md`); closed
form in `since_loss` and `seed` (constants in `sinking::breakup`, *fitted to the
observation*): the halves part along the hull (3 % of the length, over 10 s from 6 s), each
turning about its own centre; by 30 s they lie over 30° to opposite sides (over 12 s); one
half (the seeded `capsizing_half`) then rolls over to 175° between 15 and 27 s and shows its
red underside, sinking over 40–60 s; the other trims 45° broken end down between 13 and 26 s
and goes under between 18 and 34 s; by 58–60 s both are gone (the sim body, level for 60 s,
then goes down, `simulation.md` "Damage", keel). The observation's "three burning pieces"
are not a third section: a broken ship splits into bow and stern halves only (owner input,
the owner, 2026-12-12, from play). Re-read against the shots, the third is wreckage thrown
out by the blast trailing fire and smoke and, later, fire on the water beside the sections
(at 60–77 s a fire at the waterline with its reflection, still burning after the halves
went, a black column over it at 80 s) *(our reading; a guess)*: OpenSH draws burning
wreckage from big explosions ("Effects", explosion fragments) and the burning oil a keel
break spills (`simulation.md` "Fires", `game.md` "Effects"). Ship models carry hidden
fore and aft hull meshes under the whole hull (`notes/formats/dat.md`); broken, the caller
hides the whole hull, shows the halves and moves each part with the half it hangs under.

Data values used (particle library `data/Library/particles.dat`, materials in
`data/Library/Materials.dat`, decoded with `controllers::decode`): the sinking foam's size,
opacity, life and growth; bubble size and life; the smoke and flame textures (the big ship
fire's smoke, burning oil's flame, the sinking bubbles), resolved from
`BitmapParticles[].Material` to the material's texture. Not every data set has these
textures (the stock copy here lacks them); without one the procedural sprite stays. The
motion constants above are *stand-ins* (marked in the code).

**Game hook** (per frame, for every unit that is damaged or sinking): pose from the body
transform; `loss` from `UnitView::loss` (`Founder`, `PlungeBow`, `PlungeStern`, `Capsize`,
`Break`); `since_loss` from the tick the loss began; `damaged_for` from the first damage;
`break_z` where the model's halves meet; fires while integrity is below 0.5 (at the fire
anchor and aft); `oil` by cargo (tanker 1, others 0.3); then `renderer.set_ships`. Draw the
hull parts with `half_poses`/`part_pose` when broken, and the debris pieces. Call
`set_effect_sprite` once at load with the data textures. A ship that sank deeper than about
100 m and has no oil left can be dropped.

**Cost** (`stress_render_sinking_cost`, RTX 4090, 1920×1080, release): three burning,
sinking ships with oil, one broken: frame + readback 2.53 → 4.13 ms, CPU record 30 µs →
1.29 ms (2361 particles; almost all CPU time is particle generation and sorting).

**Viewer**: `--sink founder|bow|stern|capsize|break` with `--time` as the scrub (seconds
since the loss; negative: afloat and burning), `--fire`, `--oil 0..1`, `--sink-at`; the
posture is a stand-in for the simulation's sinking motion (`sink.rs`). Screenshots in
`tools/local/sink/` (break in two at 30 s, each mode at 40 s, a founder at dusk lit by its
fire, a tanker's slick from above, a plunge from below).

**Not yet**: wetness that stays after a part rises again (no per-instance history), steam
where fire meets water, the oil slick from the data texture (`splash_donut`), the slick's
own fire texture, smoke shadows, hull damage decals and holes, the camera following a
sinking ship under water (visibility under water is short; a sunk hull fades within about
40 m), and the debris library's pieces sorted by ship type.

**Hazards and survivors.** Mines, net panels, lifeboats and men in the water are ordinary
scene instances (no renderer code of their own): the game uploads the data's models once
and adds an instance per object each frame (`game.md`, "Hazards"); survivors take the
ocean's height at their point (the game's `SeaGrids`), mines and nets are posed as the simulation
places them (a net panel turned so its model +X runs along the net's line).

## Gun mounts

The deck guns and flak of the boats and the ships' guns train and elevate (game side,
`opensh/src/world/guns.rs`; data: `notes/formats/dat.md`, "Gun mounts"). The assembled
model's `Turret`s (`opensh-assets`, from the mounted gun's `wpn_Cannon`/`obj_Turret`) name
the training node and the elevating node with their limits and speeds; `GunRig::of` turns
them into the scene instances under each node and the nodes' rest transforms when the
model loads.

- **Laying** (`GunAims::update`, once per frame before the view): the gun the player looks
  from at F10/F11 (the one carrying the station's camera dummy) follows the view's bearing
  and elevation in wall time (also while paused); a mount the simulation has laid on a
  target (`CombatView::mount_targets`, every unit's mounts in mount order, matched to the
  model's turrets by gun name and order) trains on the target's bearing and elevates to
  the range table's elevation for its range, or along the line of sight at an aircraft;
  every other mount returns to rest. All in simulation time at the data's `Traverse` /
  `Elevation` speeds (8.8 cm 10°/s, stock 2 cm 180°/s and 90°/s) inside the limits (a
  limited arc clamps to its nearer edge). Stills (`--screenshot`) lay at once.
- **Drawing**: `World::draw_list` turns the instances under the training node by
  `pivot · R_y(−train) · pivot⁻¹` and those under the elevating node additionally by
  `pivot · R_x(elevation) · pivot⁻¹` (the per-node path of the propellers; nothing is added
  to `DrawInstance` or the frame). A ship broken in two keeps its guns at rest.
- **Cameras**: `World::posed_station_eyes` moves the station eyes whose dummies hang under a
  moving node with it (the gun cameras are children of the gun's body), so the eye rides
  the gun as it trains and elevates; the view direction stays the station's rest bearing
  plus the look, level, as observed by an agent playing the original stock game (2026-12-12) (`notes/observed/stations.md`, surfaced bridge, deck gun and flak).

## Periscope masts

The boats' attack and observation periscopes rise and lower on the model with the
simulation's periscopes (game side, `opensh/src/world/masts.rs`; data: `notes/formats/dat.md`,
"Periscope masts", and `sim.md`, `obj_Extensible`). The masts come from the conning tower's
`obj_Extensible` controllers (`opensh_assets::masts::periscope_masts`: `type` 0 attack, 1
observation, the travel `max_height` and the time `ext_time`), shared with the simulation so
the drawn head, the periscope view and the sensors' exposure use the same figures.
`MastRig::of` takes each mast's node subtree with its scene instances (the tube; on OAE/GWX
towers also the rotating sleeve and the pennant line).

- **Source**: `UnitView::periscopes` (every unit; the raised share 0..1 of each mast,
  `sensors::periscope::Mast::extension`), the same share the periscope view and the sensors
  use, moved by the simulation over the mast's `ext_time` sped up to the observed rate
  (`MastSpec::full_time`: stock 7.7 s; GWX attack 12.8 s, observation 6.4 s on the VIIC/II;
  `simulation.md` Periscopes). A periscope can stop part way (`periscope stop`). AI
  boats' masts move too.
- **Pose**: the model's rest pose is the housed mast (in all three data sets the head sits at
  the top of the tower's standard, at most 0.6 m above the rest of the tower; `real_masts`,
  120 masts at two dates); `World::draw_list` lifts the instances by `share × max_height`
  along the mast node's up axis (the per-node path of the propellers and guns). The one mast
  modelled raised, the OAE/GWX VIIF's (4.6 m above its tower), is housed by lowering it to
  the tower's top (`MastGeometry::drop`; a head over 1.5 m above the rest of its tower counts
  as raised, *our threshold*). A ship broken in two keeps them at rest. Boats whose models
  have no periscope controllers (XIV, XXIII) and the GWX VIIC/41 tower's missing attack mast
  show nothing.
- **Head**: `World::mast_head` gives the drawn head (model space) at the present share: the
  housed head plus `share × max_height`, the same height above the reference point as the
  simulation's `PeriscopeView::head_above_reference`. The periscope stations' camera stands
  there (`View::periscope_eye`, turned with the hull's pose), so the scope looked through
  never stands in its own view: on the VIIC the attack tube is 1.4 m forward of the
  reference point and filled the view ahead while the camera stood above the reference
  point. At the head the tube is below the eye and outside the narrow optic fields (the
  VIIC in all three sets, fore and aft, attack and observation; no subtree is hidden).
- **Waterline**: a model stands on its waterline (`opensh_assets::unit::waterline_lift`,
  `notes/formats/dat.md` "The waterline"): the type II models came 8.1 m up (keel 4.3 m
  above the water) and the XXI's 1.7–2.4 m; lowered to their hull's wake node, their keels
  reach 3.8 m (II) and 5.7–6.2 m (XXI, `.cfg` `Draft` 6.3 m), and their periscope heads
  4.2–4.8 m above the reference point like the VII/IX's.
- Not moved: the snorkel (only the XXI's model carries one, `obj_Snorkel` with 5 m in 10 s;
  the VII/IX snorkels mount as `SNK` equipment, which OpenSH does not draw, and the
  simulation has no snorkel mast height) and the radar and aerial masts (`obj_Extensible`
  `type` 3 with `max_height` 0: they do not rise).

## Periscope eyepiece

What the periscope stations show besides the 3D view while the scope rises and goes down
(observed by an agent playing the original stock game, 2026-12-13,
`notes/observed/periscope-raise.md`; game side `opensh/src/eyepiece.rs`, the page's parts in
`opensh-ui` `hud::scope`, `ui.md`):

- **Under water**: the camera at the drawn head ("Periscope masts") shows the water volume
  ("Under water"): the surface as a band above, the own bow standing up into the view below
  the centre (the casing seen from the head). On top, under the page, about ten small
  bubbles rise through the lens (0.06–0.14 of the lens a second, a little wobble, radius
  0.3–0.9 % of the lens, a pale rim with a highlight) while the head is less than 4 m under
  (`BUBBLE_DEPTH`, *ours*; observed only near the surface).
- **Breaking the surface**: the camera passes the waterline (the split view of "Under
  water"); then, for `WET_SECONDS` (1 s, observed: the waterline over the lens settled and
  cleared over about a second), the lens is milky (a pale veil fading out), runnels of water
  slide down it and a wavy white front runs from the upper third to the bottom, all fading
  out. The time since the head came out is tracked per frame (`Eyepiece::observe`); a still
  of a rising scope (headless) takes it from the head's height over its climb rate.
- **Black and back**: the page's cover slides over the view (`ui.md`, the cover): black
  below 0.3 m of raised travel, open from 0.8 m (`COVER_SHUT`, `COVER_CLEAR`, fitted), so the
  view glows in from the top when raised and darkens from the bottom up when lowered.
- **Reticle**: the stock pages' engine-drawn cross-hair and rulers are drawn over all of it,
  the cover included (`ui.md`).
- The effects are UI commands of `GameHud::present` inside the optic's opening (under the
  circle mask and the page), three procedural textures made once (bubble, runnels, front).
- **Still sequence** (`tools/local/game/scope/raise/`, a local helper renders the attack
  periscope headless every 0.2 s while raising 4 s and lowering 5 s as observed, stock VIIC
  settled 150 s at periscope depth, calm): black to 0.6 s (observed 0.4 s), the glow from the
  top at 0.8 s, under water with the bow and bubbles from 1.0 s, the surface broken at 3.4 s
  (observed 2.4 s: our boat settles at about 12 m on the gauge against the observed 11.3, so
  the head has about 0.65 m more to rise), the lens clearing to 4.4 s; lowered from 2.6 m,
  under water from 0.8 s (observed 1.4 s, the same depth difference), darkening from the
  bottom at 3.2 s, black from 3.4 s (observed 2.8–3.2 s and 3.4 s). Differences left: our
  water is darker and bluer than the original's green-blue, the own bow is lit pale grey
  where the original's is a dark shape, the sky at the crossing is overexposed white, and
  the reticle's `10` labels and bearing strip keep the layout's green where the original's
  are dark.

## Control surfaces

Rudders and diving planes turn on the model with the simulation (game side,
`opensh/src/world/surfaces.rs`; data: `notes/formats/dat.md`, "Control surfaces").
`opensh_assets::surfaces` finds each model's surfaces (the unit `.sim`'s `Rudders`,
`Front_diveplane` and `Rear_diveplane` node lists; a kind the `.sim` lists none of by node
name) and their hinges (`ControlSurface::{hinge, axis}`: model Y for a rudder, X for a
plane, through the node origin on the surface's forward half, else a quarter chord aft of
the leading edge). `SurfaceRig::of` takes each surface's node subtree with its scene
instances.

- **Source**: `UnitView::rudder` (every ship and boat: the rudder's actual angle,
  `physics::Helm::rudder`, + = starboard), `UnitView::planes` (`[bow, stern]`, + = rise;
  `PhysicsState::planes`). The simulation already moves them at its rates, so the
  renderer does not smooth them. A surface whose system the damage model destroyed stays
  where the simulation holds it (the rudder stops with no rate; the planes as the dive
  model keeps them).
- **Pose**: `World::draw_list` turns the instances about the hinge, `hinge · R(axis, a) ·
  hinge⁻¹` (the per-node path of the propellers, guns and masts): a rudder at + swings its
  trailing edge to starboard, bow planes at + put their leading edge up, stern planes at +
  their trailing edge up. A ship broken in two keeps them at rest.
- **Checked**: headless stills of the stock VIIC and the OAE XXI at full port, centre and
  full starboard, seen from below against the surface (the trailing edges swing to
  starboard at a starboard rudder), and a VIIC hard dive from the side (the dive model's
  −30° planes).
- **Not yet**: the bow planes' fold (`UnitView::bow_planes_out`): the VII, IX and II bow
  planes are one node across both sides with no fold hinge in the data; only the XXI's are
  split per side. Boats without plane nodes (two midget boats, the XXIII, one coastal boat
  and one model with a rudder only) show none; two midget boats' rudder nodes have no
  geometry.

## Torpedo-tube doors

Each tube's outer shutter and cap open and shut on the model with the simulation (game side,
`opensh/src/world/doors.rs`; data: `notes/formats/dat.md`, "Torpedo-tube doors").
`opensh_assets::doors::tube_doors` finds each tube's two door nodes (the unit `.sim`'s
`wpn_SubTorpedoSys.Tubes[]` names) and their keyframe tracks
(`anim::node_tracks_from_scene`), the tube's mouth (the cap's middle) and axis (−Z bow, +Z
stern). `DoorRig::of` takes each door's node subtree with its scene instances.

- **Source**: `UnitView::tube_doors` (tube order, 0 shut .. 1 open; `weapons::Launcher::doors`).
- **Pose**: the open share is a time on the door's clip (`TubeDoor::time_at`: open × the
  clip's 5 s), each leaf posed by its track relative to its first key
  (`DoorLeaf::transform`: `parent · L(t) · L(0)⁻¹ · parent⁻¹`), so the data's shutter swings
  first and the cap follows. Shut doors are drawn as modelled. A ship broken in two keeps
  them as modelled.
- **Checked**: `real_doors` (every tube of every boat of the three sets has both doors; the
  shut pose is the rest pose, the open pose differs); headless stills of the stock VIIC's
  bow beside and ahead, shut, open and a four-tube salvo open, and of the stern tube
  (`tools/local/game/doors/`, local), against the owner's screenshots
  (`notes/observed/torpedo-camera.md`, "The doors").

## Torpedo launches

A torpedo leaving its tube: a bright patch at the mouth, a puff growing into a burst of
bubbles, the torpedo coming out slightly upward and a stream of bubbles from its tail back
to the mouth (`opensh_render::launch`; observed: `notes/observed/torpedo-camera.md`,
"Opening a tube and firing").

```rust
renderer.set_launches(Some(&LaunchFrame { launches: &[LaunchVisual {
    mouth, direction, age, velocity, speed, length, surface, seed,
}] }));
```

- **Game side** (`opensh/src/launch.rs`): `record` keeps each `TorpedoFired` event (the
  effects tracker, for 9 s); `visuals` places each at its tube's mouth on the shooter's model
  (`World::tube_mouth`) in the render frame, along the tube's axis raised by `LAUNCH_RISE`
  (6°). The simulation launches the torpedo at once from the bow at its running speed;
  `adjust_poses` draws it instead coming out of the mouth along the launch path
  (`launch::travel`: still until 0.65 s, up to speed over 0.3 s) and blends it onto its
  simulated track between 1.5 and 2.5 s. Only the picture moves.
- **Particles** (no state; from the age): the patch (to 0.45 s), the burst (56 bubbles
  born from 0.06 s, thrown 0.4–1.1 m out of the mouth with drag, then rising 0.3 m/s and
  growing), the stream (45 bubbles a second from the torpedo's tail from 0.65 to 2.2 s,
  left where the water was). Bubbles fade at the surface. Under the scaled particle
  density; not indoors.
- **Values**: every time, size and speed is *our fit* to the observed torpedo-camera
  pictures (`documentation/open-values.md`). The data's eject particle generator
  (`eject_effect`) is not read yet.
- **Checked**: two unit tests (the patch grows into a burst, the stream follows; the
  torpedo still in the tube until the delay) and a still every 0.25 s for 2 s from ahead of
  and below the stock VIIC's bow (`tools/local/game/doors/launch_sheet.jpg`, local).

## Gunfire and air combat

Module `combat` (`opensh-render/src/combat.rs`): muzzle flashes, tracers, shell splashes,
flak bursts, hits, falling bombs and depth charges, propeller discs, smoking aircraft and
crashes into the sea. Stateless like "Sinking ships": every event carries the clock time it
began and each particle is a closed-form function of its age and seeded numbers.

```rust
renderer.set_combat(Some(&CombatFrame {
    time, wind,                       // the effects clock (sim seconds), wind at 10 m
    flashes: &[MuzzleFlash { position, direction, fired, calibre, seed }],
    shells:  &[ShellVisual { origin, end, fired, impact, calibre, tracer, seed }],
    bursts:  &[Burst { kind: Splash | Flak | Hit, position, time, size, seed }],
    stores:  &[FallingStore { kind: Bomb | DepthCharge, position, velocity, length, diameter }],
    props:   &[PropDisc { hub, axis, radius, strength }],
    trails:  &[SmokeTrail { position, velocity, size, density, burning, falling, seed }],
    crashes: &[Crash { position, time, size, seed }],
}));
```

| Effect | How |
|--------|-----|
| Muzzle flash | 25 ms flash (a glow and a stretched jet along the barrel, radiance up to 300, so bloom and the exposure react) and 5 powder-smoke puffs thrown forward, drifting with the wind (7 s). Scaled by `calibre / 0.088`. A point light (900 s² at the start, decaying in 25 ms) lights hulls, sea and smoke at night. |
| Tracer | Only for `tracer` shells: a stretched streak (50 ms of flight, 2-40 m) with a bright head on the ballistic path through `origin` and `end` (constant horizontal speed, gravity bending it), red-orange, min. 2 px wide at any distance, and a thin 1 s smoke trail of puffs every 60 ms. Non-tracer shells draw nothing; the sim's `guns.shells` fired/impact ticks give `fired`/`impact`. |
| Splash | The library's shell splash (`water_column`, spray, mist, base surge) with strength `(size/0.1)^3.6` clamped to 8: about 15 m high for 8.8 cm, 3 m for 2 cm, 36 m at most for a bomb or depth charge (*guess*). Position on the sea surface. 12 s (shorter when small). |
| Flak burst | 7 black puffs expanding for 0.15 s to a radius `6 m·√(size/0.088)` (2-10 m), 14 s, drifting up and with the wind, a 20 ms orange flash and a light (4000, decaying). |
| Hit | A flash, 6 ballistic sparks (short streaks), 3 dark smoke puffs, 4 s, with a short light. |
| Falling store | A dark streak along the velocity (`length` × `diameter`), lit like a particle; `FallingStore::pose()` gives the model transform for a game that draws the real model instead (then leave the store out). |
| Propeller disc | 10 radial wedges (stretched, soft) making a translucent disc; the wedge width follows how face-on the disc is, so it thins to a line edge-on. |
| Smoking aircraft | Puffs every 0.1 s placed where the aircraft was (`falling`: free fall, so the trail curves), grey when only smoking, black when `burning` or falling; flames and a flickering light when burning. |
| Crash | Water column (about half the span high), a fireball and black smoke (library explosion at `(size/30)^3`), burning fuel on the water for 45 s (flames, a smoke column, a light, a brief blast light). 60 s. |
| Searchlight | `CombatFrame::beams` (`SearchBeam`: lamp, direction, reach; the sim sweeps it, `simulation.md` "Searchlights"): a cold blue-white glare at the lamp (min. 3 px), 24 stretched glows along the beam widening with a 1.5° half-angle and fading as 1 / (1 + d / 300 m), ending on the sea (or at the reach), and a point light where it falls. At most the 16 nearest (`MAX_BEAMS`). *Guesses* all. |

Additive API only: `EffectsFrame`, `ShipsFrame` and `FrameDesc` are unchanged. A frame with no
combat, an empty one, `set_combat(None)` or `EffectsSettings::OFF` is byte-identical to a
frame without it (`gpu_combat_empty_and_off_leave_frames_unchanged`). Caps (nearest to the
camera kept): 64 flashes, 128 shells, 128 bursts, 64 stores, 32 props, 16 trails, 8 crashes;
`particle_density` scales counts. Particles share the effects pass (16,384 in all). Light
list: flashes, flak, hits, burning aircraft and crash fires join the ship fires' point
lights, which stay limited to the 8 nearest the camera (`MAX_SHIP_LIGHTS`), so a flash only
lights the scene while it is among them.

Renderer changes behind it: a stretched billboard (`ParticleRaw::streak`, a half-length
vector; the quad runs along it, `size` is the width, end-on it stays a dot), a smooth
`Glow` sprite layer (5th) and `EffectSprite::Glow`. Data: the viewer's `--gunfire` resolves
`amun_Shell.trace/splash/explosion` (`Shells.sim`) and `wpn_Cannon.Fire.effect`
(`GUNS_SUB.sim`) to particle-library effects and their materials' textures (stock: the
tracer effect uses `cloud_blob_add` (additive blob), the shell splashes `cloud_w_small_spots`
and `twirl_soft_big`, the big shells `splash_vert`, bullets `parapluie`, the muzzle flash
`Fire_add` and `blured_spikey_star_add`, explosions `Fire_add`, `expl_hallo_add`,
`explosion` (512²)). Handed to the renderer: `Spray` from the shell splash and `Glow` from
the trace blob (`set_effect_sprite`, once at load). The flash's star and fire textures, the
explosion textures and the particle generators' own timings are not used yet; the values
above are stand-ins (marked *guess* in the code).

**Game hook** (per frame): `time` = sim time, `wind` from the weather. `GunFired` ->
`MuzzleFlash` (position of the muzzle, direction to the target, `calibre` from the gun's
data) for the next 7 s. Each of `state.guns.shells` still in flight (`fired` <= now <
`impact`) -> `ShellVisual` with `tracer = true` for light flak (every 3rd round) and false
for the deck gun. `ShellHit` -> `Burst::Hit` on a hull or aircraft; a miss on the sea ->
`Burst::Splash` at the sea surface (add the wave height) at the impact time; `ShellBurst {
air: true }` -> `Burst::Flak`. `StoreReleased`..`StoreHit` and `state.air.stores_in_air` ->
`FallingStore` (the store lands: a `Splash` with the store's diameter, or its explosion);
`AircraftDestroyed` -> a `SmokeTrail { burning, falling }` until `AircraftCrashed` -> `Crash`
at the sea position. Flying aircraft: `PropDisc` per engine from the model's propeller nodes.
Keep each burst, flash and crash until its life (`FLASH_LIFE`, `SPLASH_LIFE`, `FLAK_LIFE`,
`HIT_LIFE`, `CRASH_LIFE`) is over. Call `set_effect_sprite` for `Spray` and `Glow` once
with the data textures.

**Cost** (`stress_render_combat_cost`, RTX 4090, 1920x1080, release, MSAA 4x): 30 recent
flashes, 24 tracers, 12 splashes, 12 flak bursts, a stick of 4 bombs, 4 propeller discs, a
burning falling aircraft and a crash = 916 particles: frame + readback 2.19 -> 2.46 ms
(+0.27 ms), CPU record 21 -> 271 us.

**Viewer**: `--gunfire` (with `--ocean`, `--look-at=x,y,z` to aim the orbit, `--time` to scrub
the 30 s script in `gunfire.rs`: the deck gun every 4 s at a target 1.5 km off, light flak
at a patrol aircraft that is hit at 17 s, burns, falls and crashes, and a bomber's stick
at 5.6 s). Screenshots in `tools/local/gunfire/` (`flash.png` the deck gun firing,
`tracers.png`, `plane.png` flak bursts around a tracer, `splash_col.png` two shell splashes,
`crash.png` the fireball and splash of the crash). The viewer has no aircraft model: only the
effects are drawn at the aircraft.

**Data sprites** (`opensh_app::combat_sprites`): `load_sprites(&vfs, &mut cache)` finds the
data textures of the shells' and guns' linked effects (splash for the spray, trace for the
glow) as `Vec<DataSprite>`; `opensh_app::sinking::apply_sprites(&mut renderer, &sprites)`
hands them over once. The viewer and the game both use them.

**Not yet**: the flash and explosion textures, the data's smoke trace of heavy shells, a
shock ring on the sea for bombs, bullet splashes as short streaks, shadows of the smoke,
sinking aircraft wreckage, a muzzle flash lighting the gun's own model (only the point
light), tracer colours by nation, and more than 8 simultaneous lights.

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

## Exposure

Physically based auto-exposure (ADR 0009), as a camera or the eye does it: meter the
frame's luminance, expose it towards mid-grey, adapt over time (`opensh_render::exposure`,
`src/pass/exposure.rs`, `shaders/exposure.wgsl`). No CPU readback in the frame path: the
result stays in a 16-byte GPU buffer that the tonemap pass reads as a uniform.

- **Histogram** (compute, 16×16 threads, one pixel each): luminance (Rec. 709) of the
  resolved HDR image, before bloom, into 256 bins: bin 0 for everything below 2^−20 (black,
  NaN), bins 1–255 evenly over log2 luminance −20 … +16 (`HISTOGRAM_MIN_LOG2`,
  `HISTOGRAM_RANGE_LOG2`: a moonless night to above the capped sun disc on the renderer's
  scale, 0.14 EV per bin). Each workgroup counts into shared-memory atomics, then adds its
  non-zero bins to the global histogram. **Centre-weighted** metering: a pixel counts
  2 + round(2 × `center_weight` × (1 − r²)) (r = distance from the centre over the inscribed
  ellipse), so the centre counts up to 1 + `center_weight` times the edges; integer weights
  keep the sums exact and independent of thread order (`center_weight` ≤ 3 keeps a 16384²
  image below 2^32).
- **Reduce** (one workgroup): the bins go to shared memory, then one thread walks them in
  order: the weighted average of log2 luminance between the `low_percentile` and
  `high_percentile` pixel shares (`trimmed_mean_log2`; drops black sea and the sun disc).
  Target exposure in EV: `clamp(adaptation_strength × (log2 0.18 − metered) +
  compensation_ev, min_ev, max_ev)`. With `adaptation_strength` < 1 only part of a
  brightness change is made up, so dusk and night stay darker than day (as the eye sees
  them) instead of all scenes ending at the same grey.
- **Adaptation**: with `FrameDesc::delta_time` = Some(dt), `ev += (target − ev) × (1 −
  e^(−dt × speed))` in EV, `brighten_speed` (1/s) when the exposure rises (into the dark:
  slow, like the eye), `darken_speed` when it falls (into the light: fast). With `None`, at
  the first auto frame and after `reset_exposure` or a mode change, the exposure snaps to
  the target.
- **Determinism**: integer atomics and a fixed-order serial walk; the same frame gives the
  same exposure and byte-identical images run to run (`gpu_render_demo_deterministic`).
- **CPU copies** of the math in `exposure.rs` (`histogram_bin`, `bin_log2`, `pixel_weight`,
  `trimmed_mean_log2`, `target_ev`, `adapt`) are what the unit tests check and what the GPU
  tests compare the readback with; change them together with the shader.
- **Manual mode** (`ExposureSettings::MANUAL`) records no exposure passes; the tonemap uses
  `Lighting::exposure` alone, exactly as before auto-exposure
  (`gpu_render_exposure_manual_is_plain_multiplier`). In auto mode `Lighting::exposure` is an extra multiplier on top
  (the viewer's `--exposure`).
- **Fallback**: an adapter without compute shaders (`DownlevelFlags::COMPUTE_SHADERS`) runs
  manual with a logged warning when auto is requested.
- **Defaults** (`ExposureSettings::AUTO`): compensation +0.25 EV, EV range −4 … +8,
  percentiles 0.15 / 0.98, centre weight 2, adaptation strength 0.75, brighten 1/s,
  darken 3/s. Tuned on game screenshots over the real ocean (`documentation/game.md`, 50° N
  in June, 1280×720, headless, so snapped). The earlier defaults (−1 EV, strength 0.6,
  tuned over the dark stand-in sea) left noon views dim, because open water reflects little
  at a high sun and a sea-filled frame meters about 1–2 EV below mid-grey. Exposure in EV
  before → after; the meter reads the HDR image before exposure, so "before" follows from
  the same reading (metered log2 luminance in brackets):

  | View | Sun | Before | After |
  |------|-----|-------:|------:|
  | external, 160 m, 5 m/s | 58° | −0.30 (−3.64) | +1.13 |
  | bridge, abeam, 5 m/s | 58° | −0.71 (−2.95) | +0.61 |
  | periscope, 5 m/s | 58° | −0.89 (−2.65) | +0.38 |
  | external, 15 m/s | 58° | −0.62 (−3.11) | +0.73 |
  | bridge, into the sun | 6° | +0.25 (−4.56) | +1.82 |
  | bridge, into the afterglow | −6° | +5.05 (−12.56) | +7.82 |
  | external | −14° | +8.00 (−19.86) | +8.00 (limit) |

  Noon over the sea now reads as bright daylight with an unclipped hull; the shown
  brightness (metered + exposure) is −2.5 at noon, −2.7 at a 6° sun, −4.7 in the afterglow
  and −11.9 at night, so dusk and night stay darker than day. With the strength at 0.75 a
  scene 4 EV darker gets 3 EV more exposure (the GPU tests check the formula, not the
  numbers).
- **Not reported** in `FrameStats` (that would need a readback); `FrameStats::auto_exposure`
  only says the passes ran. `read_exposure()` reads the state (applied EV, metered log2
  luminance, target EV) for tests and tools.
- Cost: two dispatches (8 100 + 1 workgroups at 1920×1080) and a buffer clear; within
  measurement noise (≤ 0.25 ms) on the reference GPU (`stress_render_exposure_cost`).
- **Not yet**: physical units (EV100 from lux), a local (per-region) exposure or exposure
  fusion, metering that ignores the 2D overlay areas, a debug histogram view.

## Sky

A physically based clear-sky atmosphere (`opensh_render::sky`, `shaders/atmosphere.wgsl`,
`shaders/sky.wgsl`), after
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
  on the ground (`SkyDesc::ground_albedo`, a blue-grey sea stand-in where no ocean is drawn;
  with the ocean they are clamped to the horizon, see "Ocean").
  The sun disc (limb darkening) is added through the air. Its apparent radius is
  `SkyDesc::sun_angular_radius`, default 0.55° (`sky::DEFAULT_SUN_RADIUS_DEG`, about twice
  the real 0.27°, so it reads at game fields of view; our inference: the original also draws
  its sun larger than life, from a disc about 80 px across at 1920 px in the owner's
  screenshots of the original, 2026-12-11, `notes/observed/environment.md`, field of view
  not known); its radiance is the sun illuminance over the disc's solid angle, so the size
  does not change the light, and is capped at 30 000 (half-float range). The viewpoint altitude is the camera's y, clamped to 1 m–90 km.
- **One model, two copies**: `sky.rs` (CPU) and `atmosphere.wgsl` (GPU, shared by the sky
  and the ocean through `integrate_scattering`) share constants and
  formulas and must be changed together. The CPU copy gives `Lighting::daylight`: sun colour
  = sun illuminance × transmittance at sea level; `sky_color` = sky-dome irradiance / π
  (cosine-weighted integral of the sky radiance over 128 directions); `ground_color` = ground
  albedo × (sun + sky irradiance) / π. Objects and background therefore agree at any sun
  height, including twilight. ≈ 0.15 ms per call once the tables exist.
- **Units**: `SkyDesc::sun_illuminance` defaults to 3.4 (white), which gives a noon sun colour
  close to the v1 default. A clear sky is physically much darker than sunlit surfaces (the
  shaded side of a hull gets ≈ 5–20 % of the sunlit side); auto-exposure ("Exposure")
  brightens such views, `--exposure` in the viewer multiplies on top.
- **Not yet**: aerial perspective on geometry in clear weather (the weather's haze stands in),
  a sky-view table for a cheaper per-pixel cost on weak GPUs (the cheap path today is
  `Background::Color`). Clouds, fog, moon and stars: "Weather and night". The sun position
  from date, time and place comes from `opensh-core::astro` (the viewer's `--clock`; the
  game from the simulation, ADR 0009).

MSAA 4x is used when the adapter supports it for `Rgba16Float` and `Depth32Float`, else 1x
with a warning (`RendererOptions::msaa_samples`). Samplers: trilinear, 16× anisotropic.

## Weather and night

Fog, clouds, rain and snow, and the night sky (`opensh_render::weather`,
`shaders/weather.wgsl`, `shaders/precip.wgsl`, `pass/precip.rs`). Off by default: a frame
without `set_weather` and `set_night_sky` is unchanged.

### API and the game's per-frame call

```rust
// Once per frame, before render_*:
let sky = opensh_core::astro::sky_state(t, &observer, Refraction::Standard);
let lighting = Lighting::daylight(sky.sun.direction(), SkyDesc::default());
renderer.set_weather(Some(&Weather {
    time_s: sim_time_s,            // rain fall and cloud drift
    origin: camera_world_xz,       // f64 world position of the render origin (clouds stay put)
    ..Weather::from_mission(&MissionWeather { fog, clouds, precip, wind_heading_deg,
                                              wind_speed, sea_type, month })
}));
let lst = greenwich_mean_sidereal_time_deg(t) + observer.longitude_deg;
renderer.set_night_sky(Some(&NightSky::new(sky.moon.direction(), latitude_deg, lst)));
// Data cloud textures once after start-up (see below):
renderer.set_cloud_textures(Some(&broken), Some(&overcast))?;
```

- `Weather` (plain data, `Copy`): cloud cover 0..1, `CloudKind` (Broken, Overcast, Storm:
  optical depth 10 / 24 / 60, base 1500 / 700 / 450 m, map tile 7 / 12 / 12 km), cloud base,
  fog visibility (m, Koschmieder 3.912 / V) and fog scale height, `PrecipitationKind` (None,
  Rain, Snow) and intensity 0..1, surface wetness 0..1, wind vector (m/s, towards), time and
  origin. `Weather::preset(WeatherPreset)`: clear, partly, overcast, fog, rain, storm, snow.
  `Weather::effective_visibility_m()` is the sea-level visibility from fog, precipitation and
  spray together, computed by `opensh_core::visibility` (shared with the simulation); the
  game hands it to the simulation's visual sensors (`SensorEnvironment.visibility`,
  `opensh::sky::sensor_visibility`) so detection and picture agree.
- Changing weather: `Weather::cloud_mix` 0..1 blends the deck's optical depth and overcast
  look toward the next heavier `CloudKind` (`CloudKind::heavier`, `Weather::deck_of(deck)`,
  `cloud_optical_depth`, `overcast_blend`), so the deck thickens without a step; the cloud
  map tile stays the lighter kind's until the deck is fully overcast (one change of tile size,
  7 to 12 km, at that point). The game builds the frame's `Weather` from the simulation's
  `WeatherView` every snapshot (`opensh::sky::view_weather`: kind and mix, cloud base, fog
  height 400 to 200 m as the fog thickens from 20 to 5 km, wetness, wind) and blends the
  water looks of the two neighbouring weather types (`sky::weather_index`); the sea's
  spectrum is rebuilt in the simulation's small wind steps (`simulation.md` "Weather").
- `NightSky::new(moon_direction, latitude_deg, local_sidereal_time_deg)`: moon direction
  (engine frame) and the star field's rotation (`weather::celestial_rotation`: celestial
  north pole at the latitude's elevation over north, rotated by the LST). The moon's phase
  is not passed: the disc is shaded from the true sun and moon directions.
- `WeatherSettings` (`set_weather_settings`): clouds, precipitation density 0..1, rain
  ripples, stars; `WeatherSettings::LOW` turns the costly parts off (fog and light stay).
- `weather_lighting(&Lighting, Option<&Weather>, Option<&NightSky>) -> Lighting`: the
  lighting the renderer uses under the weather (dimmer, greyer sky and ground light under
  a deck, moonlight); for callers that need the same values on the CPU.
- `Renderer::set_cloud_textures(broken, overcast)`: the data's cloud textures
  (`data/Misc`, the two 1024² cloud layers, see `notes/content/missions-and-misc.md`);
  without them a procedural 256² map is used. The map packs R = broken-cloud density from
  the first texture's alpha, equalised so that cover c leaves the densest c share of the
  sky clouded; G = overcast detail (luminance, percentile-normalised); B = macro noise;
  A = R² (mips average every channel independently, `mipmap::generate_unweighted`, so a
  mip's `A − R²` is the density's variance inside its texel).

### Mission keys → `Weather` (`Weather::from_mission`)

| Key (`notes/formats/mis.md`) | Level names (menu strings) | Mapping | Confidence |
|---|---|---|---|
| `Fog` 0..3 | None, Light, Medium, Heavy | visibility 20 / 5 / 1.5 / 0.5 km; level 0 haze scale height 400 m, levels 1..3 sea fog 200 m | names Likely (order of strings); distances **guess** (20 km = the simulation's default visibility; history for thick fog) |
| `Clouds` 0..2 | Clear, Partial, Overcast | cover 0 / 0.5 / 1; 2 → overcast deck | Likely |
| `Precip` 0..2 | None, Medium, Heavy | intensity 0 / 0.5 / 1, rain; any rain raises cover to ≥ 0.85 (overcast deck; heavy → storm deck); rain visibility 12 → 1.5 km, wetness 0.5–1 | names Likely; physics of rain visibility; deck rule **guess** |
| `SeaType` 150 + month not June–Sept. | — | snow instead of rain (visibility 4 → 0.5 km) | **guess** (no snow string or texture in the data) |
| `WindHeading`, `WindSpeed` | — | wind towards the heading (as the game's sea); rain slant, cloud drift, spray haze above 11 m/s (full at 25 m/s, 2.5 km) | towards/from Unknown; spray **guess** |

`FogRand`, `CloudsRand`, `PrecipRand`, `WindRand` and `WeatherRndInterval` (weather changes
during the mission) belong to the simulation; the renderer only draws the current state.

### Shading

- **Fog** (all passes): three exponential height layers (fog/haze, precipitation up to the
  cloud base, wind spray, 25 m) with an analytic optical depth along the ray; in-scattered
  light = sky, ground and the light under the clouds (isotropic) plus a Henyey–Greenstein
  forward lobe around the sun, so fog takes the horizon's colour (observed in the owner's screenshots of the original (2026-12-11),
  `notes/observed/storm.md`). Applied to geometry, terrain, the ocean (whose reflected sky is
  already fogged), particles (premultiplied) and the sky (rays out to 200 km).
- **Clouds**: one 2.5D deck on a sphere shell at the cloud base, ray-intersected per pixel
  (sky) or per reflection (ocean: averaged over the reflected rays' cone, below). Optical depth from the map ×
  kind; opacity 1 − e^−τ, light under it two-stream diffuse transmittance 1 / (1 + 0.1125 τ)
  of the light on top (sun at the deck, sky, moon), greyed towards the overcast
  tint observed in the owner's storm screenshots of the original (2026-12-11, sRGB ≈ 80, 85, 97), plus a forward-scattered sun rim on thin
  edges. Far away the deck fades into the sky dimmed by its mean transmittance. Cloud
  shadows: the sun's (and moon's) ray to the deck base, e^−0.6τ, on objects, terrain, the
  sea's glint and body light, and particles. The lighting (`sky_color`, `ground_color`)
  and the mean direct sun are dimmed and greyed by cover × deck on the CPU.
- **Rain and snow**: GPU particles (no buffers; position from a hash of the instance
  index, wrapped in a 24 m (rain) or 16 m (snow) box around the camera, falling at
  5.5–9 m/s or 0.7–1.3 m/s plus the wind). Rain: camera-facing streaks the length of 55 ms of motion (the
  original's slanted streaks); snow: soft flakes with a little sway. At least 1.2 px wide
  with coverage alpha, occluded by the depth buffer, not under water. Up to 24 000 drops /
  16 000 flakes × intensity × `precipitation_density`. Rain on the sea: animated ring
  ripples in the normal and less glint; wet surfaces: darker diffuse, smoother (roughness
  towards 0.12).
- **Night**: the moon's light (art-directed: 10⁻³ of the sun's top-of-atmosphere value ×
  the phase law 10^(−0.4 (0.026|α| + 4·10⁻⁹ α⁴)), warm tint) lights objects, terrain and
  the sea (moon glint) and scatters in the same atmosphere model (8 steps); the disc has
  the real radiance (2.1·10⁻⁶ of the sun), Lommel–Seeliger shading from the true sun
  direction (so the phase is right), a few maria and earthshine. The moonless sky has an
  art-directed glow tuned to the night sky observed in the owner's screenshots of the original (2026-12-11) (`environment.md`; sRGB ≈ 4, 5, 7 at the exposure
  limit). Stars: a procedural catalogue in a celestial cube map (192 cells per face edge,
  3.2 % filled, about 7 000 stars, magnitudes from N(<m) ∝ 10^(m/2)), splatted as one-pixel
  Gaussians, rotated with latitude and sidereal time, dimmed by the air and hidden by
  clouds. Twilight needs nothing extra: the sky model handles the sun below the horizon.
- **Lightning**: not drawn. It was not seen in the original (no flash in the owner's storm
  screenshots, no texture or string in the data), so it is left out until observed.

### Values

| Constant | Value | Source |
|---|---|---|
| `FOG_LEVEL_VISIBILITY_M` | 20 / 5 / 1.5 / 0.5 km | guess (see table) |
| `RAIN_VISIBILITY_M`, `SNOW_VISIBILITY_M` (light → heavy) | 12 → 1.5 km, 4 → 0.5 km | physics (typical ranges) |
| `SPRAY_WIND`, `SPRAY_VISIBILITY_M` | 11 → 25 m/s, 2.5 km | guess |
| Cloud optical depths, bases | 10/24/60, 1500/700/450 m | physics (typical cumulus, stratus, nimbostratus) |
| `OVERCAST_TINT` | 0.88, 1.00, 1.32 (linear) | observed in the owner's storm screenshots of the original (2026-12-11) |
| `MOON_LIGHT_RATIO`, `NIGHT_SKY_RATIO`, `STAR_RATIO` | 10⁻³; (1.4, 1.75, 2.5)·10⁻⁵; 4·10⁻⁷ | art direction tuned on the owner's screenshots of the original below (2026-12-11) at the auto-exposure limit (`max_ev` 8) |
| `MOON_SUN_RATIO` | 2.1·10⁻⁶ | physics |

### Cost

`cargo test -p opensh-render --release --test stress_weather -- --ignored --nocapture`,
1920×1080 over the sea with MSAA 4×, frame + readback (the readback is ≈ 2 ms of it):
no weather 2.32 ms, night sky 2.31, clear 2.37, partly 2.37, overcast 2.33, fog 2.34,
rain 2.45, storm 2.43, snow 2.46, storm on `WeatherSettings::LOW` 2.31 ms — the weather
costs ≤ 0.15 ms on the development GPU. CPU: `weather_lighting` ≈ 0.16 ms (the renderer
caches the moon's sky irradiance per 0.25° of moon elevation, so per frame it is less).

### Viewer

`--weather clear|partly|overcast|fog|rain|storm|snow`, `--visibility M` (override),
`--clock HH:MM` (UTC; sun, moon and stars from `--date YYYYMMDD`, default 19410601, and
`--lat`/`--lon`, default 50 N 20 W), `--wind` (default from the preset). The existing
`--time` stays the sea clock in seconds (it also drives the rain and clouds), so the time
of day is `--clock`. The data's cloud textures are loaded with `--data`. The view azimuth
is −`--yaw`. Screenshots (`tools/local/weather/`, 1280×720, the 7C unit, ocean):

```
--weather clear --clock 12:00 --yaw 35 --pitch 8                       # noon.png
--weather clear --clock 05:10 --yaw 250 --pitch 8                      # dawn.png (civil twilight)
--weather partly --clock 20:50 --yaw 120 --pitch 8                     # dusk.png
--weather clear --date 19440606 --clock 03:30 --lat 45 --lon -10 --yaw 131 --pitch 4   # moon_low.png
--weather clear --date 19440622 --clock 02:00 --lat 45 --lon -10 --yaw 0 --pitch 3     # stars.png
--weather overcast|storm --clock 19:30 --yaw 35 --pitch 10 --time 10    # overcast.png, storm.png
--weather fog --clock 12:00 --yaw 35 --pitch 8                         # fog500.png
--weather rain --clock 12:00 --yaw 35 --pitch 8 --time 10              # rain.png
--weather snow --date 19420115 --clock 12:00 --lat 60 --yaw 35 --pitch 8 --time 10     # snow.png
```

Compared with the original's storm (owner's screenshots, 2026-12-11, `notes/observed/storm.md`): flat blue-grey overcast
(ours ≈ 85, 88, 98 at the top), slanted white streaks over the whole view, horizon lost in
grey haze, no glint, no lightning — matching. Not matching yet: the original's night sea is
brighter than its sky (sRGB ≈ 9, 17, 24 against 4, 5, 7, `environment.md`); ours is darker
than the sky.

### Not yet

Volumetric or layered clouds (one 2.5D deck; no cloud tops from above, no god rays),
temporal reprojection, snow cover on surfaces, lens droplets (the data has a droplet normal
map, unused), the cloud transition wipe texture (unused), lightning (not observed), the
sea's night colour (above), rain hitting decks (splashes).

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
# a coast: land, harbours and sea at a harbour or lat,lon (camera --distance metres away,
# from the most open water unless --bearing; --eye-height, --date YYYYMMDD for the season,
# --map writes a top-down check image of terrain, waterline, harbour pieces and camera):
cargo run --release -p opensh-viewer -- --data ../assets/stock --terrain --place Brest --screenshot ../tools/local/coast/brest.jpg --map ../tools/local/coast/brest_map.png
cargo run --release -p opensh-viewer -- --data ../assets/stock --terrain --at 60.39,5.32 --distance 12000 --eye-height 30 --screenshot ../tools/local/coast/fjord.jpg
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
`--no-sky` (flat background, same daylight), `--exposure` (multiplier on top of the
auto-exposure; the whole exposure with `--manual-exposure`), `--manual-exposure` (no
metering), `--exposure-comp <EV>` (auto-exposure compensation), `--bloom` (strength, 0 = off),
`--shadows N` (cascades, 0 = off), `--shadow-resolution`, `--shadow-distance`. Keys: `[`/`]`
turn the sun by 15°, `-`/`=` lower/raise it by 5°, `B` sky or flat background, `H` shadows
on/off, `G` glare (bloom) on/off, `X` auto/manual exposure, `;`/`'` exposure compensation
-/+0.5 EV; the current state shows in the overlay. The window passes the real frame time
(capped at 0.1 s) as `delta_time` and keeps redrawing for 4 s after any camera, sun, exposure
or model change so the auto-exposure can adapt; a model swap calls `reset_exposure`. The
headless screenshot logs `read_exposure` after its second frame.

**At sea** (viewer `seascape.rs`, `hull.rs`): the model can be shown on the ocean with its
wake, funnel smoke, a fire and torpedo hits. Flags: `--ocean` (the sea; it replaces the
demo's ground plane), `--wind <m/s>` (default 5; waves, whitecaps, smoke drift),
`--wind-heading <deg>` (direction the wind blows towards, default 60), `--sea-seed` (default
1), `--wake` (under way: the model moves at `--speed <kn>`, default 10, and leaves a wake;
with a unit, the viewer reads the unit's wake strip from its `.val` (`wake_data.rs`, logged)
and hands the first foam frame it names to `set_wake_foam_texture`; `--procedural-foam`
keeps the procedural pattern),
`--smoke`, `--fire`, `--hit <s>` (a torpedo hit at that clock time on the hull side facing
the camera; repeatable), `--time <s>` (the sea and effects clock: the moment a screenshot
shows, the window's start). Keys: `O` sea, `1`/`2` wind −/+1 m/s, `K` under way, `3`/`4`
speed −/+1 kn, `L` smoke, `V` fire, `Y` torpedo hit now, `T` pause the clock; the state
shows in the status bar. Without these flags and keys nothing changes (the default demo
and unit screenshots are byte-identical to before).
- *Frame*: the model stays at the origin heading north (−Z, the bow direction of the
  models); the ocean's world origin moves under it at the ship's speed, so waves and the
  world-anchored wake foam pass along the hull. Smoke gets zero source velocity and the
  relative wind `w − v`, which gives exactly the world-frame plume seen from the ship;
  hit effects drift aft at the ship's speed.
- *Waterline*: ship models are built with the waterline at y = 0 (`notes/formats/dat.md`;
  a merchant's wake node sits at y = 0 too). The hull rides the waves cosmetically: heave =
  mean wave height over the waterplane (9 × 3 samples), pitch and roll = least-squares
  slopes along and across it (roll halved). No hydrodynamics.
- *Anchors*: funnels by node name — mount points `…dummy_funnel…`, else nodes whose last
  `_` word is `Cos`, `Cosh` or `cos` + digits (found by listing stock ship nodes); none
  found: above the hull centre. `opensh_assets::Model::funnels()` now gives the exact
  funnels from the unit's `obj_Funnel` controllers (node, outlet at the top of the funnel's
  geometry, smoke effect name); the viewer still uses the name rule. The fire burns a quarter length forward of the centre
  at the deck height found by a vertical ray cast through the model's triangles. A hit is a
  `WaterColumn` on the wave surface beside the hull (0.15 L aft of the centre) plus an
  `Explosion` 5 m above it.
- *Grids*: headless evaluates synchronously at `--time` (stills are reproducible to the
  byte); the window uses the shared `opensh_app::sea::SeaWorker` thread, started when the
  sea is first shown, and keeps redrawing while anything at sea is shown and the clock runs.
- *Cost* (RTX 4090, 1280×720, a 150 m merchant): wave grids 16–23 ms synchronous per still
  (worker thread in the window), `set_ocean` ≈ 2 ms per frame, ship motion and effects
  input < 0.1 ms; 300 window frames with sea, wake, smoke, fire and a hit ran in under
  3 s including start-up.
- *Known*: at winds of 2 m/s and less the ocean shows large foam blotches over much of the
  surface (renderer whitecap threshold; 3 m/s and above look right).

## 2D interface

The game's menus, HUD and station screens (`documentation/ui.md`) are drawn by the GPU at
screen resolution into their own layer and composited by the tonemap pass after the tone
curve: the interface is neither lit nor exposed, and sits under the debug overlay.

- **Input** (`ui2d.rs`, renderer-neutral): `Renderer::add_ui_texture(&[MipLevel])` uploads
  an RGBA8 sRGB texture with the caller's mip chain (`mipmap::generate` rules) and returns a
  `UiTextureHandle`; `Renderer::set_ui(Some(&UiFrame { width, height, commands }))` takes
  `UiCommand::{Image, Rotated, Fill, ExtendEdges}` in screen pixels (sRGB straight-alpha colours);
  `None` stops compositing. `Renderer::set_ui_top(width, height, &commands)` sets
  commands drawn after every following frame's own (and alone, on a layer of that size,
  while no interface is set; empty removes them): the pass keeps the last `UiFrame`'s
  commands so either can change alone (the game's performance overlay).
  `opensh_ui::gpu::GpuUi` converts a `DrawList` and uploads the
  `TextureStore` on demand. `ui2d::blank_frame()` is a black, empty 3D frame for 2D-only
  screens and headless UI renders.
- **Layer** (`pass/ui2d.rs`, `shaders/ui2d.wgsl`): `Rgba16Float`, linear, premultiplied,
  sized by the `UiFrame`, top-left aligned. It is redrawn only by the first frame after
  `set_ui` and reused until the next call (`FrameStats::ui_draw_calls` is 0 for reused
  frames).
- **Quads**: one instanced triangle-strip pipeline (96-byte instances: clipped area,
  destination, signed source rectangle, linear tint or premultiplied fill colour, turn
  (cos, sin, pivot), mode 0 image / 1 fill / 2 turned image);
  consecutive commands with the same texture are one draw, fills join any draw; one bind
  group per texture (no atlas: crops of sprite sheets are clamped in the shader, so sheets
  are used as they are). Blend `One, OneMinusSrcAlpha` on colour and alpha.
- **Sampling** mirrors the CPU reference `opensh_ui::raster` exactly: texels are read with
  `textureLoad` (never hardware-filtered, which would filter straight alpha), premultiplied
  in linear light and clamped to the source window at every mip level, so neighbouring
  sprite cells never bleed. Footprint ≤ 1 texel per pixel: Catmull-Rom bicubic on level 0
  (16 fetches, clamped to the premultiplied range); larger: trilinear between the two
  levels around `log2(footprint)` (8 fetches). Edges get the pixel's exact area coverage of
  the clipped destination, so fractional positions are anti-aliased.
- **Turned quads** (`UiCommand::Rotated`: HUD needles, bearing rings, knobs): drawn from
  the item's own texture, no rotated copy. The strip covers the turned destination's
  bounds (`ui2d::rotated_bounds`) cut by the screen and the clip; each pixel centre is
  turned back about the pivot (`ui2d::rotate_point`) into the quad's own frame and sampled
  there with the rules above (the footprint is the unturned `src`/`dst` scale). Edge
  coverage is that of a pixel-sized box in the quad's frame (exact at 0° and 90°), times
  the clip's area coverage. The CPU raster does the same per pixel.
- **Side areas** (`ExtendEdges`, ADR 0008): ends the layer pass; a band pass averages the
  6-px edge bands of the content into a `max(w, h)`×4 `Rgba32Float` texture (one row per
  side), a blur pass box-blurs each row (radius `max(w, h) / 12`), a sides pass writes the
  opaque, darkened (45 % → 10 %) continuation outside the content (full-screen triangle,
  content discarded, no blending); then quads continue in a new pass. Same rule as
  `raster::extend_edges`. Difference: the CPU raster averages over its opaque background,
  the GPU layer over transparency (only visible if a backdrop's edge is translucent).
- **Cost** (RTX 4090, Vulkan, 1920×1080): see `documentation/ui.md`, "GPU backend".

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

## GPU memory

The device asks wgpu for `MemoryHints::MemoryUsage` (smaller allocator blocks: 8–64 MB on the
device, 4–32 MB in host memory, instead of 128–256 / 64–128 MB), which cut the game's reserved
GPU memory from 738 to 495 MB on an OAE patrol at no measurable frame cost.
`Renderer::gpu_memory` returns wgpu's allocated and reserved bytes and `gpu_allocations` the
allocations by resource label (both `None` where the backend has no report);
`documentation/architecture.md` "Memory" has the budget.

## GPU timing

`gpu_timer.rs`: GPU time per pass of the main frame (the game's performance overlay,
`game.md`). The device requests `TIMESTAMP_QUERY` and `TIMESTAMP_QUERY_INSIDE_ENCODERS`
when the adapter has both (else neither, and `Renderer::set_gpu_timing(true)` returns
`false`; the overlay then says so). Off by default: no query is written. On,
`encode_frame` writes a timestamp before the shadow pass and after each pass of the frame
graph (`GPU_PASSES`: shadow, forward with terrain, ocean and sky, effects, precip,
exposure, bloom, ui, tonemap), resolves the 9 stamps into one of 3 readback buffers and
maps it after the submission; a later frame reads it after a non-blocking poll
(`Renderer::gpu_times`, a frame or two old). A frame with no free buffer is not timed;
secondary views are not timed. `FrameStats::acquire_micros` (waiting for the swap-chain
image) and `present_micros` (submit and present) complete `cpu_micros` for window frames.

## Tests

- GPU `tests/it/gpu_secondary.rs` (`gpu_secondary_*`): the view draws a non-empty, opaque
  picture of its own camera, leaves the main frame byte for byte as without it and keeps
  its stats separate, keeps targets and handle for the same size, is deterministic, shows
  through the interface (within 2 levels per channel, following the picture each frame),
  draws a given world while the main frame is empty, rejects bad sizes;
  `tests/it/stress_secondary.rs` (`stress_secondary_cost`).
- GPU `gpu_upload`: a harbour-sized scene uploads in several steps, each under 4 ms; a zero budget still progresses; cancel frees partial uploads; result equals the one-shot upload.
- Unit tests (CPU): camera (reverse-Z, orientation, framing at 4:3 / 16:9 / 21:9), bounds,
  mesh/texture/scene validation, mipmaps, primitives' winding, batching, handles, GPU struct
  sizes.
- Unit tests for the sky (sun colour by height, blue sky brighter towards the sun, table
  vs raymarched transmittance, table parameterisation round trip, multiple scattering,
  daylight consistency, half floats) and the shadow fit (splits, sphere contains the slice,
  coverage of receivers and casters, stable size under camera rotation, off/empty).
- `tests/it/gpu_terrain.rs` (`gpu_terrain_*`): a hill tile 6,000 km from the world origin is
  drawn and lit, renders the same with another frame origin (f64 offsets), and disappears
  when removed.
- `tests/it/gpu_render.rs` (`gpu_render_*`): masked-quad pixels (cut-out shows background, lit
  half red, back face culled), demo determinism, stale handles and bad sizes, the no-adapter
  error, a box's shadow darkens the ground under it and nothing else, shadow determinism,
  the sky background (blue, a vertical gradient), bloom brightens the sky around the sun
  (and off means no passes; deterministic), auto-exposure (a scene with every light 4 EV
  lower meters 4 EV darker and gets `adaptation_strength` × 4 EV more exposure, matching the
  CPU formula; manual is exactly auto pinned at 0 EV; adaptation steps follow `adapt`, and
  darkening is faster; reset snaps). The masked-quad and shadow tests run in manual
  exposure (and the masked quad with bloom off), as they compare exact pixels across
  renders. All skip cleanly without an adapter.
- 2D interface: unit tests for the command packing (batching by texture, fills joining,
  skipped dead/degenerate quads, clipping, side-extension parameters, struct sizes);
  `opensh-ui` tests `gpu_ui_matches_cpu_raster` (synthetic sheet: magnified, minified,
  mirrored, clipped, translucent and soft-edged quads, an anti-aliased fill and side
  extension against the CPU raster; layer reuse) and `real_ui_gpu_matches_cpu` (real pages,
  see `documentation/ui.md`).
- Unit tests for the exposure math (bins, trimmed mean, centre weights, target EV,
  adaptation, sanitising settings).
- `tests/it/stress_render.rs` (`#[ignore]`): `stress_render_exposure_cost`, manual vs auto
  frame time at 1920×1080; `stress_render_ocean_cost`, frame time without and with the sea
  per grid quality and the `set_ocean` cost.
- Effects: unit tests (input sanitising, heading convention, hashes, sprites fade at the
  rim and the foam tiles, wake widening/decay/depth fade, strip times through the data's, speed from the trail history (lag after a speed change), hull wash rising with speed, straight and history trails,
  camera-relative packing and budgets, particle determinism and back-to-front order, a
  water column rising and ending, smoke trailing downwind, self-shadow, emission slots);
  GPU tests `tests/it/gpu_effects.rs` (`gpu_effects_*`): effects off / empty / cleared give the
  old frame byte for byte, no hidden state between frames (also on a fresh renderer), wake
  foam brightens the sea behind a hull and a young fireball saturates, the foam texture is
  replaceable and bad input rejected; `stress_render_effects_cost`.
- Ocean: unit tests (input validation, mip downsampling, unresolved variance table, patch
  offsets exact one world wrap away, grid winding and extent, foam threshold quantile,
  Cox–Munk); GPU tests `gpu_render_ocean_*`: the sea renders (noon sky brighter than the sea,
  sea not black and blue-ish, horizon at mid-height for a level camera), determinism (two
  renders and a re-upload byte-identical), ocean off gives the previous frame byte for byte,
  bad input is rejected and a camera under the surface renders.
- Weather and night: unit tests in `weather.rs` (mission mapping incl. snow and wind
  direction, visibility levels, presets, celestial rotation (pole at the latitude, LST
  turns it), moon phase law, no weather leaves the lighting unchanged, overcast darker and
  greyer, moonlight, cloud map equalisation, particle counts); GPU tests
  `tests/it/gpu_weather.rs` (`gpu_weather_*`): 500 m fog hides a block 2 km away, overcast
  greys the zenith and the storm draws its particles, a moonlit night is dark with a bright
  moon disc, stars are sparse points in clear weather; `tests/it/stress_weather.rs`
  (`stress_weather_cost`, see "Weather and night"); viewer: `--clock` parsing.

## Path to ADR 0009

The structure is meant to grow, not be replaced:

- **Passes**: the frame is shadow cascades → forward (with sky) → resolve → effects → exposure
  (histogram compute) → bloom → tonemap. Next passes slot in between: depth pre-pass before
  forward; aerial perspective on geometry; colour grading inside
  tonemapping; TAA/upscaling replacing MSAA resolve. A small frame-graph (named transient
  targets, per-pass bind-group layouts) should replace the hand-written `encode_frame` with
  the next pass (there are seven now: shadows, forward with ocean and sky, effects,
  exposure, bloom, tonemap).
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
