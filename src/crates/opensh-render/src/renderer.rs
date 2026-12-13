//! The renderer: resource upload, the frame (CPU preparation, then the passes of
//! [`crate::pass`]) and the two output targets (offscreen image with readback, window
//! surface) sharing one drawing path.

use std::time::{Duration, Instant};

use glam::Mat4;
use wgpu::util::DeviceExt;

use crate::RenderError;
use crate::batch::{DrawItem, PassKind, PipelineKey, build_batches};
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
use crate::handle::{Handle, Slots};
use crate::hullwater::{self, HullWaterFrame, HullWaterState};
use crate::interior::{InteriorFrame, InteriorMode};
use crate::launch::{self, LaunchFrame, LaunchState};
use crate::mipmap;
use crate::ocean::{OceanFrame, OceanSettings, WaterLook};
use crate::pass::bloom::BloomPass;
use crate::pass::effects::EffectsPass;
use crate::pass::exposure::ExposurePass;
use crate::pass::forward::ForwardPass;
use crate::pass::ocean::OceanPass;
use crate::pass::precip::PrecipPass;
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

mod secondary;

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
    /// MSAA sample count: 1 or 4 (4 is used only if the adapter supports it for the HDR and
    /// depth formats; otherwise 1 with a warning).
    pub msaa_samples: u32,
    /// Sun shadow quality (change later with [`Renderer::set_shadow_settings`]).
    pub shadows: ShadowSettings,
    /// Bloom (change later with [`Renderer::set_bloom_settings`]).
    pub bloom: BloomSettings,
}

impl Default for RendererOptions {
    fn default() -> Self {
        Self {
            context: ContextOptions::default(),
            msaa_samples: 4,
            shadows: ShadowSettings::default(),
            bloom: BloomSettings::default(),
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
    /// Instances drawn.
    pub instances: u32,
    /// Triangles submitted.
    pub triangles: u64,
    /// CPU time spent recording and submitting the frame (µs), excluding readback.
    pub cpu_micros: u64,
    /// Window frames: time waiting for the next swap-chain image (µs; the GPU or the
    /// display's refresh holding the CPU back).
    pub acquire_micros: u64,
    /// Window frames: time to submit the commands and present (µs).
    pub present_micros: u64,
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
    /// The 2D interface layer ([`Self::set_ui`]).
    ui: Ui2dPass,
    ocean: OceanPass,
    terrain: TerrainPass,
    effects_pass: EffectsPass,
    precip: PrecipPass,
    /// Weather, night sky and their settings ([`Self::set_weather`]).
    weather: WeatherState,
    /// The cloud map (`weather::cloud_map`) and its repeat sampler, in the frame group.
    cloud_map: wgpu::TextureView,
    cloud_sampler: wgpu::Sampler,
    /// The effects of the following frames ([`Self::set_effects`]).
    effects: EffectsState,
    effects_settings: EffectsSettings,
    /// Damaged ships of the following frames ([`Self::set_ships`]).
    ships: ShipsState,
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
    textures: Slots<TextureKind, GpuTexture>,
    materials: Slots<MaterialKind, GpuMaterial>,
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
    /// Sanitized; `Manual` when the adapter lacks compute shaders.
    exposure: ExposureSettings,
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
}

fn supports_samples(adapter: &wgpu::Adapter, format: wgpu::TextureFormat, n: u32) -> bool {
    adapter
        .get_texture_format_features(format)
        .flags
        .sample_count_supported(n)
}

fn create_sampler(device: &wgpu::Device, mode: wgpu::AddressMode) -> wgpu::Sampler {
    device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("material sampler"),
        address_mode_u: mode,
        address_mode_v: mode,
        address_mode_w: mode,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::MipmapFilterMode::Linear,
        anisotropy_clamp: 16,
        ..Default::default()
    })
}

impl Renderer {
    /// Creates the GPU context and all fixed resources (no window needed).
    pub fn new(options: RendererOptions) -> Result<Self, RenderError> {
        let ctx = GpuContext::new(options.context)?;
        let device = &ctx.device;
        let mut samples = options.msaa_samples.max(1);
        if samples > 1
            && !(supports_samples(&ctx.adapter, HDR_FORMAT, samples)
                && supports_samples(&ctx.adapter, DEPTH_FORMAT, samples))
        {
            tracing::warn!("MSAA {samples}x not supported for the HDR target; using 1x");
            samples = 1;
        }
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
        let ui = Ui2dPass::new(device, &ctx.queue);
        let ocean = OceanPass::new(device, &ctx.queue, forward.frame_layout(), samples);
        let terrain = TerrainPass::new(device, &ctx.queue, forward.frame_layout(), samples);
        let effects_pass = EffectsPass::new(device, &ctx.queue, forward.frame_layout(), samples);
        let precip = PrecipPass::new(device, forward.frame_layout(), samples);
        let cloud_view = Self::upload_data_texture_view(&ctx, &cloud_map(None, None));
        let cloud_sampler = create_sampler(device, wgpu::AddressMode::Repeat);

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
            (&cloud_view, &cloud_sampler),
        );
        let instance_buffer = Self::create_instance_buffer(device, 256);
        let sampler_repeat = create_sampler(device, wgpu::AddressMode::Repeat);
        let sampler_clamp = create_sampler(device, wgpu::AddressMode::ClampToEdge);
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
            tonemap,
            ui,
            ocean,
            terrain,
            effects_pass,
            precip,
            weather: WeatherState::default(),
            cloud_map: cloud_view,
            cloud_sampler,
            effects: EffectsState::default(),
            effects_settings: EffectsSettings::default(),
            ships: ShipsState::default(),
            combat: CombatState::default(),
            screws: ScrewsState::default(),
            launches: LaunchState::default(),
            hull_water: HullWaterState::default(),
            meshes: Slots::default(),
            textures: Slots::default(),
            materials: Slots::default(),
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
            interior: None,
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

    /// Sun shadow settings in use (clamped to what is supported).
    pub fn shadow_settings(&self) -> ShadowSettings {
        self.shadow.settings()
    }

    /// Changes the sun shadow quality; reallocates the shadow map when its size or cascade
    /// count changes.
    pub fn set_shadow_settings(&mut self, settings: ShadowSettings) {
        if self.shadow.set_settings(&self.ctx.device, settings) {
            self.rebuild_frame_bind_group();
        }
    }

    fn rebuild_frame_bind_group(&mut self) {
        self.frame_bind_group = Self::frame_bind_group(
            &self.ctx.device,
            self.forward.frame_layout(),
            &self.frame_buffer,
            &self.shadow,
            &self.sky_luts,
            (&self.cloud_map, &self.cloud_sampler),
        );
    }

    fn frame_bind_group(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        frame_buffer: &wgpu::Buffer,
        shadow: &ShadowPass,
        sky: &SkyLuts,
        (clouds, cloud_sampler): (&wgpu::TextureView, &wgpu::Sampler),
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("frame"),
            layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: frame_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(shadow.array_view()),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(shadow.sampler()),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&sky.transmittance),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(&sky.multi_scattering),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::Sampler(&sky.sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: wgpu::BindingResource::TextureView(clouds),
                },
                wgpu::BindGroupEntry {
                    binding: 7,
                    resource: wgpu::BindingResource::Sampler(cloud_sampler),
                },
            ],
        })
    }

    /// Bloom settings in use.
    pub fn bloom_settings(&self) -> BloomSettings {
        self.bloom
    }

    /// Changes the bloom; the chain is rebuilt on the next frame when its level count
    /// changes.
    pub fn set_bloom_settings(&mut self, settings: BloomSettings) {
        self.bloom = settings;
    }

    /// Blurs the 3D scene (not the interface layer or overlay) by this radius in pixels
    /// (0 = off): the periscope view in motion.
    pub fn set_scene_blur(&mut self, radius: f32) {
        self.scene_blur = radius.max(0.0);
    }

    /// Exposure settings in use (sanitized; `Manual` if auto-exposure is unsupported).
    pub fn exposure_settings(&self) -> ExposureSettings {
        self.exposure
    }

    /// Changes the exposure control (default: [`ExposureSettings::default`], auto). Without
    /// compute shaders on the adapter, auto falls back to manual with a warning. Switching
    /// the mode forgets the adapted exposure (the next auto frame snaps).
    pub fn set_exposure_settings(&mut self, settings: ExposureSettings) {
        let mut s = settings.sanitized();
        if s.is_auto() && !self.exposure_pass.supported() {
            tracing::warn!("auto-exposure needs compute shaders; using manual exposure");
            s.mode = crate::exposure::ExposureMode::Manual;
        }
        if s.mode != self.exposure.mode {
            self.exposure_pass.reset(&self.ctx.queue);
        }
        self.exposure = s;
    }

    /// Forgets the adapted exposure, so the next auto frame snaps to its target (after a
    /// cut or a scene change).
    pub fn reset_exposure(&mut self) {
        self.exposure_pass.reset(&self.ctx.queue);
    }

    /// The auto-exposure state after the last frame (blocking GPU readback: for tests and
    /// tools, not per frame). `None` in manual mode or before the first auto frame.
    pub fn read_exposure(&self) -> Result<Option<ExposureReading>, RenderError> {
        if !self.exposure.is_auto() {
            return Ok(None);
        }
        self.exposure_pass.read(&self.ctx.device, &self.ctx.queue)
    }

    /// Sets (or with `None` removes) the sea surface drawn in every following frame
    /// (`documentation/rendering/ocean.md`, "Ocean"). Call it each frame with the wave grids for
    /// that frame's time; it uploads them (and their mips) at once. `frame.origin` places
    /// the local frame in the world, so the waves stay fixed in the world wherever the
    /// camera is. On an input error the previous surface is kept.
    pub fn set_ocean(&mut self, frame: Option<&OceanFrame<'_>>) -> Result<(), RenderError> {
        self.ocean
            .set(&self.ctx.device, &self.ctx.queue, frame)
            .map_err(RenderError::from)
    }

    /// Ocean quality in use.
    pub fn ocean_settings(&self) -> OceanSettings {
        self.ocean.settings()
    }

    /// Changes the ocean quality (clamped; the grid is rebuilt on the next frame).
    pub fn set_ocean_settings(&mut self, settings: OceanSettings) {
        self.ocean.set_settings(settings);
    }

    /// Water colours and reflectance in use.
    pub fn water_look(&self) -> WaterLook {
        self.ocean.look()
    }

    /// Sets the sea's colours and reflectance (clamped; `documentation/rendering/ocean.md`,
    /// "Ocean", "Water look"); kept until changed. The game sets them from the data's
    /// environment tables as the sun moves.
    pub fn set_water_look(&mut self, look: WaterLook) {
        self.ocean.set_look(look);
    }

    /// Texel format of the ocean grids on the GPU (`Rgba32Float` when the adapter filters
    /// it, else `Rgba16Float`).
    pub fn ocean_texture_format(&self) -> wgpu::TextureFormat {
        self.ocean.texture_format()
    }

    /// Uploads (or replaces) a terrain tile under `desc.id` (`documentation/rendering/terrain.md`,
    /// "Terrain"). Tiles stay until removed; [`Self::set_terrain`] picks which are drawn.
    pub fn add_terrain_tile(&mut self, desc: &TerrainTileDesc<'_>) -> Result<(), RenderError> {
        self.terrain
            .add_tile(&self.ctx.device, desc)
            .map_err(RenderError::from)
    }

    /// Frees a terrain tile; `false` if the id is unknown.
    pub fn remove_terrain_tile(&mut self, id: u64) -> bool {
        self.terrain.remove_tile(id)
    }

    /// Frees every terrain tile.
    pub fn clear_terrain_tiles(&mut self) {
        self.terrain.clear_tiles();
    }

    /// Number of uploaded terrain tiles.
    pub fn terrain_tile_count(&self) -> usize {
        self.terrain.tile_count()
    }

    /// Sets (or with `None` removes) the terrain drawn in every following frame: which
    /// uploaded tiles, and where the local frame's origin is in the world (call it each
    /// frame with the camera's frame; the list is copied).
    pub fn set_terrain(&mut self, frame: Option<&TerrainFrame<'_>>) {
        self.terrain.set_frame(frame);
    }

    /// Sets the terrain's ground textures and type table (replaces the flat default).
    pub fn set_terrain_look(&mut self, look: &TerrainLook) -> Result<(), RenderError> {
        self.terrain
            .set_look(&self.ctx.device, &self.ctx.queue, look)
            .map_err(RenderError::from)
    }

    /// Terrain quality in use.
    pub fn terrain_settings(&self) -> TerrainSettings {
        self.terrain.settings()
    }

    /// Changes the terrain quality (clamped).
    pub fn set_terrain_settings(&mut self, settings: TerrainSettings) {
        self.terrain.set_settings(&self.ctx.queue, settings);
    }

    /// Sets (or with `None` clears) the effects drawn in every following frame: wakes on
    /// the sea, explosions, water columns, smoke and fire (`documentation/rendering/effects.md`,
    /// "Effects"). Call it each frame with that frame's state; it copies the input (entries
    /// with non-finite values are dropped). Nothing accumulates between calls: the picture
    /// is a function of this input alone, so headless frames are deterministic.
    pub fn set_effects(&mut self, frame: Option<&EffectsFrame<'_>>) {
        self.effects = frame.map(EffectsState::from_frame).unwrap_or_default();
    }

    /// Effects quality in use.
    pub fn effects_settings(&self) -> EffectsSettings {
        self.effects_settings
    }

    /// Changes the effects quality (clamped). [`EffectsSettings::OFF`] draws frames exactly
    /// as without effects.
    pub fn set_effects_settings(&mut self, settings: EffectsSettings) {
        self.effects_settings = settings.sanitized();
    }

    /// Sets (or with `None` clears) the damaged, burning and sinking ships of every
    /// following frame (call every frame): fires with their light and soot, waterline foam,
    /// bubbles, boils, oil slicks and wet hulls ("Sinking ships"). Pose the ships' parts
    /// with [`crate::sinking::ShipVisual::part_pose`] and draw debris at
    /// [`crate::sinking::ShipVisual::debris`] yourself. [`EffectsSettings::particles`]
    /// and `wakes` switch the particles and the sea patches as for [`Self::set_effects`].
    pub fn set_ships(&mut self, frame: Option<&ShipsFrame<'_>>) {
        self.ships = frame.map(ShipsState::from_frame).unwrap_or_default();
    }

    /// Sets (or with `None` clears) the gunfire and air combat of every following frame
    /// (call every frame; `documentation/rendering/gunfire.md`, "Gunfire and air combat"): muzzle
    /// flashes, tracers, splashes, flak bursts, falling stores, propeller discs, smoking
    /// aircraft and crashes, each a function of its start time and the frame's clock.
    /// [`EffectsSettings::particles`] switches them (and their flashes' light) off.
    pub fn set_combat(&mut self, frame: Option<&CombatFrame<'_>>) {
        self.combat = frame.map(CombatState::from_frame).unwrap_or_default();
    }

    /// Sets (or with `None` clears) the propellers of every following frame (call every
    /// frame; `documentation/rendering/propeller-wash.md`, "Propeller wash"): cavitation bubbles at the
    /// blade tips, a spiral bubble trail streaming aft, a milky haze and, where a shallow
    /// screw churns the sea, a boil of foam and spray. Nothing accumulates between frames.
    /// [`EffectsSettings::particles`] gates the bubbles and spray, [`EffectsSettings::wakes`]
    /// the foam.
    pub fn set_screws(&mut self, frame: Option<&ScrewsFrame<'_>>) {
        self.screws = frame.map(ScrewsState::from_frame).unwrap_or_default();
    }

    /// Sets (or with `None` clears) the torpedo launches of every following frame (call
    /// every frame; `documentation/rendering/moving-parts.md`, "Torpedo launches"): the puff and burst
    /// of bubbles at the tube mouth and the stream back to it from the leaving torpedo.
    /// [`EffectsSettings::particles`] switches them.
    pub fn set_launches(&mut self, frame: Option<&LaunchFrame<'_>>) {
        self.launches = frame.map(LaunchState::from_frame).unwrap_or_default();
    }

    /// Sets (or with `None` clears) the hulls in the water of every following frame (call
    /// every frame; `documentation/rendering/hulls-in-water.md`, "Hulls in the water"): the sea deforms
    /// round each hull (bow wave, trough, stern wave, diverging crests), wells up over a
    /// surfacing hull, drains off its deck and rings out, and washes over a diving one.
    /// Nothing accumulates between frames (each hull says how long ago its deck crossed
    /// the sea level). Drawn only with a sea; [`EffectsSettings::wakes`] switches it,
    /// [`EffectsSettings::particles`] the water pouring off the deck.
    pub fn set_hull_water(&mut self, frame: Option<&HullWaterFrame<'_>>) {
        self.hull_water = frame.map(HullWaterState::from_frame).unwrap_or_default();
    }

    /// Sets (or with `None` clears) interior mode for every following frame
    /// (`documentation/rendering/interiors.md`, "Interiors"; build the frame with
    /// [`crate::InteriorView::prepare`]). While set, frames draw only the instances: no
    /// sky, sea, terrain, weather, shadows, wakes, ship effects, combat, particles or
    /// precipitation (their state is kept for when the mode is cleared). The lamps light
    /// the scene as point lights, materials' emissive colour is tinted by the glow colour
    /// and the room fog darkens the far end.
    pub fn set_interior(&mut self, frame: Option<&InteriorFrame<'_>>) {
        self.interior = frame.map(InteriorMode::from_frame);
    }

    /// Replaces a particle sprite with a texture (e.g. the data's smoke, flame or bubble
    /// textures; any size, resampled to 128²), `mode` telling how its pixels give the
    /// coverage; `None` restores the procedural sprite.
    pub fn set_effect_sprite(
        &mut self,
        sprite: EffectSprite,
        texture: Option<(&TextureData, SpriteAlpha)>,
    ) {
        let pixels = texture.map(|(t, mode)| {
            crate::effects::sprites::sprite_from_texture(t.width, t.height, &t.pixels, mode)
        });
        self.effects_pass
            .set_sprite(&self.ctx.queue, sprite.layer(), pixels.as_deref());
    }

    /// Replaces the foam pattern of wakes with a texture (e.g. a foam texture from the
    /// user's data; it tiles about every 9 m and the mean of RGB × alpha is the pattern), or
    /// with `None` restores the procedural one.
    pub fn set_wake_foam_texture(
        &mut self,
        texture: Option<&TextureData>,
    ) -> Result<(), RenderError> {
        self.ocean
            .set_foam_texture(&self.ctx.device, &self.ctx.queue, texture)
            .map_err(RenderError::from)
    }

    /// Sets (or with `None` clears) the weather of every following frame
    /// (`documentation/rendering/weather.md`, "Weather and night"): fog and haze, the cloud deck and
    /// its shadows, rain or snow, wet surfaces. Call it each frame (it is a copy; the
    /// clock in [`Weather::time_s`] animates the rain and drifts the clouds). The frame's
    /// [`crate::Lighting`] stays the clear-sky one: the renderer derives the light under
    /// the clouds from it.
    pub fn set_weather(&mut self, weather: Option<&Weather>) {
        self.weather.weather = weather.copied();
    }

    /// The weather in use.
    pub fn weather(&self) -> Option<Weather> {
        self.weather.weather
    }

    /// Sets (or with `None` clears) the moon and the stars: moonlight, the moon's disc with
    /// its phase (from the moon's and the frame's sun direction), the night sky's glow and
    /// the star field.
    pub fn set_night_sky(&mut self, night: Option<&NightSky>) {
        self.weather.night = night.copied();
    }

    /// Weather quality in use.
    pub fn weather_settings(&self) -> WeatherSettings {
        self.weather.settings
    }

    /// Changes the weather quality (clamped).
    pub fn set_weather_settings(&mut self, settings: WeatherSettings) {
        self.weather.set_settings(settings);
    }

    /// Replaces the procedural cloud map with one built from the data's cloud textures
    /// (`weather::cloud_map`: the broken-cloud texture's alpha is the density, the
    /// overcast one's brightness the detail); `None` for either keeps that part procedural.
    pub fn set_cloud_textures(
        &mut self,
        broken: Option<&TextureData>,
        overcast: Option<&TextureData>,
    ) -> Result<(), RenderError> {
        for t in [broken, overcast].into_iter().flatten() {
            t.validate()?;
        }
        self.cloud_map = Self::upload_data_texture_view(&self.ctx, &cloud_map(broken, overcast));
        self.rebuild_frame_bind_group();
        Ok(())
    }

    /// Bloom chain levels for an output size under the current settings (0 = off).
    fn bloom_levels(&self, width: u32, height: u32) -> u32 {
        if self.bloom.enabled() {
            chain_levels(width, height, self.bloom.levels)
        } else {
            0
        }
    }

    /// Counters of the last frame.
    pub fn last_frame_stats(&self) -> FrameStats {
        self.stats
    }

    /// Turns GPU timing of the main frame's passes on or off (`gpu_timer`); `false` when
    /// asked on but the device has no timestamp queries (nothing is timed then).
    pub fn set_gpu_timing(&mut self, on: bool) -> bool {
        self.gpu_timer.enable(&self.ctx.device, &self.ctx.queue, on)
    }

    /// The newest GPU pass times (a frame or two old), while GPU timing is on.
    pub fn gpu_times(&self) -> Option<crate::gpu_timer::GpuTimes> {
        self.gpu_timer.latest().filter(|_| self.gpu_timer.enabled())
    }

    pub(crate) fn context(&self) -> &GpuContext {
        &self.ctx
    }

    fn create_instance_buffer(device: &wgpu::Device, capacity: u64) -> wgpu::Buffer {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("instances"),
            size: capacity * std::mem::size_of::<InstanceRaw>() as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    // ---- resources -------------------------------------------------------------------

    /// Uploads a mesh.
    pub fn add_mesh(&mut self, mesh: &MeshData) -> Result<MeshHandle, RenderError> {
        mesh.validate()?;
        Ok(self.add_mesh_raw(&mesh.label, &interleave(mesh), &mesh.indices, mesh.bounds()))
    }

    /// Rewrites the vertices of an uploaded mesh (animated meshes: crew bodies and faces).
    /// The mesh must have as many vertices as when it was uploaded; its indices stay.
    /// `false` for a stale handle, a different vertex count or invalid data.
    pub fn write_mesh(&mut self, h: MeshHandle, mesh: &MeshData) -> bool {
        if mesh.validate().is_err() {
            return false;
        }
        let Some(gpu) = self.meshes.get_mut(h) else {
            return false;
        };
        let vertices = interleave(mesh);
        let bytes: &[u8] = bytemuck::cast_slice(&vertices);
        if bytes.len() as u64 != gpu.vertices.size() {
            return false;
        }
        self.ctx.queue.write_buffer(&gpu.vertices, 0, bytes);
        gpu.bounds = mesh.bounds();
        true
    }

    fn add_mesh_raw(
        &mut self,
        label: &str,
        vertices: &[crate::gpu::Vertex],
        indices: &[u32],
        bounds: Aabb,
    ) -> MeshHandle {
        let device = &self.ctx.device;
        let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(label),
            contents: bytemuck::cast_slice(vertices),
            // COPY_DST: animated meshes are rewritten in place (`write_mesh`).
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        });
        let index_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(label),
            contents: bytemuck::cast_slice(indices),
            usage: wgpu::BufferUsages::INDEX,
        });
        self.meshes.insert(GpuMesh {
            vertices: vertex_buffer,
            indices: index_buffer,
            index_count: indices.len() as u32,
            bounds,
        })
    }

    fn upload_texture_view(
        ctx: &GpuContext,
        t: &TextureData,
        alpha: mipmap::AlphaUse,
    ) -> wgpu::TextureView {
        let mips = mipmap::generate_with(t.width, t.height, &t.pixels, t.color_space, alpha);
        Self::upload_texture_mips(ctx, t, &mips)
    }

    /// A linear data texture whose mips average every channel independently
    /// ([`mipmap::generate_unweighted`]; the cloud map).
    fn upload_data_texture_view(ctx: &GpuContext, t: &TextureData) -> wgpu::TextureView {
        let mips = mipmap::generate_unweighted(t.width, t.height, &t.pixels);
        Self::upload_texture_mips(ctx, t, &mips)
    }

    fn upload_texture_mips(
        ctx: &GpuContext,
        t: &TextureData,
        mips: &[mipmap::MipLevel],
    ) -> wgpu::TextureView {
        let format = match t.color_space {
            ColorSpace::Srgb => wgpu::TextureFormat::Rgba8UnormSrgb,
            ColorSpace::Linear => wgpu::TextureFormat::Rgba8Unorm,
        };
        let levels = mipmap::mip_count(t.width, t.height);
        let texture = ctx.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(&t.label),
            size: wgpu::Extent3d {
                width: t.width,
                height: t.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: levels,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let write = |level: u32, w: u32, h: u32, data: &[u8]| {
            ctx.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &texture,
                    mip_level: level,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                data,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(w * 4),
                    rows_per_image: Some(h),
                },
                wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
            );
        };
        write(0, t.width, t.height, &t.pixels);
        for (i, m) in mips.iter().enumerate() {
            write(i as u32 + 1, m.width, m.height, &m.pixels);
        }
        texture.create_view(&wgpu::TextureViewDescriptor::default())
    }

    /// Uploads a texture and generates its full mip chain, its alpha taken as coverage
    /// ([`mipmap::AlphaUse::Coverage`]; see [`Renderer::add_texture_as`]).
    pub fn add_texture(&mut self, texture: &TextureData) -> Result<TextureHandle, RenderError> {
        self.add_texture_as(texture, mipmap::AlphaUse::Coverage)
    }

    /// Uploads a texture and generates its full mip chain, filtered for what its alpha
    /// means (scene uploads take it from the materials, [`SceneDesc::texture_alpha_uses`]).
    pub fn add_texture_as(
        &mut self,
        texture: &TextureData,
        alpha: mipmap::AlphaUse,
    ) -> Result<TextureHandle, RenderError> {
        texture.validate()?;
        let view = Self::upload_texture_view(&self.ctx, texture, alpha);
        Ok(self.textures.insert(GpuTexture { view }))
    }

    /// Creates a material. Textures stay alive while a material uses them, even if removed.
    pub fn add_material(
        &mut self,
        m: &MaterialDesc<TextureHandle>,
    ) -> Result<MaterialHandle, RenderError> {
        let resolve = |r: &Option<crate::TextureRef<TextureHandle>>| -> Result<_, RenderError> {
            Ok(match r {
                Some(r) => {
                    let t = self
                        .textures
                        .get(r.texture)
                        .ok_or_else(|| RenderError::StaleHandle(format!("{:?}", r.texture)))?;
                    let s = match r.address {
                        AddressMode::Repeat => &self.sampler_repeat,
                        AddressMode::ClampToEdge => &self.sampler_clamp,
                    };
                    (&t.view, s)
                }
                None => (&self.white_srgb, &self.sampler_repeat),
            })
        };
        let (base_view, base_sampler) = resolve(&m.base_color_texture)?;
        let (light_view, light_sampler) = resolve(&m.light_map)?;
        let (pass, cutoff) = match m.alpha_mode {
            AlphaMode::Opaque => (PassKind::Opaque, 0.0),
            AlphaMode::Mask { cutoff } => (PassKind::Mask, cutoff),
            AlphaMode::Blend => (PassKind::Blend, 0.0),
        };
        let uniforms = MaterialUniforms {
            base_color: m.base_color_factor.to_array(),
            params: [m.roughness, m.metallic, cutoff, 0.0],
            emissive: m.emissive.extend(0.0).to_array(),
        };
        let device = &self.ctx.device;
        let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(&m.label),
            contents: bytemuck::bytes_of(&uniforms),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(&m.label),
            layout: self.forward.material_layout(),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(base_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(base_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(light_view),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::Sampler(light_sampler),
                },
            ],
        });
        Ok(self.materials.insert(GpuMaterial {
            bind_group,
            pass,
            double_sided: m.double_sided,
        }))
    }

    /// Frees a mesh; returns `false` for a stale handle.
    pub fn remove_mesh(&mut self, h: MeshHandle) -> bool {
        self.meshes.remove(h).is_some()
    }

    /// Frees a texture (materials using it keep it alive); `false` for a stale handle.
    pub fn remove_texture(&mut self, h: TextureHandle) -> bool {
        self.textures.remove(h).is_some()
    }

    /// Frees a material; returns `false` for a stale handle.
    pub fn remove_material(&mut self, h: MaterialHandle) -> bool {
        self.materials.remove(h).is_some()
    }

    /// Validates and uploads a whole scene description.
    pub fn upload_scene(&mut self, scene: &SceneDesc) -> Result<UploadedScene, RenderError> {
        scene.validate()?;
        let textures = scene
            .textures
            .iter()
            .zip(scene.texture_alpha_uses())
            .map(|(t, alpha)| self.add_texture_as(t, alpha))
            .collect::<Result<Vec<_>, _>>()?;
        let meshes = scene
            .meshes
            .iter()
            .map(|m| self.add_mesh(m))
            .collect::<Result<Vec<_>, _>>()?;
        let mut materials = Vec::with_capacity(scene.materials.len());
        for m in &scene.materials {
            let mapped = m.clone().try_map_textures(|i| {
                textures.get(i).copied().ok_or(SceneError::BadIndex {
                    what: "texture",
                    index: i,
                    count: textures.len(),
                })
            })?;
            materials.push(self.add_material(&mapped)?);
        }
        let instances = scene
            .instances
            .iter()
            .map(|i| DrawInstance {
                mesh: meshes[i.mesh],
                material: materials[i.material],
                transform: i.transform,
            })
            .collect();
        Ok(UploadedScene {
            meshes,
            textures,
            materials,
            instances,
            lighting: scene.lighting,
            bounds: scene.bounds(),
        })
    }

    /// Advances an incremental upload by whole resources (a texture, a mesh or a material
    /// each) until `budget` has elapsed; always at least one resource, so it terminates.
    /// Returns the scene once every resource exists (instances only exist then, so nothing
    /// shows half-built), else `None` with the step's cost in the second field. Call once
    /// per frame with a few milliseconds; prepare with [`SceneUpload::prepare`] on a worker.
    ///
    /// Resources already created are freed by [`Renderer::cancel_scene_upload`].
    pub fn step_scene_upload(
        &mut self,
        upload: &mut SceneUpload,
        budget: Duration,
    ) -> Result<(Option<UploadedScene>, UploadStep), RenderError> {
        let start = Instant::now();
        let mut items = 0;
        while !upload.is_complete() && (items == 0 || start.elapsed() < budget) {
            self.upload_next_item(upload)?;
            items += 1;
        }
        let scene = upload.is_complete().then(|| Self::finish_upload(upload));
        Ok((
            scene,
            UploadStep {
                items,
                elapsed: start.elapsed(),
            },
        ))
    }

    fn upload_next_item(&mut self, up: &mut SceneUpload) -> Result<(), RenderError> {
        let (nt, nm) = (up.desc.textures.len(), up.desc.meshes.len());
        if up.textures.len() < nt {
            let i = up.textures.len();
            let t = &mut up.desc.textures[i];
            let view = Self::upload_texture_mips(&self.ctx, t, &up.mips[i]);
            // The CPU copies are no longer needed.
            t.pixels = Vec::new();
            up.mips[i] = Vec::new();
            up.textures.push(self.textures.insert(GpuTexture { view }));
        } else if up.meshes.len() < nm {
            let i = up.meshes.len();
            let (verts, bounds) = std::mem::replace(&mut up.vertices[i], (Vec::new(), Aabb::EMPTY));
            let m = &up.desc.meshes[i];
            let h = self.add_mesh_raw(&m.label, &verts, &m.indices, bounds);
            up.meshes.push(h);
        } else {
            let m = &up.desc.materials[up.materials.len()];
            let textures = &up.textures;
            let mapped = m.clone().try_map_textures(|i| {
                textures.get(i).copied().ok_or(SceneError::BadIndex {
                    what: "texture",
                    index: i,
                    count: textures.len(),
                })
            })?;
            let h = self.add_material(&mapped)?;
            up.materials.push(h);
        }
        Ok(())
    }

    fn finish_upload(up: &mut SceneUpload) -> UploadedScene {
        let instances = up
            .desc
            .instances
            .iter()
            .map(|i| DrawInstance {
                mesh: up.meshes[i.mesh],
                material: up.materials[i.material],
                transform: i.transform,
            })
            .collect();
        UploadedScene {
            meshes: std::mem::take(&mut up.meshes),
            textures: std::mem::take(&mut up.textures),
            materials: std::mem::take(&mut up.materials),
            instances,
            lighting: up.desc.lighting,
            bounds: up.bounds,
        }
    }

    /// Frees what an unfinished (or abandoned) incremental upload created so far.
    pub fn cancel_scene_upload(&mut self, upload: SceneUpload) {
        for h in upload.materials {
            self.remove_material(h);
        }
        for h in upload.meshes {
            self.remove_mesh(h);
        }
        for h in upload.textures {
            self.remove_texture(h);
        }
    }

    /// Frees everything an [`UploadedScene`] owns.
    pub fn release_scene(&mut self, scene: UploadedScene) {
        for h in scene.materials {
            self.remove_material(h);
        }
        for h in scene.meshes {
            self.remove_mesh(h);
        }
        for h in scene.textures {
            self.remove_texture(h);
        }
    }

    // ---- frame -----------------------------------------------------------------------

    fn ensure_targets(&mut self, width: u32, height: u32) {
        let levels = self.bloom_levels(width, height);
        if let Some(t) = &self.targets
            && (t.width, t.height) == (width, height)
            && t.bloom.as_ref().map_or(0, |b| b.views.len() as u32) == levels
        {
            return;
        }
        let device = &self.ctx.device;
        self.targets = Some(FrameTargets::new(
            device,
            (width, height),
            self.samples,
            levels,
            |hdr| {
                self.bloom_pass
                    .chain(device, hdr, width, height, levels, &self.linear_clamp)
            },
            |hdr| self.exposure_pass.bind_group(device, hdr),
            |hdr, bloom| self.tonemap_bind_group(hdr, bloom),
        ));
    }

    fn tonemap_bind_group(
        &self,
        hdr: &wgpu::TextureView,
        bloom: Option<&wgpu::TextureView>,
    ) -> wgpu::BindGroup {
        self.tonemap.bind_group(
            &self.ctx.device,
            &TonemapInputs {
                hdr,
                bloom,
                overlay: &self.overlay_view,
                ui: self.ui.layer_view(),
                bloom_fallback: &self.white_srgb,
                sampler: &self.linear_clamp,
                exposure_state: self.exposure_pass.state(),
            },
        )
    }

    fn create_overlay_texture(device: &wgpu::Device, width: u32, height: u32) -> wgpu::Texture {
        device.create_texture(&wgpu::TextureDescriptor {
            label: Some("overlay"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        })
    }

    /// Sets (or with `None` clears) the 2D overlay drawn over every following frame:
    /// sRGB RGBA8 with straight alpha, aligned to the output's top-left corner (parts outside
    /// the output are ignored). Build one with [`crate::overlay::OverlayCanvas`]. Uploads
    /// once; frames reuse it until it is set again.
    pub fn set_overlay(&mut self, image: Option<&RgbaImage>) {
        let Some(image) = image.filter(|i| i.width > 0 && i.height > 0) else {
            self.overlay_size = (0, 0);
            return;
        };
        let size = (image.width, image.height);
        let current = self.overlay.size();
        if (current.width, current.height) != size {
            self.overlay = Self::create_overlay_texture(&self.ctx.device, size.0, size.1);
            self.overlay_view = self.overlay.create_view(&Default::default());
            if let Some(t) = &self.targets {
                let bg = self.tonemap_bind_group(&t.hdr, t.bloom.as_ref().map(|b| &b.views[0]));
                self.targets.as_mut().expect("checked").tonemap_bind_group = bg;
            }
        }
        self.ctx.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.overlay,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &image.pixels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(size.0 * 4),
                rows_per_image: Some(size.1),
            },
            self.overlay.size(),
        );
        self.overlay_size = size;
    }

    /// Uploads a 2D interface texture with its mip chain (level 0 first, RGBA8 sRGB with
    /// straight alpha, each level half the previous rounded down; e.g. `mipmap::generate`).
    pub fn add_ui_texture(
        &mut self,
        levels: &[mipmap::MipLevel],
    ) -> Result<UiTextureHandle, RenderError> {
        self.ui
            .add_texture(&self.ctx.device, &self.ctx.queue, levels)
    }

    /// Writes new pixels (`width`×`height` RGBA8 sRGB, straight alpha) into a 2D interface
    /// texture uploaded with one level, of the same size, and redraws the interface layer with it on the next frame (even when the
    /// interface set is unchanged). `false` (nothing written) for a stale handle, a mip
    /// chain or another size: free it and add a new one then.
    pub fn write_ui_texture(
        &mut self,
        handle: UiTextureHandle,
        size: (u32, u32),
        pixels: &[u8],
    ) -> bool {
        self.ui.write_texture(&self.ctx.queue, handle, size, pixels)
    }

    /// Frees a 2D interface texture; `false` if the handle was stale.
    pub fn remove_ui_texture(&mut self, handle: UiTextureHandle) -> bool {
        self.ui.remove_texture(handle)
    }

    /// Sets (or with `None` clears) the 2D interface drawn over every following frame,
    /// after tonemapping and under the debug overlay ([`crate::ui2d`]). The layer is drawn
    /// once by the next frame and reused until set again; call this whenever the interface
    /// changes. Images with removed textures are skipped.
    pub fn set_ui(&mut self, frame: Option<&UiFrame<'_>>) -> Result<(), RenderError> {
        let recreated = self.ui.set(&self.ctx.device, &self.ctx.queue, frame)?;
        self.ui_recreated(recreated);
        Ok(())
    }

    /// Sets the 2D commands drawn over every following interface frame's own (and alone,
    /// on a `width`×`height` layer, while no interface is set); empty removes them. For
    /// diagnostics panels that must show over whichever screen sets the interface.
    pub fn set_ui_top(
        &mut self,
        width: u32,
        height: u32,
        commands: &[UiCommand],
    ) -> Result<(), RenderError> {
        let recreated =
            self.ui
                .set_top(&self.ctx.device, &self.ctx.queue, (width, height), commands)?;
        self.ui_recreated(recreated);
        Ok(())
    }

    fn ui_recreated(&mut self, recreated: bool) {
        if recreated && let Some(t) = &self.targets {
            let bg = self.tonemap_bind_group(&t.hdr, t.bloom.as_ref().map(|b| &b.views[0]));
            self.targets.as_mut().expect("checked").tonemap_bind_group = bg;
        }
    }

    /// Records the whole frame into `encoder`, ending in `output`: CPU preparation, then
    /// the pass sequence. `view` is `Some` for a secondary view: its own targets, always
    /// outdoors, no shadows, exposure metering, bloom or interface.
    #[allow(clippy::too_many_arguments)]
    fn encode_frame(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        frame: &FrameDesc<'_>,
        output: &wgpu::TextureView,
        output_format: wgpu::TextureFormat,
        width: u32,
        height: u32,
        view: Option<ViewTargets<'_>>,
    ) -> Result<(), RenderError> {
        if width == 0 || height == 0 || width > MAX_OUTPUT_SIZE || height > MAX_OUTPUT_SIZE {
            return Err(RenderError::InvalidSize { width, height });
        }
        let start = Instant::now();
        let main = view.is_none();
        if main {
            self.ensure_targets(width, height);
        }

        // Resolve handles and order draws; collect the shadow casters' extent.
        let mut items = Vec::with_capacity(frame.instances.len());
        let mut casters = Aabb::EMPTY;
        for inst in frame.instances {
            let mat = self
                .materials
                .get(inst.material)
                .ok_or_else(|| RenderError::StaleHandle(format!("{:?}", inst.material)))?;
            let mesh = self
                .meshes
                .get(inst.mesh)
                .ok_or_else(|| RenderError::StaleHandle(format!("{:?}", inst.mesh)))?;
            if mat.pass != PassKind::Blend {
                casters = casters.union(mesh.bounds.transformed(inst.transform));
            }
            items.push(DrawItem {
                key: PipelineKey {
                    pass: mat.pass,
                    double_sided: mat.double_sided,
                },
                material: inst.material,
                mesh: inst.mesh,
                transform: inst.transform,
            });
        }
        let camera = frame.camera;
        let (transforms, batches) = build_batches(&items, camera.position);
        let aspect = width as f32 / height as f32;
        let indoor = main && self.interior.is_some();
        // The light under the weather and by the moon; the block for weather.wgsl.
        let (weather_lighting, weather_uniforms) = if indoor {
            (frame.lighting, WeatherUniforms::off())
        } else {
            self.weather.prepare(&frame.lighting)
        };
        let lighting = &weather_lighting;
        let shadow_settings = self.shadow.settings();
        let cascades = if main && !indoor && lighting.sun_color.max_element() > 0.0 {
            fit_cascades(
                &camera,
                aspect,
                lighting.direction_to_sun,
                &shadow_settings,
                casters,
            )
        } else {
            Vec::new()
        };

        let bloom_levels = match view {
            Some(v) => v.targets.bloom.as_ref(),
            None => self.targets.as_ref().and_then(|t| t.bloom.as_ref()),
        }
        .map_or(0, |b| b.views.len() as u32);

        // Upload per-frame data.
        let device = &self.ctx.device;
        let queue = &self.ctx.queue;
        let ocean = !indoor && self.ocean.prepare(device, queue, &camera, &frame.lighting);
        let terrain = !indoor && self.terrain.prepare(device, queue, &camera, aspect);
        // Effects: wakes into the ocean's uniforms, particles into the effects pass. None
        // indoors.
        let mut fx = self.effects_settings;
        if indoor {
            fx.particles = false;
            fx.wakes = false;
        }
        let (mut wake_uniforms, wakes) = if ocean && fx.wakes && !self.effects.wakes.is_empty() {
            wake::pack(
                &self.effects.wakes,
                camera.position,
                self.effects.time,
                fx.kelvin_waves,
            )
        } else {
            (WakeUniforms::default(), 0)
        };
        // Damaged ships: their fires, bubbles, sea patches, lights and wet hulls.
        let mut ships = if indoor || self.ships.is_empty() {
            sinking::Derived::default()
        } else {
            let level = if ocean {
                self.ocean.sea_level().unwrap_or(0.0)
            } else {
                0.0
            };
            sinking::derive(&self.ships, level, camera.position)
        };
        // Propeller wash: bubbles and spray as particle groups, foam boils as sea patches.
        let screws = if indoor || self.screws.is_empty() {
            screws::Derived::default()
        } else {
            let sea = &self.ocean;
            let level = sea.sea_level().unwrap_or(0.0);
            let surface = |x: f32, z: f32| sea.surface_height(x, z).unwrap_or(level);
            screws::derive(&self.screws, fx.particle_density, camera.position, &surface)
        };
        if fx.wakes {
            ships.patches.extend(screws.patches.iter().copied());
        }
        let mut patches = 0;
        if ocean && fx.wakes && !ships.patches.is_empty() {
            wake::pack_patches(&mut wake_uniforms, &ships.patches, camera.position);
            patches = ships.patches.len().min(sinking::MAX_PATCHES) as u32;
        }
        self.ocean
            .write_wakes(queue, &wake_uniforms, wakes + patches);
        // Hulls in the water: the height and foam map round the nearest hull.
        let hull_map = if ocean && fx.wakes && !self.hull_water.is_empty() {
            hullwater::build_map(&self.hull_water, camera.position)
        } else {
            None
        };
        self.ocean
            .write_hull_map(queue, hull_map.as_ref(), camera.position);
        // Gunfire and air combat: particle groups, and flashes among the fires' lights.
        let mut combat = if fx.particles && !self.combat.is_empty() {
            let view = combat::View {
                camera: camera.position,
                per_px: 2.0 * (0.5 * camera.fov_y).tan() / height as f32,
            };
            combat::derive(&self.combat, fx.particle_density, &view)
        } else {
            combat::Derived::default()
        };
        if fx.particles {
            combat.groups.extend(screws.groups);
            if !indoor && !self.launches.is_empty() {
                let density = fx.particle_density;
                combat
                    .groups
                    .extend(launch::particles(&self.launches, density));
            }
        }
        // Water pouring off the decks of hulls that have just surfaced.
        if ocean && fx.wakes && fx.particles && !self.hull_water.is_empty() {
            let sea = &self.ocean;
            let level = sea.sea_level().unwrap_or(0.0);
            let map = hull_map.as_ref();
            let surface = |x: f32, z: f32| {
                sea.surface_height(x, z).unwrap_or(level) + map.map_or(0.0, |m| m.height(x, z))
            };
            combat.groups.extend(hullwater::drain(
                &self.hull_water,
                fx.particle_density,
                camera.position,
                &surface,
            ));
        }
        // White water heaped along surface hulls and spray at their stems ("Wakes").
        if ocean && fx.wakes && fx.particles && !indoor && !self.effects.wakes.is_empty() {
            let sea = &self.ocean;
            let level = sea.sea_level().unwrap_or(0.0);
            let map = hull_map.as_ref();
            let surface = |x: f32, z: f32| {
                sea.surface_height(x, z).unwrap_or(level) + map.map_or(0.0, |m| m.height(x, z))
            };
            combat.groups.extend(wake::wash(
                &self.effects.wakes,
                self.effects.time,
                fx.particle_density,
                camera.position,
                &surface,
            ));
        }
        if !combat.lights.is_empty() {
            ships.lights.extend(combat.lights.iter().copied());
            ships.lights.sort_by(|a, b| {
                a.position
                    .distance(camera.position)
                    .total_cmp(&b.position.distance(camera.position))
            });
            ships.lights.truncate(sinking::MAX_SHIP_LIGHTS);
        }
        let particles = if fx.particles {
            // One clock: the ships' when set (the game passes the same time to both).
            let time = if self.ships.is_empty() {
                self.effects.time
            } else {
                self.ships.time
            };
            particles::build_with(
                &self.effects,
                time,
                &ships.smoke,
                &ships.particles,
                &combat.groups,
                fx.particle_density,
                camera.position,
                lighting,
                ocean.then(|| self.ocean.sea_level()).flatten(),
            )
        } else {
            Vec::new()
        };
        self.effects_pass.prepare(
            device,
            queue,
            &particles,
            &EffectsUniforms::new(&camera, width, height),
        );
        let mut frame_uniforms = FrameUniforms::new(
            &camera,
            aspect,
            lighting,
            &cascades,
            shadow_settings.resolution,
        );
        frame_uniforms.weather = weather_uniforms;
        if let Some(room) = self.interior.as_ref().filter(|_| indoor) {
            let lamps: Vec<sinking::FireLight> = room
                .nearest_lamps(camera.position)
                .iter()
                .map(|l| sinking::FireLight {
                    position: l.position,
                    color: l.intensity,
                    soot_radius: 0.0,
                })
                .collect();
            frame_uniforms.set_ships(&lamps, &[]);
            frame_uniforms.set_interior(room.glow, room.fog.as_ref());
        } else {
            frame_uniforms.set_ships(&ships.lights, &ships.wet);
        }
        let mut precip_uniforms = EffectsUniforms::new(&camera, width, height);
        precip_uniforms.viewport[3] = 0.5 * height as f32 / (0.5 * camera.fov_y).tan();
        let precip = if indoor {
            0
        } else {
            self.weather.particle_count()
        };
        self.precip.prepare(queue, precip, &precip_uniforms);
        // The sea covers the ground: the sky shows the horizon at the sea's edge samples.
        frame_uniforms.sun_disc[2] = if ocean { 1.0 } else { 0.0 };
        // The water volume under the sea, and where its surface is at the camera.
        if ocean
            && let (Some(surface), Some(level)) = (
                self.ocean
                    .surface_height(camera.position.x, camera.position.z),
                self.ocean.sea_level(),
            )
        {
            frame_uniforms.water[0] = surface;
            frame_uniforms.water[1] = 1.0;
            frame_uniforms.water[2] = level;
        }
        frame_uniforms.set_water_optics(&self.ocean.look().underwater);
        queue.write_buffer(&self.frame_buffer, 0, bytemuck::bytes_of(&frame_uniforms));
        self.shadow.write_cascades(queue, &cascades);
        let auto_exposure = self.exposure.is_auto() && view.is_none_or(|v| v.metered);
        if auto_exposure && main {
            self.exposure_pass.write_uniforms(
                queue,
                &ExposureUniforms::new(&self.exposure, frame.delta_time),
            );
        }
        let mut tonemap_uniforms = TonemapUniforms::new(
            lighting.exposure,
            if main { self.overlay_size } else { (0, 0) },
            (self.bloom.strength, bloom_levels),
            auto_exposure,
        );
        let ui_size = if main { self.ui.layer_size() } else { (0, 0) };
        tonemap_uniforms.bloom[2] = ui_size.0 as f32;
        tonemap_uniforms.bloom[3] = ui_size.1 as f32;
        tonemap_uniforms.post[0] = if main { self.scene_blur } else { 0.0 };
        self.tonemap.write_uniforms(queue, &tonemap_uniforms);
        let raw: Vec<InstanceRaw> = transforms.into_iter().map(InstanceRaw::new).collect();
        let needed = (raw.len() * std::mem::size_of::<InstanceRaw>()) as u64;
        if needed > self.instance_buffer.size() {
            let capacity = (raw.len() as u64).next_power_of_two();
            self.instance_buffer = Self::create_instance_buffer(device, capacity);
        }
        if !raw.is_empty() {
            queue.write_buffer(&self.instance_buffer, 0, bytemuck::cast_slice(&raw));
        }
        self.tonemap.prepare(device, output_format);

        let (clear, sky) = match lighting.background {
            Background::Color(c) => (c, false),
            Background::Sky(_) => (glam::Vec3::ZERO, true),
        };
        let cx = PassContext {
            targets: match view {
                Some(v) => v.targets,
                None => self.targets.as_ref().expect("targets created above"),
            },
            batches: &batches,
            meshes: &self.meshes,
            materials: &self.materials,
            instances: &self.instance_buffer,
            frame_bind_group: &self.frame_bind_group,
        };
        let mut stats = FrameStats {
            wakes,
            ..Default::default()
        };

        // GPU timing (`gpu_timer::PASSES`): a stamp before the first pass and after each.
        let timed = main && self.gpu_timer.begin(device);
        let timer = &self.gpu_timer;
        let mark = |encoder: &mut wgpu::CommandEncoder, i: u32| {
            if timed {
                timer.mark(encoder, i);
            }
        };

        // The frame graph: passes in order. Add a pass here and in documentation/rendering/README.md.
        mark(encoder, 0);
        self.shadow.record(encoder, &cx, cascades.len(), &mut stats);
        mark(encoder, 1);
        self.forward.record(
            encoder,
            &cx,
            clear,
            sky,
            terrain.then_some(&self.terrain),
            ocean.then_some(&self.ocean),
            self.effects_pass.count() > 0 || self.precip.count() > 0,
            &mut stats,
        );
        mark(encoder, 2);
        self.effects_pass.record(device, encoder, &cx, &mut stats);
        mark(encoder, 3);
        self.precip.record(device, encoder, &cx, &mut stats);
        mark(encoder, 4);
        self.exposure_pass
            .record(encoder, &cx, auto_exposure && main, &mut stats);
        mark(encoder, 5);
        self.bloom_pass.record(encoder, &cx, &mut stats);
        mark(encoder, 6);
        if main {
            self.ui.record(encoder, &mut stats);
        }
        mark(encoder, 7);
        self.tonemap.record(encoder, &cx, output, output_format);
        mark(encoder, 8);
        if timed {
            self.gpu_timer.resolve(encoder);
        }

        stats.cpu_micros = start.elapsed().as_micros() as u64;
        self.stats = stats;
        Ok(())
    }

    fn ensure_offscreen(&mut self, width: u32, height: u32) {
        if let Some(o) = &self.offscreen
            && (o.width, o.height) == (width, height)
        {
            return;
        }
        let device = &self.ctx.device;
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("offscreen output"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: OFFSCREEN_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let view = texture.create_view(&Default::default());
        let padded_row = (width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("readback"),
            size: u64::from(padded_row) * u64::from(height),
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.offscreen = Some(Offscreen {
            width,
            height,
            texture,
            view,
            readback,
            padded_row,
        });
    }

    /// Renders `frame` headless at `width`×`height` and reads the result back (blocking).
    pub fn render_image(
        &mut self,
        frame: &FrameDesc<'_>,
        width: u32,
        height: u32,
    ) -> Result<RgbaImage, RenderError> {
        if width == 0 || height == 0 || width > MAX_OUTPUT_SIZE || height > MAX_OUTPUT_SIZE {
            return Err(RenderError::InvalidSize { width, height });
        }
        self.render_secondary(frame)?;
        self.ensure_offscreen(width, height);
        let mut encoder = self
            .ctx
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("offscreen frame"),
            });
        let out = self.offscreen.take().expect("created above");
        let result = self.encode_frame(
            &mut encoder,
            frame,
            &out.view,
            OFFSCREEN_FORMAT,
            width,
            height,
            None,
        );
        let out = self.offscreen.insert(out);
        result?;
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &out.texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &out.readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(out.padded_row),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        self.ctx.queue.submit([encoder.finish()]);
        self.gpu_timer.after_submit();

        let (tx, rx) = std::sync::mpsc::channel();
        out.readback.map_async(wgpu::MapMode::Read, .., move |r| {
            let _ = tx.send(r);
        });
        self.ctx
            .device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|e| RenderError::Readback(e.to_string()))?;
        rx.recv()
            .map_err(|e| RenderError::Readback(e.to_string()))?
            .map_err(|e| RenderError::Readback(e.to_string()))?;
        let mut pixels = Vec::with_capacity(width as usize * height as usize * 4);
        {
            let data = out
                .readback
                .get_mapped_range(..)
                .map_err(|e| RenderError::Readback(e.to_string()))?;
            for row in data.chunks_exact(out.padded_row as usize) {
                pixels.extend_from_slice(&row[..width as usize * 4]);
            }
        }
        out.readback.unmap();
        Ok(RgbaImage {
            width,
            height,
            pixels,
        })
    }

    /// Creates a window surface from anything wgpu accepts as a surface target (e.g. an
    /// `Arc<winit::window::Window>`), configured for `width`×`height`.
    pub fn create_surface(
        &self,
        target: impl Into<wgpu::SurfaceTarget<'static>>,
        width: u32,
        height: u32,
    ) -> Result<WindowSurface, RenderError> {
        WindowSurface::new(&self.ctx, target, width, height)
    }

    /// Renders `frame` into the window surface and presents it. Skips the frame (Ok) when
    /// the surface is temporarily unavailable (minimised, occluded, timeout) and
    /// reconfigures it when outdated or lost.
    pub fn render_to_surface(
        &mut self,
        surface: &mut WindowSurface,
        frame: &FrameDesc<'_>,
    ) -> Result<(), RenderError> {
        let acquire = Instant::now();
        let Some(texture) = surface.acquire(&self.ctx) else {
            return Ok(());
        };
        let acquire_micros = acquire.elapsed().as_micros() as u64;
        self.render_secondary(frame)?;
        let (width, height, format) = surface.size_and_format();
        let view = texture.texture.create_view(&wgpu::TextureViewDescriptor {
            format: Some(format),
            ..Default::default()
        });
        let mut encoder = self
            .ctx
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("window frame"),
            });
        self.encode_frame(&mut encoder, frame, &view, format, width, height, None)?;
        let present = Instant::now();
        self.ctx.queue.submit([encoder.finish()]);
        self.gpu_timer.after_submit();
        self.ctx.queue.present(texture);
        self.stats.acquire_micros = acquire_micros;
        self.stats.present_micros = present.elapsed().as_micros() as u64;
        Ok(())
    }
}
