//! The volumetric clouds' panorama as the frame group binds it
//! (`documentation/rendering/clouds.md`, "Reflection"): the panorama view's latest result,
//! copied, with mip levels below it (`cloud_shadow.wgsl` `fs_down`), so the sea's
//! reflection reads the clouds averaged over its cone (`weather.wgsl` `wx_volume_over`).

use super::{COLOR_FORMAT, PANO_SIZE};
use crate::pass::texture_entry;

/// Mip levels of the panorama (512 × 128 down to 64 × 16: cones up to about 6°).
const LEVELS: u32 = 4;

#[derive(Debug)]
pub(super) struct PanoOut {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    /// Each level alone (the passes' attachments).
    levels: Vec<wgpu::TextureView>,
    /// Per level but the last: the group reading it.
    groups: Vec<wgpu::BindGroup>,
    down: wgpu::RenderPipeline,
}

impl PanoOut {
    pub fn new(device: &wgpu::Device) -> Self {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("clouds panorama"),
            size: extent(),
            mip_level_count: LEVELS,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: COLOR_FORMAT,
            usage: wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::COPY_DST
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let levels: Vec<_> = (0..LEVELS)
            .map(|level| {
                texture.create_view(&wgpu::TextureViewDescriptor {
                    base_mip_level: level,
                    mip_level_count: Some(1),
                    ..Default::default()
                })
            })
            .collect();
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("clouds panorama mips"),
            entries: &[texture_entry(1, false)],
        });
        let groups = levels[..levels.len() - 1]
            .iter()
            .map(|level| {
                device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("clouds panorama mips"),
                    layout: &layout,
                    entries: &[wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(level),
                    }],
                })
            })
            .collect();
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("cloud_shadow.wgsl"),
            source: wgpu::ShaderSource::Wgsl(
                include_str!("../../../shaders/cloud_shadow.wgsl").into(),
            ),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("clouds panorama mips"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let down = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("clouds panorama mips"),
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
                entry_point: Some("fs_down"),
                compilation_options: Default::default(),
                targets: &[Some(COLOR_FORMAT.into())],
            }),
            multiview_mask: None,
            cache: None,
        });
        Self {
            view: texture.create_view(&Default::default()),
            texture,
            levels,
            groups,
            down,
        }
    }

    /// The panorama with its levels, as the frame group binds it.
    pub fn view(&self) -> &wgpu::TextureView {
        &self.view
    }

    pub fn texture(&self) -> &wgpu::Texture {
        &self.texture
    }

    /// Takes `latest` (the panorama view's newest picture) and rebuilds the levels below.
    pub fn update(&self, encoder: &mut wgpu::CommandEncoder, latest: &wgpu::Texture) {
        encoder.copy_texture_to_texture(
            latest.as_image_copy(),
            self.texture.as_image_copy(),
            extent(),
        );
        for (group, target) in self.groups.iter().zip(&self.levels[1..]) {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("clouds panorama mips"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_pipeline(&self.down);
            pass.set_bind_group(0, group, &[]);
            pass.draw(0..3, 0..1);
        }
    }
}

fn extent() -> wgpu::Extent3d {
    wgpu::Extent3d {
        width: PANO_SIZE.0,
        height: PANO_SIZE.1,
        depth_or_array_layers: 1,
    }
}
