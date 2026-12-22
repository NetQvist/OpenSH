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
    // The storm with a lightning flash (a bolt and both glows, 512² textures) and drops on
    // the lens (`documentation/rendering/storm.md`).
    {
        use glam::Vec2;
        use opensh_render::scene::{ColorSpace, TextureData};
        use opensh_render::{FlashFacing, FlashSprite, LensDroplets, LightningFrame};
        let tex = |v: u8| TextureData {
            label: "flash".into(),
            width: 512,
            height: 512,
            pixels: vec![v; 512 * 512 * 4],
            color_space: ColorSpace::Srgb,
        };
        r.set_lightning_textures(&[tex(200), tex(120)]);
        r.set_droplet_texture(&TextureData {
            label: "drops".into(),
            width: 32,
            height: 32,
            pixels: (0..32 * 32)
                .flat_map(|i| [(i * 7 % 256) as u8, (i * 13 % 256) as u8, 130, 255])
                .collect(),
            color_space: ColorSpace::Linear,
        });
        let sprite = |texture, position: Vec3, half: f32, facing| FlashSprite {
            texture,
            position,
            half_size: Vec2::new(half, half * 2.0),
            pivot: Vec2::new(0.5, 0.84),
            facing,
            radiance: Vec3::splat(5.0),
            alpha_blended: facing != FlashFacing::Upright,
        };
        let sprites = [
            sprite(
                0,
                Vec3::new(0.0, 200.0, -1500.0),
                75.0,
                FlashFacing::Upright,
            ),
            sprite(
                1,
                Vec3::new(0.0, 450.0, -1500.0),
                600.0,
                FlashFacing::CloudBase,
            ),
            sprite(1, Vec3::new(0.0, 0.5, -1500.0), 250.0, FlashFacing::Flat),
        ];
        r.set_weather(Some(&Weather::preset(WeatherPreset::Storm)));
        r.set_lightning(Some(&LightningFrame {
            sprites: &sprites,
            light: Vec3::splat(0.1),
        }));
        r.set_lens_droplets(Some(&LensDroplets {
            wetness: 1.0,
            time_s: 3.0,
            diffraction: 0.03,
            water_speed: 3.0,
            blur_mip: 4.0,
        }));
        let mut extras = f64::MAX;
        for _ in 0..3 {
            extras = extras.min(time(&mut r));
        }
        eprintln!("storm with a lightning flash and lens drops {extras:.3} ms");
        r.set_lightning(None);
        r.set_lens_droplets(None);
    }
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

/// The data's clear-weather cloud layer and the sea's reflection picture
/// (`documentation/rendering/weather.md`, "Clouds from the data"; `sky.md`, "Sky from the
/// data"): frame + readback at 1920×1080 over the sea in clear weather without and with a
/// 1024² layer, and with the data's sky picture without and with a reflection picture.
#[test]
#[ignore]
fn stress_weather_data_layers_cost() {
    use opensh_render::scene::{ColorSpace, TextureData};
    use opensh_render::{SkyImages, SkyLook};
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
    let layer = TextureData {
        label: "thin".into(),
        width: 1024,
        height: 1024,
        pixels: (0..1024 * 1024)
            .flat_map(|i: u32| [255, 255, 255, (i.wrapping_mul(2_654_435_761) >> 26) as u8])
            .collect(),
        color_space: ColorSpace::Srgb,
    };
    let picture = |v: u8| TextureData {
        label: "sky".into(),
        width: 512,
        height: 256,
        pixels: vec![v; 512 * 256 * 4],
        color_space: ColorSpace::Srgb,
    };
    let images = |reflection: bool| SkyImages {
        picture: picture(180),
        columns: 4,
        rows: 2,
        rings: vec![(-10.0, 0.49), (0.0, 0.467), (90.0, 0.0)],
        azimuth_sign: -1.0,
        band: vec![(0.0, 1.0), (2.0, 0.0)],
        sun: None,
        halo: None,
        moon: None,
        moon_half_angle: 0.0,
        reflection: reflection.then(|| picture(90)),
        cloud_rings: Vec::new(),
        cloud_axes: [1.0, 0.0, 0.0, 1.0],
        cloud_depth: Vec::new(),
    };
    r.set_weather(Some(&Weather::preset(WeatherPreset::Clear)));
    let mut t = [f64::MAX; 4];
    for _ in 0..3 {
        r.set_sky_images(None).unwrap();
        r.set_sky_look(None);
        r.set_cloud_layers(&[None, None, None]).unwrap();
        t[0] = t[0].min(time(&mut r));
        r.set_cloud_layers(&[Some(&layer), None, None]).unwrap();
        t[1] = t[1].min(time(&mut r));
        r.set_cloud_layers(&[None, None, None]).unwrap();
        r.set_sky_look(Some(SkyLook {
            tiles: (4, 4, 0.0),
            sun_half_angle: 0.02,
            sun_color: Vec3::ONE,
            halo_color: Vec3::ZERO,
            halo: 0.0,
            band_color: Vec3::splat(0.7),
            weather_type: 0.0,
            clouds_color: Vec3::ONE,
            clouds_reflection: 0.0,
            sun_reflect: Vec3::ONE,
            cloud_fog: None,
        }));
        r.set_sky_images(Some(&images(false))).unwrap();
        t[2] = t[2].min(time(&mut r));
        r.set_sky_images(Some(&images(true))).unwrap();
        t[3] = t[3].min(time(&mut r));
    }
    eprintln!(
        "1920x1080 sea, clear, frame + readback: {:.3} ms; with the clear-weather layer {:.3} ms; \
         data sky {:.3} ms; with its reflection picture {:.3} ms",
        t[0], t[1], t[2], t[3]
    );
}

/// The volumetric clouds and the data's cloud banks (`documentation/rendering/clouds.md`,
/// "Cost"): frame + readback at 1920×1080 over the sea, the camera turning 0.2° a frame (so
/// every frame marches; a still keeps its picture), flat deck against volumetric for the
/// partly cloudy, overcast and storm presets, and the partly cloudy sky with 2 700
/// synthetic bank puffs (GWX's count) over each.
#[test]
#[ignore]
fn stress_weather_volumetric_clouds_cost() {
    use opensh_render::scene::{ColorSpace, TextureData};
    use opensh_render::{CloudQuality, DataBitmap, SkyBank, SkyBanks};
    let mut r = match Renderer::new(RendererOptions::default()) {
        Ok(r) => r,
        Err(RenderError::NoAdapter(why)) => {
            eprintln!("skipping: {why}");
            return;
        }
        Err(e) => panic!("{e}"),
    };
    let scene = r
        .upload_scene(&SceneDesc {
            lighting: Lighting::daylight(sun_direction(160.0, 30.0), SkyDesc::default()),
            ..Default::default()
        })
        .unwrap();
    let mut yaw = 0.0f32;
    let mut time = |r: &mut Renderer| {
        let n = 40;
        let mut t0 = Instant::now();
        for i in 0..n + 2 {
            if i == 2 {
                t0 = Instant::now();
            }
            yaw += 0.2f32.to_radians();
            let cam = Camera::look_at(
                Vec3::new(0.0, 10.0, 0.0),
                Vec3::new(100.0 * yaw.sin(), 25.0, -100.0 * yaw.cos()),
                DEFAULT_FOV_Y,
                0.5,
                100_000.0,
            );
            r.render_image(&scene.frame(cam), 1920, 1080).unwrap();
        }
        t0.elapsed().as_secs_f64() * 1e3 / f64::from(n)
    };
    let puff = |life: f32, max: u32, size: f32| DataBitmap {
        max,
        life,
        rate: 10.0,
        size,
        size_curve: vec![[0.0, 7.0], [0.2, 15.0]],
        opacity: 0.045,
        opacity_curve: vec![[0.0, 0.0], [0.05, 0.7], [0.4, 1.0], [0.6, 0.0]],
        colours: vec![(0.0, Vec3::ONE)],
        direction: Vec3::Y,
        speed: 0.6,
        wind: 1.0,
        ..Default::default()
    };
    let banks = SkyBanks {
        banks: (0..18)
            .map(|i| {
                let a = i as f32 * std::f32::consts::TAU / 16.0;
                let (life, max, size) = match i {
                    0..8 => (600.0, 10, 60.0),
                    8..16 => (600.0, 70, 15.0),
                    16 => (70.0, 140, 75.0),
                    _ => (1200.0, 95, 25.0),
                };
                SkyBank {
                    position: Vec3::new(1200.0 * a.cos(), 55.0, 1200.0 * a.sin()),
                    radius: 330.0,
                    cone: 0.0,
                    drift: Vec3::new(0.0, 0.1, -1.0),
                    wake_tint: true,
                    sphere_radius: 3000.0,
                    reflected: true,
                    aurora: None,
                    layers: (0..3).map(|_| (0, puff(life, max, size))).collect(),
                }
            })
            .collect(),
        textures: vec![TextureData {
            label: "puff".into(),
            width: 256,
            height: 256,
            pixels: (0..256 * 256)
                .flat_map(|i| {
                    let (x, y) = (
                        (i % 256) as f32 / 128.0 - 1.0,
                        (i / 256) as f32 / 128.0 - 1.0,
                    );
                    let a = (1.0 - (x * x + y * y)).clamp(0.0, 1.0);
                    [240, 240, 240, (a * a * 255.0) as u8]
                })
                .collect(),
            color_space: ColorSpace::Srgb,
        }],
    };
    let presets = [
        WeatherPreset::Partly,
        WeatherPreset::Overcast,
        WeatherPreset::Storm,
    ];
    let mut flat = [f64::MAX; 3];
    let mut vol = [f64::MAX; 3];
    let mut banked = [f64::MAX; 2];
    for _ in 0..3 {
        for (i, p) in presets.iter().enumerate() {
            r.set_weather(Some(&Weather::preset(*p)));
            for (q, out) in [
                (CloudQuality::Flat, &mut flat[i]),
                (CloudQuality::Volumetric, &mut vol[i]),
            ] {
                r.set_weather_settings(WeatherSettings {
                    clouds: q,
                    ..WeatherSettings::default()
                });
                *out = out.min(time(&mut r));
            }
        }
        r.set_weather(Some(&Weather::preset(WeatherPreset::Partly)));
        r.set_sky_banks(Some(&banks));
        for (j, q) in [CloudQuality::Flat, CloudQuality::Volumetric]
            .iter()
            .enumerate()
        {
            r.set_weather_settings(WeatherSettings {
                clouds: *q,
                ..WeatherSettings::default()
            });
            banked[j] = banked[j].min(time(&mut r));
        }
        r.set_sky_banks(None);
    }
    let mut text = String::from("1920x1080 sea, turning, frame + readback:");
    for (i, p) in presets.iter().enumerate() {
        text += &format!(" {p:?} flat {:.3} / volumetric {:.3} ms;", flat[i], vol[i]);
    }
    text += &format!(
        " partly with banks: flat {:.3} / volumetric {:.3} ms",
        banked[0], banked[1]
    );
    eprintln!("{text}");
}
