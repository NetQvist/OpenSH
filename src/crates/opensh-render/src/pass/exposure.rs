//! Auto-exposure: luminance histogram of the resolved HDR image, then a one-workgroup
//! reduction to the exposure state the tonemap pass reads (`shaders/exposure.wgsl`).

use super::PassContext;
use crate::RenderError;
use crate::exposure::{ExposureReading, HISTOGRAM_BINS};
use crate::gpu::ExposureUniforms;
use crate::renderer::FrameStats;

/// Histogram workgroup edge (16×16 threads, one pixel each).
const TILE: u32 = 16;

/// Compute pipelines and their layout (absent without compute shaders).
#[derive(Debug)]
struct Pipelines {
    layout: wgpu::BindGroupLayout,
    histogram: wgpu::ComputePipeline,
    reduce: wgpu::ComputePipeline,
}

/// The exposure buffers and, when the adapter has compute shaders, the two pipelines.
#[derive(Debug)]
pub(crate) struct ExposurePass {
    pipelines: Option<Pipelines>,
    histogram: wgpu::Buffer,
    params: wgpu::Buffer,
    /// `vec4<f32>`: exposure EV, metered log2 luminance, target EV, valid flag. Storage for
    /// the reduction, uniform for the tonemap pass.
    state: wgpu::Buffer,
}

impl ExposurePass {
    /// `compute` = the adapter runs compute shaders; without, only the buffers exist and the
    /// pass records nothing.
    pub fn new(device: &wgpu::Device, compute: bool) -> Self {
        let buffer = |label, size, usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage,
                mapped_at_creation: false,
            })
        };
        use wgpu::BufferUsages as U;
        Self {
            pipelines: compute.then(|| Self::pipelines(device)),
            histogram: buffer(
                "exposure histogram",
                (HISTOGRAM_BINS * 4) as u64,
                U::STORAGE | U::COPY_DST,
            ),
            params: buffer(
                "exposure params",
                std::mem::size_of::<ExposureUniforms>() as u64,
                U::UNIFORM | U::COPY_DST,
            ),
            state: buffer(
                "exposure state",
                16,
                U::STORAGE | U::UNIFORM | U::COPY_SRC | U::COPY_DST,
            ),
        }
    }

    fn pipelines(device: &wgpu::Device) -> Pipelines {
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty,
            count: None,
        };
        let storage = wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only: false },
            has_dynamic_offset: false,
            min_binding_size: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("exposure"),
            entries: &[
                entry(
                    0,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
                entry(1, storage),
                entry(
                    2,
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                ),
                entry(3, storage),
            ],
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("exposure.wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../../shaders/exposure.wgsl").into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("exposure"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let make = |label, entry| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(label),
                layout: Some(&pipeline_layout),
                module: &module,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        Pipelines {
            histogram: make("exposure histogram", "histogram_main"),
            reduce: make("exposure reduce", "reduce_main"),
            layout,
        }
    }

    /// `true` if auto-exposure can run.
    pub fn supported(&self) -> bool {
        self.pipelines.is_some()
    }

    /// The state buffer (the tonemap pass binds it as a uniform).
    pub fn state(&self) -> &wgpu::Buffer {
        &self.state
    }

    /// The bind group reading the resolved HDR image; `None` without compute.
    pub fn bind_group(
        &self,
        device: &wgpu::Device,
        hdr: &wgpu::TextureView,
    ) -> Option<wgpu::BindGroup> {
        let p = self.pipelines.as_ref()?;
        Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("exposure"),
            layout: &p.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(hdr),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: self.histogram.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: self.params.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: self.state.as_entire_binding(),
                },
            ],
        }))
    }

    /// Uploads the per-frame parameters.
    pub fn write_uniforms(
        &self,
        queue: &crate::frame_queue::FrameQueue,
        uniforms: &ExposureUniforms,
    ) {
        queue.write_uniform(&self.params, 0, bytemuck::bytes_of(uniforms));
    }

    /// Forgets the adapted exposure: the next auto frame snaps to its target.
    pub fn reset(&self, queue: &crate::frame_queue::FrameQueue) {
        queue.write_buffer(&self.state, 0, &[0; 16]);
    }

    /// Records the histogram and the reduction when `enabled` (auto mode, supported).
    pub fn record(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        cx: &PassContext<'_>,
        enabled: bool,
        stats: &mut FrameStats,
    ) {
        let (Some(p), Some(bind_group), true) =
            (&self.pipelines, &cx.targets.exposure_bind_group, enabled)
        else {
            return;
        };
        encoder.clear_buffer(&self.histogram, 0, None);
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("exposure"),
            timestamp_writes: None,
        });
        pass.set_bind_group(0, bind_group, &[]);
        pass.set_pipeline(&p.histogram);
        pass.dispatch_workgroups(
            cx.targets.width.div_ceil(TILE),
            cx.targets.height.div_ceil(TILE),
            1,
        );
        pass.set_pipeline(&p.reduce);
        pass.dispatch_workgroups(1, 1, 1);
        stats.auto_exposure = true;
    }

    /// Reads the state back (blocking; tests and tools, never in the frame path). `None`
    /// before the first auto frame.
    pub fn read(
        &self,
        device: &wgpu::Device,
        queue: &crate::frame_queue::FrameQueue,
    ) -> Result<Option<ExposureReading>, RenderError> {
        let staging = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("exposure readback"),
            size: 16,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&Default::default());
        encoder.copy_buffer_to_buffer(&self.state, 0, &staging, 0, 16);
        queue.submit([encoder.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        staging.map_async(wgpu::MapMode::Read, .., move |r| {
            let _ = tx.send(r);
        });
        let err = |e: &dyn std::fmt::Display| RenderError::Readback(e.to_string());
        device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|e| err(&e))?;
        rx.recv().map_err(|e| err(&e))?.map_err(|e| err(&e))?;
        let v: [f32; 4] = {
            let data = staging.get_mapped_range(..).map_err(|e| err(&e))?;
            bytemuck::pod_read_unaligned(&data[..16])
        };
        staging.unmap();
        Ok((v[3] > 0.5).then_some(ExposureReading {
            exposure_ev: v[0],
            metered_log2: v[1],
            target_ev: v[2],
        }))
    }
}
