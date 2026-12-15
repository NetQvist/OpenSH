//! Reflections of objects in the sea (`documentation/rendering/reflections.md`): a hull
//! above a calm sea shows mirrored below the horizon line with reflections on; off, the
//! frame is the same as one that never had them. Skips without a GPU adapter.

use glam::{DVec2, Mat4, Vec3, Vec4};
use opensh_render::camera::{Camera, DEFAULT_FOV_Y};
use opensh_render::exposure::ExposureSettings;
use opensh_render::primitives::cuboid;
use opensh_render::sky::sun_direction;
use opensh_render::{
    BloomSettings, GraphicsSettings, Lighting, MaterialDesc, OceanCascade, OceanFrame, Reflections,
    RenderError, Renderer, RendererOptions, RgbaImage, SceneDesc, SecondaryView, SkyDesc,
};

const W: u32 = 320;
const H: u32 = 180;

fn renderer() -> Option<Renderer> {
    match Renderer::new(RendererOptions::default()) {
        Ok(mut r) => {
            // A fixed exposure: frames compare pixel for pixel, whatever came before.
            r.set_exposure_settings(ExposureSettings::MANUAL);
            // No glare: what changes above the waterline is only the reflection's.
            r.set_bloom_settings(BloomSettings::OFF);
            Some(r)
        }
        Err(RenderError::NoAdapter(why)) => {
            eprintln!("skipping GPU test: {why}");
            None
        }
        Err(e) => panic!("renderer setup failed: {e}"),
    }
}

/// A red box hull, 60 m long and 10 m above the sea (4 m below it), 150 m ahead, under a
/// noon sky behind the camera.
fn hull_scene() -> SceneDesc {
    let mut s = SceneDesc {
        lighting: Lighting::daylight(sun_direction(180.0, 50.0), SkyDesc::default()),
        ..Default::default()
    };
    let mesh = s.add_mesh(cuboid(Vec3::new(30.0, 7.0, 4.0)));
    let mat = s.add_material(MaterialDesc {
        base_color_factor: Vec4::new(0.8, 0.05, 0.05, 1.0),
        roughness: 0.8,
        ..Default::default()
    });
    s.add_instance(
        mesh,
        mat,
        Mat4::from_translation(Vec3::new(0.0, 3.0, -150.0)),
    );
    s
}

fn camera() -> Camera {
    Camera::look_at(
        Vec3::new(0.0, 6.0, 0.0),
        Vec3::new(0.0, 4.0, -100.0),
        DEFAULT_FOV_Y,
        0.5,
        100_000.0,
    )
}

/// The pixel (column, row) where the camera sees world point `p`.
fn pixel_of(p: Vec3) -> (i32, i32) {
    let ndc = camera()
        .view_projection(W as f32 / H as f32)
        .project_point3(p);
    (
        ((ndc.x * 0.5 + 0.5) * W as f32) as i32,
        ((0.5 - ndc.y * 0.5) * H as f32) as i32,
    )
}

/// Red's share of the pixel's colour.
fn redness(p: [u8; 4]) -> f32 {
    f32::from(p[0]) / (f32::from(p[0]) + f32::from(p[1]) + f32::from(p[2]) + 1.0)
}

fn render(r: &mut Renderer, reflections: Reflections) -> RgbaImage {
    r.set_graphics(GraphicsSettings {
        reflections,
        ..r.graphics()
    });
    let grids = {
        let sea = opensh_ocean::SeaState::wind(3.0, DVec2::new(0.8, -0.6));
        let field =
            opensh_ocean::WaveField::new(opensh_ocean::OceanParams::new(sea), 1).expect("field");
        field.evaluate(60.0, 4)
    };
    r.set_ocean(Some(&OceanFrame {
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
        origin: DVec2::new(3.0e5, -1.0e5),
        sea_level: 0.0,
        wind_speed: 3.0,
    }))
    .unwrap();
    let scene = r.upload_scene(&hull_scene()).unwrap();
    let img = r.render_image(&scene.frame(camera()), W, H).unwrap();
    r.release_scene(scene);
    img
}

#[test]
fn gpu_reflection_mirrors_a_hull_below_the_horizon() {
    let Some(mut r) = renderer() else { return };
    let off = render(&mut r, Reflections::Off);
    assert_eq!(r.last_frame_stats().reflection_draw_calls, 0);
    let high = render(&mut r, Reflections::High);
    let stats = r.last_frame_stats();
    assert!(stats.reflection_draw_calls > 0 && stats.reflection_instances == 1);
    // The hull's mirror image spans from the waterline down to the mirror of its top
    // (y = −10) below the horizon; sample its middle (y = −5) and check its lowest rows.
    let (cx, mid) = pixel_of(Vec3::new(0.0, -5.0, -150.0));
    let (_, bottom) = pixel_of(Vec3::new(0.0, -10.0, -150.0));
    let (_, waterline) = pixel_of(Vec3::new(0.0, 0.0, -150.0));
    eprintln!("waterline row {waterline}, mirrored middle {mid}, mirrored top {bottom}");
    assert!(
        mid > waterline && bottom > mid,
        "{waterline} {mid} {bottom}"
    );
    let red = |img: &RgbaImage, x: i32, y: i32| redness(img.pixel(x as u32, y as u32));
    let (a, b) = (red(&off, cx, mid), red(&high, cx, mid));
    eprintln!("mirror at ({cx}, {mid}): redness off {a:.3}, high {b:.3}");
    assert!(b > a + 0.08, "the red hull is mirrored: {a} → {b}");
    // The mirror image's centre of weight (its added redness over the hull's columns, by
    // row) lies at the mirror of the hull's middle, within the waves' spread (they stretch
    // a reflection along the view); nothing is added above the waterline.
    let (mut sum, mut weight) = (0.0f32, 0.0f32);
    for y in 0..H as i32 {
        let added: f32 = (cx - 40..=cx + 40)
            .map(|x| (red(&high, x, y) - red(&off, x, y)).max(0.0))
            .sum();
        if y < waterline - 1 {
            assert!(added < 0.05, "row {y} above the waterline changed: {added}");
        }
        sum += added * y as f32;
        weight += added;
    }
    let centre = sum / weight.max(1e-6);
    eprintln!("mirror image centre row {centre:.1}, hull middle mirrored at {mid}");
    assert!((centre - mid as f32).abs() <= 6.0, "{centre} vs {mid}");
    // Beside the hull the sea still mirrors only the sky.
    let (side, _) = pixel_of(Vec3::new(-80.0, -5.0, -150.0));
    for y in waterline + 2..H as i32 {
        let (p, q) = (
            off.pixel(side as u32, y as u32),
            high.pixel(side as u32, y as u32),
        );
        let d = (0..3).map(|i| p[i].abs_diff(q[i])).max().unwrap();
        assert!(d <= 2, "row {y} beside the hull: {p:?} vs {q:?}");
    }
    // Low: half size, the same mirror image.
    let low = render(&mut r, Reflections::Low);
    assert!(red(&low, cx, mid) > a + 0.08);
    // The secondary view (the event camera's inset) mirrors for its own camera.
    r.set_secondary_view(Some(SecondaryView {
        camera: Camera::look_at(
            Vec3::new(60.0, 3.0, -60.0),
            Vec3::new(0.0, 2.0, -150.0),
            DEFAULT_FOV_Y,
            0.5,
            100_000.0,
        ),
        width: 160,
        height: 90,
        world: None,
        blur: 0.0,
    }))
    .unwrap();
    render(&mut r, Reflections::High);
    let inset = r.last_secondary_stats().unwrap();
    assert!(inset.reflection_draw_calls > 0 && inset.reflection_instances == 1);
    r.set_secondary_view(None).unwrap();
    // Off again: the frame of before, pixel for pixel.
    let again = render(&mut r, Reflections::Off);
    assert!(
        off.pixels == again.pixels,
        "reflections off changed the frame"
    );
    // From under the sea nothing is reflected (the pass does not run).
    r.set_graphics(GraphicsSettings {
        reflections: Reflections::High,
        ..r.graphics()
    });
    let scene = r.upload_scene(&hull_scene()).unwrap();
    let under = Camera::look_at(
        Vec3::new(0.0, -6.0, 0.0),
        Vec3::new(0.0, -6.0, -100.0),
        DEFAULT_FOV_Y,
        0.5,
        100_000.0,
    );
    r.render_image(&scene.frame(under), W, H).unwrap();
    assert_eq!(r.last_frame_stats().reflection_draw_calls, 0);
}
