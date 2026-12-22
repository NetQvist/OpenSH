//! The particles' own motion (`documentation/rendering/temporal.md`, "Motion vectors"):
//! the effects pass drawn alone into motion and mask targets of its own, read back.

use glam::{Vec2, Vec3};

use super::*;
use crate::camera::Camera;
use crate::effects::particles::{ParticleRaw, pack_horizontal};
use crate::effects::sprites::SpriteLayer;
use crate::gpu::EffectsUniforms;
use crate::pass::PassContext;
use crate::pass::effects::{MotionTargets, OWNED_REACTIVE};
use crate::temporal::{MASK_FORMAT, MOTION_FORMAT, VelocityUniforms};

const W: u32 = 128;
const H: u32 = 96;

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

fn target(device: &wgpu::Device, format: wgpu::TextureFormat) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width: W,
            height: H,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}

/// The texture's bytes, row after row (`texel` bytes a texel).
fn read(r: &Renderer, texture: &wgpu::Texture, texel: u32) -> Vec<u8> {
    let row = (W * texel).div_ceil(256) * 256;
    let buffer = r.ctx.device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: u64::from(row * H),
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut encoder = r.ctx.device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(row),
                rows_per_image: Some(H),
            },
        },
        wgpu::Extent3d {
            width: W,
            height: H,
            depth_or_array_layers: 1,
        },
    );
    r.ctx.queue.submit([encoder.finish()]);
    buffer.map_async(wgpu::MapMode::Read, .., |m| m.expect("map"));
    r.ctx
        .device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("poll");
    let data = buffer.get_mapped_range(..).expect("mapped");
    (0..H as usize)
        .flat_map(|j| data[j * row as usize..][..(W * texel) as usize].to_vec())
        .collect()
}

fn particle(pos: Vec3, opacity: f32, velocity: Option<Vec3>) -> ParticleRaw {
    ParticleRaw {
        center_size: pos.extend(3.0).to_array(),
        albedo_opacity: [0.8, 0.8, 0.8, opacity],
        emissive_rotation: [0.0; 4],
        through_layer: [1.0, 1.0, 1.0, SpriteLayer::Puff.index()],
        inscatter_soft: [0.0, 0.0, 0.0, pack_horizontal(velocity)],
        light: [1.0, 1.0, 0.0, 1.0],
        streak: [0.0; 4],
        sheet: [0.0, 0.0, 0.0, velocity.map_or(0.0, |v| v.y)],
    }
}

/// The pixel (column, row) of `p`'s centre and its texture coordinate.
fn pixel_of(view_proj: glam::Mat4, p: Vec3) -> ((usize, usize), Vec2) {
    let c = view_proj * p.extend(1.0);
    let ndc = c.truncate().truncate() / c.w;
    let uv = Vec2::new(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    let px = uv * Vec2::new(W as f32, H as f32);
    ((px.x as usize, px.y as usize), uv)
}

/// A fast opaque particle writes its own motion (its velocity over the time since the
/// previous frame, projected) and keeps a small reactive mask; a faint one and one whose
/// motion is unknown leave the motion vectors and count by their coverage.
#[test]
fn gpu_particles_write_their_motion_where_they_own_the_pixel() {
    let mut r = match Renderer::new(crate::RendererOptions {
        msaa_samples: 1,
        ..Default::default()
    }) {
        Ok(r) => r,
        Err(RenderError::NoAdapter(why)) => {
            eprintln!("skipping GPU test: {why}");
            return;
        }
        Err(e) => panic!("renderer setup failed: {e}"),
    };
    let camera = Camera::look_at(
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::new(0.0, 0.0, -1.0),
        0.8,
        0.1,
        1000.0,
    );
    // One frame of nothing: the frame uniforms hold the camera, the depth is the sky's.
    let frame = crate::FrameDesc {
        camera,
        lighting: crate::Lighting::default(),
        instances: &[],
        delta_time: None,
    };
    r.render_image(&frame, W, H).expect("frame");

    let view_proj = camera.view_projection(W as f32 / H as f32);
    let velocity = Vec3::new(24.0, 9.0, 0.0);
    let (opaque, faint, unknown) = (
        Vec3::new(-6.0, 0.0, -30.0),
        Vec3::new(6.0, 0.0, -30.0),
        Vec3::new(0.0, 4.5, -30.0),
    );
    let particles = [
        particle(opaque, 1.0, Some(velocity)),
        particle(faint, 0.2, Some(velocity)),
        particle(unknown, 1.0, None),
    ];
    let step = 1.0_f32 / 30.0;
    let device = r.ctx.device.clone();
    r.effects_pass.prepare(
        &device,
        &r.ctx.queue,
        &particles,
        &EffectsUniforms::new(&camera, W, H),
    );
    let mut v: VelocityUniforms = bytemuck::Zeroable::zeroed();
    v.current = view_proj.to_cols_array_2d();
    v.reproject = glam::Mat4::IDENTITY.to_cols_array_2d();
    r.effects_pass.prepare_motion(&r.ctx.queue, true, 50.0, &v);
    r.effects_pass
        .prepare_motion(&r.ctx.queue, true, 50.0 + f64::from(step), &v);

    let mask = target(&device, MASK_FORMAT);
    let motion = target(&device, MOTION_FORMAT);
    let (mask_view, motion_view) = (
        mask.create_view(&Default::default()),
        motion.create_view(&Default::default()),
    );
    let mut encoder = device.create_command_encoder(&Default::default());
    {
        let clear = |view| {
            Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })
        };
        encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: None,
            color_attachments: &[clear(&mask_view), clear(&motion_view)],
            ..Default::default()
        });
    }
    let cx = PassContext {
        targets: r.targets.as_ref().expect("targets"),
        batches: &[],
        shadow_batches: &[],
        meshes: &r.meshes,
        materials: &r.materials,
        instances: &r.instance_buffer,
        frame_bind_group: &r.frame_bind_group,
    };
    let mut stats = FrameStats::default();
    r.effects_pass.record(
        &device,
        &mut encoder,
        &cx,
        r.exposure_pass.state(),
        Some(MotionTargets {
            mask: &mask_view,
            motion: &motion_view,
        }),
        &mut stats,
    );
    r.ctx.queue.submit([encoder.finish()]);
    let motion = read(&r, &motion, 8);
    let mask = read(&r, &mask, 2);
    let at = |(x, y): (usize, usize)| {
        let i = y * W as usize + x;
        let m: &[u16] = bytemuck::cast_slice(&motion[i * 8..i * 8 + 8]);
        (
            [m[0], m[1], m[2], m[3]].map(f16_to_f32),
            f32::from(mask[i * 2 + 1]) / 255.0,
        )
    };

    // The opaque particle: its motion, the uv now minus the uv a step ago.
    let (px, uv) = pixel_of(view_proj, opaque);
    let (_, before) = pixel_of(view_proj, opaque - velocity * step);
    let (mv, reactive) = at(px);
    let expected = uv - before;
    assert_eq!(mv[3], 1.0, "the opaque particle owns its pixel: {mv:?}");
    assert!(
        (Vec2::new(mv[0], mv[1]) - expected).length() < 0.02 * expected.length(),
        "its motion {mv:?}, expected {expected}"
    );
    assert!(mv[2] > 0.0, "and its depth: {mv:?}");
    assert!(
        (reactive - OWNED_REACTIVE).abs() < 2.0 / 255.0,
        "an owned pixel keeps a small reactive mask: {reactive}"
    );
    // The faint one: no motion of its own, reactive by its coverage.
    let (mv, reactive) = at(pixel_of(view_proj, faint).0);
    assert_eq!(mv, [0.0; 4], "a faint particle leaves the motion vectors");
    assert!(
        reactive > 0.05 && reactive < 0.5,
        "a faint particle stays reactive: {reactive}"
    );
    // Unknown motion: as before, reactive by its full coverage.
    let (mv, reactive) = at(pixel_of(view_proj, unknown).0);
    assert_eq!(mv, [0.0; 4], "an unknown motion is not written");
    assert!(reactive > 0.5, "and stays reactive: {reactive}");
    assert_eq!(stats.effect_particles, 3);
}
