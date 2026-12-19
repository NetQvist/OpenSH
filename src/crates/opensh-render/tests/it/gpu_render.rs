//! Headless render checks (`instructions/testing.md`, tier "gpu"). Every test skips cleanly
//! when no GPU adapter is available (CI).

use crate::common::renderer;
use crate::common::{luma, mean_luma};
use glam::{Mat4, Vec3, Vec4};
use opensh_render::camera::{Camera, DEFAULT_FOV_Y, Orbit};
use opensh_render::exposure::{ExposureSettings, adapt, target_ev};
use opensh_render::primitives::{cuboid, quad};
use opensh_render::sky::sun_direction;
use opensh_render::{
    AlphaMode, Background, BloomSettings, ColorSpace, FrameDesc, Lighting, MaterialDesc,
    OceanCascade, OceanFrame, RenderError, Renderer, RendererOptions, SceneDesc, ShadowSettings,
    SkyDesc, TextureData, TextureRef, Weather, WeatherPreset, demo,
};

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
    // Exact pixel comparisons: no glow spilling across edges, and the same exposure for
    // the two views (auto-exposure would meter them differently).
    r.set_bloom_settings(BloomSettings::OFF);
    r.set_exposure_settings(ExposureSettings::MANUAL);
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
    // Auto-exposure (the default) is on: its histogram must be deterministic too.
    assert!(r.exposure_settings().is_auto());
    let a = r.render_image(&scene.frame(cam), 160, 90).unwrap();
    let ea = r.read_exposure().unwrap();
    let b = r.render_image(&scene.frame(cam), 160, 90).unwrap();
    assert_eq!(a, b);
    assert_eq!(ea, r.read_exposure().unwrap());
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

#[test]
fn gpu_render_overlay_partial_updates_match_full() {
    let Some(mut r) = renderer() else { return };
    let scene = r.upload_scene(&masked_quad_scene()).unwrap();
    let draw = |c: &mut opensh_render::overlay::OverlayCanvas, x: i32| {
        c.fill_rect(x, 4, 6, 6, [255, 0, 0, 255]);
        c.fill_rect(20, 20, 4, 4, [0, 0, 255, 160]);
    };
    // A kept canvas: drawn, hidden, then redrawn elsewhere; each upload is the change alone.
    let mut kept = opensh_render::overlay::OverlayCanvas::new(32, 32);
    draw(&mut kept, 0);
    let changed = kept.take_changed();
    r.update_overlay(kept.image(), changed);
    r.set_overlay(None);
    kept.restart();
    draw(&mut kept, 14);
    let changed = kept.take_changed();
    assert_eq!(
        changed,
        Some(opensh_render::overlay::PixelRect {
            x: 0,
            y: 4,
            width: 24,
            height: 20
        })
    );
    r.update_overlay(kept.image(), changed);
    let partial = r
        .render_image(&scene.frame(front_camera()), 64, 64)
        .unwrap();
    let mut fresh = opensh_render::overlay::OverlayCanvas::new(32, 32);
    draw(&mut fresh, 14);
    r.set_overlay(Some(fresh.image()));
    let full = r
        .render_image(&scene.frame(front_camera()), 64, 64)
        .unwrap();
    assert_eq!(partial.pixels, full.pixels);
    assert_ne!(partial.pixel(2, 6), [255, 0, 0, 255]); // the old square is gone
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
    // Compares lit and shadowed renders pixel by pixel: one fixed exposure for both.
    r.set_exposure_settings(ExposureSettings::MANUAL);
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
        luma(under_dark) < 0.4 * luma(under_lit),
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
fn gpu_render_contact_light_is_local_and_tracks_the_sun() {
    let Some(mut r) = renderer() else { return };
    r.set_exposure_settings(ExposureSettings::MANUAL);
    r.set_bloom_settings(BloomSettings::OFF);
    let mut scene = SceneDesc::default();
    let deck = scene.add_mesh(quad(Vec3::ZERO, Vec3::X * 3.0, -Vec3::Z * 3.0, 1.0));
    let fitting = scene.add_mesh(cuboid(Vec3::new(0.18, 0.08, 0.45)));
    let mat = scene.add_material(MaterialDesc::default());
    scene.add_instance(deck, mat, Mat4::IDENTITY);
    scene.add_instance(fitting, mat, Mat4::from_translation(Vec3::Y * 0.08));
    let scene = r.upload_scene(&scene).unwrap();
    let eye = Camera::look_at(Vec3::Y * 3.0, Vec3::ZERO, DEFAULT_FOV_Y, 0.05, 100.0);
    // At 280 px the deck spans 1 cm per pixel. Make the cascades too
    // coarse to resolve the foot of the fitting and check both sides.
    let mut shot = |settings, sun: f32, size| {
        r.set_shadow_settings(settings);
        let mut f = scene.frame(eye);
        f.lighting.sun_color = Vec3::splat(3.0 * sun.abs());
        // Looking straight down with +Z up puts world +X on the left.
        let screen_right = eye.rotation * Vec3::X;
        f.lighting.direction_to_sun = (Vec3::Y + sun * screen_right).normalize();
        let image = r.render_image(&f, size, size).unwrap();
        let value = |x| luma(image.pixel(x, size / 2));
        [value(size / 2 - 24), value(size / 2 + 23), value(12)]
    };
    let on = ShadowSettings {
        resolution: 8,
        ..ShadowSettings::default()
    };
    let plain = shot(ShadowSettings::OFF, 0.0, 280);
    let ambient = shot(on, 0.0, 280);
    let left = shot(on, -1.0, 280);
    let right = shot(on, 1.0, 280);
    eprintln!("plain {plain:?}, ambient {ambient:?}, sun left {left:?}, right {right:?}");
    for i in 0..2 {
        assert!(ambient[i] < 0.96 * plain[i]);
    }
    assert!((ambient[2] - plain[2]).abs() < 1.1);
    assert!(left[1] < left[0] * 0.9 && right[0] < right[1] * 0.9);
    // A replayed bundle must follow a resized target and the off switch.
    shot(on, 0.0, 176);
    assert_eq!(ambient, shot(on, 0.0, 280));
    assert_eq!(plain, shot(ShadowSettings::OFF, 0.0, 280));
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
    // The glare alone: the local tone step (on with bloom) holds the sky round the sun down.
    r.set_local_tone(opensh_render::LocalTone::OFF);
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
        luma(near_glare) > luma(near_plain) + 10.0,
        "bloom brightens the sky around the sun: {near_plain:?} vs {near_glare:?}"
    );
    assert_eq!(plain.pixel(64, 64)[0], 255, "the disc is at the centre");
    // Deterministic with bloom too.
    r.set_bloom_settings(BloomSettings::default());
    let again = r.render_image(&scene.frame(cam), 128, 128).unwrap();
    assert!(again == glare, "two renders with bloom differ");
}

/// A grey wall filling the view, lit head-on; `scale` multiplies every light.
fn wall_scene(scale: f32) -> SceneDesc {
    let l = Lighting::default();
    let mut s = SceneDesc {
        lighting: Lighting {
            direction_to_sun: Vec3::new(0.3, 0.4, 1.0).normalize(),
            sun_color: l.sun_color * scale,
            sky_color: l.sky_color * scale,
            ground_color: l.ground_color * scale,
            background: Background::Color(Vec3::new(0.35, 0.45, 0.60) * scale),
            ..l
        },
        ..Default::default()
    };
    let wall = s.add_mesh(quad(Vec3::ZERO, Vec3::X * 4.0, Vec3::Y * 4.0, 1.0));
    let mat = s.add_material(MaterialDesc {
        base_color_factor: Vec4::new(0.5, 0.5, 0.5, 1.0),
        ..Default::default()
    });
    s.add_instance(wall, mat, Mat4::IDENTITY);
    s
}

#[test]
fn gpu_render_exposure_brightens_dark_scenes() {
    let Some(mut r) = renderer() else { return };
    r.set_bloom_settings(BloomSettings::OFF);
    let settings = r.exposure_settings();
    assert!(settings.is_auto(), "auto-exposure is the default");
    let bright = r.upload_scene(&wall_scene(1.0)).unwrap();
    let dark = r.upload_scene(&wall_scene(1.0 / 16.0)).unwrap();
    let cam = front_camera();

    let bright_img = r.render_image(&bright.frame(cam), 64, 64).unwrap();
    assert!(r.last_frame_stats().auto_exposure);
    let bright_ev = r.read_exposure().unwrap().expect("auto frame rendered");
    let dark_img = r.render_image(&dark.frame(cam), 64, 64).unwrap();
    let dark_ev = r.read_exposure().unwrap().unwrap();
    eprintln!("bright {bright_ev:?}\ndark {dark_ev:?}");

    // Every light is 4 EV lower: the meter sees it (to a histogram bin), the exposure makes
    // up `adaptation_strength` of it, and the GPU agrees with the CPU formula.
    assert!((bright_ev.metered_log2 - dark_ev.metered_log2 - 4.0).abs() < 0.2);
    for e in [bright_ev, dark_ev] {
        assert!((e.target_ev - target_ev(e.metered_log2, &settings)).abs() < 1e-4);
        assert_eq!(e.exposure_ev, e.target_ev, "no delta time: snapped");
    }
    let gained = dark_ev.exposure_ev - bright_ev.exposure_ev;
    assert!(
        (gained - 4.0 * settings.adaptation_strength).abs() < 0.2,
        "{gained}"
    );

    r.set_exposure_settings(ExposureSettings::MANUAL);
    assert_eq!(r.read_exposure().unwrap(), None);
    let dark_manual = r.render_image(&dark.frame(cam), 64, 64).unwrap();
    assert!(!r.last_frame_stats().auto_exposure);
    let (b, d, dm) = (
        mean_luma(&bright_img),
        mean_luma(&dark_img),
        mean_luma(&dark_manual),
    );
    eprintln!("mean luminance: bright {b}, dark auto {d}, dark manual {dm}");
    assert!(d > 1.2 * dm, "auto brightens the dark scene: {d} vs {dm}");
    assert!(d < b, "but it stays darker than the bright one: {d} vs {b}");
}

#[test]
fn gpu_render_exposure_manual_is_plain_multiplier() {
    let Some(mut r) = renderer() else { return };
    let scene = r.upload_scene(&wall_scene(1.0)).unwrap();
    let cam = front_camera();
    r.set_exposure_settings(ExposureSettings::MANUAL);
    let manual = r.render_image(&scene.frame(cam), 64, 64).unwrap();
    // Auto pinned to 0 EV multiplies by exactly 1: the same image as manual, so manual
    // keeps the pre-auto-exposure output bit for bit.
    r.set_exposure_settings(ExposureSettings {
        min_ev: 0.0,
        max_ev: 0.0,
        ..ExposureSettings::AUTO
    });
    let pinned = r.render_image(&scene.frame(cam), 64, 64).unwrap();
    assert_eq!(r.read_exposure().unwrap().unwrap().exposure_ev, 0.0);
    assert!(manual == pinned, "manual differs from auto at 0 EV");
    // The scene's own exposure multiplier still applies in manual mode.
    r.set_exposure_settings(ExposureSettings::MANUAL);
    let mut frame = scene.frame(cam);
    frame.lighting.exposure = 2.0;
    let brighter = r.render_image(&frame, 64, 64).unwrap();
    assert!(mean_luma(&brighter) > mean_luma(&manual) + 10.0);
}

#[test]
fn gpu_render_exposure_adapts_over_time() {
    let Some(mut r) = renderer() else { return };
    let settings = r.exposure_settings();
    let bright = r.upload_scene(&wall_scene(1.0)).unwrap();
    let dark = r.upload_scene(&wall_scene(1.0 / 16.0)).unwrap();
    let cam = front_camera();
    r.render_image(&bright.frame(cam), 64, 64).unwrap();
    let start = r.read_exposure().unwrap().unwrap();
    // Into the dark: the exposure rises by one adaptation step, not all the way.
    let step = |scene: &opensh_render::UploadedScene, r: &mut Renderer| {
        let frame = FrameDesc {
            delta_time: Some(0.25),
            ..scene.frame(cam)
        };
        r.render_image(&frame, 64, 64).unwrap();
        r.read_exposure().unwrap().unwrap()
    };
    let e1 = step(&dark, &mut r);
    let expect = adapt(start.exposure_ev, e1.target_ev, 0.25, &settings);
    eprintln!("{start:?} -> {e1:?} (expected {expect})");
    assert!(e1.exposure_ev > start.exposure_ev && e1.exposure_ev < e1.target_ev);
    assert!((e1.exposure_ev - expect).abs() < 1e-4);
    let e2 = step(&dark, &mut r);
    assert!(e2.exposure_ev > e1.exposure_ev && e2.exposure_ev < e2.target_ev);
    // Back into the light: darkening covers a larger share of the gap per step.
    let e3 = step(&bright, &mut r);
    assert!((e3.exposure_ev - adapt(e2.exposure_ev, e3.target_ev, 0.25, &settings)).abs() < 1e-4);
    let up = (e1.exposure_ev - start.exposure_ev) / (e1.target_ev - start.exposure_ev);
    let down = (e2.exposure_ev - e3.exposure_ev) / (e2.exposure_ev - e3.target_ev);
    assert!(down > up, "down {down} vs up {up}");
    // A reset snaps the next frame.
    r.reset_exposure();
    let e4 = step(&dark, &mut r);
    assert_eq!(e4.exposure_ev, e4.target_ev);
}

// ---- ocean ---------------------------------------------------------------------------

/// Wave grids of the default cascades at 10 m/s (seed 1, t = 60 s).
fn ocean_grids(wind: f64) -> opensh_ocean::FieldGrids {
    let sea = opensh_ocean::SeaState::wind(wind, glam::DVec2::new(0.8, -0.6));
    let field =
        opensh_ocean::WaveField::new(opensh_ocean::OceanParams::new(sea), 1).expect("field");
    field.evaluate(60.0, 4)
}

fn ocean_frame(grids: &opensh_ocean::FieldGrids, wind: f32) -> OceanFrame<'_> {
    OceanFrame {
        cascades: grids
            .cascades
            .iter()
            .map(|c| OceanCascade {
                patch_size: c.patch_size,
                resolution: c.resolution as u32,
                displacement: &c.displacement,
                derivatives: &c.derivatives,
            })
            .collect(),
        // Far from the world origin (the shader must stay exact there).
        origin: glam::DVec2::new(2_500_000.0, -700_000.0),
        sea_level: 0.0,
        wind_speed: wind,
    }
}

/// Noon sky behind the camera, which stands 10 m above the sea looking level towards −Z.
fn sea_scene() -> SceneDesc {
    SceneDesc {
        lighting: Lighting::daylight(sun_direction(180.0, 60.0), SkyDesc::default()),
        ..Default::default()
    }
}

fn sea_camera(height: f32) -> Camera {
    Camera::look_at(
        Vec3::new(0.0, height, 0.0),
        Vec3::new(0.0, height, -100.0),
        DEFAULT_FOV_Y,
        0.5,
        100_000.0,
    )
}

fn row_luminance(img: &opensh_render::RgbaImage, y: u32) -> f32 {
    (0..img.width).map(|x| luma(img.pixel(x, y))).sum::<f32>() / img.width as f32
}

#[test]
fn gpu_render_ocean_sea_and_horizon() {
    let Some(mut r) = renderer() else { return };
    let grids = ocean_grids(10.0);
    r.set_ocean(Some(&ocean_frame(&grids, 10.0))).unwrap();
    let scene = r.upload_scene(&sea_scene()).unwrap();
    let (w, h) = (160, 90);
    let img = r
        .render_image(&scene.frame(sea_camera(10.0)), w, h)
        .unwrap();
    assert!(r.last_frame_stats().ocean_triangles > 0);
    let rows: Vec<f32> = (0..h).map(|y| row_luminance(&img, y)).collect();
    let sky = rows[..h as usize / 4].iter().sum::<f32>() / (h / 4) as f32;
    let sea = rows[3 * h as usize / 4..].iter().sum::<f32>() / (h / 4) as f32;
    // The sky is brightest at the horizon and the sea darkens below it (less Fresnel
    // reflection). The horizon dips sqrt(2h/R) below level: about 0.1°, under a pixel here.
    let horizon = (0..h as usize)
        .max_by(|&a, &b| rows[a].total_cmp(&rows[b]))
        .unwrap();
    eprintln!("sky {sky:.1}, sea {sea:.1}, horizon row {horizon} of {h}");
    assert!(
        sky > sea * 1.3,
        "noon sky brighter than the sea: {sky} vs {sea}"
    );
    assert!(sea > 8.0, "the sea is not black: {sea}");
    assert!(
        (horizon as i32 - h as i32 / 2).abs() <= 2,
        "horizon at row {horizon}"
    );
    // The sea is blue-ish (more blue than red).
    let p = img.pixel(w / 2, h - 5);
    assert!(p[2] > p[0], "{p:?}");
}

/// Share of horizontally adjacent sea pixels (rows `y0..y1`) whose luminance jumps by more
/// than `step` (sRGB levels): a hard, binary-looking split of the surface shows as many
/// large jumps; smooth shading as few.
fn hard_edge_share(img: &opensh_render::RgbaImage, y0: u32, y1: u32, step: f32) -> f32 {
    let (mut hard, mut all) = (0u32, 0u32);
    for y in y0..y1 {
        for x in 1..img.width {
            let d = (luma(img.pixel(x, y)) - luma(img.pixel(x - 1, y))).abs();
            hard += u32::from(d > step);
            all += 1;
        }
    }
    hard as f32 / all.max(1) as f32
}

#[test]
fn gpu_render_ocean_cloud_reflection_has_no_hard_split() {
    // A rippled sea under broken cloud reflected the deck with one sharp ray per pixel: a
    // pixel-sharp mask of grey (cloud) and dark (gap) blotches looking down from a bridge,
    // and dotted bright lines at grazing views. The reflection now averages the deck over
    // the reflected rays' cone, so neighbouring pixels change gradually.
    let Some(mut r) = renderer() else { return };
    let scene = r
        .upload_scene(&SceneDesc {
            lighting: Lighting::daylight(sun_direction(150.0, 25.0), SkyDesc::default()),
            ..Default::default()
        })
        .unwrap();
    r.set_weather(Some(&Weather::preset(WeatherPreset::Partly)));
    let (w, h) = (640, 360);
    for wind in [5.0, 8.0, 12.0] {
        let grids = ocean_grids(wind);
        r.set_ocean(Some(&ocean_frame(&grids, wind as f32)))
            .unwrap();
        for (pitch, eye, rows) in [(-30.0f32, 12.0, (0, h)), (-3.0, 3.0, (h / 2 + 4, h))] {
            let (s, c) = pitch.to_radians().sin_cos();
            let cam = Camera::look_at(
                Vec3::new(0.0, eye, 0.0),
                Vec3::new(0.0, eye + 100.0 * s, -100.0 * c),
                DEFAULT_FOV_Y,
                0.5,
                100_000.0,
            );
            let img = r.render_image(&scene.frame(cam), w, h).unwrap();
            // Measured 2026-12-12: 4.4–8.2 % of the pairs jump by more than 8 levels with the
            // sharp reflection, 0–0.3 % with the cone.
            let share = hard_edge_share(&img, rows.0, rows.1, 8.0);
            eprintln!("wind {wind}, pitch {pitch}: hard-edge share {share:.4}");
            assert!(
                share < 0.015,
                "wind {wind}, pitch {pitch}: {share} of the sea's neighbours jump hard"
            );
        }
    }
}

#[test]
fn gpu_render_ocean_deterministic() {
    let Some(mut r) = renderer() else { return };
    let grids = ocean_grids(15.0);
    let frame = ocean_frame(&grids, 15.0);
    r.set_ocean(Some(&frame)).unwrap();
    let scene = r.upload_scene(&sea_scene()).unwrap();
    let cam = sea_camera(25.0);
    let a = r.render_image(&scene.frame(cam), 128, 72).unwrap();
    let b = r.render_image(&scene.frame(cam), 128, 72).unwrap();
    r.set_ocean(Some(&frame)).unwrap();
    let c = r.render_image(&scene.frame(cam), 128, 72).unwrap();
    assert!(a == b && b == c, "ocean frames differ between runs");
}

#[test]
fn gpu_render_ocean_off_leaves_frames_unchanged() {
    let Some(mut r) = renderer() else { return };
    let scene = r.upload_scene(&demo::demo_scene()).unwrap();
    let cam = Orbit::frame(scene.bounds, 0.4, 0.3, DEFAULT_FOV_Y, 16.0 / 9.0)
        .camera(scene.bounds.radius());
    let before = r.render_image(&scene.frame(cam), 96, 54).unwrap();
    assert_eq!(r.last_frame_stats().ocean_triangles, 0);
    let grids = ocean_grids(5.0);
    r.set_ocean(Some(&ocean_frame(&grids, 5.0))).unwrap();
    let with = r.render_image(&scene.frame(cam), 96, 54).unwrap();
    assert_ne!(before, with, "the ocean shows in the demo view");
    r.set_ocean(None).unwrap();
    let after = r.render_image(&scene.frame(cam), 96, 54).unwrap();
    assert_eq!(before, after, "ocean off gives the old frame byte for byte");
}

#[test]
fn gpu_render_ocean_rejects_bad_input_and_survives_underwater() {
    let Some(mut r) = renderer() else { return };
    let grids = ocean_grids(10.0);
    let mut frame = ocean_frame(&grids, 10.0);
    frame.cascades[1].derivatives = &grids.cascades[1].derivatives[1..];
    assert!(matches!(
        r.set_ocean(Some(&frame)),
        Err(RenderError::Ocean(_))
    ));
    r.set_ocean(Some(&ocean_frame(&grids, 10.0))).unwrap();
    let scene = r.upload_scene(&sea_scene()).unwrap();
    // Below the surface, looking up at it: drawn as flat dark water, no error.
    let cam = Camera::look_at(
        Vec3::new(0.0, -6.0, 0.0),
        Vec3::new(0.0, 10.0, -20.0),
        DEFAULT_FOV_Y,
        0.5,
        10_000.0,
    );
    let img = r.render_image(&scene.frame(cam), 64, 36).unwrap();
    assert!(r.last_frame_stats().ocean_triangles > 0);
    let p = img.pixel(32, 4);
    assert!(p[0] < 200 && p[1] < 200 && p[2] < 200, "{p:?}");
}

/// A checkered hull plate under water: one facing down 6 m below the surface, seen from
/// 14 m further down (the view from under a dived boat), and one facing the camera side-on
/// 8 m down, both in rain and overcast with the data's grey-green overcast water.
fn underwater_plate_contrast(below: bool) -> (f32, f32) {
    let Some(mut r) = renderer() else {
        return (0.0, 1.0);
    };
    let grids = ocean_grids(8.0);
    r.set_ocean(Some(&ocean_frame(&grids, 8.0))).unwrap();
    let mut look = r.water_look();
    look.underwater =
        opensh_render::UnderwaterLook::from_fog(Vec3::new(63.0, 83.0, 93.0) / 255.0, 0.0121);
    r.set_water_look(look);
    r.set_weather(Some(&Weather::preset(WeatherPreset::Rain)));
    let mut s = sea_scene();
    let mut pixels = Vec::new();
    for y in 0..8 {
        for x in 0..8 {
            let v = if (x + y) % 2 == 0 { 60 } else { 190 };
            pixels.extend([v, v, v, 255]);
        }
    }
    let tex = s.add_texture(TextureData {
        label: "checker".into(),
        width: 8,
        height: 8,
        pixels,
        color_space: ColorSpace::Srgb,
    });
    let (mesh, cam) = if below {
        (
            quad(
                Vec3::new(0.0, -6.0, 0.0),
                Vec3::X * 12.0,
                Vec3::Z * 12.0,
                1.0,
            ),
            Camera::look_at(
                Vec3::new(0.0, -20.0, 6.0),
                Vec3::new(0.0, -6.0, 0.0),
                DEFAULT_FOV_Y,
                0.5,
                10_000.0,
            ),
        )
    } else {
        (
            quad(
                Vec3::new(0.0, -8.0, 0.0),
                Vec3::X * 12.0,
                Vec3::Y * 4.0,
                1.0,
            ),
            Camera::look_at(
                Vec3::new(0.0, -9.0, 15.0),
                Vec3::new(0.0, -8.0, 0.0),
                DEFAULT_FOV_Y,
                0.5,
                10_000.0,
            ),
        )
    };
    let mesh = s.add_mesh(mesh);
    let mat = s.add_material(MaterialDesc {
        base_color_texture: Some(TextureRef::repeat(tex)),
        roughness: 0.8,
        double_sided: true,
        ..Default::default()
    });
    s.add_instance(mesh, mat, Mat4::IDENTITY);
    let scene = r.upload_scene(&s).unwrap();
    let img = r.render_image(&scene.frame(cam), 160, 90).unwrap();
    // The plate fills the centre: its light and dark squares must stay apart.
    let mut lum: Vec<f32> = (30..60)
        .flat_map(|y| (50..110).map(move |x| (x, y)))
        .map(|(x, y)| luma(img.pixel(x, y)))
        .collect();
    lum.sort_by(f32::total_cmp);
    let lo = lum[lum.len() / 10];
    let hi = lum[lum.len() * 9 / 10];
    (lo, hi)
}

/// A white plate facing the camera 8 m under a calm sea at noon, with or without the data's
/// `Caustics` on its material, at material clock `t`; the luminance along its middle row.
/// The caustics picture: four 8 × 8 frames stacked, each with one bright column in four
/// at its top (moved one column a frame) over an even grey bottom half.
fn caustic_plate_row(caustics: bool, t: f64) -> Vec<f32> {
    let Some(mut r) = renderer() else {
        return vec![1.0];
    };
    r.set_bloom_settings(BloomSettings::OFF);
    r.set_sun_shaft_settings(opensh_render::SunShaftSettings::OFF);
    r.set_exposure_settings(ExposureSettings::MANUAL);
    let grids = ocean_grids(0.5);
    r.set_ocean(Some(&ocean_frame(&grids, 0.5))).unwrap();
    let mut pixels = Vec::new();
    for y in 0..32u32 {
        for x in 0..8u32 {
            let (frame, row) = (y / 8, y % 8);
            let v = if row >= 4 {
                128
            } else if (x + frame) % 4 == 0 {
                255
            } else {
                64
            };
            pixels.extend([v, v, v, 255]);
        }
    }
    r.set_caustics_texture(&TextureData {
        label: "caustics".into(),
        width: 8,
        height: 32,
        pixels,
        color_space: ColorSpace::Linear,
    })
    .unwrap();
    r.set_material_clock(t);
    let mut s = sea_scene();
    let tex = s.add_texture(TextureData {
        label: "white".into(),
        width: 1,
        height: 1,
        pixels: vec![200, 200, 200, 255],
        color_space: ColorSpace::Srgb,
    });
    let mesh = s.add_mesh(quad(
        Vec3::new(0.0, -8.0, 0.0),
        Vec3::X * 6.0,
        Vec3::Y * 2.0,
        1.0,
    ));
    // Across the plate `u` = x / 8 (1.5 frame widths: six bright columns); down it, v
    // 0.05 at its top (y -6) to 0.45 at its bottom (y -10): the frames' upper halves.
    let mat = s.add_material(MaterialDesc {
        base_color_texture: Some(TextureRef::repeat(tex)),
        roughness: 0.9,
        double_sided: true,
        caustics: caustics.then_some(opensh_assets::caustics::Caustics {
            scale: [1.0, -0.1, 0.0],
            offset_y: -0.55,
            fps: 16.0,
        }),
        ..Default::default()
    });
    s.add_instance(mesh, mat, Mat4::IDENTITY);
    let scene = r.upload_scene(&s).unwrap();
    let cam = Camera::look_at(
        Vec3::new(0.0, -8.0, 9.0),
        Vec3::new(0.0, -8.0, 0.0),
        DEFAULT_FOV_Y,
        0.5,
        10_000.0,
    );
    let img = r.render_image(&scene.frame(cam), 160, 90).unwrap();
    (30..130).map(|x| luma(img.pixel(x, 45))).collect()
}

#[test]
fn gpu_render_caustics_follow_the_data() {
    let spread = |row: &[f32]| {
        let lo = row.iter().copied().fold(f32::INFINITY, f32::min);
        let hi = row.iter().copied().fold(0.0, f32::max);
        (lo, hi)
    };
    // Without the controller the plate is even.
    let (lo, hi) = spread(&caustic_plate_row(false, 0.0));
    assert!(hi - lo < 0.05 * hi.max(1.0), "plain: {lo}..{hi}");
    // With it, the picture's bright columns cross the plate.
    let first = caustic_plate_row(true, 0.0);
    let (lo, hi) = spread(&first);
    assert!(hi - lo > 0.15 * hi.max(1.0), "caustics: {lo}..{hi}");
    // A sixteenth of a second later the next frame shows: the columns moved.
    let next = caustic_plate_row(true, 1.5 / 16.0);
    let moved = first
        .iter()
        .zip(&next)
        .filter(|(a, b)| (*a - *b).abs() > 0.05 * a.max(1.0))
        .count();
    assert!(
        moved * 4 > first.len(),
        "only {moved} of {} pixels changed",
        first.len()
    );
}

#[test]
fn gpu_render_underwater_hull_keeps_texture_in_rain() {
    // The observer's report (2026-12-14): under water in light rain and overcast the dived
    // boat was a flat pale silhouette (the near veil's water colour looking up was the
    // unbounded glow up to the surface). The plate's squares stay apart, and it is not
    // blown out.
    for below in [true, false] {
        let (lo, hi) = underwater_plate_contrast(below);
        assert!(
            hi - lo > 0.12 * hi.max(1.0),
            "below={below}: lo {lo}, hi {hi}"
        );
        assert!(hi < 245.0, "below={below}: blown out ({hi})");
    }
}

/// The forward pass replays repeated opaque and masked draws from a render bundle
/// (`documentation/rendering/frame.md`, "Render bundles"): the picture is the same as
/// drawn command by command, and a changed draw list is drawn afresh.
#[test]
fn gpu_render_bundle_replays_same_picture() {
    let Some(mut r) = renderer() else { return };
    r.set_bloom_settings(BloomSettings::OFF);
    r.set_exposure_settings(ExposureSettings::MANUAL);
    let mut s = masked_quad_scene();
    let cube = s.add_mesh(cuboid(Vec3::splat(0.2)));
    let grey = s.add_material(MaterialDesc {
        base_color_factor: Vec4::new(0.5, 0.6, 0.7, 1.0),
        ..Default::default()
    });
    let glass = s.add_material(MaterialDesc {
        base_color_factor: Vec4::new(0.2, 0.9, 0.2, 0.5),
        alpha_mode: AlphaMode::Blend,
        ..Default::default()
    });
    for x in [-0.6f32, 0.0, 0.6] {
        s.add_instance(cube, grey, Mat4::from_translation(Vec3::new(x, -0.5, 0.5)));
    }
    s.add_instance(
        cube,
        glass,
        Mat4::from_translation(Vec3::new(0.3, 0.5, 0.8)),
    );
    let scene = r.upload_scene(&s).unwrap();
    let frame = scene.frame(front_camera());
    let first = r.render_image(&frame, 64, 64).unwrap();
    assert_eq!(r.last_frame_stats().bundled_draw_calls, 0);
    let second = r.render_image(&frame, 64, 64).unwrap();
    let third = r.render_image(&frame, 64, 64).unwrap();
    let stats = r.last_frame_stats();
    // The quad and the cubes (two batches) from the bundle; the glass drawn alone.
    assert_eq!((stats.bundled_draw_calls, stats.draw_calls), (2, 3));
    assert!(first.pixels == second.pixels && first.pixels == third.pixels);

    // One cube fewer: drawn command by command, as a fresh renderer draws it.
    let fewer: Vec<_> = scene.instances[..3]
        .iter()
        .chain(&scene.instances[4..])
        .copied()
        .collect();
    let frame = FrameDesc {
        instances: &fewer,
        ..frame
    };
    let changed = r.render_image(&frame, 64, 64).unwrap();
    assert_eq!(r.last_frame_stats().bundled_draw_calls, 0);
    assert_ne!(changed.pixels, third.pixels);
    let again = r.render_image(&frame, 64, 64).unwrap();
    assert_eq!(r.last_frame_stats().bundled_draw_calls, 2);
    assert_eq!(changed.pixels, again.pixels);
}
