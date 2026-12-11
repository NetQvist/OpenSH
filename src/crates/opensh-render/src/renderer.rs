//! The renderer: resource upload, the frame (shadow cascades, forward with sky, tonemap)
//! and the two output targets (offscreen image with readback, window surface) sharing one
//! drawing path.

use std::time::Instant;

use glam::Mat4;
use wgpu::util::DeviceExt;

use crate::RenderError;
use crate::batch::{DrawItem, PassKind, PipelineKey, build_batches};
use crate::bloom::{BloomSettings, chain_levels, level_size};
use crate::bounds::Aabb;
use crate::camera::Camera;
use crate::context::{AdapterSummary, ContextOptions, GpuContext};
use crate::gpu::{
    CASCADE_STRIDE, CascadeUniforms, FrameUniforms, InstanceRaw, MaterialUniforms, TonemapUniforms,
    interleave,
};
use crate::handle::{Handle, Slots};
use crate::mipmap;
use crate::pipelines::{DEPTH_FORMAT, HDR_FORMAT, Pipelines, SHADOW_FORMAT};
use crate::scene::{
    AddressMode, AlphaMode, Background, ColorSpace, Lighting, MaterialDesc, MeshData, SceneDesc,
    SceneError, TextureData,
};
use crate::shadow::{MAX_CASCADES, ShadowSettings, fit_cascades};
use crate::surface::WindowSurface;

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
    /// Instances drawn.
    pub instances: u32,
    /// Triangles submitted.
    pub triangles: u64,
    /// CPU time spent recording and submitting the frame (µs), excluding readback.
    pub cpu_micros: u64,
}

#[derive(Debug)]
struct GpuMesh {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    index_count: u32,
    /// Object-space bounds (for the shadow casters' extent).
    bounds: Aabb,
}

#[derive(Debug)]
struct GpuTexture {
    view: wgpu::TextureView,
}

#[derive(Debug)]
struct GpuMaterial {
    bind_group: wgpu::BindGroup,
    pass: PassKind,
    double_sided: bool,
}

/// Size-dependent render targets.
#[derive(Debug)]
struct Targets {
    width: u32,
    height: u32,
    hdr_msaa: Option<wgpu::TextureView>,
    hdr: wgpu::TextureView,
    depth: wgpu::TextureView,
    /// Bloom mip chain; `None` when bloom is off.
    bloom: Option<BloomChain>,
    tonemap_bind_group: wgpu::BindGroup,
}

/// The bloom chain of one output size.
#[derive(Debug)]
struct BloomChain {
    /// One view per level (level 0 is half the output size).
    views: Vec<wgpu::TextureView>,
    /// Source bind groups: 0 = the resolved HDR image, k = level k − 1.
    sources: Vec<wgpu::BindGroup>,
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

/// The sun's shadow map: one depth layer per cascade.
#[derive(Debug)]
struct ShadowMaps {
    settings: ShadowSettings,
    /// All layers, for sampling (a 1×1 single layer when shadows are off).
    array_view: wgpu::TextureView,
    /// One view per layer, for rendering.
    layer_views: Vec<wgpu::TextureView>,
}

impl ShadowMaps {
    fn new(device: &wgpu::Device, settings: ShadowSettings) -> Self {
        let settings = settings.clamped();
        let (size, layers) = if settings.enabled() {
            (settings.resolution, settings.cascades)
        } else {
            (1, 1)
        };
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("shadow map"),
            size: wgpu::Extent3d {
                width: size,
                height: size,
                depth_or_array_layers: layers,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: SHADOW_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let array_view = texture.create_view(&wgpu::TextureViewDescriptor {
            label: Some("shadow map array"),
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });
        let layer_views = if settings.enabled() {
            (0..layers)
                .map(|i| {
                    texture.create_view(&wgpu::TextureViewDescriptor {
                        label: Some("shadow cascade"),
                        dimension: Some(wgpu::TextureViewDimension::D2),
                        base_array_layer: i,
                        array_layer_count: Some(1),
                        ..Default::default()
                    })
                })
                .collect()
        } else {
            Vec::new()
        };
        Self {
            settings,
            array_view,
            layer_views,
        }
    }
}

/// The sky's look-up tables on the GPU (built once on the CPU, `sky::luts`).
#[derive(Debug)]
struct SkyLuts {
    transmittance: wgpu::TextureView,
    multi_scattering: wgpu::TextureView,
    sampler: wgpu::Sampler,
}

impl SkyLuts {
    fn new(ctx: &GpuContext) -> Self {
        let luts = crate::sky::luts();
        let upload = |label: &str, lut: &crate::sky::Lut| {
            ctx.device
                .create_texture_with_data(
                    &ctx.queue,
                    &wgpu::TextureDescriptor {
                        label: Some(label),
                        size: wgpu::Extent3d {
                            width: lut.width,
                            height: lut.height,
                            depth_or_array_layers: 1,
                        },
                        mip_level_count: 1,
                        sample_count: 1,
                        dimension: wgpu::TextureDimension::D2,
                        format: wgpu::TextureFormat::Rgba16Float,
                        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                        view_formats: &[],
                        texture_binding_view_dimension: None,
                    },
                    wgpu::util::TextureDataOrder::LayerMajor,
                    &lut.to_rgba16f(),
                )
                .create_view(&Default::default())
        };
        Self {
            transmittance: upload("sky transmittance", &luts.transmittance),
            multi_scattering: upload("sky multiple scattering", &luts.multi_scattering),
            sampler: ctx.device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("sky lut"),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            }),
        }
    }
}

/// Offscreen output format (sRGB-encoded RGBA8).
const OFFSCREEN_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

/// The renderer. Owns the GPU context, pipelines and all uploaded resources.
#[derive(Debug)]
pub struct Renderer {
    ctx: GpuContext,
    samples: u32,
    pipelines: Pipelines,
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
    shadow: ShadowMaps,
    shadow_sampler: wgpu::Sampler,
    sky_luts: SkyLuts,
    bloom: BloomSettings,
    /// Linear clamp sampler for the bloom passes and the tonemap's bloom lookup.
    linear_clamp: wgpu::Sampler,
    /// [`MAX_CASCADES`] cascade matrices at [`CASCADE_STRIDE`].
    cascade_buffer: wgpu::Buffer,
    cascade_bind_group: wgpu::BindGroup,
    tonemap_buffer: wgpu::Buffer,
    instance_buffer: wgpu::Buffer,
    targets: Option<Targets>,
    offscreen: Option<Offscreen>,
    stats: FrameStats,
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
        let pipelines = Pipelines::new(device, samples);

        let frame_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("frame uniforms"),
            size: std::mem::size_of::<FrameUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let shadow = ShadowMaps::new(device, options.shadows);
        let shadow_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("shadow"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            compare: Some(wgpu::CompareFunction::LessEqual),
            ..Default::default()
        });
        let sky_luts = SkyLuts::new(&ctx);
        let frame_bind_group = Self::frame_bind_group(
            device,
            &pipelines,
            &frame_buffer,
            &shadow.array_view,
            &shadow_sampler,
            &sky_luts,
        );
        let cascade_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("shadow cascades"),
            size: CASCADE_STRIDE * MAX_CASCADES as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let cascade_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("shadow cascade"),
            layout: &pipelines.cascade_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &cascade_buffer,
                    offset: 0,
                    size: wgpu::BufferSize::new(std::mem::size_of::<CascadeUniforms>() as u64),
                }),
            }],
        });
        let tonemap_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("tonemap uniforms"),
            size: std::mem::size_of::<TonemapUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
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
            pipelines,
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
            ),
            frame_buffer,
            frame_bind_group,
            shadow,
            shadow_sampler,
            sky_luts,
            bloom: options.bloom,
            linear_clamp: device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("linear clamp"),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            }),
            cascade_buffer,
            cascade_bind_group,
            tonemap_buffer,
            instance_buffer,
            targets: None,
            offscreen: None,
            stats: FrameStats::default(),
            ctx,
        })
    }

    /// The adapter in use.
    pub fn adapter_summary(&self) -> &AdapterSummary {
        self.ctx.adapter_summary()
    }

    /// MSAA sample count actually used.
    pub fn msaa_samples(&self) -> u32 {
        self.samples
    }

    /// Sun shadow settings in use (clamped to what is supported).
    pub fn shadow_settings(&self) -> ShadowSettings {
        self.shadow.settings
    }

    /// Changes the sun shadow quality; reallocates the shadow map when its size or cascade
    /// count changes.
    pub fn set_shadow_settings(&mut self, settings: ShadowSettings) {
        let settings = settings.clamped();
        let old = self.shadow.settings;
        if (old.cascades, old.resolution, old.enabled())
            == (settings.cascades, settings.resolution, settings.enabled())
        {
            self.shadow.settings = settings;
            return;
        }
        self.shadow = ShadowMaps::new(&self.ctx.device, settings);
        self.frame_bind_group = Self::frame_bind_group(
            &self.ctx.device,
            &self.pipelines,
            &self.frame_buffer,
            &self.shadow.array_view,
            &self.shadow_sampler,
            &self.sky_luts,
        );
    }

    fn frame_bind_group(
        device: &wgpu::Device,
        pipelines: &Pipelines,
        frame_buffer: &wgpu::Buffer,
        shadow_view: &wgpu::TextureView,
        shadow_sampler: &wgpu::Sampler,
        sky: &SkyLuts,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("frame"),
            layout: &pipelines.frame_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: frame_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(shadow_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(shadow_sampler),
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
        let device = &self.ctx.device;
        let vertices = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(&mesh.label),
            contents: bytemuck::cast_slice(&interleave(mesh)),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let indices = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(&mesh.label),
            contents: bytemuck::cast_slice(&mesh.indices),
            usage: wgpu::BufferUsages::INDEX,
        });
        Ok(self.meshes.insert(GpuMesh {
            vertices,
            indices,
            index_count: mesh.indices.len() as u32,
            bounds: Aabb::from_points(mesh.positions.iter().copied()),
        }))
    }

    fn upload_texture_view(ctx: &GpuContext, t: &TextureData) -> wgpu::TextureView {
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
        for (i, m) in mipmap::generate(t.width, t.height, &t.pixels, t.color_space)
            .iter()
            .enumerate()
        {
            write(i as u32 + 1, m.width, m.height, &m.pixels);
        }
        texture.create_view(&wgpu::TextureViewDescriptor::default())
    }

    /// Uploads a texture and generates its full mip chain.
    pub fn add_texture(&mut self, texture: &TextureData) -> Result<TextureHandle, RenderError> {
        texture.validate()?;
        let view = Self::upload_texture_view(&self.ctx, texture);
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
        };
        let device = &self.ctx.device;
        let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(&m.label),
            contents: bytemuck::bytes_of(&uniforms),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(&m.label),
            layout: &self.pipelines.material_layout,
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
            .map(|t| self.add_texture(t))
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
        let size = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        let make = |label, format, samples, usage| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size,
                    mip_level_count: 1,
                    sample_count: samples,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage,
                    view_formats: &[],
                    texture_binding_view_dimension: None,
                })
                .create_view(&Default::default())
        };
        let hdr = make(
            "hdr",
            HDR_FORMAT,
            1,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        );
        let hdr_msaa = (self.samples > 1).then(|| {
            make(
                "hdr msaa",
                HDR_FORMAT,
                self.samples,
                wgpu::TextureUsages::RENDER_ATTACHMENT,
            )
        });
        let depth = make(
            "depth",
            DEPTH_FORMAT,
            self.samples,
            wgpu::TextureUsages::RENDER_ATTACHMENT,
        );
        let bloom = (levels > 0).then(|| self.bloom_chain(&hdr, width, height, levels));
        let tonemap_bind_group = self.tonemap_bind_group(&hdr, bloom.as_ref().map(|b| &b.views[0]));
        self.targets = Some(Targets {
            width,
            height,
            hdr_msaa,
            hdr,
            depth,
            bloom,
            tonemap_bind_group,
        });
    }

    fn bloom_chain(
        &self,
        hdr: &wgpu::TextureView,
        width: u32,
        height: u32,
        levels: u32,
    ) -> BloomChain {
        let device = &self.ctx.device;
        let (w0, h0) = level_size(width, height, 0);
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("bloom chain"),
            size: wgpu::Extent3d {
                width: w0,
                height: h0,
                depth_or_array_layers: 1,
            },
            mip_level_count: levels,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: HDR_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let views: Vec<wgpu::TextureView> = (0..levels)
            .map(|i| {
                texture.create_view(&wgpu::TextureViewDescriptor {
                    label: Some("bloom level"),
                    base_mip_level: i,
                    mip_level_count: Some(1),
                    ..Default::default()
                })
            })
            .collect();
        let source = |view: &wgpu::TextureView| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("bloom source"),
                layout: &self.pipelines.bloom_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&self.linear_clamp),
                    },
                ],
            })
        };
        let sources = std::iter::once(hdr).chain(&views).map(source).collect();
        BloomChain { views, sources }
    }

    fn tonemap_bind_group(
        &self,
        hdr: &wgpu::TextureView,
        bloom: Option<&wgpu::TextureView>,
    ) -> wgpu::BindGroup {
        self.ctx
            .device
            .create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("tonemap"),
                layout: &self.pipelines.tonemap_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(hdr),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: self.tonemap_buffer.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(&self.overlay_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        // Unread when bloom is off (weight 0); any float texture fits.
                        resource: wgpu::BindingResource::TextureView(
                            bloom.unwrap_or(&self.white_srgb),
                        ),
                    },
                    wgpu::BindGroupEntry {
                        binding: 4,
                        resource: wgpu::BindingResource::Sampler(&self.linear_clamp),
                    },
                ],
            })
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

    /// Records the whole frame (forward + tonemap) into `encoder`, ending in `output`.
    fn encode_frame(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        frame: &FrameDesc<'_>,
        output: &wgpu::TextureView,
        output_format: wgpu::TextureFormat,
        width: u32,
        height: u32,
    ) -> Result<(), RenderError> {
        if width == 0 || height == 0 || width > MAX_OUTPUT_SIZE || height > MAX_OUTPUT_SIZE {
            return Err(RenderError::InvalidSize { width, height });
        }
        let start = Instant::now();
        self.ensure_targets(width, height);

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
        let lighting = &frame.lighting;
        let cascades = if lighting.sun_color.max_element() > 0.0 {
            fit_cascades(
                &camera,
                aspect,
                lighting.direction_to_sun,
                &self.shadow.settings,
                casters,
            )
        } else {
            Vec::new()
        };

        let bloom_levels = self
            .targets
            .as_ref()
            .and_then(|t| t.bloom.as_ref())
            .map_or(0, |b| b.views.len() as u32);

        // Upload per-frame data.
        let device = &self.ctx.device;
        let queue = &self.ctx.queue;
        queue.write_buffer(
            &self.frame_buffer,
            0,
            bytemuck::bytes_of(&FrameUniforms::new(
                &camera,
                aspect,
                lighting,
                &cascades,
                self.shadow.settings.resolution,
            )),
        );
        for (i, c) in cascades.iter().enumerate() {
            let u = CascadeUniforms {
                view_proj: c.view_proj.to_cols_array_2d(),
                _pad: [[0.0; 4]; 12],
            };
            queue.write_buffer(
                &self.cascade_buffer,
                i as u64 * CASCADE_STRIDE,
                bytemuck::bytes_of(&u),
            );
        }
        queue.write_buffer(
            &self.tonemap_buffer,
            0,
            bytemuck::bytes_of(&TonemapUniforms::new(
                lighting.exposure,
                self.overlay_size,
                (self.bloom.strength, bloom_levels),
            )),
        );
        let raw: Vec<InstanceRaw> = transforms.into_iter().map(InstanceRaw::new).collect();
        let needed = (raw.len() * std::mem::size_of::<InstanceRaw>()) as u64;
        if needed > self.instance_buffer.size() {
            let capacity = (raw.len() as u64).next_power_of_two();
            self.instance_buffer = Self::create_instance_buffer(device, capacity);
        }
        if !raw.is_empty() {
            queue.write_buffer(&self.instance_buffer, 0, bytemuck::cast_slice(&raw));
        }

        let mut stats = FrameStats::default();

        // Shadow cascades: depth only, opaque and masked casters.
        for (i, layer) in self
            .shadow
            .layer_views
            .iter()
            .take(cascades.len())
            .enumerate()
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("shadow cascade"),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: layer,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            pass.set_bind_group(
                0,
                &self.cascade_bind_group,
                &[(i as u64 * CASCADE_STRIDE) as u32],
            );
            pass.set_vertex_buffer(1, self.instance_buffer.slice(..));
            let mut current: Option<PipelineKey> = None;
            let mut current_material = None;
            for b in &batches {
                let Some(pipeline) = self.pipelines.shadow(b.key) else {
                    continue;
                };
                if current != Some(b.key) {
                    pass.set_pipeline(pipeline);
                    current = Some(b.key);
                    current_material = None;
                }
                if b.key.pass == PassKind::Mask && current_material != Some(b.material) {
                    let m = self.materials.get(b.material).expect("checked above");
                    pass.set_bind_group(1, &m.bind_group, &[]);
                    current_material = Some(b.material);
                }
                let mesh = self.meshes.get(b.mesh).expect("checked above");
                pass.set_vertex_buffer(0, mesh.vertices.slice(..));
                pass.set_index_buffer(mesh.indices.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..mesh.index_count, 0, b.instances.clone());
                stats.shadow_draw_calls += 1;
            }
            stats.shadow_cascades += 1;
        }

        // Forward: opaque and masked geometry, then the sky behind it, then blended geometry.
        let targets = self.targets.as_ref().expect("targets created above");
        let (clear, sky) = match lighting.background {
            Background::Color(c) => (c, false),
            Background::Sky(_) => (glam::Vec3::ZERO, true),
        };
        {
            let (view, resolve) = match &targets.hdr_msaa {
                Some(msaa) => (msaa, Some(&targets.hdr)),
                None => (&targets.hdr, None),
            };
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("forward"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: resolve,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: f64::from(clear.x),
                            g: f64::from(clear.y),
                            b: f64::from(clear.z),
                            a: 1.0,
                        }),
                        store: if resolve.is_some() {
                            wgpu::StoreOp::Discard
                        } else {
                            wgpu::StoreOp::Store
                        },
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &targets.depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(0.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            pass.set_bind_group(0, &self.frame_bind_group, &[]);
            pass.set_vertex_buffer(1, self.instance_buffer.slice(..));
            let first_blend = batches
                .iter()
                .position(|b| b.key.pass == PassKind::Blend)
                .unwrap_or(batches.len());
            let mut current: Option<PipelineKey> = None;
            let mut current_material = None;
            for (i, b) in batches.iter().enumerate() {
                if i == first_blend && sky {
                    pass.set_pipeline(self.pipelines.sky());
                    pass.draw(0..3, 0..1);
                    current = None;
                }
                if current != Some(b.key) {
                    pass.set_pipeline(self.pipelines.forward(b.key));
                    current = Some(b.key);
                }
                if current_material != Some(b.material) {
                    let m = self.materials.get(b.material).expect("checked above");
                    pass.set_bind_group(1, &m.bind_group, &[]);
                    current_material = Some(b.material);
                }
                let mesh = self.meshes.get(b.mesh).expect("checked above");
                pass.set_vertex_buffer(0, mesh.vertices.slice(..));
                pass.set_index_buffer(mesh.indices.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..mesh.index_count, 0, b.instances.clone());
                stats.draw_calls += 1;
                stats.instances += b.instances.len() as u32;
                stats.triangles += u64::from(mesh.index_count / 3) * b.instances.len() as u64;
            }
            if first_blend == batches.len() && sky {
                pass.set_pipeline(self.pipelines.sky());
                pass.draw(0..3, 0..1);
            }
        }
        // Bloom: downsample the resolved image through the chain, then add each level onto
        // the next larger one.
        if let Some(chain) = &targets.bloom {
            let level_pass = |encoder: &mut wgpu::CommandEncoder,
                              target: &wgpu::TextureView,
                              load: wgpu::LoadOp<wgpu::Color>,
                              pipeline: &wgpu::RenderPipeline,
                              source: &wgpu::BindGroup| {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("bloom"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: target,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load,
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    ..Default::default()
                });
                pass.set_pipeline(pipeline);
                pass.set_bind_group(0, source, &[]);
                pass.draw(0..3, 0..1);
            };
            for (i, view) in chain.views.iter().enumerate() {
                level_pass(
                    encoder,
                    view,
                    wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    self.pipelines.bloom_down(i == 0),
                    &chain.sources[i],
                );
            }
            for i in (0..chain.views.len() - 1).rev() {
                level_pass(
                    encoder,
                    &chain.views[i],
                    wgpu::LoadOp::Load,
                    self.pipelines.bloom_up(),
                    &chain.sources[i + 2],
                );
            }
            stats.bloom_levels = chain.views.len() as u32;
        }
        let tonemap_bg = &targets.tonemap_bind_group;
        let pipeline = self.pipelines.tonemap(device, output_format);
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("tonemap"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: output,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, tonemap_bg, &[]);
            pass.draw(0..3, 0..1);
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
        let Some(texture) = surface.acquire(&self.ctx) else {
            return Ok(());
        };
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
        self.encode_frame(&mut encoder, frame, &view, format, width, height)?;
        self.ctx.queue.submit([encoder.finish()]);
        self.ctx.queue.present(texture);
        Ok(())
    }
}
