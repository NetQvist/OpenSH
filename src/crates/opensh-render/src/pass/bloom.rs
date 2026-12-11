//! Bloom: downsample the resolved HDR image through a mip chain, then add each level onto
//! the next larger one. The tonemap pass mixes level 0 back in.

use super::{HDR_FORMAT, PassContext, sampler_entry, texture_entry};
use crate::bloom::level_size;
use crate::renderer::FrameStats;
use crate::targets::BloomChain;

/// The bloom source layout and the three bloom pipelines.
#[derive(Debug)]
pub(crate) struct BloomPass {
    /// Group 0: the source level and a linear sampler.
    layout: wgpu::BindGroupLayout,
    /// First downsample (Karis average), other downsamples, additive upsample.
    down_first: wgpu::RenderPipeline,
    down: wgpu::RenderPipeline,
    up: wgpu::RenderPipeline,
}

impl BloomPass {
    pub fn new(device: &wgpu::Device) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("bloom source"),
            entries: &[texture_entry(0, true), sampler_entry(1)],
        });
        let [down_first, down, up] = bloom_pipelines(device, &layout);
        Self {
            layout,
            down_first,
            down,
            up,
        }
    }

    /// The chain's textures and source bind groups for an output size.
    pub fn chain(
        &self,
        device: &wgpu::Device,
        hdr: &wgpu::TextureView,
        width: u32,
        height: u32,
        levels: u32,
        sampler: &wgpu::Sampler,
    ) -> BloomChain {
        let (w0, h0) = level_size(width, height, 0);
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("bloom chain"),
            size: wgpu::Extent3d {
                width: w0,
                height: h0,
                depth_or_array_layers: 1,
            },
            mip_level_count: levels,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: HDR_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let views: Vec<wgpu::TextureView> = (0..levels)
            .map(|i| {
                texture.create_view(&wgpu::TextureViewDescriptor {
                    label: Some("bloom level"),
                    base_mip_level: i,
                    mip_level_count: Some(1),
                    ..Default::default()
                })
            })
            .collect();
        let source = |view: &wgpu::TextureView| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("bloom source"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(sampler),
                    },
                ],
            })
        };
        let sources = std::iter::once(hdr).chain(&views).map(source).collect();
        BloomChain { views, sources }
    }

    /// Records the down and up passes; does nothing without a chain (bloom off).
    pub fn record(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        cx: &PassContext<'_>,
        stats: &mut FrameStats,
    ) {
        let Some(chain) = &cx.targets.bloom else {
            return;
        };
        let level_pass = |encoder: &mut wgpu::CommandEncoder,
                          target: &wgpu::TextureView,
                          load: wgpu::LoadOp<wgpu::Color>,
                          pipeline: &wgpu::RenderPipeline,
                          source: &wgpu::BindGroup| {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("bloom"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, source, &[]);
            pass.draw(0..3, 0..1);
        };
        for (i, view) in chain.views.iter().enumerate() {
            // The first downsample reads the full-resolution HDR image (Karis average).
            let pipeline = if i == 0 { &self.down_first } else { &self.down };
            level_pass(
                encoder,
                view,
                wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                pipeline,
                &chain.sources[i],
            );
        }
        for i in (0..chain.views.len() - 1).rev() {
            level_pass(
                encoder,
                &chain.views[i],
                wgpu::LoadOp::Load,
                &self.up,
                &chain.sources[i + 2],
            );
        }
        stats.bloom_levels = chain.views.len() as u32;
    }
}

/// Bloom pipelines: [first downsample, downsample, upsample (additive)].
fn bloom_pipelines(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
) -> [wgpu::RenderPipeline; 3] {
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("bloom.wgsl"),
        source: wgpu::ShaderSource::Wgsl(include_str!("../../shaders/bloom.wgsl").into()),
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("bloom"),
        bind_group_layouts: &[Some(layout)],
        immediate_size: 0,
    });
    let make = |label: &str, entry: &str, karis: bool, blend: Option<wgpu::BlendState>| {
        let constants = [("KARIS", if karis { 1.0 } else { 0.0 })];
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(label),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some(entry),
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
    };
    let add = wgpu::BlendState {
        color: wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Add,
        },
        alpha: wgpu::BlendComponent::REPLACE,
    };
    [
        make("bloom down (first)", "fs_down", true, None),
        make("bloom down", "fs_down", false, None),
        make("bloom up", "fs_up", false, Some(add)),
    ]
}
