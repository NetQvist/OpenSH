//! Flood water pass (`documentation/rendering/interiors.md`, "Flood water"): in an interior
//! frame with water ([`crate::RoomWater`]), a full-screen pass over the resolved HDR image
//! after the forward pass (which then keeps its depth), before the exposure and bloom
//! (`shaders/room_water.wgsl`). Each pixel's scene point is read back from the depth and
//! its ray cut by the water's plane. Switched off with [`RoomWaterPass::set_enabled`]
//! (the graphics option; nothing drawn and no cost then).

use super::{HDR_FORMAT, PassContext, uniform_entry};
use crate::interior::{MAX_DRIPS, RoomWater};
use crate::renderer::FrameStats;

/// Extinction of the flood water per metre, rgb (*our choice*: dirty bilge water, oil and
/// rust in it; a metre hides most of the floor, red and green kept a little longer).
const EXTINCTION: [f32; 3] = [1.1, 1.0, 1.4];
/// In-scattered share of the room's light, rgb (*our choice*: a dark green-brown).
const ALBEDO: [f32; 3] = [0.30, 0.34, 0.24];
/// The share of the lamps' direct light the water's body takes in (*our choice*: the
/// lamps' light is mostly in the light maps' level already, [`RoomWater::light`]).
const LAMP_SHARE: f32 = 0.1;
/// The surface's roughness (*our choice*: the lamps a little spread by the ripples).
const ROUGHNESS: f32 = 0.08;
/// A falling drop's radius (m).
const DROP_RADIUS: f32 = 0.012;
/// The wet surfaces' darkening at the water's edge (*our choice*).
const WET_DARKENING: f32 = 0.45;

/// Group 1 uniform of the pass (`RoomWater` in `room_water.wgsl`).
#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct RoomWaterUniforms {
    inv_view_proj: [[f32; 4]; 4],
    plane_point: [f32; 4],
    plane_normal: [f32; 4],
    extinction: [f32; 4],
    albedo: [f32; 4],
    light: [f32; 4],
    viewport: [f32; 4],
    drips: [[f32; 4]; 2 * MAX_DRIPS],
}

impl RoomWaterUniforms {
    /// The block for `water` seen through `view_proj` on a `size` output.
    pub(crate) fn new(water: &RoomWater, view_proj: glam::Mat4, size: (u32, u32)) -> Self {
        let mut drips = [[0.0, 0.0, 0.0, -1.0]; 2 * MAX_DRIPS];
        for (k, d) in water.drips.iter().enumerate() {
            if let Some(p) = d.drop {
                drips[2 * k] = p.extend(1.0).to_array();
            } else {
                drips[2 * k] = [0.0; 4];
            }
            if let Some((c, age)) = d.ring {
                drips[2 * k + 1] = c.extend(age.max(0.0)).to_array();
            }
        }
        let [er, eg, eb] = EXTINCTION;
        let [ar, ag, ab] = ALBEDO;
        RoomWaterUniforms {
            inv_view_proj: view_proj.inverse().to_cols_array_2d(),
            plane_point: water.point.extend(water.wet_band.max(0.0)).to_array(),
            plane_normal: water.normal.extend(water.clock).to_array(),
            extinction: [er, eg, eb, MAX_DRIPS as f32],
            albedo: [ar, ag, ab, ROUGHNESS],
            light: water.light.extend(LAMP_SHARE).to_array(),
            viewport: [size.0 as f32, size.1 as f32, DROP_RADIUS, WET_DARKENING],
            drips,
        }
    }
}

#[derive(Debug)]
pub(crate) struct RoomWaterPass {
    layout: wgpu::BindGroupLayout,
    pipeline: wgpu::RenderPipeline,
    uniforms: wgpu::Buffer,
    /// The graphics option: the water is drawn at all.
    enabled: bool,
    /// The water is drawn this frame.
    on: bool,
}

impl RoomWaterPass {
    pub fn new(device: &wgpu::Device, frame_layout: &wgpu::BindGroupLayout, samples: u32) -> Self {
        let (layout, pipeline) = pipeline(device, frame_layout, samples);
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("room water uniforms"),
            size: std::mem::size_of::<RoomWaterUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            layout,
            pipeline,
            uniforms,
            enabled: true,
            on: false,
        }
    }

    /// Remakes the layout and pipeline for an MSAA count (the depth it reads).
    pub fn set_samples(
        &mut self,
        device: &wgpu::Device,
        frame_layout: &wgpu::BindGroupLayout,
        samples: u32,
    ) {
        (self.layout, self.pipeline) = pipeline(device, frame_layout, samples);
    }

    /// Turns the flood water on or off (the graphics option).
    pub fn set_enabled(&mut self, on: bool) {
        self.enabled = on;
        self.on &= on;
    }

    /// Whether the flood water is drawn at all (the graphics option).
    pub fn enabled(&self) -> bool {
        self.enabled
    }

    /// The water of this frame (`None`: none), seen through `view_proj` on a `size` output.
    pub fn prepare(
        &mut self,
        queue: &crate::frame_queue::FrameQueue,
        water: Option<&RoomWater>,
        view_proj: glam::Mat4,
        size: (u32, u32),
    ) {
        self.on = false;
        let Some(w) = water.filter(|_| self.enabled) else {
            return;
        };
        let u = RoomWaterUniforms::new(w, view_proj, size);
        queue.write_uniform(&self.uniforms, 0, bytemuck::bytes_of(&u));
        self.on = true;
    }

    /// The water is drawn this frame (the forward pass keeps its depth).
    pub fn active(&self) -> bool {
        self.on
    }

    pub fn record(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        cx: &PassContext<'_>,
        stats: &mut FrameStats,
    ) {
        if !self.on {
            return;
        }
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("room water"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.uniforms.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&cx.targets.depth),
                },
            ],
        });
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("room water"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &cx.targets.hdr,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, cx.frame_bind_group, &[]);
        pass.set_bind_group(1, &bind_group, &[]);
        pass.draw(0..3, 0..1);
        stats.draw_calls += 1;
    }
}

fn pipeline(
    device: &wgpu::Device,
    frame_layout: &wgpu::BindGroupLayout,
    samples: u32,
) -> (wgpu::BindGroupLayout, wgpu::RenderPipeline) {
    let multisampled = samples > 1;
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("room water"),
        entries: &[
            uniform_entry(0, wgpu::ShaderStages::FRAGMENT),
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
        ],
    });
    let depth_type = if multisampled {
        "texture_depth_multisampled_2d"
    } else {
        "texture_depth_2d"
    };
    let source = with_frame!("room_water.wgsl").replace("DEPTH_TEXTURE_TYPE", depth_type);
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("room_water.wgsl"),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("room water"),
        bind_group_layouts: &[Some(frame_layout), Some(&layout)],
        immediate_size: 0,
    });
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("room water"),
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
            entry_point: Some("fs_main"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: HDR_FORMAT,
                blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    });
    (layout, pipeline)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The block matches `RoomWater` in `room_water.wgsl` (a matrix, six vectors, twelve
    /// drip rows) and carries the drips' states.
    #[test]
    fn uniforms_match_the_shader_and_carry_the_drips() {
        assert_eq!(
            std::mem::size_of::<RoomWaterUniforms>(),
            64 + 6 * 16 + 12 * 16
        );
        let mut water = RoomWater {
            point: glam::Vec3::new(0.0, -1.0, 0.0),
            normal: glam::Vec3::Y,
            wet_band: 0.15,
            clock: 12.0,
            light: glam::Vec3::ONE,
            drips: [crate::interior::Drip::default(); MAX_DRIPS],
        };
        water.drips[1] = crate::interior::Drip {
            drop: Some(glam::Vec3::new(1.0, 0.5, 0.0)),
            ring: Some((glam::Vec3::new(1.0, -1.0, 0.0), 0.3)),
        };
        let u = RoomWaterUniforms::new(&water, glam::Mat4::IDENTITY, (640, 480));
        assert_eq!(u.plane_point, [0.0, -1.0, 0.0, 0.15]);
        assert_eq!(u.plane_normal[3], 12.0);
        assert_eq!(u.drips[0][3], 0.0, "no drop at place 0");
        assert_eq!(u.drips[1][3], -1.0, "no ring at place 0");
        assert_eq!(u.drips[2], [1.0, 0.5, 0.0, 1.0]);
        assert_eq!(u.drips[3], [1.0, -1.0, 0.0, 0.3]);
    }
}
