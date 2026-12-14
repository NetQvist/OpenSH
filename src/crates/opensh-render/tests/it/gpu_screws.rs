//! Headless propeller-wash checks (`instructions/testing.md`, tier "gpu";
//! `documentation/rendering/propeller-wash.md`, "Propeller wash"): no screws or a stopped screw leave the
//! picture byte-identical, a turning screw shows bubbles, frames are deterministic with no
//! state between them, a deep screw shows less than a shallow one, the data's wash sprites
//! never draw their quads (a clear sprite over a bright hull leaves it untouched). Every
//! test skips cleanly
//! when no GPU adapter is available. Without a sea the surface is at y = 0.

use glam::{Mat4, Vec2, Vec3, Vec4};
use opensh_render::camera::{Camera, DEFAULT_FOV_Y};
use opensh_render::primitives::cuboid;
use opensh_render::sky::sun_direction;
use opensh_render::{
    ColorSpace, EffectSprite, EffectsSettings, Lighting, MaterialDesc, PropWash, RenderError,
    Renderer, RendererOptions, RgbaImage, SceneDesc, ScrewVisual, ScrewsFrame, SkyDesc,
    SpriteAlpha, TextureData, WashBitmap,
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

/// A wash sprite of `n`² texels: black everywhere (the colour must never be coverage),
/// opaque only within `radius` (share of the half width) of the middle.
fn wash_sprite(n: u32, radius: f32) -> TextureData {
    let mut pixels = Vec::with_capacity((n * n * 4) as usize);
    for j in 0..n {
        for i in 0..n {
            let x = (i as f32 + 0.5) / n as f32 * 2.0 - 1.0;
            let y = (j as f32 + 0.5) / n as f32 * 2.0 - 1.0;
            let a = if x * x + y * y < radius * radius {
                255
            } else {
                0
            };
            pixels.extend_from_slice(&[0, 0, 0, a]);
        }
    }
    TextureData {
        label: "wash".into(),
        width: n,
        height: n,
        pixels,
        color_space: ColorSpace::Srgb,
    }
}

/// A one-bitmap data wash: big, opaque, white sprites so any quad would show.
fn data_wash() -> PropWash {
    PropWash {
        bitmaps: vec![WashBitmap {
            rate: 30.0,
            life: 2.0,
            size: 0.8,
            size_curve: vec![Vec2::new(0.0, 1.0), Vec2::new(1.0, 1.5)],
            opacity: 1.0,
            opacity_curve: vec![Vec2::new(0.0, 1.0), Vec2::new(1.0, 0.5)],
            colour: Vec3::ONE,
            velocity: Vec3::new(0.0, 0.2, 0.0),
            weight: -0.1,
            ..Default::default()
        }],
        fade: None,
    }
}

#[test]
fn gpu_wash_sprite_never_darkens_a_bright_hull_outside_its_alpha() {
    let Some(mut r) = renderer() else { return };
    // Deep (no churn, so no spray or boil: only the data's bitmaps). A pale hull 6 m
    // beyond the screw, seen square on through the wash.
    let mut desc = SceneDesc {
        lighting: Lighting::daylight(sun_direction(160.0, 50.0), SkyDesc::default()),
        ..Default::default()
    };
    let mesh = desc.add_mesh(cuboid(Vec3::new(10.0, 6.0, 1.0)));
    let mat = desc.add_material(MaterialDesc {
        base_color_factor: Vec4::new(0.9, 0.9, 0.9, 1.0),
        ..Default::default()
    });
    desc.add_instance(
        mesh,
        mat,
        Mat4::from_translation(Vec3::new(0.0, -20.0, -6.0)),
    );
    let scene = r.upload_scene(&desc).unwrap();
    let cam = Camera::look_at(
        Vec3::new(0.0, -19.0, 12.0),
        Vec3::new(0.0, -19.0, -6.0),
        DEFAULT_FOV_Y,
        0.5,
        200.0,
    );
    let shot = |r: &mut Renderer| r.render_image(&scene.frame(cam), 128, 96).unwrap();
    let clean = shot(&mut r);
    r.set_propeller_wash(Some(data_wash()));
    let still = ScrewVisual {
        hub: Vec3::new(0.0, -20.0, 0.0),
        axis: Vec3::NEG_Z,
        velocity: Vec3::ZERO,
        throttle: 1.0,
        ..screw(20.0, 150.0)
    };
    set(&mut r, 30.0, &[still]);
    // A clear sprite (black colour, no alpha): no quad, not a darker texel.
    let clear = wash_sprite(64, 0.0);
    r.set_effect_sprite(EffectSprite::Wash(0), Some((&clear, SpriteAlpha::Alpha)));
    let with_clear = shot(&mut r);
    assert!(
        r.last_frame_stats().effect_particles > 20,
        "the wash is drawn"
    );
    assert_eq!(
        clean, with_clear,
        "a clear sprite leaves the hull untouched"
    );
    // A sprite opaque in its middle only shows there (the frame changes, the colour is
    // the bitmap's, not the texture's black).
    let dot = wash_sprite(64, 0.3);
    r.set_effect_sprite(EffectSprite::Wash(0), Some((&dot, SpriteAlpha::Alpha)));
    let with_dot = shot(&mut r);
    assert_ne!(clean, with_dot, "the opaque middle shows");
    let luma = |img: &RgbaImage| {
        img.pixels
            .chunks(4)
            .map(|p| u32::from(p[0]) + u32::from(p[1]) + u32::from(p[2]))
            .sum::<u32>()
    };
    assert!(
        luma(&with_dot) * 100 >= luma(&clean) * 97,
        "white bubbles do not darken the pale hull: {} vs {}",
        luma(&with_dot),
        luma(&clean)
    );
}
