//! Hulls in the water on the GPU (`documentation/rendering/hulls-in-water.md`, "Hulls in the water"): no
//! hulls draw frames byte-identical to frames without the call; a hull under way changes
//! the sea round it and leaves the sea far ahead of its stem untouched. At rest
//! only a measured waterline shades the sides. Skips cleanly without a GPU adapter.

use crate::common::renderer;
use glam::{DVec2, Vec3, Vec4};
use opensh_render::camera::{Camera, DEFAULT_FOV_Y};
use opensh_render::exposure::ExposureSettings;
use opensh_render::sky::sun_direction;
use opensh_render::{
    HullWater, HullWaterFrame, Lighting, OceanCascade, OceanFrame, Renderer, RgbaImage, SceneDesc,
    SkyDesc,
};

const SIZE: u32 = 384;

fn camera() -> Camera {
    Camera::look_at(
        Vec3::new(0.0, 160.0, -10.0),
        Vec3::new(0.0, 0.0, -10.0),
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
    let img = r.render_image(&up.frame(camera()), SIZE, SIZE).unwrap();
    r.release_scene(up);
    img
}

fn pixel_of(x: f32, z: f32) -> Option<(u32, u32)> {
    let clip = camera().view_projection(1.0) * Vec4::new(x, 0.0, z, 1.0);
    let ndc = clip.truncate() / clip.w;
    let px = (ndc.x * 0.5 + 0.5) * SIZE as f32;
    let py = (0.5 - ndc.y * 0.5) * SIZE as f32;
    ((0.0..SIZE as f32).contains(&px) && (0.0..SIZE as f32).contains(&py))
        .then_some((px as u32, py as u32))
}

fn boat() -> HullWater {
    HullWater {
        position: Vec3::ZERO,
        heading: 0.0,
        // About 17 kn: the hull's own waves are a few tenths of a metre (lower at 12 kn).
        speed: 8.5,
        length: 67.0,
        beam: 6.2,
        deck: 1.8,
        rise_rate: 0.0,
        crossing_age: f32::INFINITY,
        tower: 4.0,
        tower_height: 4.5,
        seed: 1,
        wash: 0.0,
        pitch: 0.0,
        roll: 0.0,
        cut: None,
    }
}

fn set_sea(r: &mut Renderer) {
    r.set_exposure_settings(ExposureSettings::MANUAL);
    let sea = opensh_ocean::SeaState::wind(4.0, DVec2::new(0.6, 0.8));
    let field =
        opensh_ocean::WaveField::new(opensh_ocean::OceanParams::new(sea), 5).expect("field");
    let grids = field.evaluate(30.0, 4);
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
        origin: DVec2::new(-800_000.0, 400_000.0),
        sea_level: 0.0,
        wind_speed: 4.0,
    }))
    .unwrap();
}

#[test]
fn gpu_hull_water_paint_film_stays_on_the_boat() {
    use opensh_render::MaterialDesc;
    use opensh_render::primitives::cuboid;

    let Some(mut r) = renderer() else { return };
    set_sea(&mut r);
    r.set_bloom_settings(opensh_render::BloomSettings::OFF);
    let mut scene = SceneDesc {
        lighting: Lighting::daylight(sun_direction(0.0, 40.0), SkyDesc::default()),
        ..Default::default()
    };
    let plate = scene.add_mesh(cuboid(Vec3::new(2.0, 1.0, 8.0)));
    let paint = scene.add_material(MaterialDesc {
        base_color_factor: Vec4::new(0.1, 0.1, 0.1, 1.0),
        ..Default::default()
    });
    scene.add_instance(plate, paint, glam::Mat4::from_translation(Vec3::Y));
    let up = r.upload_scene(&scene).unwrap();
    let eye = Camera::look_at(
        Vec3::new(10.0, 5.0, 0.0),
        Vec3::Y * 2.0,
        DEFAULT_FOV_Y,
        0.1,
        100_000.0,
    );
    let deck = |r: &mut Renderer| {
        r.render_image(&up.frame(eye), 96, 96)
            .unwrap()
            .pixel(48, 48)
    };
    let dry = deck(&mut r);
    let mut h = HullWater {
        crossing_age: 0.0,
        speed: 0.0,
        ..boat()
    };
    r.set_hull_water(Some(&HullWaterFrame { hulls: &[h] }));
    let wet = deck(&mut r);
    assert!(
        (0..3).any(|c| wet[c].abs_diff(dry[c]) > 2),
        "{wet:?} {dry:?}"
    );
    h.position.x += 50.0;
    r.set_hull_water(Some(&HullWaterFrame { hulls: &[h] }));
    assert_eq!(deck(&mut r), dry);
    r.set_hull_water(None);
    assert_eq!(deck(&mut r), dry);
}

#[test]
fn gpu_hull_water_stopped_boat_shades_only_the_cut_edges() {
    use opensh_render::hullwater::{HullCutStations, HullStation, STATIONS};

    let Some(mut r) = renderer() else { return };
    set_sea(&mut r);
    r.set_bloom_settings(opensh_render::BloomSettings::OFF);
    let plain = render(&mut r);
    let mut hull = HullWater {
        speed: 0.0,
        ..boat()
    };
    let station = HullStation {
        half_breadth: 0.5 * hull.beam,
        deck: hull.deck,
        crossing_age: f32::INFINITY,
        ..Default::default()
    };
    hull.cut = Some(HullCutStations {
        wet: [0.0, hull.length],
        entry_draught: 0.0,
        stations: [station; STATIONS],
    });
    r.set_hull_water(Some(&HullWaterFrame { hulls: &[hull] }));
    let shaded = render(&mut r);
    let changed = |x: f32| {
        (-20..=20)
            .filter(|&z| {
                let (i, j) = pixel_of(x, z as f32).expect("on screen");
                let (a, b) = (plain.pixel(i, j), shaded.pixel(i, j));
                (0..3).any(|c| a[c].abs_diff(b[c]) > 2)
            })
            .count()
    };
    for sign in [-1.0, 1.0] {
        assert!(changed(sign * station.half_breadth) > 0);
        assert_eq!(changed(sign * hull.beam), 0);
    }
    assert_eq!(changed(0.0), 0);
}

#[test]
fn gpu_hull_water_deforms_the_sea_round_the_hull_only() {
    let Some(mut r) = renderer() else { return };
    set_sea(&mut r);
    let plain = render(&mut r);
    // No hulls: byte-identical.
    r.set_hull_water(Some(&HullWaterFrame { hulls: &[] }));
    assert_eq!(render(&mut r), plain, "an empty frame changes nothing");
    // A generic wake has no measured sides to shade when stopped.
    let still = HullWater {
        speed: 0.0,
        ..boat()
    };
    r.set_hull_water(Some(&HullWaterFrame { hulls: &[still] }));
    assert_eq!(
        render(&mut r),
        plain,
        "a settled, stopped hull changes nothing"
    );
    // Under way: the sea changes beside the hull; far ahead of the stem it does not.
    r.set_hull_water(Some(&HullWaterFrame { hulls: &[boat()] }));
    let with = render(&mut r);
    let diff = |x: f32, z: f32| {
        let (px, py) = pixel_of(x, z).expect("on screen");
        let (a, b) = (plain.pixel(px, py), with.pixel(px, py));
        (0..3).map(|c| a[c].abs_diff(b[c])).max().unwrap()
    };
    let mut near = 0;
    for k in 0..40 {
        let z = -33.5 + 2.0 * k as f32;
        for x in [-5.0f32, -4.0, 4.0, 5.0] {
            if diff(x, z) > 2 {
                near += 1;
            }
        }
    }
    assert!(
        near > 40,
        "only {near} of 160 points beside the hull changed"
    );
    for k in 0..20 {
        for j in 0..21 {
            let (x, z) = (-20.0 + 2.0 * j as f32, -33.5 - 12.0 - 1.5 * k as f32);
            assert!(
                diff(x, z) <= 2,
                "the sea {:.0} m ahead of the stem changed",
                -33.5 - z
            );
        }
    }
    // Cleared: back to the plain sea.
    r.set_hull_water(None);
    assert_eq!(render(&mut r), plain, "cleared");
}
