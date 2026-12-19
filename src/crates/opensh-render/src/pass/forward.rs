//! Forward pass: opaque and masked geometry, the ocean, the sky behind them, then blended
//! geometry, into the HDR target (MSAA resolved).

use std::collections::HashMap;

use glam::Vec3;

use super::ocean::OceanPass;
use super::terrain::TerrainPass;
use super::{DEPTH_FORMAT, HDR_FORMAT, PassContext, sampler_entry, texture_entry, uniform_entry};
use crate::batch::{Batch, PassKind, PipelineKey};
use crate::gpu::{InstanceRaw, Vertex};
use crate::mesh_pool::BoundMesh;
use crate::renderer::FrameStats;

/// A filterable 2D array texture read by the fragment stage.
fn array_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2Array,
            multisampled: false,
        },
        count: None,
    }
}

/// Group 0 (frame) and group 1 (material) layouts, the forward pipelines and the sky.
#[derive(Debug)]
pub(crate) struct ForwardPass {
    contact: super::contact::ContactPass,
    frame_layout: wgpu::BindGroupLayout,
    material_layout: wgpu::BindGroupLayout,
    forward_layout: wgpu::PipelineLayout,
    forward_module: wgpu::ShaderModule,
    pipelines: HashMap<PipelineKey, wgpu::RenderPipeline>,
    sky: wgpu::RenderPipeline,
    /// The sky's group 1: the volumetric clouds' picture (`pass::clouds`).
    sky_clouds_layout: wgpu::BindGroupLayout,
    /// The sky's group 2: the data's cloud banks' picture (`pass::sky_banks`).
    sky_banks_layout: wgpu::BindGroupLayout,
    /// The sky's group 3: the night sky's stars by cell (`weather::star_grid`,
    /// `sky_stars.wgsl`), made once.
    sky_stars_layout: wgpu::BindGroupLayout,
    sky_stars: wgpu::BindGroup,
    /// MSAA sample count of the pipelines.
    samples: u32,
    /// The main view's opaque and masked draws as a render bundle (`frame.md`, "Render
    /// bundles").
    bundle: DrawBundle,
}

/// The opaque and masked draws of the last frames and, once they repeated, a render bundle
/// of them, replayed while they stay the same: wgpu then encodes one bundle instead of a
/// command per draw. The instance transforms are not part of it (the bundle reads the
/// instance buffer, rewritten every frame), so a room tilting with the hull, crew posed
/// into their meshes and lamps in the frame uniforms keep the bundle; a switched material,
/// a draw culled in or out or a regrown instance buffer record it again.
#[derive(Debug, Default)]
struct DrawBundle {
    /// The last frame's draws, with what the bundle binds for each.
    draws: Vec<(Batch, wgpu::BindGroup)>,
    /// What the bundle binds for all draws: the frame's group and the instance buffer.
    shared: Option<(wgpu::BindGroup, wgpu::Buffer, u32)>,
    contact: Option<wgpu::BindGroup>,
    bundle: Option<wgpu::RenderBundle>,
}

impl DrawBundle {
    /// Compares `batches` with the last frame's draws and keeps them; `true` when they
    /// are the same (the bundle, if made, is still valid).
    fn same(
        &mut self,
        cx: &PassContext<'_>,
        batches: &[Batch],
        samples: u32,
        contact: &wgpu::BindGroup,
    ) -> bool {
        let material = |b: &Batch| {
            &cx.materials
                .get(b.material)
                .expect("checked above")
                .bind_group
        };
        let shared = self.shared.as_ref().is_some_and(|(frame, instances, s)| {
            frame == cx.frame_bind_group && instances == cx.instances && *s == samples
        });
        if shared
            && self.contact.as_ref() == Some(contact)
            && self.draws.len() == batches.len()
            && self
                .draws
                .iter()
                .zip(batches)
                .all(|((a, g), b)| a == b && g == material(b))
        {
            return true;
        }
        self.bundle = None;
        self.contact = Some(contact.clone());
        self.shared = Some((cx.frame_bind_group.clone(), cx.instances.clone(), samples));
        self.draws.clear();
        self.draws
            .extend(batches.iter().map(|b| (b.clone(), material(b).clone())));
        false
    }
}

impl ForwardPass {
    pub fn new(device: &wgpu::Device, samples: u32) -> Self {
        let frame_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("frame"),
            entries: &[
                uniform_entry(0, wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT),
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
                    count: None,
                },
                texture_entry(3, true),
                texture_entry(4, true),
                sampler_entry(5),
                // Weather: the cloud map and its repeat sampler (weather.wgsl).
                texture_entry(6, true),
                sampler_entry(7),
                // The data's sky picture and sun texture and their sampler (data_sky.rs);
                // the data's cloud textures, one layer per weather type (weather.wgsl).
                texture_entry(8, true),
                array_entry(9),
                sampler_entry(10),
                // Hull damage marks: the mask and dirt arrays and their sampler
                // (hull_marks.rs).
                array_entry(11),
                array_entry(12),
                sampler_entry(13),
                // The data's cloud transition mask (weather.wgsl, with the cloud sampler).
                texture_entry(14, true),
                // The data's caustics picture (forward.wgsl, with the cloud sampler).
                texture_entry(15, true),
                // The volumetric clouds' Beer shadow map and panorama (weather.wgsl
                // `wx_volume_*`; pass/clouds.rs).
                texture_entry(16, true),
                texture_entry(17, true),
            ],
        });
        let material_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("material"),
            entries: &[
                // The vertex stage reads the UV transforms (animated textures).
                uniform_entry(0, wgpu::ShaderStages::VERTEX_FRAGMENT),
                texture_entry(1, true),
                sampler_entry(2),
                texture_entry(3, true),
                sampler_entry(4),
            ],
        });

        let contact = super::contact::ContactPass::new(device, &frame_layout, &material_layout);
        let forward_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("forward.wgsl"),
            source: wgpu::ShaderSource::Wgsl(with_frame!("forward.wgsl", "contact.wgsl").into()),
        });
        let forward_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("forward"),
            bind_group_layouts: &[
                Some(&frame_layout),
                Some(&material_layout),
                Some(&contact.layout),
            ],
            immediate_size: 0,
        });
        let sky_clouds_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("sky clouds"),
            entries: &[
                uniform_entry(0, wgpu::ShaderStages::FRAGMENT),
                texture_entry(1, true),
                texture_entry(2, true),
                sampler_entry(3),
            ],
        });
        let sky_banks_layout = super::sky_banks::sky_layout(device);
        let (sky_stars_layout, sky_stars) = sky_stars_group(device);
        let sky = sky_pipeline(
            device,
            &frame_layout,
            [&sky_clouds_layout, &sky_banks_layout, &sky_stars_layout],
            samples,
        );
        let mut pass = Self {
            contact,
            frame_layout,
            material_layout,
            forward_layout,
            forward_module,
            pipelines: HashMap::new(),
            sky,
            sky_clouds_layout,
            sky_banks_layout,
            sky_stars_layout,
            sky_stars,
            samples,
            bundle: DrawBundle::default(),
        };
        pass.make_pipelines(device, samples);
        pass
    }

    /// Remakes the pipelines for an MSAA count (the layouts, and so every bind group,
    /// stay).
    pub fn set_samples(&mut self, device: &wgpu::Device, samples: u32) {
        self.make_pipelines(device, samples);
        self.sky = sky_pipeline(
            device,
            &self.frame_layout,
            [
                &self.sky_clouds_layout,
                &self.sky_banks_layout,
                &self.sky_stars_layout,
            ],
            samples,
        );
    }

    fn make_pipelines(&mut self, device: &wgpu::Device, samples: u32) {
        self.samples = samples;
        self.bundle = DrawBundle::default();
        self.pipelines.clear();
        for pass in [PassKind::Opaque, PassKind::Mask, PassKind::Blend] {
            for double_sided in [false, true] {
                let key = PipelineKey { pass, double_sided };
                let p = forward_pipeline(
                    device,
                    &self.forward_layout,
                    &self.forward_module,
                    key,
                    samples,
                );
                self.pipelines.insert(key, p);
            }
        }
    }

    /// Group 0 layout (shared by the forward and sky pipelines).
    pub fn frame_layout(&self) -> &wgpu::BindGroupLayout {
        &self.frame_layout
    }

    /// The sky pipeline's group 1 layout (`pass::clouds` makes its groups).
    pub fn sky_clouds_layout(&self) -> &wgpu::BindGroupLayout {
        &self.sky_clouds_layout
    }

    /// The sky pipeline's group 2 layout (`pass::sky_banks` makes its groups).
    pub fn sky_banks_layout(&self) -> &wgpu::BindGroupLayout {
        &self.sky_banks_layout
    }

    /// Group 1 layout (also used by the masked shadow casters).
    pub fn material_layout(&self) -> &wgpu::BindGroupLayout {
        &self.material_layout
    }

    /// Records the pass: `clear` is the background colour (ignored by the sky), `sky` the
    /// sky's clouds and banks groups when the sky is drawn (`pass::clouds`,
    /// `pass::sky_banks`); `terrain`
    /// and then `ocean` (prepared for this frame, with the view's reflection picture and the
    /// mirrored sky banks' picture) are
    /// drawn after opaque and masked geometry; `keep_depth`
    /// stores the depth buffer for a later pass (the effects' soft particles); `bundle`
    /// replays the opaque and masked draws from a render bundle while they repeat (the
    /// main view; [`DrawBundle`]).
    #[allow(clippy::too_many_arguments)]
    pub fn record(
        &mut self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        cx: &PassContext<'_>,
        nearby: &[Batch],
        clear: Vec3,
        sky: Option<(&wgpu::BindGroup, &wgpu::BindGroup)>,
        terrain: Option<&TerrainPass>,
        ocean: Option<(&OceanPass, (&wgpu::BindGroup, &wgpu::BindGroup))>,
        keep_depth: bool,
        bundle: bool,
        stats: &mut FrameStats,
    ) {
        let contact = self.contact.record(device, encoder, cx, nearby).clone();
        let targets = cx.targets;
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
                    store: if keep_depth {
                        wgpu::StoreOp::Store
                    } else {
                        wgpu::StoreOp::Discard
                    },
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        pass.set_bind_group(0, cx.frame_bind_group, &[]);
        pass.set_vertex_buffer(1, cx.instances.slice(..));
        let batches = cx.batches;
        let first_blend = batches
            .iter()
            .position(|b| b.key.pass == PassKind::Blend)
            .unwrap_or(batches.len());
        let (depth_writing, blended) = batches.split_at(first_blend);
        let replay = bundle && !depth_writing.is_empty() && {
            let samples = self.samples;
            self.bundle.same(cx, depth_writing, samples, &contact)
        };
        if replay {
            if self.bundle.bundle.is_none() {
                let mut enc =
                    device.create_render_bundle_encoder(&wgpu::RenderBundleEncoderDescriptor {
                        label: Some("forward draws"),
                        color_formats: &[Some(HDR_FORMAT)],
                        depth_stencil: Some(wgpu::RenderBundleDepthStencil {
                            format: DEPTH_FORMAT,
                            depth_read_only: false,
                            stencil_read_only: true,
                        }),
                        sample_count: self.samples,
                        multiview: None,
                    });
                enc.set_bind_group(0, cx.frame_bind_group, &[]);
                enc.set_bind_group(2, &contact, &[]);
                enc.set_vertex_buffer(1, cx.instances.slice(..));
                self.draw_batches(&mut enc, cx, depth_writing, &mut FrameStats::default());
                self.bundle.bundle = Some(enc.finish(&wgpu::RenderBundleDescriptor {
                    label: Some("forward draws"),
                }));
            }
            pass.execute_bundles(self.bundle.bundle.iter());
            count_batches(cx, depth_writing, stats);
            stats.bundled_draw_calls += depth_writing.len() as u32;
            // A bundle leaves the pass's bindings unset.
            pass.set_bind_group(0, cx.frame_bind_group, &[]);
            pass.set_vertex_buffer(1, cx.instances.slice(..));
        } else {
            pass.set_bind_group(2, &contact, &[]);
            self.draw_batches(&mut pass, cx, depth_writing, stats);
        }
        // Terrain, ocean and sky after the last opaque or masked batch, before blended ones.
        if let Some(terrain) = terrain {
            terrain.draw(&mut pass, stats);
        }
        if let Some((ocean, groups)) = ocean {
            ocean.draw(&mut pass, groups, stats);
        }
        if let Some((clouds, banks)) = sky {
            pass.set_pipeline(&self.sky);
            pass.set_bind_group(1, clouds, &[]);
            pass.set_bind_group(2, banks, &[]);
            pass.set_bind_group(3, &self.sky_stars, &[]);
            pass.draw(0..3, 0..1);
        }
        if !blended.is_empty() {
            pass.set_bind_group(2, &contact, &[]);
            self.draw_batches(&mut pass, cx, blended, stats);
        }
    }

    /// Records `batches` (state set from scratch: pipeline, material, mesh buffers).
    fn draw_batches<'a>(
        &self,
        pass: &mut impl wgpu::util::RenderEncoder<'a>,
        cx: &PassContext<'_>,
        batches: &[Batch],
        stats: &mut FrameStats,
    ) {
        let mut current: Option<PipelineKey> = None;
        let mut current_material = None;
        let mut bound = BoundMesh::default();
        for b in batches {
            if current != Some(b.key) {
                pass.set_pipeline(&self.pipelines[&b.key]);
                current = Some(b.key);
            }
            if current_material != Some(b.material) {
                let m = cx.materials.get(b.material).expect("checked above");
                pass.set_bind_group(1, Some(&m.bind_group), &[]);
                current_material = Some(b.material);
            }
            let mesh = cx.meshes.get(b.mesh).expect("checked above");
            bound.draw(pass, mesh, b.instances.clone());
        }
        count_batches(cx, batches, stats);
    }
}

/// Adds `batches` to the frame's draw counts.
fn count_batches(cx: &PassContext<'_>, batches: &[Batch], stats: &mut FrameStats) {
    for b in batches {
        let mesh = cx.meshes.get(b.mesh).expect("checked above");
        stats.draw_calls += 1;
        stats.instances += b.instances.len() as u32;
        stats.triangles += u64::from(mesh.index_count / 3) * b.instances.len() as u64;
    }
}

fn forward_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    module: &wgpu::ShaderModule,
    key: PipelineKey,
    samples: u32,
) -> wgpu::RenderPipeline {
    let alpha_mode = match key.pass {
        PassKind::Opaque => 0.0,
        PassKind::Mask => 1.0,
        PassKind::Blend => 2.0,
    };
    let a2c = key.pass == PassKind::Mask && samples > 1;
    let constants = [
        ("ALPHA_MODE", alpha_mode),
        ("ALPHA_TO_COVERAGE", if a2c { 1.0 } else { 0.0 }),
    ];
    let blend =
        (key.pass == PassKind::Blend).then_some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING);
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(&format!("forward {key:?}")),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[Some(Vertex::layout()), Some(InstanceRaw::layout())],
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: (!key.double_sided).then_some(wgpu::Face::Back),
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(key.pass != PassKind::Blend),
            depth_compare: Some(wgpu::CompareFunction::Greater),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: wgpu::MultisampleState {
            count: samples,
            alpha_to_coverage_enabled: a2c,
            ..Default::default()
        },
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some("fs_contact"),
            compilation_options: wgpu::PipelineCompilationOptions {
                constants: &constants,
                ..Default::default()
            },
            targets: &[Some(wgpu::ColorTargetState {
                format: HDR_FORMAT,
                blend,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

/// The sky's group 3: the star grid's two read-only storage buffers (`sky_stars.wgsl`),
/// uploaded at creation.
fn sky_stars_group(device: &wgpu::Device) -> (wgpu::BindGroupLayout, wgpu::BindGroup) {
    use wgpu::util::DeviceExt;
    let entry = |binding| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only: true },
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    };
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("sky stars"),
        entries: &[entry(0), entry(1)],
    });
    let grid = crate::weather::star_grid();
    let stars = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("sky stars"),
        contents: bytemuck::cast_slice::<crate::weather::GpuStar, u8>(&grid.stars),
        usage: wgpu::BufferUsages::STORAGE,
    });
    let cells = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("sky star cells"),
        contents: bytemuck::cast_slice(&grid.cell_starts),
        usage: wgpu::BufferUsages::STORAGE,
    });
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("sky stars"),
        layout: &layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: stars.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: cells.as_entire_binding(),
            },
        ],
    });
    (layout, group)
}

/// The sky pipeline; `groups` are its groups 1-3 (clouds, cloud banks, stars).
fn sky_pipeline(
    device: &wgpu::Device,
    frame_layout: &wgpu::BindGroupLayout,
    groups: [&wgpu::BindGroupLayout; 3],
    samples: u32,
) -> wgpu::RenderPipeline {
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("sky.wgsl"),
        source: wgpu::ShaderSource::Wgsl(
            with_frame!("atmosphere.wgsl", "sky_stars.wgsl", "sky.wgsl").into(),
        ),
    });
    let [clouds_layout, banks_layout, stars_layout] = groups;
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("sky"),
        bind_group_layouts: &[
            Some(frame_layout),
            Some(clouds_layout),
            Some(banks_layout),
            Some(stars_layout),
        ],
        immediate_size: 0,
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("sky"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(false),
            // Only where nothing was drawn (cleared depth 0 = far plane).
            depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: wgpu::MultisampleState {
            count: samples,
            ..Default::default()
        },
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("fs_main"),
            compilation_options: Default::default(),
            targets: &[Some(HDR_FORMAT.into())],
        }),
        multiview_mask: None,
        cache: None,
    })
}
