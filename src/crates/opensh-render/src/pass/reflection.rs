//! Reflection pass (`documentation/rendering/reflections.md`): the view mirrored at sea
//! level ([`crate::reflection::ReflectionView`]), drawn before the forward pass into a
//! picture the sea samples (the ocean's group 2), distorted by the waves. Opaque and
//! masked instances and the terrain, cut at the sea, no sky (transparent: the sea keeps its
//! sky reflection there), no MSAA, no fog (the sea fogs the reflected path), no sun
//! shadows. Each view (the main view and the secondary view) has its own picture.

use std::collections::HashMap;

use super::terrain::TerrainPass;
use super::{DEPTH_FORMAT, HDR_FORMAT, PassContext, uniform_entry};
use crate::batch::{Batch, PassKind, PipelineKey};
use crate::gpu::{InstanceRaw, Vertex};
use crate::reflection::ReflectionView;
use crate::renderer::FrameStats;

/// Largest distance (m) from the sea surface to the reflected object used for the waves'
/// distortion of the picture: beyond it the reflected rays' spread is taken at this
/// distance (*our choice*: the far coast's reflection stays a broken column, not noise).
const MAX_DISTORT_DISTANCE: f32 = 200.0;

/// The ocean's group 2 uniform block (`ocean.wgsl` `Reflection`).
#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct ReflectionUniforms {
    /// World → clip of the mirrored view.
    view_proj: [[f32; 4]; 4],
    /// x: 1 = a picture is drawn, y: projection `p22`, z: `p32` (reverse-Z depth
    /// `= p32 / d − p22`), w: largest distortion distance (m).
    params: [f32; 4],
    /// xyz: the mirrored eye.
    eye: [f32; 4],
    /// xyz: the mirrored eye's forward direction.
    forward: [f32; 4],
    /// xy: the picture's size (px), zw: the 3D image's size (px).
    size: [f32; 4],
}

impl ReflectionUniforms {
    const OFF: Self = Self {
        view_proj: [[0.0; 4]; 4],
        params: [0.0; 4],
        eye: [0.0; 4],
        forward: [0.0; 4],
        size: [0.0; 4],
    };

    fn new(v: &ReflectionView, picture: (u32, u32), image: (u32, u32)) -> Self {
        let (p32, p22) = v.depth_terms;
        Self {
            view_proj: v.view_proj.to_cols_array_2d(),
            params: [1.0, p22, p32, MAX_DISTORT_DISTANCE],
            eye: v.eye.extend(1.0).to_array(),
            forward: v.forward.extend(0.0).to_array(),
            size: [
                picture.0 as f32,
                picture.1 as f32,
                image.0 as f32,
                image.1 as f32,
            ],
        }
    }
}

/// One view's picture.
#[derive(Debug)]
struct Picture {
    size: (u32, u32),
    color: wgpu::TextureView,
    depth: wgpu::TextureView,
    uniforms: wgpu::Buffer,
    /// The ocean's group 2 with this picture.
    bind_group: wgpu::BindGroup,
}

/// Which view a picture belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReflectionSlot {
    Main = 0,
    Secondary = 1,
}

#[derive(Debug)]
pub(crate) struct ReflectionPass {
    /// The ocean's group 2: uniforms, picture, its depth, a linear clamp sampler.
    layout: wgpu::BindGroupLayout,
    pipelines: HashMap<PipelineKey, wgpu::RenderPipeline>,
    /// The mirrored view's frame uniforms (group 0 of the pass).
    frame_buffer: wgpu::Buffer,
    sampler: wgpu::Sampler,
    /// Group 2 without a picture (reflections off: 1×1 placeholders, uniforms off).
    off: wgpu::BindGroup,
    pictures: [Option<Picture>; 2],
}

impl ReflectionPass {
    pub fn new(
        device: &wgpu::Device,
        queue: &crate::frame_queue::FrameQueue,
        frame_layout: &wgpu::BindGroupLayout,
        material_layout: &wgpu::BindGroupLayout,
    ) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ocean reflection"),
            entries: &[
                uniform_entry(0, wgpu::ShaderStages::FRAGMENT),
                super::texture_entry(1, true),
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                super::sampler_entry(3),
            ],
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("forward.wgsl (reflection)"),
            source: wgpu::ShaderSource::Wgsl(with_frame!("forward.wgsl").into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("reflection"),
            bind_group_layouts: &[Some(frame_layout), Some(material_layout)],
            immediate_size: 0,
        });
        let mut pipelines = HashMap::new();
        for pass in [PassKind::Opaque, PassKind::Mask] {
            for double_sided in [false, true] {
                let key = PipelineKey { pass, double_sided };
                let p = pipeline(device, &pipeline_layout, &module, key);
                pipelines.insert(key, p);
            }
        }
        let frame_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("reflection frame uniforms"),
            size: std::mem::size_of::<crate::gpu::FrameUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("reflection"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let (color, depth) = textures(device, (1, 1));
        let uniforms = uniform_buffer(device);
        queue.write_uniform(&uniforms, 0, bytemuck::bytes_of(&ReflectionUniforms::OFF));
        let off = bind_group(device, &layout, &uniforms, &color, &depth, &sampler);
        Self {
            layout,
            pipelines,
            frame_buffer,
            sampler,
            off,
            pictures: [None, None],
        }
    }

    /// The ocean's group 2 layout.
    pub fn layout(&self) -> &wgpu::BindGroupLayout {
        &self.layout
    }

    /// The mirrored view's frame uniform buffer (bound by the renderer's frame group for
    /// this pass).
    pub fn frame_buffer(&self) -> &wgpu::Buffer {
        &self.frame_buffer
    }

    /// Makes the picture of `slot` `size` (kept while the size stays) and writes its
    /// uniforms for `view` drawn over a 3D image of `image` pixels.
    pub fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &crate::frame_queue::FrameQueue,
        slot: ReflectionSlot,
        size: (u32, u32),
        view: &ReflectionView,
        image: (u32, u32),
    ) {
        let entry = &mut self.pictures[slot as usize];
        if entry.as_ref().is_none_or(|p| p.size != size) {
            let (color, depth) = textures(device, size);
            let uniforms = uniform_buffer(device);
            let bind_group = bind_group(
                device,
                &self.layout,
                &uniforms,
                &color,
                &depth,
                &self.sampler,
            );
            *entry = Some(Picture {
                size,
                color,
                depth,
                uniforms,
                bind_group,
            });
        }
        if let Some(p) = entry {
            let u = ReflectionUniforms::new(view, size, image);
            queue.write_uniform(&p.uniforms, 0, bytemuck::bytes_of(&u));
        }
    }

    /// Drops the picture of `slot` (the view went or reflections were turned off).
    pub fn release(&mut self, slot: ReflectionSlot) {
        self.pictures[slot as usize] = None;
    }

    /// The picture of `slot` and its size, for a frame capture.
    pub fn picture(&self, slot: ReflectionSlot) -> Option<(&wgpu::TextureView, (u32, u32))> {
        let p = self.pictures[slot as usize].as_ref()?;
        Some((&p.color, p.size))
    }

    /// The ocean's group 2 for a frame of `slot`: its picture when `on`, else none.
    pub fn ocean_bind_group(&self, slot: ReflectionSlot, on: bool) -> &wgpu::BindGroup {
        match &self.pictures[slot as usize] {
            Some(p) if on => &p.bind_group,
            _ => &self.off,
        }
    }

    /// Records the pass into the picture of `slot`: `batches` (opaque and masked, in the
    /// instance buffer of `cx`), then the terrain. `frame_bind_group` binds the mirrored
    /// view's frame uniforms.
    #[allow(clippy::too_many_arguments)]
    pub fn record(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        cx: &PassContext<'_>,
        slot: ReflectionSlot,
        frame_bind_group: &wgpu::BindGroup,
        batches: &[Batch],
        terrain: Option<&TerrainPass>,
        stats: &mut FrameStats,
    ) {
        let Some(p) = &self.pictures[slot as usize] else {
            return;
        };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("reflection"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &p.color,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &p.depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(0.0),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        pass.set_bind_group(0, frame_bind_group, &[]);
        pass.set_vertex_buffer(1, cx.instances.slice(..));
        let mut current: Option<PipelineKey> = None;
        let mut current_material = None;
        let mut bound = crate::mesh_pool::BoundMesh::default();
        for b in batches {
            let Some(pipeline) = self.pipelines.get(&b.key) else {
                continue;
            };
            if current != Some(b.key) {
                pass.set_pipeline(pipeline);
                current = Some(b.key);
            }
            if current_material != Some(b.material) {
                let m = cx.materials.get(b.material).expect("checked by prepare");
                pass.set_bind_group(1, &m.bind_group, &[]);
                current_material = Some(b.material);
            }
            let mesh = cx.meshes.get(b.mesh).expect("checked by prepare");
            bound.draw(&mut pass, mesh, b.instances.clone());
            stats.reflection_draw_calls += 1;
            stats.reflection_instances += b.instances.len() as u32;
        }
        if let Some(terrain) = terrain {
            stats.reflection_draw_calls += terrain.draw_reflection(&mut pass);
        }
    }
}

fn pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    module: &wgpu::ShaderModule,
    key: PipelineKey,
) -> wgpu::RenderPipeline {
    let alpha_mode = if key.pass == PassKind::Mask { 1.0 } else { 0.0 };
    let constants = [("ALPHA_MODE", alpha_mode), ("REFLECTION", 1.0)];
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(&format!("reflection {key:?}")),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[Some(Vertex::layout()), Some(InstanceRaw::layout())],
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            // The mirror flips every triangle's winding: front faces turn clockwise.
            front_face: wgpu::FrontFace::Cw,
            cull_mode: (!key.double_sided).then_some(wgpu::Face::Back),
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Greater),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some("fs_main"),
            compilation_options: wgpu::PipelineCompilationOptions {
                constants: &constants,
                ..Default::default()
            },
            targets: &[Some(wgpu::ColorTargetState {
                format: HDR_FORMAT,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

/// The picture (HDR colour, alpha = covered) and its depth, both sampled by the sea.
fn textures(
    device: &wgpu::Device,
    (width, height): (u32, u32),
) -> (wgpu::TextureView, wgpu::TextureView) {
    let make = |label, format| {
        device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
            .create_view(&Default::default())
    };
    (
        make("reflection", HDR_FORMAT),
        make("reflection depth", DEPTH_FORMAT),
    )
}

fn uniform_buffer(device: &wgpu::Device) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("reflection uniforms"),
        size: std::mem::size_of::<ReflectionUniforms>() as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    uniforms: &wgpu::Buffer,
    color: &wgpu::TextureView,
    depth: &wgpu::TextureView,
    sampler: &wgpu::Sampler,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("ocean reflection"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: uniforms.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(color),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(depth),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    })
}
