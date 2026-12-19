//! Sun shafts under water (`documentation/rendering/under-water/shafts-and-checks.md`, "Sun shafts"): while the
//! camera is below the sea in daylight, a full-screen pass marches each under-water pixel's
//! view ray and adds the bright and dim columns the moving surface casts down the refracted
//! sun direction (`shaders/sun_shafts.wgsl`). Drawn into the resolved HDR image after the
//! forward pass, before the particles, exposure and bloom; it reads the scene depth (the
//! forward pass keeps it while the shafts are drawn). No pass, no cost above the water, at
//! night or with the setting off.
//!
//! The surface's light pattern is OpenSH's own (no set's data has shafts; the data's caustics
//! picture is a stack of bands for hulls, not a tile of the surface): a tileable ridged noise
//! made once here, two layers of it drifting across each other.

use super::{HDR_FORMAT, PassContext, sampler_entry, uniform_entry};
use crate::renderer::FrameStats;

/// Quality of the sun shafts: ray-march samples per pixel (0 = off).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SunShaftSettings {
    /// Samples along each view ray (0 off; 6 cheap, 12 default, 24 high; at most 48).
    pub steps: u32,
}

impl SunShaftSettings {
    /// No shafts (no pass).
    pub const OFF: Self = Self { steps: 0 };
    /// Few samples: grainier without temporal anti-aliasing.
    pub const CHEAP: Self = Self { steps: 6 };
    /// The default.
    pub const DEFAULT: Self = Self { steps: 12 };
    /// Smooth even without temporal anti-aliasing.
    pub const HIGH: Self = Self { steps: 24 };

    /// Clamped to supported values.
    pub fn sanitized(self) -> Self {
        Self {
            steps: self.steps.min(MAX_STEPS),
        }
    }
}

impl Default for SunShaftSettings {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// Most samples per ray.
const MAX_STEPS: u32 = 48;
/// Side of the pattern texture (texels).
const PATTERN_SIZE: u32 = 128;
/// The clock wraps after this many seconds (the layers' drifts repeat within it only
/// approximately; a jump once an hour is not seen under water).
const CLOCK_WRAP_S: f64 = 3600.0;

/// `Shafts` uniform in `sun_shafts.wgsl` (group 1).
#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct ShaftUniforms {
    /// Clip → local, as the frame's projection.
    pub inv_view_proj: [[f32; 4]; 4],
    /// x, y: output size (pixels), z: steps, w: the pattern's mean squared.
    pub params: [f32; 4],
    /// xy: the render origin's world (x, z) modulo the period, z: the clock (s), w: the
    /// dither's index (0..64).
    pub anchor: [f32; 4],
}

/// What the pass needs of a frame.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ShaftInput {
    /// The frame's view-projection (jittered under temporal anti-aliasing).
    pub view_proj: glam::Mat4,
    pub size: (u32, u32),
    /// The frame block's anchor (`gpu::pattern_anchor`; zw used).
    pub anchor: [f32; 4],
    /// The effects clock (s).
    pub time: f64,
}

#[derive(Debug)]
pub(crate) struct SunShaftsPass {
    layout: wgpu::BindGroupLayout,
    pipeline: wgpu::RenderPipeline,
    uniforms: wgpu::Buffer,
    pattern: wgpu::TextureView,
    sampler: wgpu::Sampler,
    /// The pattern's mean squared (the two layers' mean product).
    mean2: f32,
    settings: SunShaftSettings,
    /// The shafts are drawn this frame.
    on: bool,
}

impl SunShaftsPass {
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        frame_layout: &wgpu::BindGroupLayout,
        samples: u32,
    ) -> Self {
        let (layout, pipeline) = shafts_pipeline(device, frame_layout, samples);
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sun shafts uniforms"),
            size: std::mem::size_of::<ShaftUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let (pixels, mean) = shaft_pattern(PATTERN_SIZE);
        let texture = wgpu::util::DeviceExt::create_texture_with_data(
            device,
            queue,
            &wgpu::TextureDescriptor {
                label: Some("sun shafts pattern"),
                size: wgpu::Extent3d {
                    width: PATTERN_SIZE,
                    height: PATTERN_SIZE,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::R8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            &pixels,
        );
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("sun shafts pattern"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        Self {
            layout,
            pipeline,
            uniforms,
            pattern: texture.create_view(&Default::default()),
            sampler,
            mean2: mean * mean,
            settings: SunShaftSettings::default(),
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
        (self.layout, self.pipeline) = shafts_pipeline(device, frame_layout, samples);
    }

    pub fn set_settings(&mut self, settings: SunShaftSettings) {
        self.settings = settings.sanitized();
    }

    pub fn settings(&self) -> SunShaftSettings {
        self.settings
    }

    /// Whether the shafts are drawn this frame (`input` with the camera under water in
    /// daylight, `None` otherwise), and their uniforms.
    pub fn prepare(&mut self, queue: &crate::frame_queue::FrameQueue, input: Option<ShaftInput>) {
        self.on = false;
        let Some(input) = input.filter(|_| self.settings.steps > 0) else {
            return;
        };
        self.on = true;
        // The dither's index from the clock (a frame at 60 Hz): it changes from frame to
        // frame for the temporal anti-aliasing, and a frame drawn again at the same moment
        // is the same picture.
        let tick = (input.time * 60.0).rem_euclid(64.0).floor() as f32;
        let u = ShaftUniforms {
            inv_view_proj: input.view_proj.inverse().to_cols_array_2d(),
            params: [
                input.size.0 as f32,
                input.size.1 as f32,
                self.settings.steps as f32,
                self.mean2,
            ],
            anchor: [
                input.anchor[2],
                input.anchor[3],
                input.time.rem_euclid(CLOCK_WRAP_S) as f32,
                tick,
            ],
        };
        queue.write_uniform(&self.uniforms, 0, bytemuck::bytes_of(&u));
    }

    /// The shafts are drawn this frame (the forward pass keeps its depth).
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
            label: Some("sun shafts"),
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
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&self.pattern),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        });
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("sun shafts"),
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

/// A tileable light network of `size`² texels (R8, 1 = brightest) and its mean (0..1):
/// three octaves of periodic value noise, bright along its mid-level lines (a ridge, raised
/// to the 4th power: thin bright lines round dim cells, as light under waves).
pub(crate) fn shaft_pattern(size: u32) -> (Vec<u8>, f32) {
    let n = size as usize;
    let mut ridge = vec![0.0f32; n * n];
    for y in 0..n {
        for x in 0..n {
            let (u, v) = (x as f32 / n as f32, y as f32 / n as f32);
            let value = 0.5 * value_noise(u, v, 6, 1)
                + 0.3 * value_noise(u, v, 12, 2)
                + 0.2 * value_noise(u, v, 24, 3);
            let r = 1.0 - (2.0 * value - 1.0).abs();
            ridge[y * n + x] = r.powi(4);
        }
    }
    let max = ridge.iter().copied().fold(1e-6f32, f32::max);
    let pixels: Vec<u8> = ridge
        .iter()
        .map(|r| (r / max * 255.0).round() as u8)
        .collect();
    let mean = pixels.iter().map(|&p| f32::from(p)).sum::<f32>() / (255.0 * (n * n) as f32);
    (pixels, mean.max(1e-3))
}

/// Periodic value noise at `(u, v)` in the unit square with `cells` cells per side (0..1),
/// smoothstep-interpolated between lattice values hashed from `seed`.
fn value_noise(u: f32, v: f32, cells: u32, seed: u32) -> f32 {
    let (fx, fy) = (u * cells as f32, v * cells as f32);
    let (x0, y0) = (fx.floor() as u32 % cells, fy.floor() as u32 % cells);
    let (x1, y1) = ((x0 + 1) % cells, (y0 + 1) % cells);
    let s = |t: f32| t * t * (3.0 - 2.0 * t);
    let (tx, ty) = (s(fx - fx.floor()), s(fy - fy.floor()));
    let h = |x: u32, y: u32| lattice(x, y, seed);
    let top = h(x0, y0) + (h(x1, y0) - h(x0, y0)) * tx;
    let bottom = h(x0, y1) + (h(x1, y1) - h(x0, y1)) * tx;
    top + (bottom - top) * ty
}

/// A lattice value in 0..1 (an integer hash).
fn lattice(x: u32, y: u32, seed: u32) -> f32 {
    let mut h = x
        .wrapping_mul(0x8da6_b343)
        .wrapping_add(y.wrapping_mul(0xd816_3841))
        .wrapping_add(seed.wrapping_mul(0xcb1a_b31f));
    h ^= h >> 15;
    h = h.wrapping_mul(0x2c1b_3c6d);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297a_2d39);
    h ^= h >> 15;
    (h >> 8) as f32 / (1u32 << 24) as f32
}

fn shafts_pipeline(
    device: &wgpu::Device,
    frame_layout: &wgpu::BindGroupLayout,
    samples: u32,
) -> (wgpu::BindGroupLayout, wgpu::RenderPipeline) {
    let multisampled = samples > 1;
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("sun shafts"),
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
            super::texture_entry(2, true),
            sampler_entry(3),
        ],
    });
    let depth_type = if multisampled {
        "texture_depth_multisampled_2d"
    } else {
        "texture_depth_2d"
    };
    let source = with_frame!("sun_shafts.wgsl").replace("DEPTH_TEXTURE_TYPE", depth_type);
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("sun_shafts.wgsl"),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("sun shafts"),
        bind_group_layouts: &[Some(frame_layout), Some(&layout)],
        immediate_size: 0,
    });
    // Added to the image; the alpha kept.
    let blend = wgpu::BlendState {
        color: wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Add,
        },
        alpha: wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::Zero,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Add,
        },
    };
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("sun shafts"),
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
                blend: Some(blend),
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

    #[test]
    fn uniforms_match_wgsl() {
        // mat4x4 + two vec4 (`Shafts` in sun_shafts.wgsl).
        assert_eq!(std::mem::size_of::<ShaftUniforms>(), 96);
    }

    #[test]
    fn pattern_tiles_and_has_lines() {
        let n = 64;
        let (p, mean) = shaft_pattern(n);
        let n = n as usize;
        // Seamless: the step across the wrap is like the steps inside.
        let step = |a: u8, b: u8| (i32::from(a) - i32::from(b)).abs();
        let inner: i32 = (0..n).map(|y| step(p[y * n + 1], p[y * n])).sum();
        let wrap: i32 = (0..n).map(|y| step(p[y * n], p[y * n + n - 1])).sum();
        assert!(wrap < 3 * inner.max(1), "wrap {wrap} inner {inner}");
        // Thin bright lines over dim cells: the mean well below the peak, some texels lit.
        assert!(mean > 0.05 && mean < 0.5, "mean {mean}");
        assert!(p.contains(&255));
        assert_eq!(shaft_pattern(n as u32), shaft_pattern(n as u32));
    }

    #[test]
    fn settings_are_clamped() {
        assert_eq!(SunShaftSettings { steps: 500 }.sanitized().steps, MAX_STEPS);
        assert_eq!(SunShaftSettings::default(), SunShaftSettings::DEFAULT);
    }
}
