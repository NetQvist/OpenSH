//! One marched view of the volumetric clouds (`documentation/rendering/clouds.md`, "Pass"):
//! its march target, its two history pictures and the rules for what a frame marches. The
//! picture is built over frames: with a usable history one pixel of each 2 × 2 block is
//! marched a frame (a quarter of the picture's pixels, a sixteenth of the screen's) and the
//! resolve fills the others from the reprojected history, clipped to the new pixels'
//! spread; a fast turn marches every pixel again; a cut marches every pixel with more steps
//! and no history.

use glam::{DVec3, Mat4, Vec3};

use super::{
    AUX_FORMAT, COLOR_FORMAT, CUT_COS, CUT_MOVE_M, CloudsInput, CloudsUniforms, FAST_MOVE_M,
    FAST_TURN_COS, HISTORY_BLEND, QUARTER_BLEND, Shared, Slow, blue_noise, sky_group,
};
use crate::weather::WeatherUniforms;

/// What a view looks through.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Projection {
    /// The frame's camera.
    Camera,
    /// Every upward direction round the frame's camera (`weather.wgsl` `wx_pano_dir`).
    Panorama,
}

/// A view's picture and march for a frame.
#[derive(Debug, Clone, Copy)]
pub(super) struct ViewPlan {
    /// The picture's size (pixels).
    pub size: (u32, u32),
    /// March steps without a history, of every pixel with one, and of a block's pixel.
    pub steps: (u32, u32, u32),
    /// The view may march by blocks.
    pub blocks: bool,
}

/// What the view does this frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Run {
    /// Not drawn: the sky shows the flat deck.
    Off,
    /// The same inputs as the last frame: its picture is kept.
    Keep,
    /// March and resolve.
    March,
}

/// The previous marched frame's view.
#[derive(Debug, Clone, Copy)]
struct PrevView {
    rotation_view_proj: Mat4,
    world_eye: DVec3,
    forward: Vec3,
    slow: Slow,
}

#[derive(Debug)]
struct Targets {
    /// The picture's size.
    size: (u32, u32),
    /// The march's target (colour, aux), the picture's size; a block march fills its
    /// top-left quarter.
    raw: [wgpu::TextureView; 2],
    /// Per history picture: what reads it as the history and writes the other.
    resolve: [wgpu::BindGroup; 2],
    /// Per history picture: the sky pass's group reading it (the camera's views).
    sky: Option<[wgpu::BindGroup; 2]>,
    /// Per history picture: colour and aux views (the resolve's attachments).
    history: [[wgpu::TextureView; 2]; 2],
    /// Per history picture: its colour texture.
    color: [wgpu::Texture; 2],
}

/// What changed since the view's last marched frame.
#[derive(Debug, Clone, Copy)]
pub(super) struct Since {
    /// The cosine of the camera's turn.
    pub turn_cos: f32,
    /// The camera's move (m).
    pub moved_m: f64,
    /// The weather or the light jumped ([`Slow::jumped`]).
    pub jumped: bool,
}

/// How a frame marches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum March {
    /// Every pixel with the most steps, no history: the first frame, a cut, a jump.
    Fresh,
    /// Every pixel, blended into the history: a fast turn or move.
    Full,
    /// One pixel of each 2 × 2 block, the others from the history.
    Blocks,
}

impl March {
    /// The march after `since` (`None`: no picture yet); `blocks`: the view may march by
    /// blocks.
    pub fn of(since: Option<Since>, blocks: bool) -> Self {
        match since {
            Some(s) if s.turn_cos > CUT_COS && s.moved_m < CUT_MOVE_M && !s.jumped => {
                if blocks && s.turn_cos >= FAST_TURN_COS && s.moved_m <= FAST_MOVE_M {
                    Self::Blocks
                } else {
                    Self::Full
                }
            }
            _ => Self::Fresh,
        }
    }
}

/// The order the pixels of a 2 × 2 block are marched in.
const BLOCK_ORDER: [(u32, u32); 4] = [(0, 0), (1, 1), (1, 0), (0, 1)];

#[derive(Debug)]
pub(super) struct CloudView {
    projection: Projection,
    uniforms: wgpu::Buffer,
    march_group: wgpu::BindGroup,
    targets: Option<Targets>,
    /// The history picture holding the latest result.
    current: usize,
    /// A result exists in `current`.
    has_result: bool,
    prev: Option<PrevView>,
    /// The last marched frame's inputs.
    key: Vec<u8>,
    frame: u32,
    run: Run,
    /// This frame's march scale (2: by blocks).
    scale: u32,
}

impl CloudView {
    pub fn new(device: &wgpu::Device, shared: &Shared, projection: Projection) -> Self {
        let (uniforms, march_group) = shared.march_group(device, "clouds march");
        Self {
            projection,
            uniforms,
            march_group,
            targets: None,
            current: 0,
            has_result: false,
            prev: None,
            key: Vec::new(),
            frame: 0,
            run: Run::Off,
            scale: 1,
        }
    }

    /// Forgets the picture: the next frame marches afresh.
    pub fn drop_history(&mut self) {
        self.has_result = false;
        self.prev = None;
    }

    /// Not drawn this frame; its history is dropped.
    pub fn off(&mut self) {
        self.run = Run::Off;
        self.drop_history();
    }

    /// [`Self::off`], and its pictures freed.
    pub fn release(&mut self) {
        self.off();
        self.targets = None;
    }

    /// A picture exists.
    pub fn has_result(&self) -> bool {
        self.has_result
    }

    /// This frame marches.
    pub fn marches(&self) -> bool {
        self.run == Run::March
    }

    /// The picture's size.
    pub fn size(&self) -> Option<(u32, u32)> {
        self.targets.as_ref().map(|t| t.size)
    }

    /// The latest picture's colour texture.
    pub fn color_texture(&self) -> Option<&wgpu::Texture> {
        self.targets
            .as_ref()
            .filter(|_| self.has_result)
            .map(|t| &t.color[self.current])
    }

    /// The sky pass's group reading the latest picture, when the view is drawn this frame.
    pub fn sky_group(&self) -> Option<&wgpu::BindGroup> {
        let t = self.targets.as_ref()?;
        (self.run != Run::Off && self.has_result)
            .then(|| t.sky.as_ref().map(|s| &s[self.current]))
            .flatten()
    }

    /// Decides this frame's work and writes its uniforms.
    pub fn prepare(
        &mut self,
        shared: &Shared,
        device: &wgpu::Device,
        queue: &crate::frame_queue::FrameQueue,
        input: &CloudsInput<'_>,
        plan: ViewPlan,
    ) {
        if self.targets.as_ref().is_none_or(|t| t.size != plan.size) {
            self.targets = Some(self.make_targets(shared, device, plan.size, input.size));
            self.drop_history();
        }
        let camera = input.camera;
        let world_eye = input.world_eye();
        let (rotation_view_proj, forward) = match self.projection {
            Projection::Camera => (
                camera.projection(input.aspect) * Mat4::from_quat(camera.rotation.inverse()),
                camera.forward(),
            ),
            // (The panorama's directions do not turn with the camera.)
            Projection::Panorama => (Mat4::IDENTITY, Vec3::NEG_Z),
        };
        let key = frame_key(input, world_eye, self.projection);
        if self.has_result && key == self.key {
            self.run = Run::Keep;
            return;
        }
        let slow = Slow::of(input);
        let since = self.prev.filter(|_| self.has_result).map(|p| Since {
            turn_cos: p.forward.dot(forward),
            moved_m: p.world_eye.distance(world_eye),
            jumped: p.slow.jumped(&slow),
        });
        let march = March::of(since, plan.blocks);
        let prev = self.prev.filter(|_| march != March::Fresh);
        self.frame = self.frame.wrapping_add(1);
        self.scale = if march == March::Blocks { 2 } else { 1 };
        let (steps, blend, offset) = match march {
            March::Fresh => (plan.steps.0, HISTORY_BLEND, (0, 0)),
            March::Full => (plan.steps.1, HISTORY_BLEND, (0, 0)),
            March::Blocks => (
                plan.steps.2,
                QUARTER_BLEND,
                BLOCK_ORDER[(self.frame % 4) as usize],
            ),
        };
        let slices = blue_noise::SLICES as u32;
        let shift = blue_noise::cycle_shift(self.frame / slices);
        let mut u = CloudsUniforms::of(input);
        if let Some(p) = prev {
            u.prev_view_proj = p.rotation_view_proj.to_cols_array_2d();
            u.prev_cam = (p.world_eye - world_eye).as_vec3().extend(1.0).to_array();
        }
        u.size = [
            plan.size.0 as f32,
            plan.size.1 as f32,
            self.scale as f32,
            if self.projection == Projection::Panorama {
                1.0
            } else {
                0.0
            },
        ];
        u.layer[3] = (self.frame % slices) as f32;
        u.light_dir[3] = steps as f32;
        u.light[3] = blend;
        u.jitter = [
            offset.0 as f32,
            offset.1 as f32,
            shift.0 as f32,
            shift.1 as f32,
        ];
        queue.write_uniform(&self.uniforms, 0, bytemuck::bytes_of(&u));
        self.prev = Some(PrevView {
            rotation_view_proj,
            world_eye,
            forward,
            slow,
        });
        self.key = key;
        self.run = Run::March;
    }

    /// Records the march and the resolve when this frame needs them; whether it did.
    pub fn record(
        &mut self,
        shared: &Shared,
        encoder: &mut wgpu::CommandEncoder,
        frame_group: &wgpu::BindGroup,
    ) -> bool {
        if self.run != Run::March {
            return false;
        }
        let Some(t) = &self.targets else {
            return false;
        };
        fn attachments(
            views: &[wgpu::TextureView; 2],
        ) -> Vec<Option<wgpu::RenderPassColorAttachment<'_>>> {
            views
                .iter()
                .map(|view| {
                    Some(wgpu::RenderPassColorAttachment {
                        view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                            store: wgpu::StoreOp::Store,
                        },
                    })
                })
                .collect()
        }
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("clouds march"),
                color_attachments: &attachments(&t.raw),
                ..Default::default()
            });
            // A block march fills the part of the target its pixels need.
            pass.set_viewport(
                0.0,
                0.0,
                t.size.0.div_ceil(self.scale) as f32,
                t.size.1.div_ceil(self.scale) as f32,
                0.0,
                1.0,
            );
            pass.set_pipeline(&shared.march);
            pass.set_bind_group(0, frame_group, &[]);
            pass.set_bind_group(1, &self.march_group, &[]);
            pass.draw(0..3, 0..1);
        }
        let next = 1 - self.current;
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("clouds resolve"),
                color_attachments: &attachments(&t.history[next]),
                ..Default::default()
            });
            pass.set_pipeline(&shared.resolve);
            pass.set_bind_group(0, frame_group, &[]);
            pass.set_bind_group(1, &t.resolve[self.current], &[]);
            pass.draw(0..3, 0..1);
        }
        self.current = next;
        self.has_result = true;
        true
    }

    /// The targets of a picture of `size`; `frame_size`: the 3D image the camera's views
    /// are composited into.
    fn make_targets(
        &self,
        shared: &Shared,
        device: &wgpu::Device,
        size: (u32, u32),
        frame_size: (u32, u32),
    ) -> Targets {
        let picture = |label, format| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: size.0,
                    height: size.1,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
        };
        let raw = [
            picture("clouds march", COLOR_FORMAT).create_view(&Default::default()),
            picture("clouds march aux", AUX_FORMAT).create_view(&Default::default()),
        ];
        let color = [0, 1].map(|_| picture("clouds", COLOR_FORMAT));
        let history = [0, 1].map(|i: usize| {
            [
                color[i].create_view(&Default::default()),
                picture("clouds aux", AUX_FORMAT).create_view(&Default::default()),
            ]
        });
        fn view(v: &wgpu::TextureView) -> wgpu::BindingResource<'_> {
            wgpu::BindingResource::TextureView(v)
        }
        let resolve = [0, 1].map(|i: usize| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("clouds resolve"),
                layout: &shared.resolve_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: self.uniforms.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 4,
                        resource: view(&raw[0]),
                    },
                    wgpu::BindGroupEntry {
                        binding: 5,
                        resource: view(&raw[1]),
                    },
                    wgpu::BindGroupEntry {
                        binding: 6,
                        resource: view(&history[i][0]),
                    },
                    wgpu::BindGroupEntry {
                        binding: 7,
                        resource: view(&history[i][1]),
                    },
                    wgpu::BindGroupEntry {
                        binding: 8,
                        resource: wgpu::BindingResource::Sampler(&shared.history_sampler),
                    },
                ],
            })
        });
        // (The pictures span the 3D image in texture coordinates.)
        let on = [
            1.0,
            1.0 / frame_size.0 as f32,
            1.0 / frame_size.1 as f32,
            0.0,
        ];
        let sky = (self.projection == Projection::Camera).then(|| {
            [0, 1].map(|i: usize| {
                sky_group(
                    device,
                    &shared.sky_layout,
                    on,
                    (&history[i][0], &history[i][1]),
                    &shared.history_sampler,
                )
            })
        });
        Targets {
            size,
            raw,
            resolve,
            sky,
            history,
            color,
        }
    }
}

/// The inputs that decide the view's picture, as bytes (equal bytes: the same picture).
/// The panorama's does not turn with the camera.
fn frame_key(input: &CloudsInput<'_>, world_eye: DVec3, projection: Projection) -> Vec<u8> {
    let c = input.camera;
    let mut key = Vec::with_capacity(
        256 + std::mem::size_of::<WeatherUniforms>()
            + std::mem::size_of::<crate::data_sky::DataSkyUniforms>(),
    );
    key.extend_from_slice(bytemuck::bytes_of(&world_eye.to_array()));
    if projection == Projection::Camera {
        key.extend_from_slice(bytemuck::bytes_of(&c.rotation.to_array()));
        key.extend_from_slice(bytemuck::bytes_of(&[
            c.fov_y,
            input.aspect,
            input.size.0 as f32,
            input.size.1 as f32,
        ]));
    }
    key.extend_from_slice(bytemuck::bytes_of(&c.position.y));
    key.extend_from_slice(bytemuck::bytes_of(input.weather));
    let v = input.volume;
    key.extend_from_slice(bytemuck::bytes_of(&[
        v.light_dir.x,
        v.light_dir.y,
        v.light_dir.z,
        v.light.x,
        v.light.y,
        v.light.z,
        v.thickness_m,
        v.extinction,
        v.storm,
    ]));
    key.extend_from_slice(bytemuck::bytes_of(&input.layer));
    key.extend_from_slice(bytemuck::bytes_of(&input.data_sky));
    key
}
