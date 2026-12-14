//! The sea by position (`documentation/rendering/ocean.md`, "Sea by position"): the drawn
//! field scaled in height by the weather fronts' lattice. A uniform lattice draws the
//! field as it is; a rougher lattice changes the picture; and the scale is anchored to the
//! world: the same world point seen through two render origins renders the same.
//! Skips cleanly without a GPU adapter.

use std::sync::Arc;

use glam::{DVec2, Vec3};
use opensh_core::sea_scale::SeaScale;
use opensh_render::camera::{Camera, DEFAULT_FOV_Y};
use opensh_render::sky::sun_direction;
use opensh_render::{
    Lighting, OceanCascade, OceanFrame, RenderError, Renderer, RendererOptions, RgbaImage,
    SceneDesc, SkyDesc,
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

const ORIGIN: DVec2 = DVec2::new(2_500_000.0, -700_000.0);

/// The sea from 15 m above world `ORIGIN` looking down-sea, the render origin `shift`
/// metres from `ORIGIN`.
fn render(r: &mut Renderer, grids: &opensh_ocean::FieldGrids, shift: DVec2) -> RgbaImage {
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
        origin: ORIGIN + shift,
        sea_level: 0.0,
        wind_speed: 9.0,
    }))
    .unwrap();
    let scene = r
        .upload_scene(&SceneDesc {
            lighting: Lighting::daylight(sun_direction(160.0, 35.0), SkyDesc::default()),
            ..Default::default()
        })
        .unwrap();
    let eye = Vec3::new(-shift.x as f32, 15.0, -shift.y as f32);
    let cam = Camera::look_at(
        eye,
        eye + Vec3::new(30.0, -12.0, -100.0),
        DEFAULT_FOV_Y,
        0.5,
        100_000.0,
    );
    r.render_image(&scene.frame(cam), 320, 180).unwrap()
}

/// Largest channel difference and mean difference (sRGB levels).
fn compare(a: &RgbaImage, b: &RgbaImage) -> (u8, f64) {
    let (mut max, mut sum) = (0u8, 0u64);
    for y in 0..a.height {
        for x in 0..a.width {
            let (p, q) = (a.pixel(x, y), b.pixel(x, y));
            for i in 0..3 {
                let d = p[i].abs_diff(q[i]);
                max = max.max(d);
                sum += u64::from(d);
            }
        }
    }
    (max, sum as f64 / f64::from(3 * a.width * a.height))
}

#[test]
fn gpu_ocean_scale_is_drawn_and_anchored_to_the_world() {
    let Some(mut r) = renderer() else { return };
    let sea = opensh_ocean::SeaState::wind(9.0, DVec2::new(0.8, -0.6));
    let field =
        opensh_ocean::WaveField::new(opensh_ocean::OceanParams::new(sea), 3).expect("field");
    let grids = field.evaluate(40.0, 4);
    let plain = render(&mut r, &grids, DVec2::ZERO);
    // A uniform lattice is the field as it is, byte for byte.
    r.set_sea_scale(Arc::new(SeaScale::around(ORIGIN, |_| 1.0)));
    assert_eq!(plain, render(&mut r, &grids, DVec2::ZERO));
    // Rougher here and more so to the east: a different picture.
    let ramp = |p: DVec2| (1.6 + (p.x - ORIGIN.x) / 5_000.0).clamp(0.2, 3.0);
    r.set_sea_scale(Arc::new(SeaScale::around(ORIGIN, ramp)));
    let scaled = render(&mut r, &grids, DVec2::ZERO);
    let (max, mean) = compare(&plain, &scaled);
    assert!(
        max > 10 && mean > 0.2,
        "scaled sea looks the same: {max} {mean}"
    );
    // The same world point through another render origin: the same picture.
    let moved = render(&mut r, &grids, DVec2::new(1_234.5, -2_345.25));
    let (max, mean) = compare(&scaled, &moved);
    eprintln!("moved origin: max {max}, mean {mean:.4}");
    assert!(
        max <= 3 && mean < 0.05,
        "the scale slid with the origin: {max} {mean}"
    );
}
