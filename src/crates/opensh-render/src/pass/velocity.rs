//! Motion vectors pass (`documentation/rendering/temporal.md`, "Motion vectors";
//! `shaders/velocity.wgsl`): right after the forward pass, the camera's motion for every
//! pixel from the depth buffer (with the sun's visibility there into the temporal mask),
//! the sea's own motion over it (`OceanPass::draw_motion`), then the moved instances with
//! their own motion (morphed meshes with their vertices' too). Runs only when the display
//! settings need motion vectors (temporal anti-aliasing, upscaling, motion blur).

use super::uniform_entry;
use crate::gpu::Vertex;
use crate::handle::Slots;
use crate::pass::ocean::OceanPass;
use crate::renderer::{MeshHandle, MeshKind};
use crate::resources::GpuMesh;
use crate::temporal::{MASK_FORMAT, MOTION_FORMAT, MovingRaw, SUN_FORMAT, VelocityUniforms};

/// What the motion vectors pass writes and reads besides the depth.
#[derive(Debug, Clone, Copy)]
pub(crate) struct VelocityTargets<'a> {
    pub motion: &'a wgpu::TextureView,
    /// The temporal mask (its shadow change; the particles add their coverage later).
    pub mask: &'a wgpu::TextureView,
    /// The sun's visibility per pixel: this frame's (written) and the previous frame's.
    pub sun: (&'a wgpu::TextureView, &'a wgpu::TextureView),
}

#[derive(Debug)]
pub(crate) struct VelocityPass {
    layout: wgpu::BindGroupLayout,
    camera: wgpu::RenderPipeline,
    object: wgpu::RenderPipeline,
    /// Morphed meshes: the previous positions from a storage buffer (`None` where the
    /// device cannot read storage buffers in vertex shaders or cannot morph).
    morph: Option<(wgpu::BindGroupLayout, wgpu::RenderPipeline)>,
    uniforms: wgpu::Buffer,
    /// The last uniforms written (the particles' own motion reads the same matrices).
    written: VelocityUniforms,
    instances: wgpu::Buffer,
}

fn create_instances(device: &wgpu::Device, capacity: u64) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("moving instances"),
        size: capacity.max(1) * std::mem::size_of::<MovingRaw>() as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

type Pipelines = (
    wgpu::BindGroupLayout,
    wgpu::RenderPipeline,
    wgpu::RenderPipeline,
    Option<(wgpu::BindGroupLayout, wgpu::RenderPipeline)>,
);

/// The layout and the pipelines for an MSAA count (the depth they read); the morph
/// pipeline when `morph`. Group 0 is the frame's (`frame_layout`: the sun's shadow).
fn pipelines(
    device: &wgpu::Device,
    frame_layout: &wgpu::BindGroupLayout,
    samples: u32,
    morph: bool,
) -> Pipelines {
    let multisampled = samples > 1;
    let layout = bind_layout(device, multisampled);
    let depth_type = if multisampled {
        "texture_depth_multisampled_2d"
    } else {
        "texture_depth_2d"
    };
    let source = with_frame!("velocity.wgsl").replace("DEPTH_TEXTURE_TYPE", depth_type);
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("velocity.wgsl"),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("motion vectors"),
        bind_group_layouts: &[Some(frame_layout), Some(&layout)],
        immediate_size: 0,
    });
    let morph_layout = morph.then(|| {
        device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("motion vectors (morph)"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: true },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        })
    });
    let morph_pipeline_layout = morph_layout.as_ref().map(|m| {
        device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("motion vectors (morph)"),
            bind_group_layouts: &[Some(frame_layout), Some(&layout), Some(m)],
            immediate_size: 0,
        })
    });
    // The camera's draw writes the mask and the sun's visibility; the objects keep them
    // (their surfaces' are already there, from the depth).
    let make = |label: &str,
                vs: &str,
                fs: &str,
                buffers: &[Option<wgpu::VertexBufferLayout<'_>>],
                layout: &wgpu::PipelineLayout| {
        motion_pipeline(device, &module, (label, vs, fs), buffers, layout)
    };
    let camera = make(
        "motion vectors (camera)",
        "vs_camera",
        "fs_camera",
        &[],
        &pipeline_layout,
    );
    let buffers = [Some(Vertex::layout()), Some(MovingRaw::layout())];
    let object = make(
        "motion vectors (objects)",
        "vs_object",
        "fs_object",
        &buffers,
        &pipeline_layout,
    );
    let morph = morph_layout.zip(morph_pipeline_layout).map(|(l, pl)| {
        let p = make(
            "motion vectors (morphed objects)",
            "vs_morph",
            "fs_object",
            &buffers,
            &pl,
        );
        (l, p)
    });
    (layout, camera, object, morph)
}

/// The bind group layout of the motion pass: the frame's mask and the depth (multisampled
/// or not) the passes read.
fn bind_layout(device: &wgpu::Device, multisampled: bool) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("motion vectors"),
        entries: &[
            uniform_entry(0, wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT),
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Depth,
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 2,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
        ],
    })
}

/// One motion pipeline: `(label, vertex entry, fragment entry)`. The camera's draw writes the
/// mask and the sun's visibility; the objects keep them (their surfaces' are already there,
/// from the depth).
fn motion_pipeline(
    device: &wgpu::Device,
    module: &wgpu::ShaderModule,
    (label, vs, fs): (&str, &str, &str),
    buffers: &[Option<wgpu::VertexBufferLayout<'_>>],
    pipeline_layout: &wgpu::PipelineLayout,
) -> wgpu::RenderPipeline {
    let mask = if fs == "fs_camera" {
        wgpu::ColorWrites::ALL
    } else {
        wgpu::ColorWrites::empty()
    };
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(pipeline_layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some(vs),
            compilation_options: Default::default(),
            buffers,
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            // Both sides: double-sided materials; the depth test sorts it out.
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some(fs),
            compilation_options: Default::default(),
            targets: &[
                Some(MOTION_FORMAT.into()),
                Some(wgpu::ColorTargetState {
                    format: MASK_FORMAT,
                    blend: None,
                    write_mask: mask,
                }),
                Some(wgpu::ColorTargetState {
                    format: SUN_FORMAT,
                    blend: None,
                    write_mask: mask,
                }),
            ],
        }),
        multiview_mask: None,
        cache: None,
    })
}

impl VelocityPass {
    /// `morph`: whether morphed meshes get their vertices' motion (the device morphs and
    /// reads storage buffers in vertex shaders).
    pub fn new(
        device: &wgpu::Device,
        frame_layout: &wgpu::BindGroupLayout,
        samples: u32,
        morph: bool,
    ) -> Self {
        let (layout, camera, object, morph) = pipelines(device, frame_layout, samples, morph);
        Self {
            layout,
            camera,
            object,
            morph,
            uniforms: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("motion vectors uniforms"),
                size: std::mem::size_of::<VelocityUniforms>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            written: bytemuck::Zeroable::zeroed(),
            instances: create_instances(device, 64),
        }
    }

    /// Remakes the layout and pipelines for an MSAA count.
    pub fn set_samples(
        &mut self,
        device: &wgpu::Device,
        frame_layout: &wgpu::BindGroupLayout,
        samples: u32,
    ) {
        (self.layout, self.camera, self.object, self.morph) =
            pipelines(device, frame_layout, samples, self.morph.is_some());
    }

    /// Uploads the frame's uniforms and moved instances.
    pub fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &crate::frame_queue::FrameQueue,
        uniforms: &VelocityUniforms,
        moving: &[(MeshHandle, MovingRaw)],
    ) {
        queue.write_uniform(&self.uniforms, 0, bytemuck::bytes_of(uniforms));
        self.written = *uniforms;
        if moving.is_empty() {
            return;
        }
        let bytes = std::mem::size_of_val(moving.first().map(|m| &m.1).expect("not empty"));
        if (moving.len() * bytes) as u64 > self.instances.size() {
            self.instances = create_instances(device, (moving.len() as u64).next_power_of_two());
        }
        let raw: Vec<MovingRaw> = moving.iter().map(|m| m.1).collect();
        queue.write_buffer(&self.instances, 0, bytemuck::cast_slice(&raw));
    }

    /// The uniforms of the frame being prepared ([`Self::prepare`]).
    pub fn uniforms(&self) -> &VelocityUniforms {
        &self.written
    }

    /// Records the pass into `targets` from the frame's depth buffer kept by the forward
    /// pass; `frame` is the view's frame bind group; `ocean` draws the sea's own motion (when it moves); `previous` gives a mesh
    /// whose morph changed since the last frame its previous positions.
    #[allow(clippy::too_many_arguments)]
    pub fn record<'a>(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        (frame, depth): (&wgpu::BindGroup, &wgpu::TextureView),
        targets: VelocityTargets<'_>,
        ocean: Option<&OceanPass>,
        meshes: &Slots<MeshKind, GpuMesh>,
        previous: &dyn Fn(MeshHandle) -> Option<&'a wgpu::Buffer>,
        moving: &[(MeshHandle, MovingRaw)],
    ) {
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("motion vectors"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.uniforms.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(depth),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(targets.sun.1),
                },
            ],
        });
        let attachment = |view| {
            Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })
        };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("motion vectors"),
            color_attachments: &[
                attachment(targets.motion),
                attachment(targets.mask),
                attachment(targets.sun.0),
            ],
            ..Default::default()
        });
        pass.set_bind_group(0, frame, &[]);
        pass.set_bind_group(1, &bind_group, &[]);
        pass.set_pipeline(&self.camera);
        pass.draw(0..3, 0..1);
        if let Some(ocean) = ocean {
            ocean.draw_motion(device, &mut pass, &self.uniforms, depth);
            // The sea's pipeline has a group 1 of its own: ours again.
            pass.set_bind_group(1, &bind_group, &[]);
        }
        if moving.is_empty() {
            return;
        }
        pass.set_vertex_buffer(1, self.instances.slice(..));
        // Runs of the same mesh (the list is sorted by mesh) are one instanced draw.
        let mut start = 0;
        while start < moving.len() {
            let mesh = moving[start].0;
            let end = moving[start..]
                .iter()
                .position(|m| m.0 != mesh)
                .map_or(moving.len(), |n| start + n);
            let morph = self.morph.as_ref().zip(previous(mesh));
            if let Some(m) = meshes.get(mesh) {
                if let Some(((layout, pipeline), before)) = morph {
                    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                        label: Some("motion vectors (morph)"),
                        layout,
                        entries: &[wgpu::BindGroupEntry {
                            binding: 0,
                            resource: before.as_entire_binding(),
                        }],
                    });
                    pass.set_pipeline(pipeline);
                    pass.set_bind_group(2, &group, &[]);
                } else {
                    pass.set_pipeline(&self.object);
                }
                // Each mesh alone: the morph's previous positions are read by
                // `vertex_index`, counted from the mesh's first vertex.
                m.draw_alone(&mut pass, start as u32..end as u32);
            }
            start = end;
        }
    }
}
