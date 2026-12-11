//! Headless render checks (`instructions/testing.md`, tier "gpu"). Every test skips cleanly
//! when no GPU adapter is available (CI).

use glam::{Mat4, Vec3, Vec4};
use opensh_render::camera::{Camera, DEFAULT_FOV_Y, Orbit};
use opensh_render::primitives::quad;
use opensh_render::{
    AlphaMode, ColorSpace, Lighting, MaterialDesc, RenderError, Renderer, RendererOptions,
    SceneDesc, TextureData, TextureRef, demo,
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

/// A red quad facing the camera whose texture's left half is transparent (mask).
fn masked_quad_scene() -> SceneDesc {
    let mut s = SceneDesc {
        lighting: Lighting {
            direction_to_sun: Vec3::Z,
            ..Lighting::default()
        },
        ..Default::default()
    };
    let tex = s.add_texture(TextureData {
        label: "half".into(),
        width: 2,
        height: 1,
        pixels: vec![255, 255, 255, 0, 255, 255, 255, 255],
        color_space: ColorSpace::Srgb,
    });
    let mesh = s.add_mesh(quad(Vec3::ZERO, Vec3::X * 0.5, Vec3::Y * 0.5, 1.0));
    let mat = s.add_material(MaterialDesc {
        base_color_factor: Vec4::new(1.0, 0.0, 0.0, 1.0),
        base_color_texture: Some(TextureRef::clamp(tex)),
        alpha_mode: AlphaMode::Mask { cutoff: 0.5 },
        ..Default::default()
    });
    s.add_instance(mesh, mat, Mat4::IDENTITY);
    s
}

fn front_camera() -> Camera {
    Camera::look_at(
        Vec3::new(0.0, 0.0, 3.0),
        Vec3::ZERO,
        DEFAULT_FOV_Y,
        0.1,
        10.0,
    )
}

#[test]
fn gpu_render_masked_quad_pixels() {
    let Some(mut r) = renderer() else { return };
    let scene = r.upload_scene(&masked_quad_scene()).unwrap();
    let img = r
        .render_image(&scene.frame(front_camera()), 64, 64)
        .unwrap();
    assert_eq!(
        (img.width, img.height, img.pixels.len()),
        (64, 64, 64 * 64 * 4)
    );
    let background = img.pixel(2, 2);
    let hole = img.pixel(24, 32);
    let red = img.pixel(40, 32);
    assert_eq!(hole, background, "masked-out half shows the background");
    assert!(
        red[0] > 2 * red[1].max(1) && red[0] > 2 * red[2].max(1),
        "lit opaque half is red: {red:?}"
    );
    assert_eq!(red[3], 255);
    // Back face is culled (single-sided): from behind only background.
    let behind = Camera::look_at(
        Vec3::new(0.0, 0.0, -3.0),
        Vec3::ZERO,
        DEFAULT_FOV_Y,
        0.1,
        10.0,
    );
    let img = r.render_image(&scene.frame(behind), 64, 64).unwrap();
    assert_eq!(img.pixel(32, 32), background);
}

#[test]
fn gpu_render_demo_deterministic() {
    let Some(mut r) = renderer() else { return };
    let desc = demo::demo_scene();
    let scene = r.upload_scene(&desc).unwrap();
    let cam = Orbit::frame(scene.bounds, 0.3, 0.5, DEFAULT_FOV_Y, 16.0 / 9.0)
        .camera(scene.bounds.radius());
    let a = r.render_image(&scene.frame(cam), 160, 90).unwrap();
    let b = r.render_image(&scene.frame(cam), 160, 90).unwrap();
    assert_eq!(a, b);
    let distinct: std::collections::HashSet<[u8; 4]> = (0..90)
        .flat_map(|y| (0..160).map(move |x| (x, y)))
        .map(|(x, y)| a.pixel(x, y))
        .collect();
    assert!(distinct.len() > 50, "image has content");
    assert_eq!(r.last_frame_stats().instances, desc.instances.len() as u32);
}

#[test]
fn gpu_render_stale_handle_and_bad_size() {
    let Some(mut r) = renderer() else { return };
    let scene = r.upload_scene(&masked_quad_scene()).unwrap();
    assert!(matches!(
        r.render_image(&scene.frame(front_camera()), 0, 10),
        Err(RenderError::InvalidSize { .. })
    ));
    assert!(r.remove_material(scene.materials[0]));
    assert!(matches!(
        r.render_image(&scene.frame(front_camera()), 8, 8),
        Err(RenderError::StaleHandle(_))
    ));
}

/// The "no adapter" path that CI relies on for skipping: a backend this platform lacks,
/// without fallback.
#[cfg(not(target_os = "macos"))]
#[test]
fn gpu_render_no_adapter_is_reported() {
    let options = RendererOptions {
        context: opensh_render::ContextOptions {
            backend: opensh_render::BackendChoice::Metal,
            allow_fallback: false,
        },
        ..Default::default()
    };
    assert!(matches!(
        Renderer::new(options),
        Err(RenderError::NoAdapter(_))
    ));
}

#[test]
fn gpu_render_overlay_composited() {
    let Some(mut r) = renderer() else { return };
    let scene = r.upload_scene(&masked_quad_scene()).unwrap();
    // Opaque red in the top-left 8×8, half-transparent elsewhere is left transparent.
    let mut canvas = opensh_render::overlay::OverlayCanvas::new(32, 32);
    canvas.fill_rect(0, 0, 8, 8, [255, 0, 0, 255]);
    r.set_overlay(Some(canvas.image()));
    let img = r
        .render_image(&scene.frame(front_camera()), 64, 64)
        .unwrap();
    assert_eq!(img.pixel(2, 2), [255, 0, 0, 255]);
    let plain = img.pixel(20, 2);
    assert_ne!(plain, [255, 0, 0, 255]);
    // Cleared: the corner shows the scene again.
    r.set_overlay(None);
    let img = r
        .render_image(&scene.frame(front_camera()), 64, 64)
        .unwrap();
    assert_eq!(img.pixel(2, 2), img.pixel(20, 2));
}
