//! Headless propeller-wash checks (`instructions/testing.md`, tier "gpu";
//! `documentation/rendering/propeller-wash.md`, "Propeller wash"): no screws or a stopped screw leave the
//! picture byte-identical, a turning screw shows bubbles, frames are deterministic with no
//! state between them, a deep screw shows less than a shallow one. Every test skips cleanly
//! when no GPU adapter is available. Without a sea the surface is at y = 0.

use glam::Vec3;
use opensh_render::camera::{Camera, DEFAULT_FOV_Y};
use opensh_render::sky::sun_direction;
use opensh_render::{
    EffectsSettings, Lighting, RenderError, Renderer, RendererOptions, RgbaImage, SceneDesc,
    ScrewVisual, ScrewsFrame, SkyDesc,
};

fn renderer() -> Option<Renderer> {
    match Renderer::new(RendererOptions::default()) {
        Ok(r) => Some(r),
        Err(RenderError::NoAdapter(why)) => {
            eprintln!("skipping GPU test: {why}");
            None
        }
        Err(e) => panic!("renderer setup failed: {e}"),
    }
}

/// A camera beside the wash, looking across it (the sky behind, so differences are bubbles).
fn camera() -> Camera {
    Camera::look_at(
        Vec3::new(14.0, -4.0, 14.0),
        Vec3::new(0.0, -2.0, 6.0),
        DEFAULT_FOV_Y,
        0.5,
        100_000.0,
    )
}

fn render(r: &mut Renderer) -> RgbaImage {
    let lighting = Lighting::daylight(sun_direction(160.0, 50.0), SkyDesc::default());
    let up = r
        .upload_scene(&SceneDesc {
            lighting,
            ..Default::default()
        })
        .unwrap();
    let img = r.render_image(&up.frame(camera()), 192, 108).unwrap();
    r.release_scene(up);
    img
}

fn screw(depth: f32, rpm: f32) -> ScrewVisual {
    ScrewVisual {
        hub: Vec3::new(0.0, -depth, 0.0),
        axis: Vec3::NEG_Z,
        radius: 1.0,
        velocity: Vec3::new(0.0, 0.0, -6.0),
        rpm,
        load: 0.6,
        throttle: 0.6,
        seed: 5,
    }
}

fn set(r: &mut Renderer, time: f64, screws: &[ScrewVisual]) {
    r.set_screws(Some(&ScrewsFrame { time, screws }));
}

#[test]
fn gpu_screws_off_leaves_frames_unchanged() {
    let Some(mut r) = renderer() else { return };
    let before = render(&mut r);
    set(&mut r, 10.0, &[]);
    assert_eq!(before, render(&mut r), "empty frame");
    set(&mut r, 10.0, &[screw(3.0, 0.0)]);
    assert_eq!(before, render(&mut r), "stopped screw");
    set(&mut r, 10.0, &[screw(3.0, 150.0)]);
    let with = render(&mut r);
    assert_ne!(before, with, "bubbles show");
    assert!(r.last_frame_stats().effect_particles > 50);
    r.set_effects_settings(EffectsSettings::OFF);
    assert_eq!(before, render(&mut r), "settings off");
    r.set_effects_settings(EffectsSettings::default());
    r.set_screws(None);
    assert_eq!(before, render(&mut r), "cleared");
}

#[test]
fn gpu_screws_deterministic_without_history() {
    let Some(mut a) = renderer() else { return };
    let Some(mut b) = renderer() else { return };
    set(&mut a, 40.0, &[screw(3.0, 150.0)]);
    let first = render(&mut a);
    // Other frames in between do not change the picture at 40 s.
    set(&mut a, 55.5, &[screw(8.0, 90.0)]);
    let _ = render(&mut a);
    set(&mut a, 40.0, &[screw(3.0, 150.0)]);
    assert_eq!(first, render(&mut a), "same renderer, any history");
    set(&mut b, 40.0, &[screw(3.0, 150.0)]);
    assert_eq!(first, render(&mut b), "fresh renderer");
}

#[test]
fn gpu_screws_deep_shows_fewer_bubbles_than_shallow() {
    let Some(mut r) = renderer() else { return };
    let particles = |r: &mut Renderer, depth| {
        set(r, 20.0, &[screw(depth, 150.0)]);
        render(r);
        r.last_frame_stats().effect_particles
    };
    let shallow = particles(&mut r, 2.0);
    let deep = particles(&mut r, 60.0);
    assert!(shallow > 0 && deep < shallow, "{shallow} vs {deep}");
}
