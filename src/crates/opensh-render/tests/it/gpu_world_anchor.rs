//! The camera does not change the world (`instructions/code-conventions.md`, "Camera state
//! never feeds world state"): the same sea, wake and rain seen from the same world point
//! render the same whatever render origin the frame uses (the game moves the origin with
//! the focused unit and the free camera). Before, the hull's foam breakup and the rain
//! rings were laid out relative to the render origin and slid with it. With
//! `OPENSH_SEACAM_DUMP` set to a folder, the frames are written there (PPM).
//! Skips cleanly without a GPU adapter.

use crate::common::renderer;
use glam::{DVec2, Vec2, Vec3};
use opensh_render::camera::{Camera, DEFAULT_FOV_Y};
use opensh_render::exposure::ExposureSettings;
use opensh_render::sky::sun_direction;
use opensh_render::{
    EffectsFrame, EffectsSettings, Lighting, OceanCascade, OceanFrame, Renderer, RgbaImage,
    SceneDesc, SkyDesc, SurfaceMark, TextureData, Wake, WakeKind, Weather, WeatherPreset,
    WeatherSettings,
};

const WIDTH: u32 = 384;
const HEIGHT: u32 = 216;
/// World (x, z) of the first render origin.
const ORIGIN: DVec2 = DVec2::new(2_500_000.0, -700_000.0);

/// The scene from 30 m above world `ORIGIN`, a hull at speed 120 m ahead, rain, with the
/// render origin `shift` metres from `ORIGIN` (local coordinates moved to match).
fn render(r: &mut Renderer, grids: &opensh_ocean::FieldGrids, shift: DVec2) -> RgbaImage {
    let local = |x: f32, y: f32, z: f32| Vec3::new(x - shift.x as f32, y, z - shift.y as f32);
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
        wind_speed: 6.0,
    }))
    .unwrap();
    let mut rain = Weather::preset(WeatherPreset::Rain);
    rain.origin = ORIGIN + shift;
    rain.time_s = 30.0;
    r.set_weather(Some(&rain));
    let wakes = [Wake {
        position: local(0.0, 0.0, -120.0),
        heading: 0.3,
        speed: 8.0,
        beam: 8.0,
        length: 70.0,
        kind: WakeKind::Hull,
        hull_strip: None,
        bow_spray: None,
        run: 0.0,
        trail: &[],
    }];
    r.set_effects(Some(&EffectsFrame {
        time: 10.0,
        wakes: &wakes,
        ..EffectsFrame::default()
    }));
    r.set_surface_marks(&[SurfaceMark {
        position: local(-14.0, -20.0, -70.0),
        heading: 0.6,
        size: Vec2::splat(4.0),
        keel: 25.0,
        depth: 10.0,
        velocity: Vec3::ZERO,
    }]);
    let camera = Camera::look_at(
        local(0.0, 30.0, 0.0),
        local(0.0, 0.0, -120.0),
        DEFAULT_FOV_Y,
        0.5,
        100_000.0,
    );
    let lighting = Lighting::daylight(sun_direction(160.0, 40.0), SkyDesc::default());
    let up = r
        .upload_scene(&SceneDesc {
            lighting,
            ..Default::default()
        })
        .unwrap();
    let img = r.render_image(&up.frame(camera), WIDTH, HEIGHT).unwrap();
    r.release_scene(up);
    img
}

#[test]
fn gpu_sea_and_wake_do_not_move_with_the_render_origin() {
    let Some(mut r) = renderer() else { return };
    r.set_exposure_settings(ExposureSettings::MANUAL);
    r.set_effects_settings(EffectsSettings::default());
    // (The falling rain is drawn round the camera, in the air; the rings on the sea stay.)
    r.set_weather_settings(WeatherSettings {
        precipitation_density: 0.0,
        ..WeatherSettings::default()
    });
    r.set_surface_mark_picture(Some(&TextureData {
        width: 1,
        height: 1,
        pixels: vec![255, 128, 0, 255],
        ..TextureData::default()
    }));
    let sea = opensh_ocean::SeaState::wind(6.0, DVec2::new(0.8, -0.6));
    let field =
        opensh_ocean::WaveField::new(opensh_ocean::OceanParams::new(sea), 1).expect("field");
    let grids = field.evaluate(60.0, 4);
    let a = render(&mut r, &grids, DVec2::ZERO);
    for shift in [DVec2::new(300.37, -211.81), DVec2::new(-1234.5, 777.25)] {
        let b = render(&mut r, &grids, shift);
        // f32 rounding of the camera-relative coordinates moves an edge by a pixel here
        // and there; a pattern that slides with the origin changes most of the wake.
        let (mut changed, mut sum) = (0u32, 0u64);
        for y in 0..HEIGHT {
            for x in 0..WIDTH {
                let (p, q) = (a.pixel(x, y), b.pixel(x, y));
                let d = (0..3).map(|i| p[i].abs_diff(q[i])).max().unwrap_or(0);
                sum += u64::from(d);
                if d > 8 {
                    changed += 1;
                }
            }
        }
        if let Ok(dir) = std::env::var("OPENSH_SEACAM_DUMP") {
            for (name, img) in [("a", &a), ("b", &b)] {
                let mut out = format!("P6 {WIDTH} {HEIGHT} 255\n").into_bytes();
                for y in 0..HEIGHT {
                    for x in 0..WIDTH {
                        out.extend_from_slice(&img.pixel(x, y)[..3]);
                    }
                }
                std::fs::write(format!("{dir}/{name}_{}.ppm", shift.x as i32), out).unwrap();
            }
        }
        let share = f64::from(changed) / f64::from(WIDTH * HEIGHT);
        let mean = sum as f64 / f64::from(WIDTH * HEIGHT);
        assert!(
            share < 0.002 && mean < 0.5,
            "origin moved by {shift}: {:.3} % of pixels differ by more than 8 levels, mean {mean:.2}",
            100.0 * share
        );
    }
}
