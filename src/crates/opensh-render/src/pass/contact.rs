//! Camera depth for short sun rays and ambient occlusion on nearby models.
//! Single-sampled even under MSAA. The receiver is shaded in the forward
//! pass with its own position and normal, before emission, fog and resolve.

use super::{DEPTH_FORMAT, PassContext, shadow};
use crate::batch::{Batch, PipelineKey};
use std::collections::HashMap;

#[derive(Debug)]
struct Depth {
    size: (u32, u32),
    view: wgpu::TextureView,
    group: wgpu::BindGroup,
}

impl Depth {
    fn new(device: &wgpu::Device, layout: &wgpu::BindGroupLayout, size: (u32, u32)) -> Self {
        let view = device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("contact depth"),
                size: wgpu::Extent3d {
                    width: size.0,
                    height: size.1,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: DEPTH_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
            .create_view(&Default::default());
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("contact depth"),
            layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            }],
        });
        Self { size, view, group }
    }
}

#[derive(Debug)]
pub(super) struct ContactPass {
    pub layout: wgpu::BindGroupLayout,
    pipelines: HashMap<PipelineKey, wgpu::RenderPipeline>,
    off: Depth,
    active: Option<Depth>,
}

impl ContactPass {
    pub fn new(
        device: &wgpu::Device,
        frame: &wgpu::BindGroupLayout,
        material: &wgpu::BindGroupLayout,
    ) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("contact depth"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Depth,
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            }],
        });
        Self {
            off: Depth::new(device, &layout, (1, 1)),
            active: None,
            layout,
            pipelines: shadow::depth_pipelines(device, frame, material, true),
        }
    }

    pub fn record(
        &mut self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        cx: &PassContext<'_>,
        batches: &[Batch],
    ) -> &wgpu::BindGroup {
        if batches.is_empty() {
            return &self.off.group;
        }
        let size = (cx.targets.width, cx.targets.height);
        if self.active.as_ref().is_none_or(|d| d.size != size) {
            self.active = Some(Depth::new(device, &self.layout, size));
        }
        let depth = self.active.as_ref().expect("created above");
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("contact depth"),
            color_attachments: &[],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &depth.view,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(0.0),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        pass.set_bind_group(0, cx.frame_bind_group, &[]);
        shadow::draw_depth(&mut pass, cx, &self.pipelines, batches);
        &depth.group
    }
}
