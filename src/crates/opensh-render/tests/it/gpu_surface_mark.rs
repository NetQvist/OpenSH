//! The mark on the sea over a dived boat (`documentation/rendering/effects/surface-mark.md`):
//! its picture's colours by day and by night, its top towards the bow, shown with the
//! particles switched off too, and nothing without a picture or with a clear one; it stays
//! where it is whatever render origin the frame uses. With
//! `OPENSH_SEACAM_DUMP` set to a folder, the frames are written there (PPM).
//! Skips cleanly without a GPU adapter.

use crate::common::renderer;
use glam::{DVec2, DVec3, Vec2, Vec3};
use opensh_render::camera::{Camera, DEFAULT_FOV_Y};
use opensh_render::sky::sun_direction;
use opensh_render::{
    EffectsFrame, EffectsSettings, Lighting, NightSky, OceanCascade, OceanFrame, Renderer,
    RgbaImage, SceneDesc, SkyDesc, SurfaceMark, TextureData,
};

const WIDTH: u32 = 320;
const HEIGHT: u32 = 180;

/// The sea from 12 m up with a boat's mark 35 m ahead (heading away from the eye), the
/// render origin `shift` metres from the world's (local coordinates moved to match).
fn shot(r: &mut Renderer, grids: &opensh_ocean::FieldGrids, sun: f32, shift: DVec3) -> RgbaImage {
    let local = |x: f32, y: f32, z: f32| Vec3::new(x, y, z) - shift.as_vec3();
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
        origin: DVec2::new(shift.x, shift.z),
        sea_level: -shift.y as f32,
        wind_speed: 5.0,
    }))
    .unwrap();
    r.set_effects(Some(&EffectsFrame::default()));
    r.set_surface_marks(&[SurfaceMark {
        position: local(0.0, -20.0, -35.0),
        heading: 0.0,
        size: Vec2::splat(4.0),
        keel: 25.0,
        depth: 10.0,
        velocity: Vec3::ZERO,
    }]);
    let camera = Camera::look_at(
        local(0.0, 12.0, 0.0),
        local(0.0, 0.0, -35.0),
        0.4 * DEFAULT_FOV_Y,
        0.5,
        100_000.0,
    );
    let up = r
        .upload_scene(&SceneDesc {
            lighting: Lighting::daylight(sun_direction(200.0, sun), SkyDesc::default()),
            ..Default::default()
        })
        .unwrap();
    // The automatic exposure settles over a few frames.
    r.reset_exposure();
    let mut img = r.render_image(&up.frame(camera), WIDTH, HEIGHT).unwrap();
    for _ in 0..4 {
        img = r.render_image(&up.frame(camera), WIDTH, HEIGHT).unwrap();
    }
    r.release_scene(up);
    img
}

/// A picture whose top half is orange and whose bottom half is blue.
fn two_halves(alpha: u8) -> TextureData {
    TextureData {
        width: 2,
        height: 2,
        pixels: [[255, 128, 0, alpha]; 2]
            .into_iter()
            .chain([[0, 64, 255, alpha]; 2])
            .flatten()
            .collect(),
        ..TextureData::default()
    }
}

/// The pixels where `a` is markedly redder (`red`) or bluer than `b`: how many and their
/// mean row.
fn tinted(a: &RgbaImage, b: &RgbaImage, red: bool) -> (u32, f32) {
    let warmth = |p: [u8; 4]| i32::from(p[0]) - i32::from(p[2]);
    let (mut n, mut rows) = (0u32, 0u32);
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let d = warmth(a.pixel(x, y)) - warmth(b.pixel(x, y));
            if (red && d > 40) || (!red && d < -40) {
                n += 1;
                rows += y;
            }
        }
    }
    (n, rows as f32 / n.max(1) as f32)
}

/// A light sea.
fn grids() -> opensh_ocean::FieldGrids {
    let sea = opensh_ocean::SeaState::wind(5.0, DVec2::new(0.8, -0.6));
    opensh_ocean::WaveField::new(opensh_ocean::OceanParams::new(sea), 1)
        .expect("field")
        .evaluate(60.0, 4)
}

fn dump(name: &str, img: &RgbaImage) {
    if let Ok(dir) = std::env::var("OPENSH_SEACAM_DUMP") {
        let mut out = format!("P6 {WIDTH} {HEIGHT} 255\n").into_bytes();
        for y in 0..HEIGHT {
            for x in 0..WIDTH {
                out.extend_from_slice(&img.pixel(x, y)[..3]);
            }
        }
        std::fs::write(format!("{dir}/mark_{name}.ppm"), out).unwrap();
    }
}

#[test]
fn gpu_the_mark_shows_its_picture_over_the_boat() {
    let Some(mut r) = renderer() else { return };
    let grids = grids();
    // No moon: the darkest night there is.
    r.set_night_sky(Some(&NightSky::new(Vec3::NEG_Y, 50.0, 30.0)));
    for (name, sun) in [("day", 40.0), ("dusk", -4.0), ("night", -20.0)] {
        r.set_surface_mark_picture(None);
        let bare = shot(&mut r, &grids, sun, DVec3::ZERO);
        r.set_surface_mark_picture(Some(&two_halves(0)));
        let clear = shot(&mut r, &grids, sun, DVec3::ZERO);
        assert_eq!(clear, bare, "{name}: a clear picture");
        r.set_surface_mark_picture(Some(&two_halves(255)));
        for (particles, fx) in [
            ("on", EffectsSettings::default()),
            ("off", EffectsSettings::OFF),
        ] {
            r.set_effects_settings(fx);
            let img = shot(&mut r, &grids, sun, DVec3::ZERO);
            dump(&format!("{name}_{particles}"), &img);
            let (red, red_row) = tinted(&img, &bare, true);
            let (blue, blue_row) = tinted(&img, &bare, false);
            println!("{name}, particles {particles}: {red} px at {red_row}, {blue} at {blue_row}");
            assert!(
                red > 100,
                "{name}, particles {particles}: {red} orange pixels"
            );
            assert!(
                blue > 50,
                "{name}, particles {particles}: {blue} blue pixels"
            );
            // The picture's top towards the bow, here the farther (upper) side.
            assert!(red_row + 4.0 < blue_row, "{name}: {red_row} {blue_row}");
        }
        r.set_effects_settings(EffectsSettings::default());
    }
}

#[test]
fn gpu_the_mark_does_not_move_with_the_render_origin() {
    let Some(mut r) = renderer() else { return };
    let grids = grids();
    let mut seen = |shift| {
        r.set_surface_mark_picture(None);
        let bare = shot(&mut r, &grids, 40.0, shift);
        r.set_surface_mark_picture(Some(&two_halves(255)));
        let img = shot(&mut r, &grids, 40.0, shift);
        (tinted(&img, &bare, true), tinted(&img, &bare, false))
    };
    let ((red, red_row), (blue, blue_row)) = seen(DVec3::ZERO);
    assert!(red > 100 && blue > 50, "{red} {blue}");
    // The game's origin heaves with the unit in view and is the eye itself in the free camera.
    for shift in [
        DVec3::new(300.37, 3.25, -211.81),
        DVec3::new(-1234.5, 400.0, 777.25),
    ] {
        let ((r2, r2_row), (b2, b2_row)) = seen(shift);
        println!(
            "{shift}: {red}/{r2} px at {red_row}/{r2_row}, {blue}/{b2} at {blue_row}/{b2_row}"
        );
        let near = |a: u32, b: u32| a.abs_diff(b) * 20 <= a;
        assert!(
            near(red, r2) && near(blue, b2),
            "{shift}: {red}/{r2}, {blue}/{b2}"
        );
        assert!(
            (red_row - r2_row).abs() < 0.5 && (blue_row - b2_row).abs() < 0.5,
            "{shift}: {red_row}/{r2_row}, {blue_row}/{b2_row}"
        );
    }
}
