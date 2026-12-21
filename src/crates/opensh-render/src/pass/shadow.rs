//! Sun shadow pass: one depth-only render per cascade into a layer of the shadow map.

use std::collections::HashMap;

use super::{PassContext, SHADOW_FORMAT};
use crate::batch::{PassKind, PipelineKey};
use crate::gpu::{CASCADE_STRIDE, CascadeUniforms, InstanceRaw, Vertex};
use crate::renderer::FrameStats;
use crate::shadow::{Cascade, MAX_CASCADES, ShadowSettings};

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

/// The shadow caster pipelines, the cascade matrices and the shadow map.
#[derive(Debug)]
pub(crate) struct ShadowPass {
    /// Shadow casters by (pass, double-sided); opaque and mask only.
    pipelines: HashMap<PipelineKey, wgpu::RenderPipeline>,
    /// [`MAX_CASCADES`] cascade matrices at [`CASCADE_STRIDE`].
    cascade_buffer: wgpu::Buffer,
    cascade_bind_group: wgpu::BindGroup,
    maps: ShadowMaps,
    sampler: wgpu::Sampler,
}

impl ShadowPass {
    /// `material_layout` is the forward pass's (masked casters read the base colour).
    pub fn new(
        device: &wgpu::Device,
        material_layout: &wgpu::BindGroupLayout,
        settings: ShadowSettings,
    ) -> Self {
        // Group 0: one cascade's matrix (dynamic offset).
        let cascade_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("shadow cascade"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let pipelines = depth_pipelines(device, &cascade_layout, material_layout, false);
        let cascade_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("shadow cascades"),
            size: CASCADE_STRIDE * MAX_CASCADES as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let cascade_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("shadow cascade"),
            layout: &cascade_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &cascade_buffer,
                    offset: 0,
                    size: wgpu::BufferSize::new(std::mem::size_of::<CascadeUniforms>() as u64),
                }),
            }],
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("shadow"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            compare: Some(wgpu::CompareFunction::LessEqual),
            ..Default::default()
        });
        Self {
            pipelines,
            cascade_buffer,
            cascade_bind_group,
            maps: ShadowMaps::new(device, settings),
            sampler,
        }
    }

    /// Settings in use (clamped to what is supported).
    pub fn settings(&self) -> ShadowSettings {
        self.maps.settings
    }

    /// Applies new settings; reallocates the shadow map when its size or cascade count
    /// changes. Returns `true` when the frame bind group (which samples the map) must be
    /// rebuilt.
    pub fn set_settings(&mut self, device: &wgpu::Device, settings: ShadowSettings) -> bool {
        let settings = settings.clamped();
        let old = self.maps.settings;
        if (old.cascades, old.resolution, old.enabled())
            == (settings.cascades, settings.resolution, settings.enabled())
        {
            self.maps.settings = settings;
            return false;
        }
        self.maps = ShadowMaps::new(device, settings);
        true
    }

    /// The whole shadow map, for sampling in the frame bind group.
    pub fn array_view(&self) -> &wgpu::TextureView {
        &self.maps.array_view
    }

    /// One view per cascade and the maps' edge in texels, for a frame capture.
    pub fn layers(&self) -> (&[wgpu::TextureView], u32) {
        (&self.maps.layer_views, self.maps.settings.resolution)
    }

    /// The comparison sampler of the frame bind group.
    pub fn sampler(&self) -> &wgpu::Sampler {
        &self.sampler
    }

    /// Uploads the cascade matrices.
    pub fn write_cascades(&self, queue: &crate::frame_queue::FrameQueue, cascades: &[Cascade]) {
        for (i, c) in cascades.iter().enumerate() {
            let u = CascadeUniforms {
                view_proj: c.view_proj.to_cols_array_2d(),
                _pad: [[0.0; 4]; 12],
            };
            queue.write_uniform(
                &self.cascade_buffer,
                i as u64 * CASCADE_STRIDE,
                bytemuck::bytes_of(&u),
            );
        }
    }

    /// Records one depth-only pass per cascade: the opaque and masked casters in its
    /// volume (`PassContext::shadow_batches`).
    pub fn record(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        cx: &PassContext<'_>,
        cascades: usize,
        stats: &mut FrameStats,
    ) {
        for (i, layer) in self.maps.layer_views.iter().take(cascades).enumerate() {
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
            let Some(batches) = cx.shadow_batches.get(i) else {
                continue;
            };
            draw_depth(&mut pass, cx, &self.pipelines, batches);
            stats.shadow_draw_calls += batches.len() as u32;
            stats.shadow_cascades += 1;
        }
    }
}

/// Both sets of batches contain only opaque and alpha-tested geometry.
pub(super) fn draw_depth(
    pass: &mut wgpu::RenderPass<'_>,
    cx: &PassContext<'_>,
    pipelines: &HashMap<PipelineKey, wgpu::RenderPipeline>,
    batches: &[crate::batch::Batch],
) {
    pass.set_vertex_buffer(1, cx.instances.slice(..));
    let mut current: Option<PipelineKey> = None;
    let mut current_material = None;
    let mut bound = crate::mesh_pool::BoundMesh::default();
    for b in batches {
        if current != Some(b.key) {
            pass.set_pipeline(&pipelines[&b.key]);
            current = Some(b.key);
            current_material = None;
        }
        if b.key.pass == PassKind::Mask && current_material != Some(b.material) {
            let m = cx.materials.get(b.material).expect("checked above");
            pass.set_bind_group(1, &m.bind_group, &[]);
            current_material = Some(b.material);
        }
        let mesh = cx.meshes.get(b.mesh).expect("checked above");
        bound.draw(pass, mesh, b.instances.clone());
    }
}

/// The camera and cascade blocks both start with the view-projection matrix.
pub(super) fn depth_pipelines(
    device: &wgpu::Device,
    cascade_layout: &wgpu::BindGroupLayout,
    material_layout: &wgpu::BindGroupLayout,
    camera: bool,
) -> HashMap<PipelineKey, wgpu::RenderPipeline> {
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("shadow.wgsl"),
        source: wgpu::ShaderSource::Wgsl(include_str!("../../shaders/shadow.wgsl").into()),
    });
    let opaque_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("shadow opaque"),
        bind_group_layouts: &[Some(cascade_layout)],
        immediate_size: 0,
    });
    let mask_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("shadow mask"),
        bind_group_layouts: &[Some(cascade_layout), Some(material_layout)],
        immediate_size: 0,
    });
    let mut pipelines = HashMap::new();
    for pass in [PassKind::Opaque, PassKind::Mask] {
        for double_sided in [false, true] {
            let key = PipelineKey { pass, double_sided };
            let mask = pass == PassKind::Mask;
            let p = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(&format!("shadow {key:?}")),
                layout: Some(if mask { &mask_layout } else { &opaque_layout }),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some(if mask { "vs_mask" } else { "vs_main" }),
                    compilation_options: Default::default(),
                    buffers: &[Some(Vertex::layout()), Some(InstanceRaw::layout())],
                },
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    front_face: wgpu::FrontFace::Ccw,
                    cull_mode: (!double_sided).then_some(wgpu::Face::Back),
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: if camera {
                        super::DEPTH_FORMAT
                    } else {
                        SHADOW_FORMAT
                    },
                    depth_write_enabled: Some(true),
                    depth_compare: Some(if camera {
                        wgpu::CompareFunction::Greater
                    } else {
                        wgpu::CompareFunction::Less
                    }),
                    stencil: Default::default(),
                    // Receivers are offset along their normal in forward.wgsl; a small slope
                    // bias here covers the rest.
                    bias: wgpu::DepthBiasState {
                        constant: 0,
                        slope_scale: if camera { 0.0 } else { 1.0 },
                        clamp: 0.0,
                    },
                }),
                multisample: wgpu::MultisampleState::default(),
                fragment: mask.then_some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some("fs_mask"),
                    compilation_options: Default::default(),
                    targets: &[],
                }),
                multiview_mask: None,
                cache: None,
            });
            pipelines.insert(key, p);
        }
    }
    pipelines
}
