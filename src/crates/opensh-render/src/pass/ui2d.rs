//! 2D interface pass (`documentation/rendering/ui-backend.md`, "2D interface"): draws the
//! [`crate::ui2d`] commands into a screen-sized premultiplied layer of sRGB-encoded values
//! (blended in gamma space), which the tonemap pass composites over the tonemapped frame.
//!
//! The layer is redrawn only after a [`Ui2dPass::set`] whose packed frame (quads, edge
//! parameters, steps, size) differs from the one drawn, or after [`Ui2dPass::touch`];
//! frames in between reuse it. The edge bind groups are built with the layer (and again
//! when the edge buffer grows), not per `set`. Quads
//! with the same texture are one instanced draw (`ui2d.wgsl`, `vs_quad`/`fs_quad`); a side
//! extension (`ExtendEdges`) ends the layer pass, averages the content's edge bands into a
//! small texture, box-blurs it and writes the side areas, then quads continue.

use super::uniform_entry;
use crate::RenderError;
use crate::graphics::UiFilter;
use crate::handle::Slots;
use crate::mipmap::MipLevel;
use crate::renderer::FrameStats;
use crate::scene::{MAX_TEXTURE_SIZE, SceneError};
use crate::ui2d::{
    EdgeParams, MAX_UI_FIELD_RECTS, Packed, QuadRaw, Step, UiCommand, UiField, UiFrame,
    UiTextureHandle, UiTextureKind,
};

/// The layer's format: premultiplied sRGB-encoded values, blendable.
pub(crate) const LAYER_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
/// Edge band averages and their blur (one row per side).
const EDGE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba32Float;
/// Stride of the per-extension parameters in the uniform buffer.
const EDGE_STRIDE: u64 = 256;

fn texture_entry(binding: u32, visibility: wgpu::ShaderStages) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: false },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}

fn make_texture(
    device: &wgpu::Device,
    label: &str,
    (width, height): (u32, u32),
    format: wgpu::TextureFormat,
    levels: u32,
    usage: wgpu::TextureUsages,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: levels,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}

/// A texture's shape field as bound with it (`ui2d.wgsl`, group 1 bindings 1 and 2): the
/// field atlas and its table (`FieldTable`: count, scale, range; per rectangle its source
/// window and atlas position); a 1×1 empty atlas with no rectangles for textures without
/// one.
#[derive(Debug, Clone)]
struct FieldBinding {
    view: wgpu::TextureView,
    params: wgpu::Buffer,
}

impl FieldBinding {
    fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        size: (u32, u32),
        pixels: &[u8],
        table: &[[f32; 4]],
    ) -> FieldBinding {
        let texture = make_texture(
            device,
            "ui2d field",
            size,
            wgpu::TextureFormat::Rgba8Unorm,
            1,
            wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        );
        queue.write_texture(
            texture.as_image_copy(),
            pixels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(size.0 * 4),
                rows_per_image: Some(size.1),
            },
            texture.size(),
        );
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ui2d field table"),
            size: FIELD_TABLE_BYTES,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut all = vec![[0.0f32; 4]; FIELD_TABLE_BYTES as usize / 16];
        for (slot, row) in all.iter_mut().zip(table) {
            *slot = *row;
        }
        queue.write_buffer(&buffer, 0, bytemuck::cast_slice(&all));
        FieldBinding {
            view: texture.create_view(&Default::default()),
            params: buffer,
        }
    }
}

/// Bytes of a field table: a header and two rows per rectangle (`ui2d.wgsl`, `FieldTable`).
const FIELD_TABLE_BYTES: u64 = 16 * (1 + 2 * MAX_UI_FIELD_RECTS as u64);

/// The bind group of an interface texture and its shape field.
fn texture_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    label: &str,
    view: &wgpu::TextureView,
    field: &FieldBinding,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(label),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(&field.view),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: field.params.as_entire_binding(),
            },
        ],
    })
}

/// The layer and the edge textures of one size.
#[derive(Debug)]
struct Layer {
    size: (u32, u32),
    view: wgpu::TextureView,
    band: wgpu::TextureView,
    blur: wgpu::TextureView,
    /// Edge bind groups reading the layer, the band and the blur (built on the first
    /// `set` with edges after the layer or the edge buffer was (re)created).
    edge_groups: Option<[wgpu::BindGroup; 3]>,
}

/// An interface texture: its bind group, and for an uploaded one the texture itself (to
/// write new pixels into, [`Ui2dPass::write_texture`], or make its mips from,
/// [`Ui2dPass::add_mips`]).
#[derive(Debug)]
struct UiTexture {
    group: wgpu::BindGroup,
    /// The uploaded texture; `None` for a rendered view.
    uploaded: Option<wgpu::Texture>,
    /// A font atlas: its glyphs get crisp text ([`Ui2dPass::set_text`]).
    text: bool,
    /// Its shape field ([`Ui2dPass::set_field`]).
    field: Option<FieldBinding>,
}

/// The pass: pipelines, uploaded textures, the layer and the prepared frame.
#[derive(Debug)]
pub(crate) struct Ui2dPass {
    screen_buffer: wgpu::Buffer,
    screen_group: wgpu::BindGroup,
    texture_layout: wgpu::BindGroupLayout,
    edge_layout: wgpu::BindGroupLayout,
    quad_pipeline: wgpu::RenderPipeline,
    band_pipeline: wgpu::RenderPipeline,
    blur_pipeline: wgpu::RenderPipeline,
    sides_pipeline: wgpu::RenderPipeline,
    mips: super::ui2d_mips::UiMips,
    textures: Slots<UiTextureKind, UiTexture>,
    /// Bound for draws of fills only.
    blank: wgpu::BindGroup,
    /// The empty field bound with textures that have none.
    no_field: FieldBinding,
    /// Stands in for the layer in the tonemap pass when no interface is set.
    placeholder: wgpu::TextureView,
    layer: Option<Layer>,
    instances: wgpu::Buffer,
    edge_buffer: wgpu::Buffer,
    steps: Vec<Step>,
    /// The quads and edge parameters in the buffers (with [`Self::steps`], the packed
    /// frame last set: an equal one changes nothing).
    quads: Vec<QuadRaw>,
    edges: Vec<EdgeParams>,
    /// An interface is set (the tonemap composites the layer).
    active: bool,
    /// The layer must be redrawn.
    dirty: bool,
    max_edge_len: u32,
    /// The last frame given to [`Self::set`] (size and commands), kept so that the top
    /// commands can be changed without it.
    base: Option<(u32, u32, Vec<UiCommand>)>,
    /// Commands drawn after the base frame's ([`Self::set_top`]; diagnostics panels).
    top: Vec<UiCommand>,
    /// The size of a layer of top commands alone (no base frame set).
    top_size: (u32, u32),
    /// The magnifying filter and crisp text in the shader's `Screen` uniform (z, w).
    options: [f32; 2],
}

impl Ui2dPass {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("ui2d.wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../../shaders/ui2d.wgsl").into()),
        });
        let screen_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ui2d screen"),
            entries: &[uniform_entry(
                0,
                wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
            )],
        });
        let texture_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ui2d texture"),
            entries: &[
                texture_entry(0, wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT),
                texture_entry(1, wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT),
                uniform_entry(2, wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT),
            ],
        });
        let edge_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ui2d edges"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: true,
                        min_binding_size: wgpu::BufferSize::new(
                            std::mem::size_of::<EdgeParams>() as u64
                        ),
                    },
                    count: None,
                },
                texture_entry(2, wgpu::ShaderStages::FRAGMENT),
            ],
        });
        let screen_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ui2d screen"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let screen_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ui2d screen"),
            layout: &screen_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: screen_buffer.as_entire_binding(),
            }],
        });

        let quad_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("ui2d quads"),
            bind_group_layouts: &[Some(&screen_layout), Some(&texture_layout)],
            immediate_size: 0,
        });
        let attributes = wgpu::vertex_attr_array![
            0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 3 => Float32x4, 4 => Float32x4,
            5 => Uint32
        ];
        let premultiplied = wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                operation: wgpu::BlendOperation::Add,
            },
        };
        let quad_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("ui2d quads"),
            layout: Some(&quad_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_quad"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<QuadRaw>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &attributes,
                })],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_quad"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: LAYER_FORMAT,
                    blend: Some(premultiplied),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let edge_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("ui2d edges"),
            bind_group_layouts: &[Some(&edge_layout)],
            immediate_size: 0,
        });
        let full = |label, entry, format| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&edge_pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("vs_full"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let band_pipeline = full("ui2d edge bands", "fs_band", EDGE_FORMAT);
        let blur_pipeline = full("ui2d edge blur", "fs_blur", EDGE_FORMAT);
        let sides_pipeline = full("ui2d sides", "fs_sides", LAYER_FORMAT);

        let blank_texture = make_texture(
            device,
            "ui2d blank",
            (1, 1),
            wgpu::TextureFormat::Rgba8UnormSrgb,
            1,
            wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        );
        queue.write_texture(
            blank_texture.as_image_copy(),
            &[0; 4],
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4),
                rows_per_image: Some(1),
            },
            blank_texture.size(),
        );
        let no_field = FieldBinding::new(device, queue, (1, 1), &[0; 4], &[]);
        let blank = texture_group(
            device,
            &texture_layout,
            "ui2d blank",
            &blank_texture.create_view(&Default::default()),
            &no_field,
        );
        let placeholder = make_texture(
            device,
            "ui2d layer placeholder",
            (1, 1),
            LAYER_FORMAT,
            1,
            wgpu::TextureUsages::TEXTURE_BINDING,
        )
        .create_view(&Default::default());
        let limits = device.limits();
        Self {
            screen_buffer,
            screen_group,
            texture_layout,
            edge_layout,
            quad_pipeline,
            band_pipeline,
            blur_pipeline,
            sides_pipeline,
            mips: super::ui2d_mips::UiMips::new(device),
            textures: Slots::default(),
            blank,
            no_field,
            placeholder,
            layer: None,
            instances: Self::instance_buffer(device, 256),
            edge_buffer: Self::edge_buffer(device, 4),
            steps: Vec::new(),
            quads: Vec::new(),
            edges: Vec::new(),
            active: false,
            dirty: false,
            max_edge_len: limits.max_texture_dimension_2d,
            base: None,
            top: Vec::new(),
            top_size: (0, 0),
            options: [0.0, 0.0],
        }
    }

    fn instance_buffer(device: &wgpu::Device, capacity: u64) -> wgpu::Buffer {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ui2d quads"),
            size: capacity * std::mem::size_of::<QuadRaw>() as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    fn edge_buffer(device: &wgpu::Device, capacity: u64) -> wgpu::Buffer {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ui2d edges"),
            size: capacity * EDGE_STRIDE,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    /// Uploads a texture with its mip chain (level 0 first; RGBA8 sRGB, straight alpha;
    /// each level half the previous, rounded down, at least 1).
    pub fn add_texture(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        levels: &[MipLevel],
    ) -> Result<UiTextureHandle, RenderError> {
        let bad = |l: &MipLevel| SceneError::TextureSize {
            label: "ui texture".into(),
            width: l.width,
            height: l.height,
            len: l.pixels.len(),
        };
        let Some(first) = levels.first() else {
            return Err(SceneError::TextureSize {
                label: "ui texture (no levels)".into(),
                width: 0,
                height: 0,
                len: 0,
            }
            .into());
        };
        let (w, h) = (first.width, first.height);
        if w == 0 || h == 0 || w > MAX_TEXTURE_SIZE || h > MAX_TEXTURE_SIZE {
            return Err(bad(first).into());
        }
        for (i, l) in levels.iter().enumerate() {
            let expect = ((w >> i).max(1), (h >> i).max(1));
            if (l.width, l.height) != expect
                || l.pixels.len() != l.width as usize * l.height as usize * 4
            {
                return Err(bad(l).into());
            }
        }
        let texture = make_texture(
            device,
            "ui2d texture",
            (w, h),
            wgpu::TextureFormat::Rgba8UnormSrgb,
            levels.len() as u32,
            wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_DST
                | wgpu::TextureUsages::COPY_SRC,
        );
        for (i, l) in levels.iter().enumerate() {
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &texture,
                    mip_level: i as u32,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                &l.pixels,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(l.width * 4),
                    rows_per_image: Some(l.height),
                },
                wgpu::Extent3d {
                    width: l.width,
                    height: l.height,
                    depth_or_array_layers: 1,
                },
            );
        }
        let group = texture_group(
            device,
            &self.texture_layout,
            "ui2d texture",
            &texture.create_view(&Default::default()),
            &self.no_field,
        );
        Ok(self.textures.insert(UiTexture {
            group,
            uploaded: Some(texture),
            text: false,
            field: None,
        }))
    }

    /// Writes new pixels into an uploaded single-level texture of the same size (no new
    /// texture or bind group) and redraws the layer on the next recording ([`Self::touch`]).
    /// `false` (nothing written) for a stale handle, a rendered view, a mip chain or another
    /// size: upload a new texture then.
    pub fn write_texture(
        &mut self,
        queue: &wgpu::Queue,
        handle: UiTextureHandle,
        size: (u32, u32),
        pixels: &[u8],
    ) -> bool {
        self.write_texture_rows(queue, handle, size, pixels, 0..size.1)
    }

    /// [`Self::write_texture`] of the rows `rows` only: `pixels` is the whole image, the
    /// rows outside the range are left as they are on the GPU (an empty range writes
    /// nothing and returns `true` for a matching texture).
    pub fn write_texture_rows(
        &mut self,
        queue: &wgpu::Queue,
        handle: UiTextureHandle,
        (width, height): (u32, u32),
        pixels: &[u8],
        rows: std::ops::Range<u32>,
    ) -> bool {
        let Some(texture) = self
            .textures
            .get(handle)
            .and_then(|t| t.uploaded.as_ref())
            .filter(|t| t.mip_level_count() == 1)
        else {
            return false;
        };
        let size = texture.size();
        if (size.width, size.height) != (width, height)
            || pixels.len() != width as usize * height as usize * 4
        {
            return false;
        }
        let rows = rows.start.min(height)..rows.end.min(height);
        if rows.is_empty() {
            return true;
        }
        let row_bytes = width as usize * 4;
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture,
                mip_level: 0,
                origin: wgpu::Origin3d {
                    x: 0,
                    y: rows.start,
                    z: 0,
                },
                aspect: wgpu::TextureAspect::All,
            },
            &pixels[rows.start as usize * row_bytes..rows.end as usize * row_bytes],
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width * 4),
                rows_per_image: Some(rows.end - rows.start),
            },
            wgpu::Extent3d {
                width,
                height: rows.end - rows.start,
                depth_or_array_layers: 1,
            },
        );
        self.touch();
        true
    }

    /// Registers a texture the renderer draws into itself (the secondary view's picture:
    /// RGBA8 sRGB, one level) so interface commands can show it.
    pub fn add_view(&mut self, device: &wgpu::Device, view: &wgpu::TextureView) -> UiTextureHandle {
        let group = texture_group(
            device,
            &self.texture_layout,
            "ui2d rendered texture",
            view,
            &self.no_field,
        );
        self.textures.insert(UiTexture {
            group,
            uploaded: None,
            text: false,
            field: None,
        })
    }

    /// Gives an uploaded single-level texture its full mip chain, made on the GPU from level
    /// 0 (`ui2d_mips`): a new texture with the chain replaces it under the same handle.
    /// `false` (nothing done) for a stale handle, a rendered view or a texture with mips.
    pub fn add_mips(
        &mut self,
        device: &wgpu::Device,
        queue: &crate::frame_queue::FrameQueue,
        handle: UiTextureHandle,
    ) -> bool {
        let Some(t) = self.textures.get_mut(handle) else {
            return false;
        };
        let Some(old) = t.uploaded.as_ref().filter(|t| t.mip_level_count() == 1) else {
            return false;
        };
        let size = old.size();
        let levels = 32 - size.width.max(size.height).leading_zeros();
        if levels <= 1 {
            return false;
        }
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("ui2d texture"),
            size,
            mip_level_count: levels,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_DST
                | wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[super::ui2d_mips::RAW_FORMAT],
            texture_binding_view_dimension: None,
        });
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("ui2d mips"),
        });
        encoder.copy_texture_to_texture(old.as_image_copy(), texture.as_image_copy(), size);
        self.mips.record(device, &mut encoder, &texture);
        queue.submit([encoder.finish()]);
        t.group = texture_group(
            device,
            &self.texture_layout,
            "ui2d texture",
            &texture.create_view(&Default::default()),
            t.field.as_ref().unwrap_or(&self.no_field),
        );
        t.uploaded = Some(texture);
        // Draws of it bind the new group.
        self.touch();
        true
    }

    /// Redraws the layer on the next recording even without a new [`Self::set`] (a
    /// texture it shows was redrawn by the renderer).
    pub fn touch(&mut self) {
        if self.active {
            self.dirty = true;
        }
    }

    /// Marks a texture as a font atlas (or not): its unturned quads get crisp text when
    /// that option is on. `false` if the handle was stale.
    pub fn set_text(&mut self, handle: UiTextureHandle, text: bool) -> bool {
        let Some(t) = self.textures.get_mut(handle) else {
            return false;
        };
        if t.text != text {
            t.text = text;
            // The packed quads' modes change with it.
            self.quads.clear();
            self.touch();
        }
        true
    }

    /// Gives an uploaded texture its shape field (replacing any it had) and redraws the
    /// layer on the next recording. `false` (nothing done) for a stale handle, a rendered
    /// view, an empty or oversized field or pixels of another size.
    pub fn set_field(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        handle: UiTextureHandle,
        field: &UiField<'_>,
    ) -> bool {
        let (w, h) = field.size;
        if w == 0
            || h == 0
            || w > self.max_edge_len
            || h > self.max_edge_len
            || field.pixels.len() != w as usize * h as usize * 4
            || field.scale <= 0.0
            || field.range <= 0.0
            || field.rects.is_empty()
        {
            return false;
        }
        let Some(t) = self.textures.get_mut(handle) else {
            return false;
        };
        let Some(texture) = t.uploaded.as_ref() else {
            return false;
        };
        let rects = &field.rects[..field.rects.len().min(MAX_UI_FIELD_RECTS)];
        let mut table = vec![[rects.len() as f32, field.scale, field.range, 0.0]];
        for r in rects {
            let src = r.src;
            // Normalised (mirrored quads compare by their window).
            let (x, y) = (src.x.min(src.x + src.w), src.y.min(src.y + src.h));
            table.push([x, y, src.w.abs(), src.h.abs()]);
            table.push([r.at[0] as f32, r.at[1] as f32, 0.0, 0.0]);
        }
        let binding = FieldBinding::new(device, queue, (w, h), field.pixels, &table);
        t.group = texture_group(
            device,
            &self.texture_layout,
            "ui2d texture",
            &texture.create_view(&Default::default()),
            &binding,
        );
        t.field = Some(binding);
        self.touch();
        true
    }

    /// Sets the magnifying filter and crisp text; a change redraws the layer on the next
    /// recording.
    #[expect(clippy::float_cmp, reason = "any change at all redraws")]
    pub fn set_options(
        &mut self,
        queue: &crate::frame_queue::FrameQueue,
        filter: UiFilter,
        crisp_text: bool,
    ) {
        let options = [filter.shader_value(), if crisp_text { 1.0 } else { 0.0 }];
        if options != self.options {
            self.options = options;
            queue.write_buffer(&self.screen_buffer, 8, bytemuck::cast_slice(&options));
            self.touch();
        }
    }

    /// Frees a texture; `false` if the handle was stale.
    pub fn remove_texture(&mut self, handle: UiTextureHandle) -> bool {
        self.textures.remove(handle).is_some()
    }

    /// The view the tonemap pass composites (the layer, or a placeholder).
    pub fn layer_view(&self) -> &wgpu::TextureView {
        self.layer.as_ref().map_or(&self.placeholder, |l| &l.view)
    }

    /// The composited layer size ((0, 0) = nothing to composite).
    pub fn layer_size(&self) -> (u32, u32) {
        match &self.layer {
            Some(l) if self.active => l.size,
            _ => (0, 0),
        }
    }

    /// Prepares `frame` for drawing (or with `None` stops compositing), with the top
    /// commands ([`Self::set_top`]) after its own. Returns `true` when the layer texture
    /// was recreated (bind groups reading it must be rebuilt).
    pub fn set(
        &mut self,
        device: &wgpu::Device,
        queue: &crate::frame_queue::FrameQueue,
        frame: Option<&UiFrame<'_>>,
    ) -> Result<bool, RenderError> {
        match frame {
            Some(f) => match &mut self.base {
                Some((w, h, commands)) => {
                    (*w, *h) = (f.width, f.height);
                    commands.clear();
                    commands.extend_from_slice(f.commands);
                }
                None => self.base = Some((f.width, f.height, f.commands.to_vec())),
            },
            None => self.base = None,
        }
        self.prepare(device, queue)
    }

    /// Sets the commands drawn over every following frame's own (a `width`×`height`
    /// layer of them alone while no frame is set); empty removes them.
    pub fn set_top(
        &mut self,
        device: &wgpu::Device,
        queue: &crate::frame_queue::FrameQueue,
        (width, height): (u32, u32),
        top: &[UiCommand],
    ) -> Result<bool, RenderError> {
        self.top.clear();
        self.top.extend_from_slice(top);
        self.top_size = (width, height);
        self.prepare(device, queue)
    }

    /// The base frame with the top commands after it.
    fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &crate::frame_queue::FrameQueue,
    ) -> Result<bool, RenderError> {
        let base = self.base.take();
        let result = match &base {
            Some((w, h, commands)) if self.top.is_empty() => self.set_frame(
                device,
                queue,
                Some(&UiFrame {
                    width: *w,
                    height: *h,
                    commands,
                }),
            ),
            Some((w, h, commands)) => {
                let merged: Vec<UiCommand> = commands.iter().chain(&self.top).copied().collect();
                self.set_frame(
                    device,
                    queue,
                    Some(&UiFrame {
                        width: *w,
                        height: *h,
                        commands: &merged,
                    }),
                )
            }
            None if !self.top.is_empty() => {
                let top = std::mem::take(&mut self.top);
                let r = self.set_frame(
                    device,
                    queue,
                    Some(&UiFrame {
                        width: self.top_size.0,
                        height: self.top_size.1,
                        commands: &top,
                    }),
                );
                self.top = top;
                r
            }
            None => self.set_frame(device, queue, None),
        };
        self.base = base;
        result
    }

    fn set_frame(
        &mut self,
        device: &wgpu::Device,
        queue: &crate::frame_queue::FrameQueue,
        frame: Option<&UiFrame<'_>>,
    ) -> Result<bool, RenderError> {
        let Some(frame) = frame else {
            self.active = false;
            self.dirty = false;
            self.steps.clear();
            self.quads.clear();
            self.edges.clear();
            return Ok(false);
        };
        let (width, height) = (frame.width, frame.height);
        if width == 0 || height == 0 || width > MAX_TEXTURE_SIZE || height > MAX_TEXTURE_SIZE {
            return Err(RenderError::InvalidSize { width, height });
        }
        let Packed {
            quads,
            edges,
            mut steps,
        } = crate::ui2d::pack(frame, |h| self.textures.get(h).map(|t| t.text));
        if width.max(height) > self.max_edge_len && !edges.is_empty() {
            tracing::warn!("ui2d: layer too large for side extension; sides left as drawn");
            steps.retain(|s| !matches!(s, Step::Edges { .. }));
        }
        let recreated = self
            .layer
            .as_ref()
            .is_none_or(|l| l.size != (width, height));
        if recreated {
            let usage =
                wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
            let edge_len = width.max(height).min(self.max_edge_len);
            let view = |t: wgpu::Texture| t.create_view(&Default::default());
            self.layer = Some(Layer {
                size: (width, height),
                view: view(make_texture(
                    device,
                    "ui2d layer",
                    (width, height),
                    LAYER_FORMAT,
                    1,
                    usage,
                )),
                band: view(make_texture(
                    device,
                    "ui2d edge bands",
                    (edge_len, 4),
                    EDGE_FORMAT,
                    1,
                    usage,
                )),
                blur: view(make_texture(
                    device,
                    "ui2d edge blur",
                    (edge_len, 4),
                    EDGE_FORMAT,
                    1,
                    usage,
                )),
                edge_groups: None,
            });
        }
        // The same packed frame on the same layer: the layer and buffers hold it already.
        if !recreated
            && self.active
            && steps == self.steps
            && quads == self.quads
            && edges == self.edges
        {
            return Ok(false);
        }
        queue.write_buffer(
            &self.screen_buffer,
            0,
            bytemuck::cast_slice(&[
                width as f32,
                height as f32,
                self.options[0],
                self.options[1],
            ]),
        );
        if !quads.is_empty() {
            let needed = (quads.len() * std::mem::size_of::<QuadRaw>()) as u64;
            if needed > self.instances.size() {
                self.instances =
                    Self::instance_buffer(device, (quads.len() as u64).next_power_of_two());
            }
            queue.write_buffer(&self.instances, 0, bytemuck::cast_slice(&quads));
        }
        let layer = self.layer.as_mut().expect("created above");
        if !edges.is_empty() {
            let needed = edges.len() as u64 * EDGE_STRIDE;
            if needed > self.edge_buffer.size() {
                self.edge_buffer =
                    Self::edge_buffer(device, (edges.len() as u64).next_power_of_two());
                layer.edge_groups = None;
            }
            let mut bytes = vec![0u8; needed as usize];
            for (i, e) in edges.iter().enumerate() {
                let at = i * EDGE_STRIDE as usize;
                bytes[at..at + std::mem::size_of::<EdgeParams>()]
                    .copy_from_slice(bytemuck::bytes_of(e));
            }
            queue.write_buffer(&self.edge_buffer, 0, &bytes);
            let group = |source: &wgpu::TextureView| {
                device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("ui2d edges"),
                    layout: &self.edge_layout,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                                buffer: &self.edge_buffer,
                                offset: 0,
                                size: wgpu::BufferSize::new(
                                    std::mem::size_of::<EdgeParams>() as u64
                                ),
                            }),
                        },
                        wgpu::BindGroupEntry {
                            binding: 2,
                            resource: wgpu::BindingResource::TextureView(source),
                        },
                    ],
                })
            };
            if layer.edge_groups.is_none() {
                layer.edge_groups =
                    Some([group(&layer.view), group(&layer.band), group(&layer.blur)]);
            }
        }
        self.steps = steps;
        self.quads = quads;
        self.edges = edges;
        self.active = true;
        self.dirty = true;
        Ok(recreated)
    }

    /// Redraws the layer if [`Self::set`] changed it since the last recording.
    pub fn record(&mut self, encoder: &mut wgpu::CommandEncoder, stats: &mut FrameStats) {
        if !self.active || !self.dirty {
            return;
        }
        self.dirty = false;
        let Some(layer) = &self.layer else { return };
        let mut draw_calls = 0;
        let mut cleared = false;
        let mut i = 0;
        let steps = &self.steps;
        // At least one pass, so an empty frame clears the layer.
        while i < steps.len() || !cleared {
            // A run of draws in one pass.
            let start = i;
            while i < steps.len() && matches!(steps[i], Step::Draw { .. }) {
                i += 1;
            }
            if i > start || !cleared {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("ui2d"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &layer.view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: if cleared {
                                wgpu::LoadOp::Load
                            } else {
                                wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT)
                            },
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    ..Default::default()
                });
                cleared = true;
                pass.set_pipeline(&self.quad_pipeline);
                pass.set_bind_group(0, &self.screen_group, &[]);
                pass.set_vertex_buffer(0, self.instances.slice(..));
                for step in &steps[start..i] {
                    let Step::Draw { texture, instances } = step else {
                        continue;
                    };
                    let group = match texture {
                        Some(h) => match self.textures.get(*h) {
                            Some(t) => &t.group,
                            None => continue,
                        },
                        None => &self.blank,
                    };
                    pass.set_bind_group(1, group, &[]);
                    pass.draw(0..4, instances.clone());
                    draw_calls += 1;
                }
            }
            if let Some(Step::Edges { index }) = steps.get(i)
                && let Some(groups) = &layer.edge_groups
            {
                let offset = (u64::from(*index) * EDGE_STRIDE) as u32;
                let runs = [
                    (&self.band_pipeline, &layer.band, &groups[0]),
                    (&self.blur_pipeline, &layer.blur, &groups[1]),
                    (&self.sides_pipeline, &layer.view, &groups[2]),
                ];
                for (k, (pipeline, target, group)) in runs.into_iter().enumerate() {
                    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("ui2d edges"),
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view: target,
                            depth_slice: None,
                            resolve_target: None,
                            ops: wgpu::Operations {
                                load: if k == 2 {
                                    wgpu::LoadOp::Load
                                } else {
                                    wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT)
                                },
                                store: wgpu::StoreOp::Store,
                            },
                        })],
                        ..Default::default()
                    });
                    pass.set_pipeline(pipeline);
                    pass.set_bind_group(0, group, &[offset]);
                    pass.draw(0..3, 0..1);
                    draw_calls += 1;
                }
            }
            if i < steps.len() && matches!(steps[i], Step::Edges { .. }) {
                i += 1;
            }
        }
        stats.ui_draw_calls = draw_calls;
    }
}
