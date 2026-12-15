//! Headless checks of instance culling (`instructions/testing.md`, tier "gpu";
//! `documentation/rendering/frame.md`, "Culling"): instances behind the camera are not
//! drawn, those partly in view are, shadow casters outside a cascade are skipped while
//! those out of view that shade it are kept, the culled frame is pixel-identical to the
//! unculled one, and the event camera's inset culls for its own camera. Every test skips
//! cleanly when no GPU adapter is available.

use glam::{Mat4, Vec3, Vec4};
use opensh_render::primitives::{cuboid, quad};
use opensh_render::scene::{MaterialDesc, SceneDesc};
use opensh_render::{
    Camera, CullSettings, DrawInstance, FrameDesc, Lighting, RenderError, Renderer,
    RendererOptions, SecondaryView, UploadedScene,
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

const W: u32 = 320;
const H: u32 = 240;

/// Frustum culling only (no size test), for pixel identity.
const FRUSTUM: CullSettings = CullSettings {
    frustum: true,
    detail_pixels: 0.0,
};

/// Instance indices of [`scene`].
const GROUND: usize = 0;
const AHEAD: usize = 1;
const BEHIND: usize = 2;
const ABEAM: usize = 3;
const ACROSS: usize = 4;
const TOWER: usize = 5;

/// A sea floor, "ships" (60 m boxes) ahead of, behind, far abeam of and across the camera
/// (partly in view), and a tall tower behind the camera whose shadow falls into view.
fn scene() -> SceneDesc {
    let mut s = SceneDesc {
        lighting: Lighting::default(),
        ..Default::default()
    };
    let ground = s.add_mesh(quad(Vec3::ZERO, Vec3::X * 300.0, -Vec3::Z * 300.0, 1.0));
    let hull = s.add_mesh(cuboid(Vec3::new(4.0, 4.0, 30.0)));
    let tower = s.add_mesh(cuboid(Vec3::new(2.0, 40.0, 2.0)));
    let mat = |s: &mut SceneDesc, c: Vec4| {
        s.add_material(MaterialDesc {
            label: "c".into(),
            base_color_factor: c,
            ..Default::default()
        })
    };
    let grey = mat(&mut s, Vec4::new(0.5, 0.5, 0.5, 1.0));
    let red = mat(&mut s, Vec4::new(0.8, 0.1, 0.1, 1.0));
    let blue = mat(&mut s, Vec4::new(0.1, 0.2, 0.8, 1.0));
    s.add_instance(ground, grey, Mat4::IDENTITY);
    let at = |x: f32, y: f32, z: f32| Mat4::from_translation(Vec3::new(x, y, z));
    s.add_instance(hull, red, at(0.0, 4.0, -70.0));
    s.add_instance(hull, red, at(0.0, 4.0, 70.0));
    s.add_instance(hull, blue, at(-250.0, 4.0, -30.0));
    // From 40 m behind the camera to 20 m ahead of it, 9 m to the right.
    s.add_instance(hull, blue, at(9.0, 4.0, 10.0));
    s.add_instance(tower, grey, at(-30.0, 40.0, 20.0));
    s
}

/// Above the ground looking down along −Z.
fn camera() -> Camera {
    Camera::look_at(
        Vec3::new(0.0, 10.0, 0.0),
        Vec3::new(0.0, 0.0, -20.0),
        0.8,
        0.5,
        2000.0,
    )
}

fn frame<'a>(s: &'a UploadedScene, instances: &'a [DrawInstance]) -> FrameDesc<'a> {
    FrameDesc {
        instances,
        ..s.frame(camera())
    }
}

#[test]
fn gpu_cull_is_pixel_identical_and_skips_what_is_out_of_view() {
    let Some(mut r) = renderer() else { return };
    let s = r.upload_scene(&scene()).unwrap();
    let all = s.instances.clone();

    r.set_cull_settings(CullSettings::OFF);
    let reference = r.render_image(&frame(&s, &all), W, H).unwrap();
    let off = r.last_frame_stats();
    r.set_cull_settings(FRUSTUM);
    let culled = r.render_image(&frame(&s, &all), W, H).unwrap();
    let on = r.last_frame_stats();
    assert_eq!(reference, culled, "culling changed the picture");

    assert_eq!(off.instances, all.len() as u32);
    assert_eq!(off.culled_instances, 0);
    // Ground, the ship ahead and the one across the camera's position; not the ship
    // behind, the one far abeam or the tower behind.
    assert_eq!(on.instances, 3, "{on:?}");
    assert_eq!(on.culled_instances, 3);
    assert!(on.triangles < off.triangles);
    // Shadows: every caster in every cascade without culling; with it each cascade keeps
    // only what meets its volume.
    assert!(off.shadow_cascades > 1);
    assert_eq!(off.shadow_instances, off.shadow_cascades * all.len() as u32);
    assert!(
        on.shadow_instances < off.shadow_instances,
        "{} of {}",
        on.shadow_instances,
        off.shadow_instances
    );
}

#[test]
fn gpu_cull_keeps_partly_visible_and_out_of_view_casters() {
    let Some(mut r) = renderer() else { return };
    let s = r.upload_scene(&scene()).unwrap();
    r.set_cull_settings(FRUSTUM);
    let all = s.instances.clone();
    let without = |skip: usize| -> Vec<DrawInstance> {
        all.iter()
            .enumerate()
            .filter(|&(i, _)| i != skip)
            .map(|(_, d)| *d)
            .collect()
    };
    let full = r.render_image(&frame(&s, &all), W, H).unwrap();
    // The ship reaching past the camera into view is drawn (removing it changes the
    // picture, and the count drops).
    let n = r.last_frame_stats().instances;
    let no_across = without(ACROSS);
    assert_ne!(full, r.render_image(&frame(&s, &no_across), W, H).unwrap());
    assert_eq!(r.last_frame_stats().instances, n - 1);
    // The tower behind the camera is not drawn, but its shadow is.
    let no_tower = without(TOWER);
    let img = r.render_image(&frame(&s, &no_tower), W, H).unwrap();
    assert_eq!(r.last_frame_stats().instances, n, "the tower was drawn");
    assert_ne!(full, img, "the tower's shadow is missing");
    // The ship behind changes nothing in view (its shadow falls away from the camera).
    let no_behind = without(BEHIND);
    assert_eq!(full, r.render_image(&frame(&s, &no_behind), W, H).unwrap());
    let _ = (GROUND, AHEAD, ABEAM);
}

#[test]
fn gpu_cull_secondary_view_culls_for_its_own_camera() {
    let Some(mut r) = renderer() else { return };
    let s = r.upload_scene(&scene()).unwrap();
    r.set_cull_settings(FRUSTUM);
    // The event camera looking back along +Z: the ship behind the main camera is in its
    // view.
    let back = Camera::look_at(
        Vec3::new(0.0, 10.0, 0.0),
        Vec3::new(0.0, 0.0, 40.0),
        0.8,
        0.5,
        2000.0,
    );
    r.set_secondary_view(Some(SecondaryView {
        camera: back,
        width: 128,
        height: 96,
        world: None,
        blur: 0.0,
    }))
    .unwrap();
    let all = s.instances.clone();
    let main_img = r.render_image(&frame(&s, &all), W, H).unwrap();
    let main = r.last_frame_stats();
    let inset = r.last_secondary_stats().expect("inset stats");
    let inset_img = r.read_secondary_view().unwrap().expect("inset");
    let no_behind: Vec<DrawInstance> = all
        .iter()
        .enumerate()
        .filter(|&(i, _)| i != BEHIND)
        .map(|(_, d)| *d)
        .collect();
    let main_img2 = r.render_image(&frame(&s, &no_behind), W, H).unwrap();
    let inset2 = r.last_secondary_stats().expect("inset stats");
    let inset_img2 = r.read_secondary_view().unwrap().expect("inset");
    // The main view does not draw the ship behind it; the inset does.
    assert_eq!(main.instances, r.last_frame_stats().instances);
    assert_eq!(main_img, main_img2);
    assert_eq!(inset.instances, inset2.instances + 1, "{inset:?}");
    assert_ne!(
        inset_img, inset_img2,
        "the ship behind is missing from the inset"
    );
    // And the inset leaves out the ship ahead of the main camera (behind its own).
    assert!(inset.culled_instances > 0);
}

#[test]
fn gpu_cull_drops_small_parts_far_away_not_hulls() {
    let Some(mut r) = renderer() else { return };
    let mut sc = scene();
    let crew = sc.add_mesh(cuboid(Vec3::new(0.3, 0.9, 0.3)));
    let mat = sc.instances[AHEAD].material;
    let hull = sc.instances[AHEAD].mesh;
    let at = |z: f32| Mat4::from_translation(Vec3::new(0.0, 1.0, z));
    sc.add_instance(crew, mat, at(-30.0));
    sc.add_instance(crew, mat, at(-1900.0));
    sc.add_instance(hull, mat, at(-1900.0));
    let s = r.upload_scene(&sc).unwrap();
    // Looking out to the horizon.
    let cam = Camera::look_at(
        Vec3::new(0.0, 10.0, 0.0),
        Vec3::new(0.0, 5.0, -100.0),
        0.8,
        0.5,
        2000.0,
    );
    r.set_cull_settings(FRUSTUM);
    r.render_image(&s.frame(cam), W, H).unwrap();
    let frustum = r.last_frame_stats();
    r.set_cull_settings(CullSettings::default());
    r.render_image(&s.frame(cam), W, H).unwrap();
    let detail = r.last_frame_stats();
    // Only the far crew figure goes; the near one and the far hull stay.
    assert_eq!(frustum.culled_instances, 3, "{frustum:?}");
    assert_eq!(detail.instances + 1, frustum.instances, "{detail:?}");
}
