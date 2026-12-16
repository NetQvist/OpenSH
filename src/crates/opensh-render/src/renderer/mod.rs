//! The renderer: resource upload, the frame (CPU preparation, then the passes of
//! [`crate::pass`]) and the two output targets (offscreen image with readback, window
//! surface) sharing one drawing path.

use std::time::{Duration, Instant};

use glam::Mat4;
use wgpu::util::DeviceExt;

use crate::RenderError;
use crate::batch::{DrawItem, PassKind, PipelineKey};
use crate::bloom::{BloomSettings, chain_levels};
use crate::bounds::Aabb;
use crate::camera::Camera;
use crate::combat::{self, CombatFrame, CombatState};
use crate::context::{AdapterSummary, ContextOptions, GpuContext};
use crate::effects::wake::{self, WakeUniforms};
use crate::effects::{
    EffectSprite, EffectsFrame, EffectsSettings, EffectsState, SpriteAlpha, particles,
};
use crate::exposure::{ExposureReading, ExposureSettings};
use crate::gpu::{
    EffectsUniforms, ExposureUniforms, FrameUniforms, InstanceRaw, MaterialUniforms,
    TonemapUniforms, interleave,
};
use crate::graphics::GraphicsSettings;
use crate::handle::{Handle, Slots};
use crate::hullwater::{self, HullWaterFrame, HullWaterState};
use crate::interior::{InteriorFrame, InteriorMode};
use crate::launch::{self, LaunchFrame, LaunchState};
use crate::mipmap;
use crate::ocean::{OceanFrame, OceanSettings, WaterLook};
use crate::pass::bloom::BloomPass;
use crate::pass::compose::{ComposeInputs, ComposePass};
use crate::pass::effects::EffectsPass;
use crate::pass::exposure::ExposurePass;
use crate::pass::forward::ForwardPass;
use crate::pass::ocean::OceanPass;
use crate::pass::precip::PrecipPass;
use crate::pass::reflection::{ReflectionPass, ReflectionSlot};
use crate::pass::shadow::ShadowPass;
use crate::pass::terrain::TerrainPass;
use crate::pass::tonemap::{TonemapInputs, TonemapPass};
use crate::pass::ui2d::Ui2dPass;
use crate::pass::{DEPTH_FORMAT, HDR_FORMAT, PassContext};
use crate::resources::{GpuMaterial, GpuMesh, GpuTexture, SkyLuts};
use crate::scene::{
    AddressMode, AlphaMode, Background, ColorSpace, Lighting, MaterialDesc, MeshData, SceneDesc,
    SceneError, TextureData,
};
use crate::screws::{self, ScrewsFrame, ScrewsState};
use crate::shadow::{ShadowSettings, fit_cascades};
use crate::sinking::{self, ShipsFrame, ShipsState};
use crate::surface::WindowSurface;
use crate::targets::FrameTargets;
use crate::terrain::{TerrainFrame, TerrainLook, TerrainSettings, TerrainTileDesc};
use crate::ui2d::{UiCommand, UiFrame, UiTextureHandle};
use crate::upload::{SceneUpload, UploadStep};
use crate::weather::{
    NightSky, Weather, WeatherSettings, WeatherState, WeatherUniforms, cloud_map,
};
use resources::{MarkTextures, SkyTextures};

mod frame;
mod graphics;
mod inputs;
mod layers;
mod morph;
mod output;
mod prepare;
mod resources;
pub(crate) use resources::upload_array;
mod secondary;
mod settings;
mod storm;
mod terrain_look;

use frame::FrameOutput;
use prepare::{FrameScratch, FrameView};

pub use morph::{MorphDesc, MorphHandle, MorphKind, MorphPoseDesc, MorphTarget, MorphTargetKind};
pub use secondary::{MAX_SECONDARY_SIZE, SecondaryView, SecondaryWorld};

/// The targets of a secondary view's frame ([`Renderer::set_secondary_view`]).
#[derive(Debug, Clone, Copy)]
struct ViewTargets<'a> {
    targets: &'a FrameTargets,
    /// Tonemap with the main view's auto-exposure state (else the manual exposure).
    metered: bool,
}

/// Marker kind for mesh handles.
#[derive(Debug)]
pub enum MeshKind {}
/// Marker kind for texture handles.
#[derive(Debug)]
pub enum TextureKind {}
/// Marker kind for material handles.
#[derive(Debug)]
pub enum MaterialKind {}

/// Handle to an uploaded mesh.
pub type MeshHandle = Handle<MeshKind>;
/// Handle to an uploaded texture.
pub type TextureHandle = Handle<TextureKind>;
/// Handle to an uploaded material.
pub type MaterialHandle = Handle<MaterialKind>;

/// Largest accepted output edge in pixels.
pub const MAX_OUTPUT_SIZE: u32 = 16384;

/// Options for [`Renderer::new`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RendererOptions {
    /// Adapter/backend selection.
    pub context: ContextOptions,
    /// MSAA sample count: 1, 2, 4 or 8 (used only if the adapter supports it for the HDR
    /// and depth formats; otherwise the next lower supported count with a warning). Change
    /// it later with [`Renderer::set_msaa_samples`].
    pub msaa_samples: u32,
    /// Sun shadow quality (change later with [`Renderer::set_shadow_settings`]).
    pub shadows: ShadowSettings,
    /// Bloom (change later with [`Renderer::set_bloom_settings`]).
    pub bloom: BloomSettings,
    /// Display quality (change later with [`Renderer::set_graphics`]).
    pub graphics: GraphicsSettings,
}

impl Default for RendererOptions {
    fn default() -> Self {
        Self {
            context: ContextOptions::default(),
            msaa_samples: 4,
            shadows: ShadowSettings::default(),
            bloom: BloomSettings::default(),
            graphics: GraphicsSettings::default(),
        }
    }
}

/// One object to draw: uploaded mesh and material plus its world transform.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DrawInstance {
    /// Mesh.
    pub mesh: MeshHandle,
    /// Material.
    pub material: MaterialHandle,
    /// Object → world.
    pub transform: Mat4,
}

/// Everything that varies per frame.
#[derive(Debug, Clone, Copy)]
pub struct FrameDesc<'a> {
    /// The viewpoint; the aspect ratio comes from the output size.
    pub camera: Camera,
    /// Lighting.
    pub lighting: Lighting,
    /// Objects to draw.
    pub instances: &'a [DrawInstance],
    /// Seconds since the previous frame, for the auto-exposure's adaptation over time.
    /// `None` snaps the exposure to this frame's target (deterministic headless frames).
    pub delta_time: Option<f32>,
}

/// Handles of a [`SceneDesc`] after [`Renderer::upload_scene`].
#[derive(Debug, Clone)]
pub struct UploadedScene {
    /// Meshes, in scene order.
    pub meshes: Vec<MeshHandle>,
    /// Textures, in scene order.
    pub textures: Vec<TextureHandle>,
    /// Materials, in scene order.
    pub materials: Vec<MaterialHandle>,
    /// Instances with resolved handles.
    pub instances: Vec<DrawInstance>,
    /// The scene's lighting.
    pub lighting: Lighting,
    /// World bounds of all instances.
    pub bounds: Aabb,
}

impl UploadedScene {
    /// A frame of this scene from `camera`.
    pub fn frame(&self, camera: Camera) -> FrameDesc<'_> {
        FrameDesc {
            camera,
            lighting: self.lighting,
            instances: &self.instances,
            delta_time: None,
        }
    }
}

/// Tightly packed RGBA8 image (sRGB-encoded, rows top to bottom), e.g. a screenshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RgbaImage {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// `width * height * 4` bytes.
    pub pixels: Vec<u8>,
}

impl RgbaImage {
    /// The pixel at (`x`, `y`) (top-left origin). Panics when out of range.
    pub fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        let i = (y as usize * self.width as usize + x as usize) * 4;
        [
            self.pixels[i],
            self.pixels[i + 1],
            self.pixels[i + 2],
            self.pixels[i + 3],
        ]
    }
}

/// Counters of the last rendered frame.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FrameStats {
    /// Instanced draw calls issued in the forward pass.
    pub draw_calls: u32,
    /// Shadow cascades rendered.
    pub shadow_cascades: u32,
    /// Instanced draw calls issued in the shadow passes (all cascades).
    pub shadow_draw_calls: u32,
    /// Bloom chain levels processed (0 = bloom off).
    pub bloom_levels: u32,
    /// The auto-exposure passes ran (the exposure value itself stays on the GPU; see
    /// [`Renderer::read_exposure`]).
    pub auto_exposure: bool,
    /// Triangles of the ocean grid (0 = no ocean drawn); also counted in `triangles`.
    pub ocean_triangles: u64,
    /// Terrain tiles drawn (one draw call each, counted in `draw_calls`).
    pub terrain_tiles: u32,
    /// Terrain triangles (also counted in `triangles`).
    pub terrain_triangles: u64,
    /// Wakes drawn on the sea.
    pub wakes: u32,
    /// Effect particles (billboards) drawn.
    pub effect_particles: u32,
    /// Rain drops or snow flakes drawn.
    pub precipitation_particles: u32,
    /// Draw calls redrawing the 2D interface layer (0 when it was reused or is unset).
    pub ui_draw_calls: u32,
    /// Of `draw_calls`, those replayed from the forward pass's render bundle (the opaque
    /// and masked draws repeated from the last frame; `frame.md`, "Render bundles").
    pub bundled_draw_calls: u32,
    /// Instances drawn.
    pub instances: u32,
    /// Instances left out of the view by culling (outside its frustum or too small;
    /// frame.md, "Culling").
    pub culled_instances: u32,
    /// Instances drawn into the shadow cascades (all cascades; each caster once per
    /// cascade whose volume it meets).
    pub shadow_instances: u32,
    /// Triangles submitted.
    pub triangles: u64,
    /// Draw calls of the reflection pass (instanced draws and terrain tiles; 0 when
    /// reflections are off or nothing is above the sea in the mirrored view).
    pub reflection_draw_calls: u32,
    /// Instances drawn into the reflection pass.
    pub reflection_instances: u32,
    /// CPU time spent recording and submitting the frame (µs), excluding readback.
    pub cpu_micros: u64,
    /// Window frames: time waiting for the next swap-chain image (µs; the GPU or the
    /// display's refresh holding the CPU back).
    pub acquire_micros: u64,
    /// Window frames: time to submit the commands and present (µs).
    pub present_micros: u64,
    /// Window frames: the `encoder.finish` part of [`Self::present_micros`] (µs): wgpu
    /// validates the frame's recorded passes and encodes them into the device's command
    /// buffer here (`documentation/rendering/frame-cost.md`).
    pub finish_micros: u64,
    /// Window frames: the `queue.submit` part of [`Self::present_micros`] (µs): the queued
    /// writes, the resource barriers, the submission and the device's maintenance.
    pub submit_micros: u64,
}

/// Offscreen output texture plus its readback buffer.
#[derive(Debug)]
struct Offscreen {
    width: u32,
    height: u32,
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    readback: wgpu::Buffer,
    padded_row: u32,
}

/// Offscreen output format (sRGB-encoded RGBA8).
const OFFSCREEN_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

/// The renderer. Owns the GPU context, pipelines and all uploaded resources.
#[derive(Debug)]
pub struct Renderer {
    ctx: GpuContext,
    samples: u32,
    forward: ForwardPass,
    shadow: ShadowPass,
    bloom_pass: BloomPass,
    exposure_pass: ExposurePass,
    tonemap: TonemapPass,
    /// FXAA, render scale, gamma and the layers when the display settings need it.
    compose: ComposePass,
    /// Display quality ([`Self::set_graphics`]), sanitized.
    graphics: GraphicsSettings,
    /// The 2D interface layer ([`Self::set_ui`]).
    ui: Ui2dPass,
    ocean: OceanPass,
    /// Reflections of objects in the sea (`documentation/rendering/reflections.md`).
    reflection: ReflectionPass,
    /// The frame group of the reflection pass (its mirrored view's uniforms).
    reflection_frame_bind_group: wgpu::BindGroup,
    terrain: TerrainPass,
    effects_pass: EffectsPass,
    precip: PrecipPass,
    /// Weather, night sky and their settings ([`Self::set_weather`]).
    weather: WeatherState,
    /// The cloud map (`weather::cloud_map`) and its repeat sampler, in the frame group.
    cloud_map: wgpu::TextureView,
    /// The data's cloud transition mask ([`Self::set_cloud_transition`]; 1×1 white
    /// without), in the frame group.
    cloud_wipe: wgpu::TextureView,
    /// The data's clear-weather cloud layer ([`Self::set_thin_clouds`]; a 1×1 clear map
    /// without), in the frame group.
    cloud_thin: wgpu::TextureView,
    /// The data's caustics picture (`set_caustics_texture`; flat mid-grey until set).
    caustics_texture: wgpu::TextureView,
    cloud_sampler: wgpu::Sampler,
    /// Lightning, rain splashes and the lens's drops (`crate::storm`).
    storm: crate::storm::StormState,
    /// The data sky's textures in the frame group ([`Self::set_sky_images`]).
    sky_textures: SkyTextures,
    /// The data sky's tables and look ([`Self::set_sky_look`]).
    data_sky: crate::data_sky::DataSkyState,
    /// The sun halo, hidden by what stands in front of the sun.
    glare: crate::pass::glare::GlarePass,
    /// The main view's volumetric clouds (`documentation/rendering/clouds.md`).
    clouds: crate::pass::clouds::CloudsPass,
    /// The data's cloud banks on the sky (`pass::sky_banks`).
    sky_banks: crate::pass::sky_banks::SkyBanksPass,
    /// The effects of the following frames ([`Self::set_effects`]).
    effects: EffectsState,
    effects_settings: EffectsSettings,
    /// Damaged ships of the following frames ([`Self::set_ships`]).
    ships: ShipsState,
    /// Hull damage marks of the following frames ([`Self::set_hull_marks`]).
    hull_marks: crate::hull_marks::HullMarksState,
    /// Their textures in the frame group ([`Self::set_hull_mark_textures`]).
    mark_textures: MarkTextures,
    /// Gunfire and air combat of the following frames ([`Self::set_combat`]).
    combat: CombatState,
    /// Propeller wash of the following frames ([`Self::set_screws`]).
    screws: ScrewsState,
    /// Torpedo launches of the following frames ([`Self::set_launches`]).
    launches: LaunchState,
    /// Hulls in the water of the following frames ([`Self::set_hull_water`]).
    hull_water: HullWaterState,
    /// Interior mode of the following frames ([`Self::set_interior`]).
    interior: Option<InteriorMode>,
    meshes: Slots<MeshKind, GpuMesh>,
    /// The meshes uploaded once for every scene bringing them (`SceneDesc::shared_meshes`).
    mesh_shares: crate::resources::MeshShares,
    /// The materials shared by content (`resources::MaterialKey`).
    material_shares: crate::resources::MaterialShares,
    /// Window frames record the shadow and reflection passes into an encoder of their own
    /// ([`Self::early_commands`]), finished in parallel with the rest.
    split_finish: bool,
    /// That encoder of the frame being submitted.
    early_commands: Option<wgpu::CommandEncoder>,
    /// The shared vertex and index buffers the meshes live in (`mesh_pool.rs`).
    mesh_pool: crate::mesh_pool::MeshPool,
    /// Vertex morphs and their targets ([`Self::add_morph`]).
    morphs: morph::Morphs,
    textures: crate::resources::TextureTable,
    materials: Slots<MaterialKind, GpuMaterial>,
    /// Materials with an animated texture and their world clock (`texanim.rs`).
    animated: crate::texanim::AnimatedMaterials,
    sampler_repeat: wgpu::Sampler,
    sampler_clamp: wgpu::Sampler,
    white_srgb: wgpu::TextureView,
    /// 2D overlay composited by the tonemap pass; a 1×1 placeholder when unused.
    overlay: wgpu::Texture,
    overlay_view: wgpu::TextureView,
    /// Overlay size in use ((0, 0) = none).
    overlay_size: (u32, u32),
    frame_buffer: wgpu::Buffer,
    frame_bind_group: wgpu::BindGroup,
    sky_luts: SkyLuts,
    bloom: BloomSettings,
    /// Blur radius of the scene in pixels (0 = none; [`Renderer::set_scene_blur`]).
    scene_blur: f32,
    /// A full-screen page hides the main view's 3D scene ([`Renderer::set_world_hidden`]).
    world_hidden: bool,
    /// Sanitized; `Manual` when the adapter lacks compute shaders.
    exposure: ExposureSettings,
    /// The camera of the last prepared frame is below the sea surface (its exposure takes
    /// [`crate::ocean::UNDERWATER_EXPOSURE_EV`]).
    camera_under_water: bool,
    /// The exposure of the last prepared frame that shows the data sky's colours as stored
    /// (`DataSkyState::display_exposure`); `None` without the data sky or indoors.
    display_exposure: Option<f32>,
    /// Linear clamp sampler for the bloom passes and the tonemap's bloom lookup.
    linear_clamp: wgpu::Sampler,
    instance_buffer: wgpu::Buffer,
    targets: Option<FrameTargets>,
    offscreen: Option<Offscreen>,
    /// The secondary view drawn before each frame ([`Self::set_secondary_view`]).
    secondary: Option<secondary::Secondary>,
    stats: FrameStats,
    /// GPU time per pass ([`Self::set_gpu_timing`]).
    gpu_timer: crate::gpu_timer::GpuTimer,
    /// Per-frame working lists, reused from frame to frame.
    scratch: FrameScratch,
    /// Instance culling ([`Self::set_cull_settings`]).
    cull: crate::cull::CullSettings,
    /// Motion vectors (temporal anti-aliasing, upscaling, motion blur).
    velocity: crate::pass::velocity::VelocityPass,
    /// Temporal anti-aliasing and upscaling.
    taa: crate::pass::taa::TaaPass,
    /// The main view's temporal history.
    temporal: crate::temporal::TemporalView,
    /// The secondary view's temporal history.
    secondary_temporal: crate::temporal::TemporalView,
    /// The render origin of the following frames ([`Self::set_view_origin`]).
    render_origin: glam::DVec3,
    /// The moved instances of the frame being prepared.
    moving: Vec<(MeshHandle, crate::temporal::MovingRaw)>,
    /// The meshes whose morphs changed since the previous main frame (`morph.rs`).
    morphed: std::collections::HashSet<MeshHandle>,
    /// The jittered view-projection for the frame uniforms of the frame being prepared.
    jittered: Option<Mat4>,
    /// The material textures' LOD bias of the frame being prepared (upscaling).
    lod_bias: f32,
    /// The tonemap's HDR block of the frame being prepared (`TonemapUniforms::hdr`).
    hdr_frame: [f32; 4],
}

fn supports_samples(adapter: &wgpu::Adapter, format: wgpu::TextureFormat, n: u32) -> bool {
    adapter
        .get_texture_format_features(format)
        .flags
        .sample_count_supported(n)
}

fn create_sampler(
    device: &wgpu::Device,
    mode: wgpu::AddressMode,
    anisotropy: u16,
) -> wgpu::Sampler {
    device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("material sampler"),
        address_mode_u: mode,
        address_mode_v: mode,
        address_mode_w: mode,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::MipmapFilterMode::Linear,
        anisotropy_clamp: anisotropy,
        ..Default::default()
    })
}

impl Renderer {
    /// Creates the GPU context and all fixed resources (no window needed).
    pub fn new(options: RendererOptions) -> Result<Self, RenderError> {
        let ctx = GpuContext::new(options.context)?;
        let device = &ctx.device;
        let samples = Self::usable_msaa(&ctx.adapter, options.msaa_samples);
        let graphics = options.graphics.sanitized();
        let forward = ForwardPass::new(device, samples);
        let shadow = ShadowPass::new(device, forward.material_layout(), options.shadows);
        let bloom_pass = BloomPass::new(device);
        let compute = ctx
            .adapter
            .get_downlevel_capabilities()
            .flags
            .contains(wgpu::DownlevelFlags::COMPUTE_SHADERS);
        let exposure_pass = ExposurePass::new(device, compute);
        let tonemap = TonemapPass::new(device);
        let mut ui = Ui2dPass::new(device, &ctx.queue);
        ui.set_options(&ctx.queue, graphics.ui_filter, graphics.crisp_text);
        let reflection = ReflectionPass::new(
            device,
            &ctx.queue,
            forward.frame_layout(),
            forward.material_layout(),
        );
        let ocean = OceanPass::new(
            device,
            &ctx.queue,
            forward.frame_layout(),
            reflection.layout(),
            samples,
        );
        let terrain = TerrainPass::new(device, &ctx.queue, forward.frame_layout(), samples);
        let effects_pass = EffectsPass::new(device, &ctx.queue, forward.frame_layout(), samples);
        let precip = PrecipPass::new(&ctx, forward.frame_layout(), samples);
        let velocity = crate::pass::velocity::VelocityPass::new(
            device,
            forward.frame_layout(),
            samples,
            morph::supported(&ctx.adapter, device)
                && ctx
                    .adapter
                    .get_downlevel_capabilities()
                    .flags
                    .contains(wgpu::DownlevelFlags::VERTEX_STORAGE),
        );
        let cloud_view = Self::upload_data_texture_view(&ctx, &cloud_map(None, None));
        let cloud_sampler = create_sampler(device, wgpu::AddressMode::Repeat, 16);
        let cloud_wipe = Self::upload_data_texture_view(
            &ctx,
            &TextureData {
                label: "cloud transition (none)".into(),
                width: 1,
                height: 1,
                pixels: vec![255; 4],
                color_space: ColorSpace::Linear,
            },
        );
        let cloud_thin =
            Self::upload_data_texture_view(&ctx, &crate::weather::thin_cloud_map(None));
        let caustics_texture = Self::upload_data_texture_view(
            &ctx,
            &TextureData {
                label: "caustics (none)".into(),
                width: 1,
                height: 1,
                pixels: vec![128, 128, 128, 255],
                color_space: ColorSpace::Linear,
            },
        );
        // A flat drop map (no shift, no water) until the data's is set.
        let storm = crate::storm::StormState::new(
            Self::upload_data_texture_view(
                &ctx,
                &TextureData {
                    label: "lens droplets (none)".into(),
                    width: 1,
                    height: 1,
                    pixels: vec![128, 128, 128, 0],
                    color_space: ColorSpace::Linear,
                },
            ),
            device,
        );
        let sky_textures = SkyTextures::new(&ctx, None);
        let mark_textures = MarkTextures::new(&ctx, &[], &[]);
        let glare = crate::pass::glare::GlarePass::new(device, forward.frame_layout(), samples);
        let clouds = crate::pass::clouds::CloudsPass::new(
            device,
            forward.frame_layout(),
            forward.sky_clouds_layout(),
            compute,
        );
        let sky_banks =
            crate::pass::sky_banks::SkyBanksPass::new(device, forward.sky_banks_layout());

        let frame_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("frame uniforms"),
            size: std::mem::size_of::<FrameUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sky_luts = SkyLuts::new(&ctx);
        let frame_bind_group = Self::frame_bind_group(
            device,
            forward.frame_layout(),
            &frame_buffer,
            &shadow,
            &sky_luts,
            (
                &cloud_view,
                &cloud_wipe,
                &caustics_texture,
                &cloud_sampler,
                &cloud_thin,
            ),
            (&sky_textures, &mark_textures),
        );
        let reflection_frame_bind_group = Self::frame_bind_group(
            device,
            forward.frame_layout(),
            reflection.frame_buffer(),
            &shadow,
            &sky_luts,
            (
                &cloud_view,
                &cloud_wipe,
                &caustics_texture,
                &cloud_sampler,
                &cloud_thin,
            ),
            (&sky_textures, &mark_textures),
        );
        let instance_buffer = Self::create_instance_buffer(device, 256);
        let sampler_repeat = create_sampler(device, wgpu::AddressMode::Repeat, graphics.anisotropy);
        let sampler_clamp =
            create_sampler(device, wgpu::AddressMode::ClampToEdge, graphics.anisotropy);
        let compose = ComposePass::new(device);
        let overlay = Self::create_overlay_texture(device, 1, 1);
        let overlay_view = overlay.create_view(&Default::default());

        Ok(Self {
            overlay,
            overlay_view,
            overlay_size: (0, 0),
            samples,
            forward,
            shadow,
            bloom_pass,
            exposure_pass,
            camera_under_water: false,
            display_exposure: None,
            tonemap,
            compose,
            graphics,
            ui,
            ocean,
            reflection,
            reflection_frame_bind_group,
            terrain,
            effects_pass,
            precip,
            weather: WeatherState::default(),
            cloud_map: cloud_view,
            cloud_wipe,
            cloud_thin,
            caustics_texture,
            cloud_sampler,
            storm,
            sky_textures,
            data_sky: crate::data_sky::DataSkyState::default(),
            glare,
            clouds,
            sky_banks,
            effects: EffectsState::default(),
            effects_settings: EffectsSettings::default(),
            ships: ShipsState::default(),
            hull_marks: Default::default(),
            mark_textures,
            combat: CombatState::default(),
            screws: ScrewsState::default(),
            launches: LaunchState::default(),
            hull_water: HullWaterState::default(),
            meshes: Slots::default(),
            mesh_shares: Default::default(),
            material_shares: Default::default(),
            split_finish: false,
            early_commands: None,
            mesh_pool: crate::mesh_pool::MeshPool::new(
                morph::supported(&ctx.adapter, device),
                device.limits().min_storage_buffer_offset_alignment,
            ),
            morphs: morph::Morphs::default(),
            textures: Default::default(),
            materials: Slots::default(),
            animated: Default::default(),
            sampler_repeat,
            sampler_clamp,
            white_srgb: Self::upload_texture_view(
                &ctx,
                &TextureData {
                    label: "white".into(),
                    width: 1,
                    height: 1,
                    pixels: vec![255; 4],
                    color_space: ColorSpace::Srgb,
                },
                mipmap::AlphaUse::Coverage,
            ),
            frame_buffer,
            frame_bind_group,
            sky_luts,
            bloom: options.bloom,
            scene_blur: 0.0,
            world_hidden: false,
            exposure: ExposureSettings::default(),
            linear_clamp: device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("linear clamp"),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            }),
            instance_buffer,
            targets: None,
            offscreen: None,
            secondary: None,
            stats: FrameStats::default(),
            gpu_timer: crate::gpu_timer::GpuTimer::default(),
            scratch: FrameScratch::default(),
            cull: crate::cull::CullSettings::default(),
            interior: None,
            velocity,
            taa: crate::pass::taa::TaaPass::new(device),
            temporal: Default::default(),
            secondary_temporal: Default::default(),
            render_origin: glam::DVec3::ZERO,
            moving: Vec::new(),
            morphed: Default::default(),
            jittered: None,
            lod_bias: 0.0,
            hdr_frame: [0.0, 1.0, 1.0, 0.0],
            ctx,
        })
    }

    /// The adapter in use.
    pub fn adapter_summary(&self) -> &AdapterSummary {
        self.ctx.adapter_summary()
    }

    /// GPU memory held through wgpu's allocator: bytes in live allocations and bytes of
    /// the memory blocks reserved for them; `None` when the backend does not report it
    /// (memory reports, `documentation/architecture.md` "Memory").
    pub fn gpu_memory(&self) -> Option<(u64, u64)> {
        self.ctx
            .device
            .generate_allocator_report()
            .map(|r| (r.total_allocated_bytes, r.total_reserved_bytes))
    }

    /// The live GPU allocations by resource label, largest total first (bytes, count);
    /// `None` when the backend does not report them.
    pub fn gpu_allocations(&self) -> Option<Vec<(String, u64, usize)>> {
        let report = self.ctx.device.generate_allocator_report()?;
        let mut by: std::collections::HashMap<String, (u64, usize)> =
            std::collections::HashMap::new();
        for a in report.allocations {
            let e = by.entry(a.name).or_default();
            e.0 += a.size;
            e.1 += 1;
        }
        let mut out: Vec<_> = by.into_iter().map(|(k, (b, n))| (k, b, n)).collect();
        out.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        Some(out)
    }

    /// MSAA sample count actually used.
    pub fn msaa_samples(&self) -> u32 {
        self.samples
    }

    /// The MSAA sample counts this adapter supports for the frame's HDR and depth targets
    /// (ascending, always starting with 1).
    pub fn msaa_supported(&self) -> Vec<u32> {
        Self::supported_msaa(&self.ctx.adapter)
    }

    /// The supported count for a wanted one (the next lower supported; a warning when it
    /// differs).
    fn usable_msaa(adapter: &wgpu::Adapter, wanted: u32) -> u32 {
        let wanted = wanted.clamp(1, 8).next_power_of_two();
        let samples = Self::supported_msaa(adapter)
            .into_iter()
            .rev()
            .find(|&n| n <= wanted)
            .unwrap_or(1);
        if samples != wanted {
            tracing::warn!("MSAA {wanted}x not supported for the HDR target; using {samples}x");
        }
        samples
    }

    fn supported_msaa(adapter: &wgpu::Adapter) -> Vec<u32> {
        // Without the adapter's own format features only the guaranteed counts are valid.
        let own = adapter
            .features()
            .contains(wgpu::Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES);
        [1, 2, 4, 8]
            .into_iter()
            .filter(|&n| {
                n == 1
                    || ((own || n == 4)
                        && supports_samples(adapter, HDR_FORMAT, n)
                        && supports_samples(adapter, DEPTH_FORMAT, n))
            })
            .collect()
    }

    pub(crate) fn context(&self) -> &GpuContext {
        &self.ctx
    }
}
