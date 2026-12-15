//! Headless checks of the secondary view (`instructions/testing.md`, tier "gpu";
//! `documentation/rendering/frame.md`, "Secondary view"): it renders a picture of its own
//! camera, leaves the main frame byte for byte as without it, shows through the 2D
//! interface as a texture and goes away when cleared. Every test skips cleanly when no GPU
//! adapter is available.

use glam::{DVec2, Vec3};
use opensh_render::camera::{Camera, DEFAULT_FOV_Y, Orbit};
use opensh_render::{
    OceanCascade, OceanFrame, RenderError, Renderer, RendererOptions, RgbaImage, SecondaryView,
    SecondaryWorld, UiCommand, UiFrame, UiRect, demo,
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

fn set_sea(r: &mut Renderer, grids: &opensh_ocean::FieldGrids) {
    let frame = OceanFrame {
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
        origin: DVec2::new(1_000_000.0, 200_000.0),
        sea_level: -0.5,
        wind_speed: 6.0,
    };
    r.set_ocean(Some(&frame)).unwrap();
}

fn grids() -> opensh_ocean::FieldGrids {
    let sea = opensh_ocean::SeaState::wind(6.0, DVec2::new(0.8, -0.6));
    let field =
        opensh_ocean::WaveField::new(opensh_ocean::OceanParams::new(sea), 1).expect("field");
    field.evaluate(60.0, 4)
}

/// A low camera beside the demo scene, looking across it (a different view from the
/// main camera's).
fn side_camera() -> Camera {
    Camera::look_at(
        Vec3::new(9.0, 1.5, 6.0),
        Vec3::new(0.0, 0.5, 0.0),
        DEFAULT_FOV_Y,
        0.1,
        10_000.0,
    )
}

const W: u32 = 320;
const H: u32 = 240;
const PIC_W: u32 = 128;
const PIC_H: u32 = 84;

fn distinct_colours(img: &RgbaImage) -> usize {
    let mut seen: Vec<[u8; 4]> = img
        .pixels
        .chunks_exact(4)
        .map(|p| [p[0] & 0xF0, p[1] & 0xF0, p[2] & 0xF0, 255])
        .collect();
    seen.sort_unstable();
    seen.dedup();
    seen.len()
}

#[test]
fn gpu_secondary_renders_without_disturbing_the_main_frame() {
    let Some(mut r) = renderer() else { return };
    let g = grids();
    set_sea(&mut r, &g);
    let scene = r.upload_scene(&demo::demo_scene()).unwrap();
    let main_cam = Orbit::frame(scene.bounds, 0.6, 0.4, DEFAULT_FOV_Y, W as f32 / H as f32)
        .camera(scene.bounds.radius());
    let frame = scene.frame(main_cam);

    let before = r.render_image(&frame, W, H).unwrap();
    let stats_before = r.last_frame_stats();
    assert!(r.secondary_view_texture().is_none());
    assert!(r.read_secondary_view().unwrap().is_none());

    let view = SecondaryView {
        camera: side_camera(),
        width: PIC_W,
        height: PIC_H,
        world: None,
        blur: 0.0,
    };
    let handle = r.set_secondary_view(Some(view.clone())).unwrap().unwrap();
    assert_eq!(r.secondary_view_texture(), Some(handle));
    let with = r.render_image(&frame, W, H).unwrap();
    assert_eq!(before, with, "the secondary view changed the main frame");
    assert_eq!(r.last_frame_stats().draw_calls, stats_before.draw_calls);
    let sec_stats = r.last_secondary_stats().expect("secondary stats");
    assert_eq!(sec_stats.shadow_cascades, 0);
    assert_eq!(sec_stats.bloom_levels, 0);
    assert!(sec_stats.draw_calls > 0 && sec_stats.ocean_triangles > 0);

    let pic = r.read_secondary_view().unwrap().expect("picture");
    assert_eq!((pic.width, pic.height), (PIC_W, PIC_H));
    assert!(
        distinct_colours(&pic) > 8,
        "secondary picture looks empty ({} colours)",
        distinct_colours(&pic)
    );
    assert!(pic.pixels.chunks_exact(4).all(|p| p[3] == 255));
    // Its own camera: not a scaled copy of the main frame's corner.
    assert_ne!(
        pic.pixel(PIC_W / 2, PIC_H / 2),
        before.pixel(PIC_W / 2, PIC_H / 2)
    );

    // Same size again: the targets and the texture handle stay.
    let mut moved = view.clone();
    moved.camera.position.y += 0.5;
    assert_eq!(r.set_secondary_view(Some(moved)).unwrap(), Some(handle));
    // Deterministic: the same view draws the same picture.
    r.set_secondary_view(Some(view)).unwrap();
    r.render_image(&frame, W, H).unwrap();
    assert_eq!(r.read_secondary_view().unwrap().unwrap(), pic);

    // Cleared: no texture, frames as before.
    assert_eq!(r.set_secondary_view(None).unwrap(), None);
    assert!(r.secondary_view_texture().is_none());
    assert!(r.last_secondary_stats().is_none());
    assert_eq!(r.render_image(&frame, W, H).unwrap(), before);
}

#[test]
fn gpu_secondary_shows_through_the_interface() {
    let Some(mut r) = renderer() else { return };
    let scene = r.upload_scene(&demo::demo_scene()).unwrap();
    let main_cam = Orbit::frame(scene.bounds, 0.6, 0.4, DEFAULT_FOV_Y, W as f32 / H as f32)
        .camera(scene.bounds.radius());
    let frame = scene.frame(main_cam);
    let handle = r
        .set_secondary_view(Some(SecondaryView {
            camera: side_camera(),
            width: PIC_W,
            height: PIC_H,
            world: None,
            blur: 0.0,
        }))
        .unwrap()
        .unwrap();
    let (x0, y0) = (6u32, H - PIC_H - 6);
    let commands = [UiCommand::Image {
        texture: handle,
        src: UiRect::new(0.0, 0.0, PIC_W as f32, PIC_H as f32),
        dst: UiRect::new(x0 as f32, y0 as f32, PIC_W as f32, PIC_H as f32),
        tint: [255; 4],
        clip: None,
    }];
    r.set_ui(Some(&UiFrame {
        width: W,
        height: H,
        commands: &commands,
    }))
    .unwrap();
    let shown = r.render_image(&frame, W, H).unwrap();
    let pic = r.read_secondary_view().unwrap().unwrap();
    let mut worst = 0u8;
    for y in 0..PIC_H {
        for x in 0..PIC_W {
            let a = shown.pixel(x0 + x, y0 + y);
            let b = pic.pixel(x, y);
            for c in 0..3 {
                worst = worst.max(a[c].abs_diff(b[c]));
            }
        }
    }
    assert!(worst <= 2, "picture in the interface differs by {worst}");
    // The layer follows the picture every frame without a new set_ui.
    let mut view = SecondaryView {
        camera: side_camera(),
        width: PIC_W,
        height: PIC_H,
        world: None,
        blur: 0.0,
    };
    view.camera = Camera::look_at(
        Vec3::new(-9.0, 4.0, -6.0),
        Vec3::ZERO,
        DEFAULT_FOV_Y,
        0.1,
        10_000.0,
    );
    r.set_secondary_view(Some(view)).unwrap();
    let next = r.render_image(&frame, W, H).unwrap();
    let pic2 = r.read_secondary_view().unwrap().unwrap();
    assert_ne!(pic, pic2);
    let p = next.pixel(x0 + PIC_W / 2, y0 + PIC_H / 2);
    let q = pic2.pixel(PIC_W / 2, PIC_H / 2);
    assert!((0..3).all(|c| p[c].abs_diff(q[c]) <= 2));
}

#[test]
fn gpu_secondary_draws_the_world_given_while_indoors() {
    let Some(mut r) = renderer() else { return };
    let scene = r.upload_scene(&demo::demo_scene()).unwrap();
    let view = |world| SecondaryView {
        camera: side_camera(),
        width: PIC_W,
        height: PIC_H,
        world,
        blur: 0.0,
    };
    // An empty main frame; the view brings the scene itself.
    let empty = opensh_render::ui2d::blank_frame();
    r.set_secondary_view(Some(view(None))).unwrap();
    r.render_image(&empty, W, H).unwrap();
    let bare = r.read_secondary_view().unwrap().unwrap();
    r.set_secondary_view(Some(view(Some(SecondaryWorld {
        lighting: scene.lighting,
        instances: scene.instances,
    }))))
    .unwrap();
    r.render_image(&empty, W, H).unwrap();
    let full = r.read_secondary_view().unwrap().unwrap();
    assert!(distinct_colours(&full) > distinct_colours(&bare));
}

#[test]
fn gpu_secondary_rejects_bad_sizes() {
    let Some(mut r) = renderer() else { return };
    for (w, h) in [
        (0, 10),
        (10, 0),
        (opensh_render::MAX_SECONDARY_SIZE + 1, 10),
    ] {
        let e = r.set_secondary_view(Some(SecondaryView {
            camera: side_camera(),
            width: w,
            height: h,
            world: None,
            blur: 0.0,
        }));
        assert!(matches!(e, Err(RenderError::InvalidSize { .. })), "{w}x{h}");
    }
    assert!(r.secondary_view_texture().is_none());
}
