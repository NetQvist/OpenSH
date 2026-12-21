//! The camera does not change the world (`instructions/code-conventions.md`, "Camera state
//! never feeds world state"): the same sea, wake and rain seen from the same world point
//! render the same whatever render origin the frame uses (the game moves the origin with
//! the focused unit and the free camera). Before, the hull's foam breakup and the rain
//! rings were laid out relative to the render origin and slid with it. With
//! `OPENSH_SEACAM_DUMP` set to a folder, the frames are written there (PPM).
//! Skips cleanly without a GPU adapter.

use crate::common::renderer;
use glam::{DVec2, DVec3, Vec3};
use opensh_render::camera::{Camera, DEFAULT_FOV_Y};
use opensh_render::exposure::ExposureSettings;
use opensh_render::sky::sun_direction;
use opensh_render::{
    EffectsFrame, EffectsSettings, Lighting, OceanCascade, OceanFrame, PointEffect,
    PointEffectKind, Renderer, RgbaImage, SceneDesc, SkyDesc, SmokeEmitter, SmokeKind, Wake,
    WakeKind, Weather, WeatherPreset, WeatherSettings,
};

const WIDTH: u32 = 384;
const HEIGHT: u32 = 216;
/// World (x, z) of the first render origin.
const ORIGIN: DVec2 = DVec2::new(2_500_000.0, -700_000.0);

/// The scene from 30 m above world `ORIGIN`, a hull at speed 120 m ahead, a fire, a water column
/// and an explosion by it, with the
/// render origin `shift` metres from `ORIGIN` (local coordinates moved to match), in the
/// weather `weather`, the view turned `yaw` radians to the right.
fn render(
    r: &mut Renderer,
    grids: &opensh_ocean::FieldGrids,
    shift: DVec3,
    weather: &Weather,
    yaw: f32,
) -> RgbaImage {
    let local = |x: f32, y: f32, z: f32| {
        Vec3::new(x - shift.x as f32, y - shift.y as f32, z - shift.z as f32)
    };
    let origin = ORIGIN + DVec2::new(shift.x, shift.z);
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
        origin,
        sea_level: -shift.y as f32,
        wind_speed: 6.0,
    }))
    .unwrap();
    r.set_view_origin(DVec3::new(origin.x, shift.y, origin.y));
    let mut rain = *weather;
    rain.origin = origin;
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
    let point = |kind, x: f32, age| PointEffect {
        kind,
        position: local(x, 0.0, -140.0),
        age,
        strength: 0.3,
        seed: 7,
    };
    let points = [
        point(PointEffectKind::WaterColumn, 35.0, 1.5),
        point(PointEffectKind::Explosion, -45.0, 2.5),
    ];
    let smoke = [SmokeEmitter {
        position: local(-10.0, 8.0, -130.0),
        velocity: Vec3::ZERO,
        size: 6.0,
        density: 0.8,
        kind: SmokeKind::Fire,
        seed: 3,
        out_for: 0.0,
    }];
    r.set_effects(Some(&EffectsFrame {
        time: 10.0,
        wind: Vec3::new(4.0, 0.0, -3.0),
        wakes: &wakes,
        points: &points,
        smoke: &smoke,
    }));
    let camera = Camera::look_at(
        local(0.0, 30.0, 0.0),
        local(120.0 * yaw.sin(), 0.0, -120.0 * yaw.cos()),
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
    // With the falling rain, the splashes and the fog's banks: each stands in the world.
    r.set_weather_settings(WeatherSettings::default());
    let sea = opensh_ocean::SeaState::wind(6.0, DVec2::new(0.8, -0.6));
    let field =
        opensh_ocean::WaveField::new(opensh_ocean::OceanParams::new(sea), 1).expect("field");
    let grids = field.evaluate(60.0, 4);
    // (Every effect of the weather: rain, a storm's shafts, spray and distant rain, fog's
    // banks, snow, clouds and their shadows.)
    let mut snow = Weather::preset(WeatherPreset::Rain);
    snow.precipitation = opensh_render::PrecipitationKind::Snow;
    let rain = Weather::preset(WeatherPreset::Rain);
    let (one, two) = (
        // (The game's origin heaves with the unit in view and is the eye itself in the free camera.)
        DVec3::new(300.37, 3.25, -211.81),
        DVec3::new(-1234.5, 400.0, 777.25),
    );
    for (weather, shift) in [
        (rain, one),
        (rain, two),
        (Weather::preset(WeatherPreset::Fog), two),
        (Weather::preset(WeatherPreset::Partly), two),
        (Weather::preset(WeatherPreset::Storm), one),
        (Weather::preset(WeatherPreset::Fog), one),
        (Weather::preset(WeatherPreset::Partly), one),
        (snow, one),
    ] {
        let a = render(&mut r, &grids, DVec3::ZERO, &weather, 0.0);
        let b = render(&mut r, &grids, shift, &weather, 0.0);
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
            "{:?} {:?}, origin moved by {shift}: {:.3} % of pixels differ by more than 8 levels, mean {mean:.2}",
            weather.precipitation,
            weather.cloud_kind,
            100.0 * share
        );
    }
}

/// The luma of `img` less its 9 × 9 mean, over a 3 × 3 mean: the small patterns.
fn detail(img: &RgbaImage) -> Vec<f32> {
    let (w, h) = (WIDTH as i32, HEIGHT as i32);
    let luma: Vec<f32> = (0..h)
        .flat_map(|y| (0..w).map(move |x| (x, y)))
        .map(|(x, y)| crate::common::luma(img.pixel(x as u32, y as u32)))
        .collect();
    let mean = |x: i32, y: i32, r: i32| {
        let (mut sum, mut n) = (0.0, 0.0);
        for yy in (y - r).max(0)..=(y + r).min(h - 1) {
            for xx in (x - r).max(0)..=(x + r).min(w - 1) {
                sum += luma[(yy * w + xx) as usize];
                n += 1.0;
            }
        }
        sum / n
    };
    (0..h)
        .flat_map(|y| (0..w).map(move |x| (x, y)))
        .map(|(x, y)| mean(x, y, 1) - mean(x, y, 4))
        .collect()
}

/// How alike `a` and `b` are where `to` maps a pixel of `a` into `b` (−1 … 1).
fn likeness(a: &[f32], b: &[f32], to: impl Fn(f32, f32) -> (f32, f32)) -> f64 {
    let (w, h) = (WIDTH as i32, HEIGHT as i32);
    let (mut ab, mut aa, mut bb) = (0.0f64, 0.0f64, 0.0f64);
    for y in 0..h {
        for x in 0..w {
            let (u, v) = to(x as f32, y as f32);
            if u < 0.0 || v < 0.0 || u >= (w - 1) as f32 || v >= (h - 1) as f32 {
                continue;
            }
            let (i, j) = (u as i32, v as i32);
            let (fu, fv) = (u - i as f32, v - j as f32);
            let at = |i: i32, j: i32| b[(j * w + i) as usize];
            let q = (at(i, j) * (1.0 - fu) + at(i + 1, j) * fu) * (1.0 - fv)
                + (at(i, j + 1) * (1.0 - fu) + at(i + 1, j + 1) * fu) * fv;
            let p = f64::from(a[(y * w + x) as usize]);
            ab += p * f64::from(q);
            aa += p * p;
            bb += f64::from(q) * f64::from(q);
        }
    }
    ab / (aa * bb).sqrt().max(1e-9)
}

/// Turning the view leaves every drop, flake and splash where it is. A pure turn moves each
/// pixel in a way that does not depend on its distance, so the picture before, moved that
/// way, must be the picture after; a pattern laid out on the screen or round the view
/// direction stays at its pixels instead.
#[test]
fn gpu_rain_and_snow_stay_put_when_the_view_turns() {
    let Some(mut r) = renderer() else { return };
    r.set_exposure_settings(ExposureSettings::MANUAL);
    let sea = opensh_ocean::SeaState::wind(3.0, DVec2::new(0.8, -0.6));
    let field =
        opensh_ocean::WaveField::new(opensh_ocean::OceanParams::new(sea), 1).expect("field");
    let grids = field.evaluate(60.0, 4);
    let yaw = 0.07f32;
    // The two views' bases, and a pixel of the first seen in the second.
    let base = |yaw: f32| {
        let f = Vec3::new(120.0 * yaw.sin(), -30.0, -120.0 * yaw.cos()).normalize();
        let right = f.cross(Vec3::Y).normalize();
        (right, right.cross(f), f)
    };
    let (a0, b0) = (base(0.0), base(yaw));
    let half = (DEFAULT_FOV_Y * 0.5).tan() / (HEIGHT as f32 * 0.5);
    let (cx, cy) = (WIDTH as f32 * 0.5 - 0.5, HEIGHT as f32 * 0.5 - 0.5);
    let turned = |x: f32, y: f32| {
        let d = a0.2 + a0.0 * ((x - cx) * half) - a0.1 * ((y - cy) * half);
        let z = d.dot(b0.2);
        (cx + d.dot(b0.0) / z / half, cy - d.dot(b0.1) / z / half)
    };
    let mut snow = Weather::preset(WeatherPreset::Rain);
    snow.precipitation = opensh_render::PrecipitationKind::Snow;
    for (name, weather) in [
        ("rain", Weather::preset(WeatherPreset::Rain)),
        ("storm", Weather::preset(WeatherPreset::Storm)),
        ("snow", snow),
    ] {
        // What falls alone: the picture less the same one without it.
        let mut falling = |yaw: f32| {
            let mut of = |density: f32| {
                r.set_weather_settings(WeatherSettings {
                    precipitation_density: density,
                    ..WeatherSettings::default()
                });
                detail(&render(&mut r, &grids, DVec3::ZERO, &weather, yaw))
            };
            let (wet, dry) = (of(1.0), of(0.0));
            wet.iter().zip(&dry).map(|(w, d)| w - d).collect::<Vec<_>>()
        };
        let (a, b) = (falling(0.0), falling(yaw));
        let moved = likeness(&a, &b, turned);
        let stuck = likeness(&a, &b, |x, y| (x, y));
        assert!(
            // (One-pixel flakes blur as the picture is resampled: snow reaches about 0.57.)
            moved > 0.5 && stuck < 0.3,
            "{name}: like the turned picture {moved:.2}, like the same pixels {stuck:.2}"
        );
    }
}
