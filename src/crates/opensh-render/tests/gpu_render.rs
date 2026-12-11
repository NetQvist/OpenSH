//! Headless render checks (`instructions/testing.md`, tier "gpu"). Every test skips cleanly
//! when no GPU adapter is available (CI).

use glam::{Mat4, Vec3, Vec4};
use opensh_render::camera::{Camera, DEFAULT_FOV_Y, Orbit};
use opensh_render::primitives::{cuboid, quad};
use opensh_render::sky::sun_direction;
use opensh_render::{
    AlphaMode, Background, BloomSettings, ColorSpace, Lighting, MaterialDesc, RenderError,
    Renderer, RendererOptions, SceneDesc, ShadowSettings, SkyDesc, TextureData, TextureRef, demo,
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
    // Exact pixel comparisons: no glow spilling across edges.
    r.set_bloom_settings(BloomSettings::OFF);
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

fn luminance(p: [u8; 4]) -> f32 {
    0.2126 * f32::from(p[0]) + 0.7152 * f32::from(p[1]) + 0.0722 * f32::from(p[2])
}

/// A large ground plane with a box floating 6 m above it, lit by a nearly overhead sun
/// and a dim ambient (so a shadow is unmistakable).
fn shadow_scene() -> SceneDesc {
    let mut s = SceneDesc {
        lighting: Lighting {
            direction_to_sun: Vec3::new(0.1, 1.0, 0.05).normalize(),
            sky_color: Vec3::splat(0.03),
            ground_color: Vec3::splat(0.01),
            ..Lighting::default()
        },
        ..Default::default()
    };
    // Front face up: half_u × half_v = X × -Z = +Y.
    let ground = s.add_mesh(quad(Vec3::ZERO, Vec3::X * 60.0, -Vec3::Z * 60.0, 1.0));
    let block = s.add_mesh(cuboid(Vec3::new(2.0, 0.5, 2.0)));
    let mat = s.add_material(MaterialDesc::default());
    s.add_instance(ground, mat, Mat4::IDENTITY);
    s.add_instance(block, mat, Mat4::from_translation(Vec3::new(0.0, 6.0, 0.0)));
    s
}

/// Looks at the ground point under the box's shadow (the box's centre moved down the sun
/// direction), from the side so the box does not hide it.
fn shadow_camera() -> Camera {
    Camera::look_at(
        Vec3::new(0.0, 10.0, 25.0),
        Vec3::new(-0.6, 0.0, -0.3),
        DEFAULT_FOV_Y,
        0.1,
        300.0,
    )
}

fn render_shadow_scene(r: &mut Renderer, shadows: ShadowSettings) -> opensh_render::RgbaImage {
    r.set_shadow_settings(shadows);
    let scene = r.upload_scene(&shadow_scene()).unwrap();
    r.render_image(&scene.frame(shadow_camera()), 64, 64)
        .unwrap()
}

#[test]
fn gpu_render_shadow_darkens_ground() {
    let Some(mut r) = renderer() else { return };
    let lit = render_shadow_scene(&mut r, ShadowSettings::OFF);
    assert_eq!(r.last_frame_stats().shadow_cascades, 0);
    let shadowed = render_shadow_scene(&mut r, ShadowSettings::default());
    let stats = r.last_frame_stats();
    assert!(stats.shadow_cascades > 0, "{stats:?}");
    assert!(stats.shadow_draw_calls > 0, "{stats:?}");

    // The image centre is the ground point under the box; the bottom row is ground far away
    // from the shadow.
    let (under_lit, under_dark) = (lit.pixel(32, 32), shadowed.pixel(32, 32));
    let (far_lit, far_dark) = (lit.pixel(32, 62), shadowed.pixel(32, 62));
    eprintln!("under: {under_lit:?} -> {under_dark:?}; far: {far_lit:?} -> {far_dark:?}");
    assert!(
        luminance(under_dark) < 0.4 * luminance(under_lit),
        "ground under the box is shadowed: {under_lit:?} vs {under_dark:?}"
    );
    for c in 0..3 {
        assert!(
            far_lit[c].abs_diff(far_dark[c]) <= 4,
            "unshadowed ground unchanged: {far_lit:?} vs {far_dark:?}"
        );
    }
}

#[test]
fn gpu_render_shadows_deterministic() {
    let Some(mut r) = renderer() else { return };
    let a = render_shadow_scene(&mut r, ShadowSettings::default());
    let b = render_shadow_scene(&mut r, ShadowSettings::default());
    assert_eq!(a, b);
}

#[test]
fn gpu_render_sky_background() {
    let Some(mut r) = renderer() else { return };
    let mut desc = SceneDesc {
        lighting: Lighting::daylight(sun_direction(0.0, 40.0), SkyDesc::default()),
        ..Default::default()
    };
    assert!(matches!(desc.lighting.background, Background::Sky(_)));
    let block = desc.add_mesh(cuboid(Vec3::splat(0.5)));
    let mat = desc.add_material(MaterialDesc::default());
    desc.add_instance(
        block,
        mat,
        Mat4::from_translation(Vec3::new(0.0, 1.7, -6.0)),
    );
    // Looking slightly upward, away from the sun's side.
    let cam = Camera::look_at(
        Vec3::new(0.0, 1.7, 0.0),
        Vec3::new(0.0, 3.5, -10.0),
        DEFAULT_FOV_Y,
        0.1,
        100.0,
    );
    let scene = r.upload_scene(&desc).unwrap();
    let sky = r.render_image(&scene.frame(cam), 64, 64).unwrap();

    desc.lighting.background = Background::Color(Vec3::new(0.35, 0.45, 0.60));
    let scene2 = r.upload_scene(&desc).unwrap();
    let flat = r.render_image(&scene2.frame(cam), 64, 64).unwrap();

    let top = sky.pixel(32, 4);
    eprintln!("sky top {top:?}, flat top {:?}", flat.pixel(32, 4));
    assert!(top[2] > top[0], "sky is blue-dominant: {top:?}");
    assert_ne!(top, flat.pixel(32, 4), "sky differs from the flat colour");
    assert_ne!(sky.pixel(32, 4), sky.pixel(32, 20), "sky has a gradient");
}

#[test]
fn gpu_render_bloom_spreads_the_sun() {
    let Some(mut r) = renderer() else { return };
    let sun = sun_direction(0.0, 20.0);
    let desc = SceneDesc {
        lighting: Lighting::daylight(sun, SkyDesc::default()),
        ..Default::default()
    };
    let scene = r.upload_scene(&desc).unwrap();
    // Looking straight at the sun: its disc is at the image centre.
    let eye = Vec3::new(0.0, 2.0, 0.0);
    let cam = Camera::look_at(eye, eye + sun, DEFAULT_FOV_Y, 0.1, 100.0);
    let glare = r.render_image(&scene.frame(cam), 128, 128).unwrap();
    assert!(r.last_frame_stats().bloom_levels > 0);
    r.set_bloom_settings(BloomSettings::OFF);
    let plain = r.render_image(&scene.frame(cam), 128, 128).unwrap();
    assert_eq!(r.last_frame_stats().bloom_levels, 0);

    let (near_glare, near_plain) = (glare.pixel(64 + 12, 64), plain.pixel(64 + 12, 64));
    eprintln!("12 px from the sun: {near_plain:?} -> {near_glare:?}");
    assert!(
        luminance(near_glare) > luminance(near_plain) + 10.0,
        "bloom brightens the sky around the sun: {near_plain:?} vs {near_glare:?}"
    );
    assert_eq!(plain.pixel(64, 64)[0], 255, "the disc is at the centre");
    // Deterministic with bloom too.
    r.set_bloom_settings(BloomSettings::default());
    let again = r.render_image(&scene.frame(cam), 128, 128).unwrap();
    assert!(again == glare, "two renders with bloom differ");
}
