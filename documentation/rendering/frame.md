# Rendering: conventions, scene API, frame and passes, secondary view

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
    alpha is a gloss mask (`notes/formats/dat/README.md`, texture flag bit 15), so ship paint is no longer
    weighted by its gloss: before glossy light patches outweighed dull dark
    ones and distant camouflage came out 10–20 % lighter. `Renderer::add_texture` keeps
    coverage; `add_texture_as` takes the choice.
- `MaterialDesc<T> { base_color_factor, base_color_texture, light_map, alpha_mode, roughness,
  metallic, double_sided }`; texture references are `TextureRef<T> { texture, address:
  Repeat | ClampToEdge }`, where `T` is a scene-local index (`usize`) or a `TextureHandle`.
- `AlphaMode::Opaque | Mask { cutoff } | Blend`.
- `Lighting { direction_to_sun, sun_color, sky_color, ground_color, background, ambient_fill,
  object_sun, exposure }` (the last three art direction: `lighting.md`, "Fill light");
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
| `SceneUpload::prepare(SceneDesc)` (worker, no GPU) → `step_scene_upload(&mut up, budget)` → `(Option<UploadedScene>, UploadStep)`; `cancel_scene_upload` | Budgeted upload: `prepare` does the CPU work (validation, mip chains, vertex interleave); each render-thread step creates whole resources (texture, mesh, material) until the time budget is spent (at least one), and returns the scene (instances) only when complete. `upload_scene` stays as the one-shot path. Measured on a harbour-sized synthetic scene (4000 instances, 300 meshes, 120 textures at 256/512, 200 materials; optimized dev profile): one-shot `upload_scene` 437 ms, of which about 93 % is CPU mip generation (452 ms in `prepare` on a worker); the GPU copies are 31 ms in total, done in 14 steps of at most 2.8 ms at a 2 ms budget. A step's worst case is a new GPU memory block: the first allocation costs about 0.1 ms per MB, so with 32–64 MB blocks (`MemoryHints::MemoryUsage`) steps stalled 3–6 ms (stress test worst step median 5.4 ms over 12 runs, none under 4 ms); with 8–16 MB blocks (`context.rs`) 2.0–3.4 ms, mean step 1.7–2.0 ms at a 1.5 ms budget (release). Submitting each step's copies at once made it worse (the submit took the stall). |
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
| `set_graphics(GraphicsSettings)`, `set_msaa_samples(n)` → count | Display quality at run time (`graphics.md`); the MSAA count remakes the multisampled pipelines and targets at once. |
| `set_view_origin(DVec3)`, `reset_temporal()` | The render origin's world position (for the motion vectors across origin moves) and a cut: the temporal histories start again (`temporal.md`). |
| `set_cull_settings(CullSettings)` / `cull_settings()` | Instance culling ("Culling"): frustum on/off, the small-part size threshold in pixels; `CullSettings::OFF` draws everything. |
| `last_frame_stats()` | Draw calls, instances, triangles (ocean triangles separately too), instances culled from the view, shadow cascades, shadow draw calls and caster instances, bloom levels, whether auto-exposure ran, CPU record time. |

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
`ocean` and `terrain` (recorded inside the forward pass), `effects`, `exposure`, `bloom`, `ui2d`, `tonemap`, `compose`) that owns its bind-group layouts and pipelines and records itself from a
`PassContext` (the frame targets, draw batches, mesh and material slots, instance buffer and
frame bind group). The size-dependent transient targets live in `FrameTargets`
(`targets.rs`). `Renderer::encode_frame` (`renderer/frame.rs`) first prepares the frame on
the CPU in named steps (`renderer/prepare.rs`: resolve items and build batches, sea effects,
particles, frame uniforms, exposure and tonemap uniforms, instance upload), then calls the
passes as an explicit ordered list (the "frame graph"). wgpu inserts the resource barriers
between passes, so there is no dynamic graph and no target aliasing yet; a new pass is added
to that list and to this section.

The renderer's code is split by concern under `src/renderer/`: `mod.rs` (types, the
`Renderer` struct, `new`), `settings.rs` (quality settings and looks), `inputs.rs` (the
per-frame `set_*` inputs), `resources.rs` (meshes, textures, materials, scene upload),
`layers.rs` (overlay and interface layer), `graphics.rs` (display quality, the compose pass's
setup), `frame.rs` and `prepare.rs` (recording a frame),
`output.rs` (offscreen readback, window surfaces), `secondary.rs` (secondary view).

Per-frame memory: the `set_*` inputs (`set_effects`, `set_ships`, `set_combat`,
`set_screws`, `set_launches`, `set_hull_water`) copy the caller's borrowed frame into the
renderer's own copy of the previous frame, reusing its lists (`refill.rs`; nested lists such
as wake trails and ship fires keep theirs too). The frame's working lists (draw items, draw
order, instance transforms, batches, instance data, interior lamps, the hull map's layout
and the CPU's queries of it, the frame's ready-made particle groups, the bow wash's lists
and the particle builder's lists) live in `FrameScratch` and are cleared, not reallocated,
each frame. The shadow cascades (at most four) and the derived effects of ships, screws and
combat are still built per frame.

The CPU's effects work in the sea effects and particles steps (the hull map, the bow wash
and draining decks, the particles' generation, self-shadow, sort and upload) was most of
the frame's encode stage; in the game (stock convoy mission from the bridge, about 3,250
particles, release) it is about 0.6 ms a frame (`effects/quality-cost.md`, "Cost"; 3.1–4.2 ms before the
hull map moved to the GPU and the wash and particles were reworked). The rest of the
encode stage is recording the passes (0.3–1.5 ms there) and the submit (about 0.8 ms).

```
build_batches (CPU) ─► shadow cascades ─► forward pass ──(MSAA resolve)──► effects ─► precipitation ─► exposure ─► bloom chain ─► tonemap pass ─► output
fit_cascades (CPU)     Depth32F array      opaque, mask, terrain, ocean, sky, blend particles  rain/snow       histogram,  down ×N,      bloom mix,     sRGB RGBA8 (offscreen
effects (CPU)          (1 layer each)      Rgba16Float ×4 + Depth32F ×4      (reads     (reads depth)   reduce      up ×N−1       exposure, ACES + readback) or swapchain
weather (CPU)                                                                depth)                     (compute)   Rgba16Float
set_ui (CPU) ─► ui2d layer (redrawn only when set_ui changed it; Rgba16Float, premultiplied) ──────────► composited by the tonemap pass
```

With a secondary view ("Secondary view") the same sequence first runs for its camera into
its own targets (no shadows, exposure, bloom or ui2d) in a command buffer submitted before
this one; the ui2d layer then samples its picture.

**Command buffers.** wgpu encodes a command encoder's recorded passes at its `finish`
(`frame-survey.md`, bottleneck 1). A window frame records its shadow cascades and its
reflection pass, which read nothing the frame's other passes write, into an encoder of its
own; `finish_parallel` (`renderer/output.rs`) finishes it on a worker of the shared pool
(`opensh_core::parallel`) while the render thread finishes the main encoder, and both go to
one submission, that one first. Headless frames and secondary views keep one encoder.

**Mesh buffers.** Every uploaded mesh lives in shared vertex and index buffers (`mesh_pool.rs`:
slabs of 64 MiB of vertices and 32 MiB of indices, sub-allocated first-fit, a larger mesh
in a buffer of its own; vertex ranges aligned to the vertex size and, where the morph pass
writes vertices, the storage offset alignment). The forward, reflection and shadow passes
draw with `first_index`/`base_vertex` and set the vertex and index buffers only when the
slab changes (`BoundMesh`): most draws are one command. The motion vectors' pass binds each
mesh's own ranges (it reads the morph's previous positions by `vertex_index`). Meshes are
uploaded straight through the queue (not the upload ring, which would keep chunks as large
as the scene's meshes); a freed range is reused only after the next submission.

**Render bundles.** The main view's opaque and masked draws (`pass/forward.rs`,
`DrawBundle`) are kept from frame to frame: when a frame's list (pipeline, material and its
bind group, mesh and instance range of every batch, with the frame's bind group, the
instance buffer and the sample count) equals the last frame's, the draws are recorded once
into a `wgpu::RenderBundle` and replayed by `execute_bundles` while the list stays the same;
any change draws command by command again and records a new bundle the frame after. The
instance transforms are not part of the list (the bundle reads the instance buffer,
rewritten every frame), so a room tilting with the hull, crew posed into their meshes,
lamps (frame uniforms) and moving ships keep it; a switched material, a draw culled in or
out or a regrown instance buffer record it anew. Terrain, sea, sky and blended draws are
recorded as before. `FrameStats::bundled_draw_calls` counts the replayed draws.

**Shared geometry.** The data stores repeated pieces as meshes of their own with equal
vertices: a room's hanging food, cans and valve wheels, a hull's fittings, and the same
equipment mounted on many classes. The rooms' and the units' importer
(`SceneImporter::sharing_geometry`, `import.rs`) converts equal meshes once by content, so
the batching draws them as one instanced draw (the GWX command room: 441 → 275 draws, OAE
331 → 224; the convoy at night from the bridge at 1080p: stock 257 → 246, OAE 259 → 213,
GWX 330 → 271), and marks them shared (`SceneDesc::shared_meshes`): the renderer uploads a
mesh once for every scene bringing it, keyed by a hash of its interleaved vertices and
indices (`resources::MeshShares`, freed with its last scene; as the textures are). Meshes
something writes after the upload stay a scene's own: the meshes the morph pass blends
into (a unit's `Model::morphs`, `SceneImporter::keep_own`: flags, sails, deck crew, tower
gun crews; a class's units still share them and wave in step) and the posed crew bodies
and faces (`add_mesh_unshared`). `write_mesh` and `bind_morph` refuse a shared mesh.
`Renderer::mesh_memory` gives the distinct meshes and their bytes, `material_count` the
materials (`bench-meshes`).

**Shared materials.** `Renderer::add_material` (every scene upload) returns, with one more
reference, the material still held that is equal by content (`resources::MaterialKey`: the
uniform block bit for bit, the texture handles — one per image — with address modes, and
double-sidedness; not the label); the last `remove_material` frees it (`resources::Shares`,
as the shared meshes). Animated materials (textures, running caustics) rewrite their
uniforms and are always their own. Switched state materials keep working: parts switch
variants by handle, and a variant differs in emissive or tile offset; no per-instance tint
lives in a material. After the load: stock 477 → 255 materials, OAE 673 → 374, GWX
676 → 422 (one bind group each); equal meshes with equal materials join one draw, but
classes mostly paint equal fittings with their own textures, so draws fall a little
(`frame-survey.md`, "A (5)").

The sea's grids of the frame's time are blended by a compute pass recorded before the
shadow pass, in frames that draw the sea and only when the blend changed (`ocean.md`,
"Upload"). The hull map (`hulls-in-water.md`, "On the GPU") is built by a compute pass
recorded in the sea effects step, before the passes, in frames with hulls in the water
near the camera.

**Hidden world** (`Renderer::set_world_hidden`, set by the game every frame): while an
opaque full-screen page hides the main view (the navigation and attack maps: their chart or
paper is an opaque image the size of the screen under the original's page,
`MapState::covers_view`), the main frame skips every 3D step: no draw lists, culling,
shadows, sea, effects, particles or exposure metering (the adapted exposure is kept). It
clears the HDR image to black and runs the ui2d layer, the tonemap (which lays the layer
and overlay over it) and the compose pass, so the picture is the same. The game keeps the
simulation, sound, world and sea state going; secondary views draw as usual. Pages that
leave part of the view open are drawn over the 3D frame as before: the crew screen (the
stations column is see-through), the recognition manual (a panel over the optics), the
original's 2D pages with their own art (orders, log, radio messages, the bound crew page:
their art's cover at wide aspects is not verified). On the navigation map at 1920×1080 the
encode stage falls from ≈ 3.6 ms to 0.01 ms and the draws from 310 (192 shadow) to none.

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
   material and mesh, and culled ("Culling"): only those in view are sorted into the view's
   draws, and each shadow cascade gets its own caster draws. Opaque, then masked draws sorted by (pipeline, material, mesh), runs of
   equal keys become one instanced draw; blended draws are sorted back to front by origin
   distance and drawn one by one. Per-instance model and normal matrices go to one instance
   vertex buffer (grown to the next power of two): the view's instances, then each
   cascade's. The world bounds of all opaque and masked instances, culled or not (mesh bounds
   kept at upload), are the shadow casters' extent, so the cascades fit as without culling.
2. **Shadow cascades** (`shadow.rs`, `shaders/shadow.wgsl`): see "Shadows". One depth-only
   pass per cascade reuses the batches and the instance buffer; skipped entirely when
   shadows are off, the sun is below the horizon (`sun_color` zero) or nothing casts.
2b. **Reflection** (`pass/reflection.rs`, `shaders/forward.wgsl` and `terrain.wgsl` with
   `REFLECTION`): with reflections on and the camera above the sea, the view mirrored at sea
   level into a picture the ocean reads (its group 2); see `reflections.md`.
3. **Forward pass** (`shaders/forward.wgsl`): 6 pipeline variants (opaque/mask/blend ×
   culled/double-sided) selected by WGSL override constants. Bind group 0 = frame,
   1 = material (uniform, base texture + sampler, light map + sampler; a material without a
   texture binds a 1×1 white texture, so its base colour factor alone counts).
   - **Missing textures** (`opensh_assets::model`, `MISSING_TEXTURE_GREY`): a model material
     whose named texture, paint-scheme slot or equipment slot (`notes/formats/dat/README.md`) does not resolve
     gets a neutral mid-grey base colour (sRGB 128) and a warning naming the file, never the
     stored diffuse (a slot's grey code near white). Survey `real_units_materials_resolve`:
     stock 0 misses in 356 used unit materials, OAE 1 in 1900, GWX 7 in 2448 (files absent
     from the mod data: the test fails on a miss whose file is in the set); no unit material
     is emissive or blank white in any set. Each unit's hull (the material over most of its
     triangles) is textured, and no alpha-tested hull is cut out over half its texels, except
     OAE 1 and GWX 3 hulls whose faces index past a multi-material node's list (unknown
     slot, `notes/formats/dat/unit-assembly.md`, "Face material indices out of range"; drawn in the neutral grey). Shading: Lambert diffuse + GGX specular (height-correlated Smith,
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
3b. **Motion vectors** (`shaders/velocity.wgsl`, `pass/velocity.rs`; `temporal.md`): only
   with TAA, upscaling or motion blur, from the depth buffer (kept then): the camera's
   motion, the sea's waves, the moved or morphed instances, and the temporal mask.
4. **Effects** (`shaders/effects.wgsl`): billboard particles over the resolved HDR image,
   soft against the forward pass's depth (kept only when particles, precipitation, the
   sun halo or motion vectors are drawn); see "Effects". Under TAA they also write their coverage
   into the temporal mask (`temporal.md`). Skipped when there are no particles.
4b. **Precipitation** (`shaders/precip.wgsl`, `pass/precip.rs`): rain streaks or snow flakes
   around the camera, generated on the GPU from the instance index; see "Weather and
   night". Skipped without precipitation.
4c. **Sun glare** (`shaders/glare.wgsl`, `pass/glare.rs`): the data's sun halo, added round
   the sun and hidden by the share of the sun's disc the scene depth covers; see `sky.md`,
   "Sky from the data". Skipped without the data's halo or with the sun 1° down. Timed
   with the precipitation (`gpu_timer`).
5. **Exposure** (`shaders/exposure.wgsl`, compute): see "Exposure". Skipped in manual mode.
6. **Bloom** (`shaders/bloom.wgsl`): see "Bloom".
7. **2D interface** (`shaders/ui2d.wgsl`): redraws the interface layer when `set_ui` changed
   it; see "2D interface". Skipped otherwise.
8. **Tonemap pass** (`shaders/tonemap.wgsl`): bloom mixed in, exposure (`Lighting::exposure`
   × the auto-exposure state in auto mode), ACES filmic fit
   (S. Hill: input/output matrices + RRT/ODT rational fit, without the fit's constant term, which cut every input below about 0.0035 to black: night hulls and the twilight sky vanished), written to an sRGB target. One pipeline per output format,
   created on first use. After the tone curve it composites the 2D interface layer
   (premultiplied "over", see "2D interface"), then the debug overlay.
9. **Temporal pass** (`temporal.md`): only with TAA or upscaling. Blends the tonemapped
   source with the reprojected history at the output size. Its motion vectors (from the
   depth buffer for the camera, the sea's waves, the moved or morphed instances) and the
   temporal mask (shadow changes, the particles' coverage) are drawn right after the
   forward pass, before the effects, with TAA, upscaling or motion blur.
10. **Compose** (`shaders/compose.wgsl`): only when the display settings need it (FXAA, TAA,
   upscaling, motion blur, a render scale or gamma other than 1; `graphics.md`). Then the 3D
   passes run at the render scale, the tonemap writes a display-encoded `Rgba8Unorm` source
   (`Rgba16Float` with HDR output) without the interface and overlay, and this pass filters
   it (or takes the temporal pass's output) to the output size, blurs along the motion and
   composites those two at full resolution.

## Culling

Every drawn instance is culled on the CPU before sorting and encoding (`src/cull.rs`,
`renderer/prepare.rs` `prepare_draws`, `prepare_shadow_draws`), so a culled instance costs
no sort slot, instance upload or draw. Culling is pure rendering: it decides what is drawn,
never what exists or what the simulation sees (`instructions/code-conventions.md`, "Camera
state never feeds world state"). Settings: `CullSettings` (`Renderer::set_cull_settings`).

- **Bounds.** Each instance's world box is its mesh's bounds (kept at upload, renewed by
  `write_mesh`, so the CPU-posed crew figures' boxes follow their pose) through its
  transform. No vertex shader moves vertices, so the boxes are exact, not padded.
- **View frustum** (`CullSettings::frustum`, default on): a box wholly outside one of the
  six planes of the view's clip volume (taken from its view-projection matrix, so reverse-Z,
  the far plane and Hor+ widths are those the GPU clips with) is not drawn. Conservative
  (a box near a corner of the volume may pass), and the GPU clips at the same planes, so the
  picture is pixel-identical to drawing everything (`gpu_cull_is_pixel_identical_…`).
- **Per view.** Each view culls for its own camera and keeps its own draw list: the main
  view (whatever the player looks through: external, free, bridge, periscope and UZO
  optics with their narrow field of view, the gun stations, the rooms) and the event
  camera's inset ("Secondary view"), so an object behind the main camera but in the
  inset's view is drawn there and nowhere else (`gpu_cull_secondary_view_culls_…`). The
  recognition manual and museum draw one model (culled the same way, nothing to gain); the
  maps draw no 3D world.
- **Shadow casters, per cascade.** Opaque and masked instances are tested against each
  cascade's orthographic volume (its sides round the cascade's sphere, its sun side at the
  highest caster, its far side behind the slice), not the camera's frustum: a caster out of
  view whose shadow falls into view (a tall structure behind the camera) is kept. Each
  cascade draws only the casters in its volume, from its own range of the instance buffer.
  Also pixel-identical (the cascade's depth range is fitted to all casters as before).
- **Small parts far away** (`CullSettings::detail_pixels`, default 1 px; 0 = off): an
  instance whose bounding sphere has a radius under `cull::SMALL_PART_RADIUS` (4 m) and
  spans fewer than that many pixels across at its distance (from the view's vertical field
  of view and image height, so the periscope's zoom keeps them) is dropped from the view
  and from the shadow maps: fittings, small guns, crew figures, debris. Hulls, buildings
  and anything larger never go, at any distance within the view range. Not
  pixel-identical (a sub-pixel speck may lose its MSAA sample).
- **Rooms.** An interior frame draws only the room's own instances (the game passes no
  outside units in a room; the scopes are main-view stations of their own), so no outside
  world is drawn there; the room's instances are frustum-culled like any others.
- **Counters.** `FrameStats::culled_instances` (left out of the view), `instances` (drawn),
  `shadow_instances` (all cascades).
- **Cost** (`stress_cull_cost`, synthetic scenes at 1920×1080, 4× MSAA, 4 cascades at 2048;
  RTX 4090): convoy 48 ships 1632 → 236 instances, shadow casters 6528 → 95 (all cascades),
  CPU record 331 → 211 µs, GPU shadow 0.46 → 0.03 ms, forward 0.22 → 0.10 ms; periscope
  at 6× zoom 1632 → 102 instances; harbour 848 → 180 instances, shadow 3392 → 368. In the
  game (a stock convoy mission and a harbour mission at 1920×1080, the realtest build,
  means over 600 frames, GPU shared with other work so times vary): convoy free camera 727
  → 310 draw calls, 2204 → 781 instances, 713k → 569k triangles, 2900 → 192 shadow draws,
  encode 5.2 → 4.6 ms, GPU shadow 0.15 → 0.02 ms, forward 2.5 → 1.6 ms; bridge 727 → 256
  draws, 2204 → 843 instances, shadow draws 2900 → 446, encode 11.7 → 3.8 ms (the before
  run had hitches), forward 1.3 → 1.0 ms; attack periscope 727 → 299 draws, 2204 → 904
  instances, shadow draws 2900 → 434, encode 7.4 → 4.0 ms; harbour free camera 131 → 56
  draws, 119 → 33 instances, shadow draws 476 → 56, encode 3.4 → 2.7 ms. The triangles
  left are mostly the own boat and the nearest ships (and terrain), so the forward pass's
  GPU time falls less than the draw counts.

## Secondary view

A second camera on the same world, drawn small before every main frame: the game's event
camera following a torpedo (`documentation/game/event-camera.md`, "Event camera"). Code:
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
  exposure when the world is given, as the main view's is then the room's), lifted by
  `ocean::SECONDARY_UNDERWATER_EV` (4 EV) while its camera is under water (the main view
  is usually above it; fitted to the original's torpedo-camera inset), no overlay or
  interface. MSAA is the renderer's (the pipelines are shared); with TAA it keeps a history
  of its own (`temporal.md`). Its picture format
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
  plus readback, GPU shared with other work so runs vary): a 321×211 view (the
  event camera at 1080 lines) +0.2 ms in the quietest run, without the sea ±0; CPU record
  30–90 µs for the view (`stress_secondary_cost`).
