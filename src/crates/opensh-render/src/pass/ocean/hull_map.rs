//! The hull maps built on the GPU (`shaders/hull_map.wgsl`; `documentation/rendering/
//! hulls-in-water.md`, "On the GPU", "More than one map"): the CPU lays the maps out
//! ([`crate::hullwater::MapLayout`], a few kilobytes of uniforms), a compute pass writes
//! level 0 of each map in use (a layer of the ocean's hull map texture) and then each
//! coarser level from the one below.

use crate::hullwater::{HullMapUniforms, MAP_LEVELS, MAP_SIZE, MAX_MAPS};

#[cfg(test)]
mod tests;

/// Workgroup side of both entry points.
const GROUP: u32 = 8;

/// The pipelines, the uniform block and one bind group per level (made once per renderer;
/// the texture is fixed).
#[derive(Debug)]
pub(super) struct HullMapBuilder {
    build: wgpu::ComputePipeline,
    downsample: wgpu::ComputePipeline,
    uniforms: wgpu::Buffer,
    /// Level 0: the uniforms and level 0's storage view.
    level0: wgpu::BindGroup,
    /// Levels 1 …: the level's storage view and the level below.
    levels: Vec<wgpu::BindGroup>,
    /// The maps of a layout written since the last build was recorded (0: none pending).
    pending: u32,
}

impl HullMapBuilder {
    pub(super) fn new(device: &wgpu::Device, texture: &wgpu::Texture) -> Self {
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty,
            count: None,
        };
        let storage = wgpu::BindingType::StorageTexture {
            access: wgpu::StorageTextureAccess::WriteOnly,
            format: wgpu::TextureFormat::Rgba16Float,
            view_dimension: wgpu::TextureViewDimension::D2Array,
        };
        let build_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("hull map build"),
            entries: &[
                entry(
                    0,
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                ),
                entry(1, storage),
            ],
        });
        let down_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("hull map downsample"),
            entries: &[
                entry(1, storage),
                entry(
                    2,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                ),
            ],
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("hull_map.wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../../../shaders/hull_map.wgsl").into()),
        });
        let pipeline = |label, layout: &wgpu::BindGroupLayout, entry| {
            let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(label),
                bind_group_layouts: &[Some(layout)],
                immediate_size: 0,
            });
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(label),
                layout: Some(&pipeline_layout),
                module: &module,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        let build = pipeline("hull map build", &build_layout, "build");
        let downsample = pipeline("hull map downsample", &down_layout, "downsample");
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("hull map layout"),
            size: std::mem::size_of::<HullMapUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let view = |level: usize| {
            texture.create_view(&wgpu::TextureViewDescriptor {
                label: Some("hull map level"),
                dimension: Some(wgpu::TextureViewDimension::D2Array),
                base_mip_level: level as u32,
                mip_level_count: Some(1),
                base_array_layer: 0,
                array_layer_count: Some(MAX_MAPS as u32),
                ..Default::default()
            })
        };
        let views: Vec<wgpu::TextureView> = (0..MAP_LEVELS).map(view).collect();
        let level0 = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("hull map build"),
            layout: &build_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniforms.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&views[0]),
                },
            ],
        });
        let levels = (1..MAP_LEVELS)
            .map(|level| {
                device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("hull map downsample"),
                    layout: &down_layout,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: wgpu::BindingResource::TextureView(&views[level]),
                        },
                        wgpu::BindGroupEntry {
                            binding: 2,
                            resource: wgpu::BindingResource::TextureView(&views[level - 1]),
                        },
                    ],
                })
            })
            .collect();
        Self {
            build,
            downsample,
            uniforms,
            level0,
            levels,
            pending: 0,
        }
    }

    /// Writes the layout of this frame's maps; [`Self::record`] builds them.
    pub(super) fn write(
        &mut self,
        queue: &crate::frame_queue::FrameQueue,
        uniforms: &HullMapUniforms,
    ) {
        queue.write_uniform(&self.uniforms, 0, bytemuck::bytes_of(uniforms));
        self.pending = (uniforms.map[1] as u32).min(MAX_MAPS as u32);
    }

    /// Records the build of the maps last written (nothing when none is pending).
    pub(super) fn record(&mut self, encoder: &mut wgpu::CommandEncoder) {
        let maps = std::mem::take(&mut self.pending);
        if maps == 0 {
            return;
        }
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("hull map"),
            timestamp_writes: None,
        });
        let groups = |side: usize| (side as u32).div_ceil(GROUP);
        pass.set_pipeline(&self.build);
        pass.set_bind_group(0, &self.level0, &[]);
        pass.dispatch_workgroups(groups(MAP_SIZE), groups(MAP_SIZE), maps);
        pass.set_pipeline(&self.downsample);
        for (k, group) in self.levels.iter().enumerate() {
            let side = MAP_SIZE >> (k + 1);
            pass.set_bind_group(0, group, &[]);
            pass.dispatch_workgroups(groups(side), groups(side), maps);
        }
    }
}
