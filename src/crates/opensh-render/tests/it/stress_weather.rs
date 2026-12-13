//! Weather cost (`instructions/testing.md`, tier "stress"): `#[ignore]`, run with
//! `cargo test -p opensh-render --release --test stress_weather -- --ignored --nocapture`.
//! Skips without a GPU adapter.

use std::time::Instant;

use glam::{DVec2, Vec3};
use opensh_render::camera::{Camera, DEFAULT_FOV_Y};
use opensh_render::sky::sun_direction;
use opensh_render::{
    Lighting, NightSky, OceanCascade, OceanFrame, RenderError, Renderer, RendererOptions,
    SceneDesc, SkyDesc, Weather, WeatherPreset, WeatherSettings,
};

/// Frame + readback at 1920×1080 over the sea (10 m up, looking at the horizon) without
/// weather and with each preset, plus the night sky, and the storm on the cheap settings;
/// and the CPU cost of preparing the weather uniforms.
#[test]
#[ignore]
fn stress_weather_cost() {
    let mut r = match Renderer::new(RendererOptions::default()) {
        Ok(r) => r,
        Err(RenderError::NoAdapter(why)) => {
            eprintln!("skipping: {why}");
            return;
        }
        Err(e) => panic!("{e}"),
    };
    let sea = opensh_ocean::SeaState::wind(10.0, DVec2::new(0.8, -0.6));
    let field = opensh_ocean::WaveField::new(opensh_ocean::OceanParams::new(sea), 1).unwrap();
    let grids = field.evaluate(60.0, 8);
    let ocean = OceanFrame {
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
        origin: DVec2::new(1.0e6, 2.0e5),
        sea_level: 0.0,
        wind_speed: 10.0,
    };
    r.set_ocean(Some(&ocean)).unwrap();
    let scene = r
        .upload_scene(&SceneDesc {
            lighting: Lighting::daylight(sun_direction(160.0, 30.0), SkyDesc::default()),
            ..Default::default()
        })
        .unwrap();
    let cam = Camera::look_at(
        Vec3::new(0.0, 10.0, 0.0),
        Vec3::new(0.0, 20.0, -100.0),
        DEFAULT_FOV_Y,
        0.5,
        100_000.0,
    );
    let desc = scene.frame(cam);
    let time = |r: &mut Renderer| {
        r.render_image(&desc, 1920, 1080).unwrap();
        let n = 40;
        let t = Instant::now();
        for _ in 0..n {
            r.render_image(&desc, 1920, 1080).unwrap();
        }
        t.elapsed().as_secs_f64() * 1e3 / f64::from(n)
    };
    let night = NightSky::new(sun_direction(200.0, 30.0), 50.0, 120.0);
    let presets = [
        WeatherPreset::Clear,
        WeatherPreset::Partly,
        WeatherPreset::Overcast,
        WeatherPreset::Fog,
        WeatherPreset::Rain,
        WeatherPreset::Storm,
        WeatherPreset::Snow,
    ];
    let mut off = f64::MAX;
    let mut with_night = f64::MAX;
    let mut on = [f64::MAX; 7];
    let mut storm_low = f64::MAX;
    for _ in 0..3 {
        r.set_weather(None);
        r.set_night_sky(None);
        off = off.min(time(&mut r));
        r.set_night_sky(Some(&night));
        with_night = with_night.min(time(&mut r));
        for (i, p) in presets.iter().enumerate() {
            r.set_weather(Some(&Weather::preset(*p)));
            on[i] = on[i].min(time(&mut r));
        }
        r.set_weather_settings(WeatherSettings::LOW);
        r.set_weather(Some(&Weather::preset(WeatherPreset::Storm)));
        storm_low = storm_low.min(time(&mut r));
        r.set_weather_settings(WeatherSettings::default());
    }
    let mut text = format!(
        "1920x1080 sea, frame + readback: no weather {off:.3} ms; night sky {with_night:.3} ms"
    );
    for (p, t) in presets.iter().zip(on) {
        text += &format!("; {p:?} {t:.3} ms");
    }
    text += &format!("; storm on LOW settings {storm_low:.3} ms");
    eprintln!("{text}");
    // CPU: the per-frame preparation (lighting under the deck, uniforms).
    let lighting = Lighting::daylight(sun_direction(160.0, 30.0), SkyDesc::default());
    let storm = Weather::preset(WeatherPreset::Storm);
    let n = 2000;
    let t = Instant::now();
    for _ in 0..n {
        std::hint::black_box(opensh_render::weather::weather_lighting(
            &lighting,
            Some(&storm),
            Some(&night),
        ));
    }
    eprintln!(
        "weather_lighting (storm + night) {:.4} ms per call",
        t.elapsed().as_secs_f64() * 1e3 / f64::from(n)
    );
}
