//! The ocean's wave grids on the GPU (`documentation/rendering/ocean/grids.md`, "Upload"): the
//! textures the ocean samples and the compute pass that blends two grid sets into them.
//!
//! Each [`OceanSet`] arrives with its texels in an upload buffer (written from the
//! caller's worker thread) and a GPU buffer of its own. A frame that draws the sea copies
//! a new set's texels into its buffer on the GPU and blends its two sets into the sampled
//! textures, every mip level, unless the same blend is already there; the render thread
//! copies no texels.
//!
//! For the motion vectors (`documentation/rendering/temporal.md`) the displacement shown
//! before a new blend is first copied into a texture of its own (the previous frame's
//! sea), only while motion vectors are on.

use crate::ocean::{OceanBlend, OceanTexels, mip_levels, texel_offset};

/// One level's block of the blend uniforms (`ocean_blend.wgsl`), at a 256-byte stride.
#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct LevelUniforms {
    size: u32,
    displacement: u32,
    derivatives: u32,
    cascade_stride: u32,
    w: f32,
    _pad: [u32; 3],
}

/// Stride of the per-level uniform blocks (the dynamic-offset alignment).
const LEVEL_STRIDE: u64 = 256;

/// The blend pipeline (made once per renderer).
#[derive(Debug)]
pub(super) struct BlendPipeline {
    targets: wgpu::BindGroupLayout,
    sources: wgpu::BindGroupLayout,
    pipeline: wgpu::ComputePipeline,
}

impl BlendPipeline {
    pub(super) fn new(device: &wgpu::Device, texels: OceanTexels) -> Self {
        let format = texels.format();
        let target = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::StorageTexture {
                access: wgpu::StorageTextureAccess::WriteOnly,
                format,
                view_dimension: wgpu::TextureViewDimension::D2Array,
            },
            count: None,
        };
        let targets = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ocean blend targets"),
            entries: &[target(0), target(1)],
        });
        let source = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Storage { read_only: true },
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let sources = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ocean blend sources"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: true,
                        min_binding_size: wgpu::BufferSize::new(
                            std::mem::size_of::<LevelUniforms>() as u64,
                        ),
                    },
                    count: None,
                },
                source(1),
                source(2),
            ],
        });
        let (name, texel, unpack) = match texels {
            OceanTexels::F32 => ("rgba32float", "vec4<f32>", "unpack_texel"),
            OceanTexels::F16 => ("rgba16float", "vec2<u32>", "unpack_texel_half"),
        };
        let source = include_str!("../../../shaders/ocean_blend.wgsl")
            .replace("TEXEL_FORMAT", name)
            .replace("array<TEXEL>", &format!("array<{texel}>"))
            .replace("UNPACK(", &format!("{unpack}("));
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("ocean_blend.wgsl"),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("ocean blend"),
            bind_group_layouts: &[Some(&targets), Some(&sources)],
            immediate_size: 0,
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("ocean blend"),
            layout: Some(&pipeline_layout),
            module: &module,
            entry_point: Some("main"),
            compilation_options: Default::default(),
            cache: None,
        });
        Self {
            targets,
            sources,
            pipeline,
        }
    }
}

/// The sampled textures and the blend's bind groups, for one `(resolution, cascades)`.
#[derive(Debug)]
pub(super) struct GpuGrids {
    pub(super) displacement: wgpu::TextureView,
    pub(super) derivatives: wgpu::TextureView,
    pub(super) resolution: u32,
    pub(super) layers: u32,
    /// The displacement texture (copied from for the previous frame's).
    displacement_texture: wgpu::Texture,
    /// The displacement before the last new blend (the previous frame's sea), every mip
    /// level; made on first use.
    pub(super) previous: Option<(wgpu::Texture, wgpu::TextureView)>,
    /// One bind group per mip level (its storage views).
    levels: Vec<wgpu::BindGroup>,
    /// The per-level uniform blocks.
    uniforms: wgpu::Buffer,
    /// The two sets' buffers bound for the blend, and their ids.
    sources: Option<((u64, u64), wgpu::BindGroup)>,
    /// The blend in the sampled textures: set ids and the weight's bits.
    shown: Option<(u64, u64, u32)>,
    /// The uniform blocks being written.
    blocks: Vec<u8>,
}

impl GpuGrids {
    pub(super) fn new(
        device: &wgpu::Device,
        pipeline: &BlendPipeline,
        texels: OceanTexels,
        resolution: u32,
        layers: u32,
    ) -> Self {
        let levels = mip_levels(resolution);
        let make = |label| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: resolution,
                    height: resolution,
                    depth_or_array_layers: layers,
                },
                mip_level_count: levels,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: texels.format(),
                usage: wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::STORAGE_BINDING
                    | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
                texture_binding_view_dimension: Some(wgpu::TextureViewDimension::D2Array),
            })
        };
        let displacement = make("ocean displacement");
        let derivatives = make("ocean derivatives");
        let view = |t: &wgpu::Texture, level: Option<u32>| {
            t.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2Array),
                base_mip_level: level.unwrap_or(0),
                mip_level_count: level.map(|_| 1),
                ..Default::default()
            })
        };
        let level_groups = (0..levels)
            .map(|level| {
                let (d, g) = (
                    view(&displacement, Some(level)),
                    view(&derivatives, Some(level)),
                );
                device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("ocean blend level"),
                    layout: &pipeline.targets,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: wgpu::BindingResource::TextureView(&d),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: wgpu::BindingResource::TextureView(&g),
                        },
                    ],
                })
            })
            .collect();
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ocean blend levels"),
            size: LEVEL_STRIDE * u64::from(levels),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            displacement: view(&displacement, None),
            derivatives: view(&derivatives, None),
            resolution,
            layers,
            displacement_texture: displacement,
            previous: None,
            levels: level_groups,
            uniforms,
            sources: None,
            shown: None,
            blocks: vec![0; levels as usize * LEVEL_STRIDE as usize],
        }
    }

    /// Makes the sampled textures hold `blend` (recording the blend into `encoder`);
    /// nothing when they already do. With `keep_previous`, a new blend first copies the
    /// displacement shown so far into [`Self::previous`]. Returns whether it did.
    pub(super) fn show(
        &mut self,
        device: &wgpu::Device,
        queue: &crate::frame_queue::FrameQueue,
        encoder: &mut wgpu::CommandEncoder,
        pipeline: &BlendPipeline,
        blend: &OceanBlend,
        keep_previous: bool,
    ) -> bool {
        let single = blend.is_single();
        let (a, b) = (&blend.a, if single { &blend.a } else { &blend.b });
        let w = if single { 0.0 } else { blend.w };
        let key = (a.id(), b.id(), w.to_bits());
        if self.shown == Some(key) {
            return false;
        }
        let (Some(buffer_a), Some(buffer_b)) = (&a.buffer, &b.buffer) else {
            return false;
        };
        // The sets' texels into their buffers (the first blend of each).
        a.record_upload(encoder);
        b.record_upload(encoder);
        let kept = keep_previous && self.shown.is_some();
        if kept {
            self.copy_previous(device, encoder);
        }
        let ids = (a.id(), b.id());
        if self.sources.as_ref().is_none_or(|(k, _)| *k != ids) {
            let group =
                device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("ocean blend sources"),
                    layout: &pipeline.sources,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                                buffer: &self.uniforms,
                                offset: 0,
                                size: wgpu::BufferSize::new(
                                    std::mem::size_of::<LevelUniforms>() as u64
                                ),
                            }),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: buffer_a.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 2,
                            resource: buffer_b.as_entire_binding(),
                        },
                    ],
                });
            self.sources = Some((ids, group));
        }
        let n = self.resolution;
        let stride = texel_offset(n, 1, 0, 0) as u32;
        for level in 0..self.levels.len() as u32 {
            let u = LevelUniforms {
                size: (n >> level).max(1),
                displacement: texel_offset(n, 0, 0, level) as u32,
                derivatives: texel_offset(n, 0, 1, level) as u32,
                cascade_stride: stride,
                w,
                _pad: [0; 3],
            };
            let at = level as usize * LEVEL_STRIDE as usize;
            self.blocks[at..at + std::mem::size_of::<LevelUniforms>()]
                .copy_from_slice(bytemuck::bytes_of(&u));
        }
        queue.write_uniform(&self.uniforms, 0, &self.blocks);
        let sources = &self.sources.as_ref().expect("bound above").1;
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("ocean blend"),
            timestamp_writes: None,
        });
        pass.set_pipeline(&pipeline.pipeline);
        for (level, group) in self.levels.iter().enumerate() {
            let size = (n >> level).max(1);
            pass.set_bind_group(0, group, &[]);
            pass.set_bind_group(1, sources, &[level as u32 * LEVEL_STRIDE as u32]);
            pass.dispatch_workgroups(size.div_ceil(8), size.div_ceil(8), self.layers);
        }
        drop(pass);
        self.shown = Some(key);
        kept
    }

    /// Records the copy of the displacement shown (every level) into [`Self::previous`].
    fn copy_previous(&mut self, device: &wgpu::Device, encoder: &mut wgpu::CommandEncoder) {
        let source = &self.displacement_texture;
        let (texture, _) = self.previous.get_or_insert_with(|| {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("ocean displacement (previous frame)"),
                size: source.size(),
                mip_level_count: source.mip_level_count(),
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: source.format(),
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
                texture_binding_view_dimension: Some(wgpu::TextureViewDimension::D2Array),
            });
            let view = texture.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2Array),
                ..Default::default()
            });
            (texture, view)
        });
        for level in 0..source.mip_level_count() {
            let size = (self.resolution >> level).max(1);
            encoder.copy_texture_to_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: source,
                    mip_level: level,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                wgpu::TexelCopyTextureInfo {
                    texture,
                    mip_level: level,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                wgpu::Extent3d {
                    width: size,
                    height: size,
                    depth_or_array_layers: self.layers,
                },
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Both shader variants compile (the adapter in use picks one; `F16` only where 32-bit
    /// floats do not filter).
    #[test]
    fn gpu_blend_pipelines_compile_for_both_formats() {
        let ctx = match crate::context::GpuContext::new(Default::default()) {
            Ok(c) => c,
            Err(e) => {
                eprintln!("skipping GPU test: {e}");
                return;
            }
        };
        for texels in [OceanTexels::F32, OceanTexels::F16] {
            let scope = ctx.device.push_error_scope(wgpu::ErrorFilter::Validation);
            let pipeline = BlendPipeline::new(&ctx.device, texels);
            let _grids = GpuGrids::new(&ctx.device, &pipeline, texels, 16, 2);
            let error = crate::context::block_on(scope.pop());
            assert!(error.is_none(), "{texels:?}: {error:?}");
        }
    }
}
