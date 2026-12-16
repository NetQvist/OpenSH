//! Headless weather and night checks (`instructions/testing.md`, tier "gpu"): fog hides a
//! far object, overcast darkens and greys the sky, rain draws its particles, the night is
//! dark with stars and a bright moon disc. Skip without a GPU adapter.

use glam::{Mat4, Vec3, Vec4};
use opensh_render::camera::{Camera, DEFAULT_FOV_Y};
use opensh_render::exposure::ExposureSettings;
use opensh_render::primitives::cuboid;
use opensh_render::sky::sun_direction;
use opensh_render::{
    FrameDesc, Lighting, MaterialDesc, NightSky, RenderError, Renderer, RendererOptions, RgbaImage,
    SceneDesc, SkyDesc, Weather, WeatherPreset,
};

fn renderer() -> Option<Renderer> {
    match Renderer::new(RendererOptions::default()) {
        Ok(mut r) => {
            r.set_exposure_settings(ExposureSettings::MANUAL);
            Some(r)
        }
        Err(RenderError::NoAdapter(why)) => {
            eprintln!("skipping GPU test: {why}");
            None
        }
        Err(e) => panic!("renderer setup failed: {e}"),
    }
}

/// A dark 40 m block 3 km in front of a camera 5 m above y = 0, under the sky.
fn scene(sun_elevation: f32) -> SceneDesc {
    let mut s = SceneDesc {
        lighting: Lighting::daylight(sun_direction(160.0, sun_elevation), SkyDesc::default()),
        ..Default::default()
    };
    let mesh = s.add_mesh(cuboid(Vec3::splat(20.0)));
    let mat = s.add_material(MaterialDesc {
        base_color_factor: Vec4::new(0.05, 0.05, 0.05, 1.0),
        ..Default::default()
    });
    s.add_instance(
        mesh,
        mat,
        Mat4::from_translation(Vec3::new(0.0, 20.0, -3000.0)),
    );
    s
}

fn camera() -> Camera {
    Camera::look_at(
        Vec3::new(0.0, 5.0, 0.0),
        Vec3::new(0.0, 25.0, -3000.0),
        DEFAULT_FOV_Y,
        0.5,
        10_000.0,
    )
}

fn render(r: &mut Renderer, s: &SceneDesc, exposure: f32) -> RgbaImage {
    let up = r.upload_scene(s).unwrap();
    let mut frame: FrameDesc<'_> = up.frame(camera());
    frame.lighting.exposure = exposure;
    let img = r.render_image(&frame, 320, 180).unwrap();
    r.release_scene(up);
    img
}

fn luma(p: [u8; 4]) -> f32 {
    0.2126 * f32::from(p[0]) + 0.7152 * f32::from(p[1]) + 0.0722 * f32::from(p[2])
}

#[test]
fn gpu_weather_fog_hides_the_far_block() {
    let Some(mut r) = renderer() else { return };
    let s = scene(40.0);
    let clear = render(&mut r, &s, 4.0);
    r.set_weather(Some(&Weather::preset(WeatherPreset::Fog)));
    let fog = render(&mut r, &s, 4.0);
    let (block, sky) = ((160, 90), (160, 20));
    // Clear: the block stands dark against the sky; in heavy fog (2.1 km to 2 % contrast,
    // `FOG_LEVEL_VISIBILITY_M[3]`) it is gone at 3 km.
    let (b, k) = (
        luma(clear.pixel(block.0, block.1)),
        luma(clear.pixel(sky.0, sky.1)),
    );
    assert!(b + 20.0 < k, "clear block {b} sky {k}");
    let contrast = (luma(fog.pixel(block.0, block.1)) - luma(fog.pixel(sky.0, sky.1))).abs();
    assert!(contrast < 8.0, "fog contrast {contrast}");
}

#[test]
fn gpu_weather_overcast_greys_and_rain_draws() {
    let Some(mut r) = renderer() else { return };
    let s = scene(40.0);
    let clear = render(&mut r, &s, 1.0);
    r.set_weather(Some(&Weather::preset(WeatherPreset::Overcast)));
    let over = render(&mut r, &s, 1.0);
    let zenith = |img: &RgbaImage| img.pixel(160, 2);
    let (c, o) = (zenith(&clear), zenith(&over));
    // Clear sky is blue; the deck is greyer (blue no longer dominates as much).
    let blueness = |p: [u8; 4]| f32::from(p[2]) - f32::from(p[0]);
    assert!(blueness(o) < blueness(c), "{c:?} vs {o:?}");
    assert_eq!(r.last_frame_stats().precipitation_particles, 0);
    r.set_weather(Some(&Weather::preset(WeatherPreset::Storm)));
    let storm = render(&mut r, &s, 1.0);
    assert!(r.last_frame_stats().precipitation_particles > 0);
    assert_ne!(storm, over);
}

#[test]
fn gpu_weather_night_is_dark_with_moon_and_stars() {
    let Some(mut r) = renderer() else { return };
    // Sun far below the horizon; full moon straight ahead in the view.
    let s = scene(-40.0);
    let moon = (Vec3::new(0.0, 25.0, -2000.0) - Vec3::new(0.0, 5.0, 0.0)).normalize()
        + Vec3::new(0.0, 0.12, 0.0);
    let night = NightSky::new(moon.normalize(), 50.0, 30.0);
    r.set_night_sky(Some(&night));
    // A night exposure (as the auto exposure's limit would give).
    let img = render(&mut r, &s, 256.0);
    let mut brightest = 0.0f32;
    let mut sum = 0.0;
    for y in 0..img.height {
        for x in 0..img.width {
            let l = luma(img.pixel(x, y));
            brightest = brightest.max(l);
            sum += l;
        }
    }
    let mean = sum / (img.width * img.height) as f32;
    assert!(mean < 60.0, "night mean {mean}");
    assert!(brightest > 200.0, "moon disc {brightest}");
    // Without the night sky the frame differs (no stars, no moon, no glow).
    r.set_night_sky(None);
    assert_ne!(render(&mut r, &s, 256.0), img);
}

#[test]
fn gpu_weather_stars_are_points() {
    let Some(mut r) = renderer() else { return };
    let mut s = scene(-40.0);
    s.instances.clear();
    // No moon (below the horizon); clear weather (its haze must not hide the stars).
    r.set_night_sky(Some(&NightSky::new(Vec3::NEG_Y, 50.0, 30.0)));
    r.set_weather(Some(&Weather::preset(WeatherPreset::Clear)));
    let up = r.upload_scene(&s).unwrap();
    let cam = Camera::look_at(
        Vec3::new(0.0, 5.0, 0.0),
        Vec3::new(0.0, 1000.0, -600.0),
        DEFAULT_FOV_Y,
        0.5,
        10_000.0,
    );
    let mut frame: FrameDesc<'_> = up.frame(cam);
    frame.lighting.exposure = 256.0;
    let img = r.render_image(&frame, 320, 180).unwrap();
    let mut lum: Vec<f32> = (0..img.height)
        .flat_map(|y| (0..img.width).map(move |x| (x, y)))
        .map(|(x, y)| luma(img.pixel(x, y)))
        .collect();
    lum.sort_by(f32::total_cmp);
    let median = lum[lum.len() / 2];
    let bright = lum.iter().filter(|&&l| l > median + 40.0).count();
    eprintln!("night sky median {median}, {bright} star pixels");
    // Dark sky with scattered points: some, but few, bright pixels.
    assert!(median < 40.0, "median {median}");
    assert!(
        (5..lum.len() / 50).contains(&bright),
        "{bright} star pixels"
    );
}

/// The mean brightness of an image.
fn mean_luma(img: &RgbaImage) -> f32 {
    let mut sum = 0.0;
    for y in 0..img.height {
        for x in 0..img.width {
            sum += luma(img.pixel(x, y));
        }
    }
    sum / (img.width * img.height) as f32
}

#[test]
fn gpu_weather_lightning_lights_the_storm_and_draws_its_bolt() {
    use glam::Vec2;
    use opensh_render::scene::{ColorSpace, TextureData};
    use opensh_render::{FlashFacing, FlashSprite, LightningFrame};
    let Some(mut r) = renderer() else { return };
    let s = scene(-20.0);
    r.set_weather(Some(&Weather::preset(WeatherPreset::Storm)));
    let dark = render(&mut r, &s, 4.0);
    // A white bolt texture; one bolt 1.5 km ahead, its pivot at the bottom.
    r.set_lightning_textures(&[TextureData {
        label: "bolt".into(),
        width: 4,
        height: 4,
        pixels: vec![255; 64],
        color_space: ColorSpace::Srgb,
    }]);
    let bolt = FlashSprite {
        texture: 0,
        position: Vec3::new(0.0, 100.0, -1500.0),
        half_size: Vec2::new(40.0, 150.0),
        pivot: Vec2::new(0.5, 1.0),
        facing: FlashFacing::Upright,
        radiance: Vec3::splat(20.0),
        alpha_blended: false,
    };
    r.set_lightning(Some(&LightningFrame {
        sprites: &[bolt],
        light: Vec3::splat(0.3),
    }));
    let lit = render(&mut r, &s, 4.0);
    assert!(
        mean_luma(&lit) > mean_luma(&dark) + 5.0,
        "{} vs {}",
        mean_luma(&lit),
        mean_luma(&dark)
    );
    r.set_lightning(None);
    let after = render(&mut r, &s, 4.0);
    assert!((mean_luma(&after) - mean_luma(&dark)).abs() < 1.0);
}

#[test]
fn gpu_weather_lens_drops_bend_the_picture() {
    use opensh_render::LensDroplets;
    use opensh_render::scene::{ColorSpace, TextureData};
    let Some(mut r) = renderer() else { return };
    let s = scene(40.0);
    let dry = render(&mut r, &s, 1.0);
    // A drop map that shifts everywhere.
    let mut px = Vec::new();
    for y in 0..8u8 {
        for x in 0..8u8 {
            px.extend([x * 32, y * 32, 128, 255]);
        }
    }
    r.set_droplet_texture(&TextureData {
        label: "drops".into(),
        width: 8,
        height: 8,
        pixels: px,
        color_space: ColorSpace::Linear,
    });
    r.set_lens_droplets(Some(&LensDroplets {
        wetness: 1.0,
        time_s: 2.0,
        diffraction: 0.05,
        water_speed: 3.0,
        blur_mip: 2.0,
    }));
    let wet = render(&mut r, &s, 1.0);
    assert_ne!(dry, wet);
    r.set_lens_droplets(None);
    assert_eq!(render(&mut r, &s, 1.0), dry);
}

/// Writes `img` as a PPM into `tools/local/lensdrops/` when that folder exists (a look at
/// the drops; `documentation/rendering/storm.md`, "Lens droplets").
fn keep(img: &RgbaImage, name: &str) {
    let dir =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tools/local/lensdrops");
    if !dir.is_dir() {
        return;
    }
    let mut out = format!("P6\n{} {}\n255\n", img.width, img.height).into_bytes();
    for y in 0..img.height {
        for x in 0..img.width {
            out.extend_from_slice(&img.pixel(x, y)[..3]);
        }
    }
    let _ = std::fs::write(dir.join(format!("{name}.ppm")), out);
}

#[test]
fn gpu_weather_spray_near_the_eye_wets_a_dry_lens() {
    use opensh_render::scene::{ColorSpace, TextureData};
    use opensh_render::{EffectsFrame, LensDroplets, PointEffect, PointEffectKind};
    let Some(mut r) = renderer() else { return };
    let s = scene(40.0);
    let mut px = Vec::new();
    for y in 0..8u8 {
        for x in 0..8u8 {
            px.extend([x * 32, y * 32, 128, 255]);
        }
    }
    r.set_droplet_texture(&TextureData {
        label: "drops".into(),
        width: 8,
        height: 8,
        pixels: px,
        color_space: ColorSpace::Linear,
    });
    // A dry lens (no rain) looked through.
    let dry_lens = LensDroplets {
        wetness: 0.0,
        time_s: 2.0,
        diffraction: 0.05,
        water_speed: 3.0,
        blur_mip: 2.0,
    };
    // A shell's splash a second old: 2 m ahead its spray hangs round the lens.
    let splash = |z: f32| PointEffect {
        kind: PointEffectKind::ShellSplash,
        position: Vec3::new(0.0, 0.0, z),
        age: 1.0,
        strength: 1.0,
        seed: 3,
    };
    let shot = |r: &mut Renderer, z: f32, lens: Option<&LensDroplets>| {
        let pts = [splash(z)];
        r.set_effects(Some(&EffectsFrame {
            time: 10.0,
            wind: Vec3::ZERO,
            wakes: &[],
            points: &pts,
            smoke: &[],
        }));
        r.set_lens_droplets(lens);
        render(r, &s, 1.0)
    };
    // Far off: the dry lens stays dry (the frame as without a lens).
    let far_none = shot(&mut r, -400.0, None);
    let far_dry = shot(&mut r, -400.0, Some(&dry_lens));
    assert_eq!(far_none, far_dry, "spray far off wets no lens");
    // Close: the spray wets it.
    let near_none = shot(&mut r, -2.0, None);
    let near_dry = shot(&mut r, -2.0, Some(&dry_lens));
    assert_ne!(
        near_none, near_dry,
        "spray at the eye puts drops on the lens"
    );
    keep(&near_none, "gpu_splash_no_lens");
    keep(&near_dry, "gpu_splash_lens");
}

#[test]
fn gpu_weather_thin_clouds_show_in_clear_weather() {
    // The data's clear-weather layer (`CloudTextures[0]`) is drawn by its alpha under a
    // clear sky; a fully clear texture (stock's) draws nothing.
    let Some(mut r) = renderer() else { return };
    let s = scene(40.0);
    r.set_weather(Some(&Weather::preset(WeatherPreset::Clear)));
    let clear = render(&mut r, &s, 1.0);
    let layer = |a: u8| opensh_render::scene::TextureData {
        label: "thin".into(),
        width: 4,
        height: 4,
        pixels: [255, 255, 255, a].repeat(16),
        color_space: opensh_render::scene::ColorSpace::Srgb,
    };
    r.set_cloud_layers(&[Some(&layer(0)), None, None]).unwrap();
    assert_eq!(render(&mut r, &s, 1.0), clear);
    r.set_cloud_layers(&[Some(&layer(160)), None, None])
        .unwrap();
    let thin = render(&mut r, &s, 1.0);
    let zenith = |img: &RgbaImage| img.pixel(160, 2);
    let blueness = |p: [u8; 4]| f32::from(p[2]) - f32::from(p[0]);
    assert!(
        blueness(zenith(&thin)) + 4.0 < blueness(zenith(&clear)),
        "{:?} vs {:?}",
        zenith(&thin),
        zenith(&clear)
    );
    // Broken cloud (half cover) is the next weather type: the layer is gone.
    assert_eq!(opensh_render::weather::thin_cloud_share(0.5), 0.0);
    r.set_cloud_layers(&[None, None, None]).unwrap();
    assert_eq!(render(&mut r, &s, 1.0), clear);
}
