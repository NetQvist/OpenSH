//! The hull map built on the GPU (`shaders/hull_map.wgsl`; `documentation/rendering/
//! hulls-in-water.md`, "On the GPU"): the CPU lays the map out
//! ([`crate::hullwater::MapLayout`], a few hundred bytes of uniforms), a compute pass writes
//! level 0 of the ocean's hull map and then each coarser level from the one below.

use crate::hullwater::{HullMapUniforms, MAP_LEVELS, MAP_SIZE};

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
    /// A layout was written since the last build was recorded.
    pending: bool,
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
            view_dimension: wgpu::TextureViewDimension::D2,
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
                        view_dimension: wgpu::TextureViewDimension::D2,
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
                base_mip_level: level as u32,
                mip_level_count: Some(1),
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
            pending: false,
        }
    }

    /// Writes the layout of this frame's map; [`Self::record`] builds it.
    pub(super) fn write(
        &mut self,
        queue: &crate::frame_queue::FrameQueue,
        uniforms: &HullMapUniforms,
    ) {
        queue.write_uniform(&self.uniforms, 0, bytemuck::bytes_of(uniforms));
        self.pending = true;
    }

    /// Records the build of the map last written (nothing when none is pending).
    pub(super) fn record(&mut self, encoder: &mut wgpu::CommandEncoder) {
        if !std::mem::take(&mut self.pending) {
            return;
        }
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("hull map"),
            timestamp_writes: None,
        });
        let groups = |side: usize| (side as u32).div_ceil(GROUP);
        pass.set_pipeline(&self.build);
        pass.set_bind_group(0, &self.level0, &[]);
        pass.dispatch_workgroups(groups(MAP_SIZE), groups(MAP_SIZE), 1);
        pass.set_pipeline(&self.downsample);
        for (k, group) in self.levels.iter().enumerate() {
            let side = MAP_SIZE >> (k + 1);
            pass.set_bind_group(0, group, &[]);
            pass.dispatch_workgroups(groups(side), groups(side), 1);
        }
    }
}

#[cfg(test)]
mod tests {
    use glam::Vec3;

    use super::*;
    use crate::hullwater::{
        HullField, HullWater, HullWaterFrame, HullWaterState, MAX_HULLS, build_map,
    };

    fn f16_to_f32(h: u16) -> f32 {
        let sign = if h & 0x8000 != 0 { -1.0 } else { 1.0 };
        let exp = i32::from((h >> 10) & 0x1f);
        let man = f32::from(h & 0x3ff);
        sign * match exp {
            0 => man * 2f32.powi(-24),
            31 => f32::INFINITY,
            e => (1.0 + man / 1024.0) * 2f32.powi(e - 15),
        }
    }

    /// Every level of the texture, as f32 texels.
    fn read_levels(
        ctx: &crate::context::GpuContext,
        texture: &wgpu::Texture,
    ) -> Vec<Vec<[f32; 4]>> {
        (0..MAP_LEVELS)
            .map(|level| {
                let n = (MAP_SIZE >> level) as u32;
                let row = (n * 8).div_ceil(256) * 256;
                let buffer = ctx.device.create_buffer(&wgpu::BufferDescriptor {
                    label: None,
                    size: u64::from(row * n),
                    usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                let mut encoder = ctx.device.create_command_encoder(&Default::default());
                encoder.copy_texture_to_buffer(
                    wgpu::TexelCopyTextureInfo {
                        texture,
                        mip_level: level as u32,
                        origin: wgpu::Origin3d::ZERO,
                        aspect: wgpu::TextureAspect::All,
                    },
                    wgpu::TexelCopyBufferInfo {
                        buffer: &buffer,
                        layout: wgpu::TexelCopyBufferLayout {
                            offset: 0,
                            bytes_per_row: Some(row),
                            rows_per_image: Some(n),
                        },
                    },
                    wgpu::Extent3d {
                        width: n,
                        height: n,
                        depth_or_array_layers: 1,
                    },
                );
                ctx.queue.submit([encoder.finish()]);
                buffer.map_async(wgpu::MapMode::Read, .., |r| r.expect("map"));
                ctx.device
                    .poll(wgpu::PollType::wait_indefinitely())
                    .expect("poll");
                let data = buffer.get_mapped_range(..).expect("mapped");
                let mut out = Vec::with_capacity((n * n) as usize);
                for j in 0..n as usize {
                    let line: &[u16] =
                        bytemuck::cast_slice(&data[j * row as usize..][..n as usize * 8]);
                    out.extend(
                        line.chunks_exact(4)
                            .map(|c| std::array::from_fn(|k| f16_to_f32(c[k]))),
                    );
                }
                out
            })
            .collect()
    }

    fn boat(x: f32, z: f32, heading: f32) -> HullWater {
        HullWater {
            position: Vec3::new(x, 0.0, z),
            heading,
            speed: 5.7,
            length: 67.0,
            beam: 6.2,
            deck: 1.8,
            rise_rate: 0.0,
            crossing_age: f32::INFINITY,
            tower: 4.0,
            tower_height: 4.5,
            seed: 7,
            wash: 0.0,
        }
    }

    /// The GPU's map, every level, equals the CPU's reference within the half floats'
    /// rounding: under way among other hulls, just surfaced, diving, surfacing, a fast
    /// destroyer, waves washing along stopped and moving hulls.
    #[test]
    fn gpu_hull_map_matches_the_cpu_reference() {
        let ctx = match crate::context::GpuContext::new(Default::default()) {
            Ok(c) => c,
            Err(e) => {
                eprintln!("skipping GPU test: {e}");
                return;
            }
        };
        let (texture, _) = super::super::hull_map_texture(&ctx.device);
        let mut builder = HullMapBuilder::new(&ctx.device, &texture);
        let b = boat(0.0, 0.0, 0.3);
        let scenes = [
            vec![b, boat(60.0, 80.0, 0.3), boat(-90.0, 40.0, 2.4)],
            vec![HullWater {
                crossing_age: 1.0,
                speed: 1.0,
                ..b
            }],
            vec![HullWater {
                crossing_age: 3.0,
                deck: -0.5,
                rise_rate: -1.0,
                ..b
            }],
            vec![HullWater {
                deck: -1.0,
                rise_rate: 1.0,
                ..b
            }],
            vec![
                HullWater {
                    speed: 15.0,
                    length: 114.0,
                    beam: 12.0,
                    heading: 4.0,
                    ..b
                },
                boat(30.0, -20.0, 2.0),
            ],
            // Waves washing at the waterline: a stopped hull and one under way.
            vec![
                HullWater {
                    speed: 0.0,
                    wash: 0.8,
                    ..b
                },
                HullWater {
                    wash: 0.4,
                    ..boat(70.0, -30.0, 1.0)
                },
            ],
        ];
        assert!(scenes.iter().all(|s| s.len() <= MAX_HULLS));
        for (n, hulls) in scenes.iter().enumerate() {
            let state = HullWaterState::from_frame(&HullWaterFrame { hulls });
            let camera = Vec3::new(10.0, 8.0, 3.0);
            let reference = build_map(&state, camera).expect("a map");
            let mut field = HullField::default();
            assert!(field.update(&state, camera));
            builder.write(&ctx.queue, &field.layout.uniforms());
            let mut encoder = ctx.device.create_command_encoder(&Default::default());
            builder.record(&mut encoder);
            ctx.queue.submit([encoder.finish()]);
            let levels = read_levels(&ctx, &texture);
            for (level, gpu) in levels.iter().enumerate() {
                let (cpu, _) = reference.level(level);
                let mut worst = (0.0f32, 0);
                for (k, (g, c)) in gpu.iter().zip(cpu).enumerate() {
                    for ch in 0..4 {
                        // Half floats: 11 significant bits (and a mean of rounded texels).
                        let err = (g[ch] - c[ch]).abs() - 2e-3 * c[ch].abs();
                        if err > worst.0 {
                            worst = (err, k);
                        }
                    }
                }
                assert!(
                    worst.0 < 2e-3,
                    "scene {n} level {level}: texel {} gpu {:?} cpu {:?}",
                    worst.1,
                    gpu[worst.1],
                    cpu[worst.1]
                );
            }
        }
    }
}
