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
