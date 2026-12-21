//! Frame capture: the buffers read back are those the frame drew.

use crate::common::renderer_manual;
use opensh_render::camera::{DEFAULT_FOV_Y, Orbit};
use opensh_render::{BufferKind, BufferStats, GraphicsSettings, PostAa, demo};

const SIZE: (u32, u32) = (320, 180);

#[test]
fn gpu_capture_reads_the_frames_buffers() {
    let Some(mut r) = renderer_manual() else {
        return;
    };
    assert!(
        r.capture_frame().unwrap().buffers.is_empty(),
        "no frame yet"
    );
    let scene = r.upload_scene(&demo::demo_scene()).unwrap();
    let cam = Orbit::frame(scene.bounds, 0.5, 0.4, DEFAULT_FOV_Y, 16.0 / 9.0)
        .camera(scene.bounds.radius());
    let uncaptured = r.render_image(&scene.frame(cam), SIZE.0, SIZE.1).unwrap();
    assert!(r.capture_frame().unwrap().buffer("depth").is_none());
    r.set_frame_capture(true);
    let plain = r.render_image(&scene.frame(cam), SIZE.0, SIZE.1).unwrap();
    assert!(
        plain.pixels == uncaptured.pixels,
        "keeping the depth changes nothing"
    );
    let c = r.capture_frame().unwrap();
    for b in &c.buffers {
        assert_eq!(b.texels.len(), (b.width * b.height) as usize, "{}", b.name);
        let s = BufferStats::of(b);
        assert_eq!(s.nan + s.infinite, 0, "{}: {s:?}", b.name);
    }
    let hdr = c.buffer("hdr").unwrap();
    assert_eq!(
        (hdr.width, hdr.height, hdr.kind),
        (320, 180, BufferKind::Radiance)
    );
    assert!(BufferStats::of(hdr).channels[1].max > 0.0);
    // The demo stands near the middle, the sky behind it is at the far plane.
    let depth = &c.buffer("depth").unwrap().texels;
    let near = depth.iter().map(|t| t[0]).fold(0.0, f32::max);
    assert!(near > 0.0 && near <= 1.0, "{near}");
    // Casters in the cascades, and the picture is the same after a capture.
    let casters = c
        .buffers
        .iter()
        .filter(|b| b.kind == BufferKind::SunDepth)
        .filter(|b| BufferStats::of(b).channels[0].min < 1.0)
        .count();
    let names: Vec<_> = c
        .buffers
        .iter()
        .map(|b| (&b.name, BufferStats::of(b)))
        .collect();
    assert!(casters > 0, "{names:#?} {:?}", r.last_frame_stats());
    assert!(c.buffer("motion").is_none());
    let again = r.render_image(&scene.frame(cam), SIZE.0, SIZE.1).unwrap();
    assert!(plain.pixels == again.pixels);
    assert_eq!(r.gpu_errors(), 0);
}

#[test]
fn gpu_capture_has_the_motion_of_a_temporal_frame() {
    let Some(mut r) = renderer_manual() else {
        return;
    };
    r.set_graphics(GraphicsSettings {
        post_aa: PostAa::Taa,
        ..Default::default()
    });
    let scene = r.upload_scene(&demo::demo_scene()).unwrap();
    let cam = |yaw| {
        Orbit::frame(scene.bounds, yaw, 0.4, DEFAULT_FOV_Y, 16.0 / 9.0)
            .camera(scene.bounds.radius())
    };
    let motion = |r: &mut opensh_render::Renderer, yaw| {
        r.render_image(&scene.frame(cam(yaw)), SIZE.0, SIZE.1)
            .unwrap();
        let c = r.capture_frame().unwrap();
        assert!(c.buffer("mask").is_some());
        let s = BufferStats::of(c.buffer("motion").unwrap());
        s.channels[0].max.abs().max(s.channels[0].min.abs())
    };
    motion(&mut r, 0.5);
    let still = motion(&mut r, 0.5);
    let turned = motion(&mut r, 0.6);
    assert!(still < 1e-4, "a held camera: {still}");
    assert!(turned > 0.01, "a turned camera: {turned}");
    assert_eq!(r.gpu_errors(), 0);
}
