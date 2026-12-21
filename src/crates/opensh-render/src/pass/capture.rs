//! Reads one of the frame's buffers back to the CPU (`documentation/rendering/frame-capture.md`):
//! a full-screen draw copies it into an `Rgba32Float` target, which is then mapped. The
//! buffers need no usage beyond the `TEXTURE_BINDING` they have, so a frame costs the same
//! whether or not it is ever captured. Tools and tests only, never in the frame path.

use crate::RenderError;
use crate::frame_queue::FrameQueue;

/// The copy's format: every buffer's values fit, NaN and infinities included.
const COPY_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba32Float;
/// Bytes per texel of [`COPY_FORMAT`].
const TEXEL_BYTES: u32 = 16;

/// How the shader binds a buffer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CaptureSource {
    /// A single-sampled colour texture.
    Color,
    /// A single-sampled depth texture.
    Depth,
    /// A multisampled depth texture (its first sample is read).
    DepthMsaa,
}

impl CaptureSource {
    fn entry_point(self) -> &'static str {
        match self {
            Self::Color => "fs_color",
            Self::Depth => "fs_depth",
            Self::DepthMsaa => "fs_depth_msaa",
        }
    }

    fn sample_type(self) -> wgpu::TextureSampleType {
        match self {
            Self::Color => wgpu::TextureSampleType::Float { filterable: false },
            Self::Depth | Self::DepthMsaa => wgpu::TextureSampleType::Depth,
        }
    }
}

/// The capture shader; its pipelines are made as they are asked for.
#[derive(Debug)]
pub(crate) struct CapturePass {
    module: wgpu::ShaderModule,
}

impl CapturePass {
    pub fn new(device: &wgpu::Device) -> Self {
        Self {
            module: device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("capture.wgsl"),
                source: wgpu::ShaderSource::Wgsl(include_str!("../../shaders/capture.wgsl").into()),
            }),
        }
    }

    fn pipeline(
        &self,
        device: &wgpu::Device,
        source: CaptureSource,
    ) -> (wgpu::RenderPipeline, wgpu::BindGroupLayout) {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("capture"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: source.sample_type(),
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: source == CaptureSource::DepthMsaa,
                },
                count: None,
            }],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("capture"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("capture"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &self.module,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &self.module,
                entry_point: Some(source.entry_point()),
                compilation_options: Default::default(),
                targets: &[Some(COPY_FORMAT.into())],
            }),
            multiview_mask: None,
            cache: None,
        });
        (pipeline, layout)
    }

    /// The texels of `view` (`width`×`height`), row by row from the top (blocking).
    pub fn read(
        &self,
        device: &wgpu::Device,
        queue: &FrameQueue,
        view: &wgpu::TextureView,
        source: CaptureSource,
        (width, height): (u32, u32),
    ) -> Result<Vec<[f32; 4]>, RenderError> {
        let (pipeline, layout) = self.pipeline(device, source);
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("capture"),
            layout: &layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(view),
            }],
        });
        let size = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        let copy = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("capture copy"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: COPY_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let target = copy.create_view(&Default::default());
        let row = (width * TEXEL_BYTES).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let staging = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("capture readback"),
            size: u64::from(row) * u64::from(height),
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("capture"),
        });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("capture"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_pipeline(&pipeline);
            pass.set_bind_group(0, &bind_group, &[]);
            pass.draw(0..3, 0..1);
        }
        encoder.copy_texture_to_buffer(
            copy.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &staging,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: Some(height),
                },
            },
            size,
        );
        queue.submit([encoder.finish()]);
        let err = |e: &dyn std::fmt::Display| RenderError::Readback(e.to_string());
        let (tx, rx) = std::sync::mpsc::channel();
        staging.map_async(wgpu::MapMode::Read, .., move |r| {
            let _ = tx.send(r);
        });
        device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|e| err(&e))?;
        rx.recv().map_err(|e| err(&e))?.map_err(|e| err(&e))?;
        let mut texels = Vec::with_capacity(width as usize * height as usize);
        {
            let data = staging.get_mapped_range(..).map_err(|e| err(&e))?;
            for line in data.chunks_exact(row as usize) {
                let line = &line[..(width * TEXEL_BYTES) as usize];
                texels.extend(line.chunks_exact(TEXEL_BYTES as usize).map(|t| {
                    let v: [f32; 4] = bytemuck::pod_read_unaligned(t);
                    v
                }));
            }
        }
        staging.unmap();
        Ok(texels)
    }
}
