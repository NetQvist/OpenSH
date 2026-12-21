//! Headless weather and night checks (`instructions/testing.md`, tier "gpu"): fog hides a
//! far object, overcast darkens and greys the sky, rain draws its particles, the night is
//! dark with stars and a bright moon disc. Skip without a GPU adapter.

use crate::common::renderer_manual as renderer;
use crate::common::{luma, mean_luma};
use glam::{Mat4, Vec3, Vec4};
use opensh_render::camera::{Camera, DEFAULT_FOV_Y};
use opensh_render::primitives::cuboid;
use opensh_render::sky::sun_direction;
use opensh_render::{
    FrameDesc, Lighting, MaterialDesc, NightSky, Renderer, RgbaImage, SceneDesc, SkyDesc, Weather,
    WeatherPreset,
};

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
    // Against the fog on both sides of it (higher up the fog is thinner and shows sky).
    for beside in [140, 180] {
        let contrast = (luma(fog.pixel(block.0, block.1)) - luma(fog.pixel(beside, block.1))).abs();
        assert!(contrast < 3.0, "fog contrast {contrast}");
    }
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

/// Altitude and azimuth (degrees, azimuth from north through east) of a J2000 star at
/// `lat`/`lon` (east +) at a UT instant, by the textbook formulas (Julian Day, the mean
/// sidereal time of the IAU 1982 expression, the hour angle), written apart from the
/// engine's `opensh_core::astro` and its precession.
fn textbook_alt_az(
    ra: f64,
    dec: f64,
    lat: f64,
    lon: f64,
    ymd_hm: (i32, u32, u32, u32, u32),
) -> (f64, f64) {
    let (mut y, mut m, d, h, mi) = ymd_hm;
    if m <= 2 {
        y -= 1;
        m += 12;
    }
    let a = y.div_euclid(100);
    let b = 2 - a + a.div_euclid(4);
    let jd = (365.25 * f64::from(y + 4716)).floor()
        + (30.6001 * f64::from(m + 1)).floor()
        + f64::from(d)
        + f64::from(b)
        - 1524.5
        + (f64::from(h) + f64::from(mi) / 60.0) / 24.0;
    let t = (jd - 2_451_545.0) / 36_525.0;
    // Precession from J2000 to the date, the first-order annual rates (Meeus 21.1:
    // m = 3.075 s, n = 1.336 s = 20.04").
    let years = t * 100.0;
    let (ra0, dec0) = (ra.to_radians(), dec.to_radians());
    let ra = ra + years * (3.075 + 1.336 * ra0.sin() * dec0.tan()) * 15.0 / 3600.0;
    let dec = dec + years * 20.04 * ra0.cos() / 3600.0;
    let gmst = 280.460_618_37 + 360.985_647_366_29 * (jd - 2_451_545.0) + 0.000_387_933 * t * t;
    let ha = (gmst + lon - ra).to_radians();
    let (dec, phi) = (dec.to_radians(), lat.to_radians());
    let alt = (phi.sin() * dec.sin() + phi.cos() * dec.cos() * ha.cos()).asin();
    let az =
        (-dec.cos() * ha.sin()).atan2(dec.sin() * phi.cos() - dec.cos() * ha.cos() * phi.sin());
    (alt.to_degrees(), az.to_degrees().rem_euclid(360.0))
}

/// The sky pass draws each named bright star where the textbook puts it for the time and
/// place (`documentation/rendering/sky.md`, "Stars"): the night sky is built as the game
/// builds it (`opensh::sky`: the mean sidereal time + east longitude, the observer's
/// latitude, the date's precession), a 4° camera is aimed at the star's textbook altitude
/// and azimuth (engine frame: east +X, up +Y, north −Z), and a star must stand within 0.25° of
/// the frame's centre. Ursa Major from 47.5 N in October, Orion in
/// December, the Southern Cross from 30 S. Brighter stars carry more light on the screen.
#[test]
fn gpu_weather_named_stars_stand_where_the_textbook_puts_them() {
    use opensh_core::astro::{UtcDateTime, greenwich_mean_sidereal_time_deg};
    let Some(mut r) = renderer() else { return };
    let mut s = scene(-40.0);
    s.instances.clear();
    r.set_weather(Some(&Weather::preset(WeatherPreset::Clear)));
    let up = r.upload_scene(&s).unwrap();
    // (name, RA J2000 deg, Dec deg) from the star atlases.
    type Named = (&'static str, f64, f64);
    // Latitude, east longitude, UT date and time, the stars.
    type Case = (f64, f64, (i32, u32, u32, u32, u32), &'static [Named]);
    let cases: [Case; 3] = [
        (
            47.5,
            -5.0,
            (1941, 10, 15, 21, 0),
            &[
                ("Dubhe", 165.932, 61.751),
                ("Merak", 165.460, 56.382),
                ("Phecda", 178.458, 53.695),
                ("Alioth", 193.507, 55.960),
                ("Alkaid", 206.885, 49.313),
                ("Megrez", 183.857, 57.033),
            ],
        ),
        (
            47.5,
            -5.0,
            (1941, 12, 15, 0, 0),
            &[
                ("Betelgeuse", 88.793, 7.407),
                ("Rigel", 78.634, -8.202),
                ("Bellatrix", 81.283, 6.350),
                ("Alnilam", 84.053, -1.202),
            ],
        ),
        (
            -30.0,
            20.0,
            (1941, 5, 1, 21, 0),
            &[
                ("Acrux", 186.650, -63.099),
                ("Gacrux", 187.791, -57.113),
                ("Becrux", 191.930, -59.689),
            ],
        ),
    ];
    let size = 160u32;
    let fov = 4f32.to_radians();
    let mut light: Vec<(&str, f32)> = Vec::new();
    for (lat, lon, when, stars) in cases {
        let (y, mo, d, h, mi) = when;
        let t = UtcDateTime::new(y, mo as u8, d as u8, h as u8, mi as u8, 0.0)
            .unwrap()
            .julian_day();
        let lst = greenwich_mean_sidereal_time_deg(t) + lon;
        r.set_night_sky(Some(&NightSky::at_epoch(Vec3::NEG_Y, lat, lst, t)));
        for &(name, ra, dec) in stars {
            let (alt, az) = textbook_alt_az(ra, dec, lat, lon, when);
            assert!(alt > 8.0, "{name} at {alt:.1}° is too low for the check");
            let (a, z) = (alt.to_radians() as f32, az.to_radians() as f32);
            let dir = Vec3::new(a.cos() * z.sin(), a.sin(), -a.cos() * z.cos());
            let eye = Vec3::new(0.0, 5.0, 0.0);
            let cam = Camera::look_at(eye, eye + dir * 1000.0, fov, 0.5, 10_000.0);
            let mut frame: FrameDesc<'_> = up.frame(cam);
            frame.lighting.exposure = 256.0;
            let img = r.render_image(&frame, size, size).unwrap();
            // The brightest point within 0.25° of the centre must be a star standing out
            // of the dark sky (a 4° field may hold a brighter neighbour elsewhere).
            let c = (size as f32 - 1.0) / 2.0;
            let reach = 0.25 * size as f32 / 4.0;
            let mut lum: Vec<f32> = Vec::new();
            let mut centre = 0.0f32;
            let mut near = Vec::new();
            for py in 0..size {
                for px in 0..size {
                    let l = luma(img.pixel(px, py));
                    lum.push(l);
                    if (px as f32 - c).hypot(py as f32 - c) <= reach {
                        centre = centre.max(l);
                        near.push(l);
                    }
                }
            }
            lum.sort_by(f32::total_cmp);
            let median = lum[lum.len() / 2];
            light.push((
                name,
                near.iter().map(|l| (l - median).max(0.0)).sum::<f32>(),
            ));
            eprintln!("{name}: alt {alt:.2} az {az:.2}; centre {centre:.0}, sky {median:.0}");
            assert!(
                centre > median + 100.0,
                "{name} ({y}-{mo:02}-{d:02} {h:02}:{mi:02} UT at {lat}, {lon}): no star within 0.25° of alt {alt:.2} az {az:.2} ({centre} over {median})"
            );
        }
    }
    r.release_scene(up);
    // The magnitudes read: Dubhe (1.8) and Rigel (0.1) carry clearly more light on the
    // screen than Megrez (3.3).
    let of = |n: &str| light.iter().find(|l| l.0 == n).unwrap().1;
    eprintln!("light: {light:?}");
    assert!(of("Dubhe") > 2.0 * of("Megrez"), "{light:?}");
    assert!(of("Rigel") > 1.5 * of("Dubhe"), "{light:?}");
}
