# Shared code: renderer

Building blocks of `opensh-gfx` (layer 1, the renderer-neutral graphics types) and `opensh-render` (layer 2), the wgpu renderer; `opensh-render` re-exports everything of `opensh-gfx` at its old paths. Rules: `instructions/rendering.md`. Rules and the crate index: `README.md`.

### opensh-gfx

| Need | Use | Crate |
|------|-----|-------|
| Generational resource handles | `handle::{Handle<K>, Slots<K, V>}` | `opensh-gfx` |
| sRGB-correct mip chains | `mipmap::generate`, `MipLevel` | `opensh-gfx` |
| An RGBA8 picture (screenshot, texture source) and its colour space | `image::{RgbaImage, ColorSpace}` | `opensh-gfx` |
| The 2D interface layer's input and the backend that draws it (an interface crate drawing without the renderer: a test backend, the GPU one) | `ui2d::{UiCommand, UiFrame, UiField, UiFieldRect, UiRect, UiTextureHandle, UiBackend}`, `rotated_bounds`, `rotate_point` (the renderer implements `UiBackend` in `renderer/layers.rs`) | `opensh-gfx` |
| Display options the menus edit | `options::{Upscaling, UiFilter, Reflections, CloudQuality}` | `opensh-gfx` |

### opensh-render

| Need | Use | Crate |
|------|-----|-------|
| A bitmap's outline as a distance field (tracing the half-coverage line, restoring cut corners, multi-channel field, the check against the bitmap); a texture's fields as an atlas for the GPU | `field::{rect_field, ShapeField, TexelRect, sample}`; `TextureStore::add_fields`; the renderer side `Renderer::set_ui_texture_field` (`opensh_gfx::ui2d::UiField`) | `opensh-ui`, `opensh-render` |
| Mission weather → render weather (fog visibility, clouds, rain/snow), effective visibility for sensors, moon and stars | `weather::{Weather::from_mission, Weather::effective_visibility_m, NightSky::new}`, `Renderer::{set_weather, set_night_sky}` | `opensh-render` |
| Camera, orbit, framing a box | `camera::{Camera, Orbit}` | `opensh-render` |
| Box against a view or shadow volume; projected size of a box | `cull::{Frustum, ViewCull}` (crate-private; `Frustum::from_matrix` for any clip volume with depth 0..w) | `opensh-render` |
| Writing a GPU buffer in the renderer: an upload ring copied ahead of the submission; uniform blocks skipped when unchanged | `ctx.queue` (`frame_queue::FrameQueue`: `write_buffer`, `write_uniform`, `submit`; `write_buffer_direct` only for large one-off uploads into bytes the ring has not written since the last submission; crate-private; never a raw `wgpu::Queue` write to a buffer) | `opensh-render` |
| Uploaded meshes in shared vertex and index buffers (sub-allocated slabs; a draw binds them only when the slab changes) | `mesh_pool::{MeshPool, GpuMesh, BoundMesh}` (crate-private; `GpuMesh::draw_alone` for passes that read vertices by `vertex_index`) | `opensh-render` |
| Equal meshes converted and uploaded once (in a scene: instanced draws; across scenes: one GPU mesh), meshes written later kept apart | `import::SceneImporter::{sharing_geometry, keep_own, add_mesh_unshared}`, `SceneDesc::shared_meshes` (`resources::MeshShares`, crate-private) | `opensh-render` |
| Resources uploaded once and shared by content with reference counts (meshes by `MeshKey`, materials by `MaterialKey`: equal materials are one bind group; animated ones never shared) | `resources::Shares<K, H>` (crate-private); `Renderer::add_material` shares automatically, `Renderer::material_count` | `opensh-render` |
| Renderer's per-frame copies refilled in place (flat lists, lists of entries with their own lists) | `refill::{copy_filtered, rebuild, refilled}` (crate-private); `renderer::prepare::FrameScratch` | `opensh-render` |
| Particle groups built each frame into lists kept between frames; the sea's height along a line read every few centimetres and interpolated | `effects::particles::ParticleGroups`, `effects::wake::SeaTrack` (crate-private) | `opensh-render` |
| The hull map: laid out on the CPU, built on the GPU; the CPU's exact reads of it without building it | `hullwater::{MapLayout, HullField}`, `pass::ocean::hull_map::HullMapBuilder` (crate-private; `hullwater::build_map` is the tests' CPU reference) | `opensh-render` |
| A 2D texture array with mips from square RGBA8 layers (hull marks, lightning) | `renderer::upload_array` (crate-private; `hull_marks::array_layers` resamples a list to one edge) | `opensh-render` |
| Test meshes | `primitives::{quad, cuboid, uv_sphere}` | `opensh-render` |
| Debug/tool text and panels over a frame; the 8×8 glyph walk (also used by the maps' canvas) | `overlay::OverlayCanvas` + `Renderer::set_overlay` (kept canvas redrawn often: `OverlayCanvas::{restart, take_changed}` + `Renderer::update_overlay`); `overlay::text_pixels` | `opensh-render` |
| 2D interface on the GPU (textured quads, fills, side extension over the tonemapped frame); mip chains made on the GPU when first drawn minified | `opensh_gfx::ui2d::{UiCommand, UiFrame}` (re-exported as `opensh_render::ui2d`) + `Renderer::{add_ui_texture, add_ui_mips, write_ui_texture, set_ui}`; from a `DrawList` via `opensh_ui::gpu::GpuUi` over `UiBackend` | `opensh-render`, `opensh-ui` |
| Everything a mission's stations show loaded behind the loading screen (HUD pages, rooms, deck crews, pipeline variants) | `opensh::preload::{Preload, boat_stations}`, `Interiors::{prepare, add_prepared}`, `opensh_hud::game_hud::GameHud::{preload_paths, finish_preload}`, `Renderer::prepare_secondary_view` | `opensh`, `opensh-hud`, `opensh-render` |
| First-person camera | `camera::FlyCamera` (`from_orbit`/`to_orbit`) | `opensh-render` |
| Engine-neutral render input; screenshot image | `scene::SceneDesc`; `RgbaImage` (`opensh-gfx`) | `opensh-render` |
| Sun/sky lighting, sky radiance, sun direction from degrees | `Lighting::daylight`, `sky::{radiance, sun_at, sun_direction}` (one atmosphere model; `atmosphere.wgsl` mirrors it) | `opensh-render` |
| Sea surface on screen (wave grids in, world-anchored); grid sets prepared off the render thread and blended on the GPU | `ocean::{OceanFrame, OceanSettings}` + `Renderer::set_ocean`; `ocean::{OceanSet, OceanBlend}` + `Renderer::set_ocean_blend` | `opensh-render` |
| Wakes, torpedo tracks, explosions, water columns, smoke and fire on screen | `effects::EffectsFrame` + `Renderer::set_effects` | `opensh-render` |
| Sun shadow quality | `shadow::ShadowSettings` (`Renderer::set_shadow_settings`) | `opensh-render` |
| Exposure (auto from a luminance histogram, or manual) | `exposure::ExposureSettings` (`Renderer::set_exposure_settings`, `reset_exposure`), `FrameDesc::delta_time` for adaptation | `opensh-render` |
| The tonemap's curve on the CPU, its inverse, the exposure that shows a display colour as stored | `exposure::tone_curve`, `tone_curve_inverse`, `display_exposure` (WGSL: `frame.wgsl` `ds_tone_inverse`) | `opensh-render` |
| Glare around bright pixels | `bloom::BloomSettings` (`Renderer::set_bloom_settings`) | `opensh-render` |
| Display quality: FXAA, TAA, upscaling, motion blur, render scale, gamma, anisotropy; live MSAA; vertical sync and HDR output of a window | `graphics::{GraphicsSettings, VSync, PostAa}`, `Upscaling` (`opensh-gfx` `options`) (`Renderer::set_graphics`, `set_msaa_samples`, `WindowSurface::{set_vsync_mode, set_hdr}`); the Graphics page's options as `opensh::graphics` | `opensh-render`, `opensh` |
| Motion vectors and temporal history (anything that needs the previous frame) | `temporal::TemporalView` + `pass::velocity`; `Renderer::{set_view_origin, reset_temporal}` | `opensh-render` |
| A particle pass's colour targets and attachments (HDR "over", optional reactive mask) | `pass::{particle_targets, particle_attachments}` | `opensh-render` |
| Part → instance map for moving parts | `import::ModelInstances` | `opensh-render` |
| A data effect's particles at an age (seeded, stateless; flat, additive, under water) | `effects::data_effect::emit` (crate-private; `Renderer::set_data_effects`, `PointEffectKind::Data`, `Burst::effect`) | `opensh-render` |
| A running generator emitting along a moving source's path (time lattice, `MaxParticles` cap, each particle from where the source was at its birth) | `effects::data_effect::emit_along` (crate-private; torpedo trails, hull bubbles, aircraft trails) | `opensh-render` |
| Fires close together sharing their smoke | `effects::particles::smoke_shares` (crate-private) | `opensh-render` |
| The CPU half of a scene upload on any thread (mip chains, spread over the cores for texture-heavy scenes; vertices), the GPU half in budgeted steps | `SceneUpload::prepare`, `Renderer::step_scene_upload` (`Duration::MAX`: all at once) | `opensh-render` |
| Shader helpers shared by every pipeline (`PI`, sRGB conversions, `luminance`, GGX terms; never copy one into a `.wgsl` file) | `shaders/common.wgsl`, prepended by `pass::with_frame!` (frame-based shaders) or `pass::with_common!` (stand-alone ones) | `opensh-render` |
