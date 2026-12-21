//! The data's sky on the GPU (`documentation/rendering/sky.md`, "Sky from the data"): the
//! sea reflects the dome's reflection picture (`reflex_*`) where the data gives one, the
//! sky picture and the sun disc come from the one atlas. Skip without a GPU adapter.

use crate::common::renderer_manual as renderer;
use glam::{DVec2, Vec3};
use opensh_render::camera::{Camera, DEFAULT_FOV_Y};
use opensh_render::scene::{ColorSpace, TextureData};
use opensh_render::sky::sun_direction;
use opensh_render::{
    Lighting, OceanCascade, OceanFrame, Renderer, RgbaImage, SceneDesc, SkyDesc, SkyImages, SkyLook,
};

fn flat(w: u32, h: u32, rgba: [u8; 4]) -> TextureData {
    TextureData {
        label: "flat".into(),
        width: w,
        height: h,
        pixels: rgba.repeat((w * h) as usize),
        color_space: ColorSpace::Srgb,
    }
}

/// A 4 × 2 tile atlas of one colour, a reflection picture of another, a white sun.
fn images(reflection: Option<[u8; 4]>) -> SkyImages {
    SkyImages {
        picture: flat(64, 32, [90, 120, 160, 255]),
        columns: 4,
        rows: 2,
        rings: vec![(-10.0, 0.49), (0.0, 0.467), (90.0, 0.0)],
        azimuth_sign: -1.0,
        band: vec![(0.0, 1.0), (1.0, 0.0)],
        sun: Some(flat(8, 8, [255, 255, 255, 255])),
        halo: None,
        moon: None,
        moon_half_angle: 0.0,
        reflection: reflection.map(|c| flat(64, 32, c)),
        cloud_rings: Vec::new(),
        cloud_axes: [1.0, 0.0, 0.0, 1.0],
        cloud_depth: Vec::new(),
    }
}

fn look() -> SkyLook {
    SkyLook {
        tiles: (4, 4, 0.0),
        sun_half_angle: 0.05,
        sun_color: Vec3::ONE,
        halo_color: Vec3::ZERO,
        halo: 0.0,
        band_color: Vec3::new(0.65, 0.69, 0.73),
        weather_type: 0.0,
        clouds_color: Vec3::ONE,
        clouds_reflection: 0.0,
        sun_reflect: Vec3::ONE,
        cloud_fog: None,
    }
}

fn render(r: &mut Renderer, cam: Camera) -> RgbaImage {
    let sea = opensh_ocean::SeaState::wind(6.0, DVec2::new(0.8, -0.6));
    let field =
        opensh_ocean::WaveField::new(opensh_ocean::OceanParams::new(sea), 1).expect("field");
    let grids = field.evaluate(30.0, 4);
    let frame = OceanFrame {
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
        origin: DVec2::ZERO,
        sea_level: 0.0,
        wind_speed: 6.0,
    };
    r.set_ocean(Some(&frame)).unwrap();
    let scene = r
        .upload_scene(&SceneDesc {
            lighting: Lighting::daylight(sun_direction(0.0, 30.0), SkyDesc::default()),
            ..Default::default()
        })
        .unwrap();
    let mut f = scene.frame(cam);
    f.lighting.exposure = 2.0;
    let img = r.render_image(&f, 160, 90).unwrap();
    r.release_scene(scene);
    img
}

fn sea_camera() -> Camera {
    Camera::look_at(
        Vec3::new(0.0, 10.0, 0.0),
        Vec3::new(0.0, 0.0, -200.0),
        DEFAULT_FOV_Y,
        0.5,
        100_000.0,
    )
}

/// Mean (r, g, b) of the rows `rows`.
fn mean(img: &RgbaImage, rows: std::ops::Range<u32>) -> [f32; 3] {
    let mut s = [0.0f32; 3];
    let mut n = 0.0;
    for y in rows {
        for x in 0..img.width {
            let p = img.pixel(x, y);
            for c in 0..3 {
                s[c] += f32::from(p[c]);
            }
            n += 1.0;
        }
    }
    s.map(|v| v / n)
}

#[test]
fn gpu_data_sky_sea_reflects_the_reflection_picture() {
    let Some(mut r) = renderer() else { return };
    r.set_sky_look(Some(look()));
    let mut seas = Vec::new();
    for c in [[220, 40, 40, 255], [40, 220, 40, 255]] {
        r.set_sky_images(Some(&images(Some(c)))).unwrap();
        seas.push(render(&mut r, sea_camera()));
    }
    // The sea (lower half) takes the reflection picture's colour; the sky does not.
    let (red, green) = (mean(&seas[0], 60..90), mean(&seas[1], 60..90));
    assert!(
        red[0] - red[1] > green[0] - green[1] + 3.0,
        "red {red:?} green {green:?}"
    );
    // (the bloom of the brighter sea moves a level or so)
    let (a, b) = (mean(&seas[0], 0..5), mean(&seas[1], 0..5));
    assert!((0..3).all(|c| (a[c] - b[c]).abs() < 1.0), "{a:?} {b:?}");
    // Without a reflection picture the sea reflects the model's sky (neither tint).
    r.set_sky_images(Some(&images(None))).unwrap();
    let model = mean(&render(&mut r, sea_camera()), 60..90);
    assert!(model[0] - model[1] < red[0] - red[1], "{model:?} {red:?}");
}

#[test]
fn gpu_data_sky_wave_glitter_follows_the_sun() {
    let Some(mut r) = renderer() else { return };
    // A flat reflection picture has no painted path. The resolved waves
    // should sparkle only around the mirror bearing and only with direct light.
    r.set_sky_images(Some(&images(Some([40, 40, 40, 255]))))
        .unwrap();
    let mut gain = |bearing| {
        let pos = Vec3::Y * 10.0;
        let cam = Camera::look_at(
            pos,
            pos + sun_direction(bearing, -30.0),
            DEFAULT_FOV_Y,
            0.1,
            100_000.0,
        );
        r.set_sky_look(Some(SkyLook {
            sun_reflect: Vec3::ZERO,
            ..look()
        }));
        let base = render(&mut r, cam);
        r.set_sky_look(Some(look()));
        let lit = render(&mut r, cam);
        let mut sum = 0.0;
        for y in 25..65 {
            for x in 60..100 {
                sum += f32::from(lit.pixel(x, y)[1]) - f32::from(base.pixel(x, y)[1]);
            }
        }
        sum / 1600.0
    };
    let along = gain(0.0);
    let across = gain(90.0);
    eprintln!("glitter along {along}, across {across}");
    assert!(along > 3.0 && across.abs() < 1.0, "{along} {across}");
}

#[test]
fn gpu_data_sky_sun_disc_from_the_atlas() {
    let Some(mut r) = renderer() else { return };
    r.set_sky_look(Some(look()));
    let sun = sun_direction(0.0, 30.0);
    let cam = Camera::look_at(
        Vec3::new(0.0, 10.0, 0.0),
        Vec3::new(0.0, 10.0, 0.0) + sun * 1000.0,
        DEFAULT_FOV_Y,
        0.5,
        100_000.0,
    );
    r.set_sky_images(Some(&images(Some([40, 40, 40, 255]))))
        .unwrap();
    let with = render(&mut r, cam);
    let mut no_sun = images(Some([40, 40, 40, 255]));
    no_sun.sun = None;
    r.set_sky_images(Some(&no_sun)).unwrap();
    let without = render(&mut r, cam);
    let lum = |p: [u8; 4]| u32::from(p[0]) + u32::from(p[1]) + u32::from(p[2]);
    assert!(
        lum(with.pixel(80, 45)) > lum(without.pixel(80, 45)) + 30,
        "{:?} vs {:?}",
        with.pixel(80, 45),
        without.pixel(80, 45)
    );
    // Even the deliberately oversized, solid square test tile must
    // resolve to a compact core and a weaker, continuous shoulder.
    let lift = |x| lum(with.pixel(x, 45)) as i32 - lum(without.pixel(x, 45)) as i32;
    let (core, near, far) = (lift(80), lift(83), lift(95));
    assert!(core > near && near > far, "{core} {near} {far}");
}

#[test]
fn gpu_data_sky_volumetric_clouds_follow_the_data_layer() {
    // Under the data's sky the volumetric clouds take their coverage from the data's cloud
    // layer (`clouds.wgsl` `cl_layer_cover`), not from the deck's map: with the weather
    // type's texture clear the volume draws no clouds (the sky as the flat layer leaves
    // it, though the weather's broken deck would have clouds there); with it opaque the
    // volume covers the sky.
    use opensh_render::weather::{CloudQuality, WeatherSettings};
    use opensh_render::{Weather, WeatherPreset};
    let Some(mut r) = renderer() else { return };
    let mut sky = images(None);
    sky.cloud_rings = vec![(-10.0, 1.0), (0.0, 0.9), (10.0, 0.4), (90.0, 0.01)];
    r.set_sky_images(Some(&sky)).unwrap();
    r.set_sky_look(Some(SkyLook {
        weather_type: 1.0,
        ..look()
    }));
    r.set_weather(Some(&Weather::preset(WeatherPreset::Partly)));
    let up = Camera::look_at(
        Vec3::new(0.0, 10.0, 0.0),
        Vec3::new(0.0, 10.0 + 700.0, -1000.0),
        DEFAULT_FOV_Y,
        0.5,
        100_000.0,
    );
    let shot = |r: &mut Renderer, alpha: u8, q: CloudQuality| {
        let layer = flat(16, 16, [235, 235, 235, alpha]);
        r.set_cloud_layers(&[Some(&layer), Some(&layer), Some(&layer)])
            .unwrap();
        r.set_weather_settings(WeatherSettings {
            clouds: q,
            ..WeatherSettings::default()
        });
        mean(&render(r, up), 0..45)
    };
    let flat_clear = shot(&mut r, 0, CloudQuality::Flat);
    let vol_clear = shot(&mut r, 0, CloudQuality::Volumetric);
    let vol_opaque = shot(&mut r, 255, CloudQuality::Volumetric);
    assert!(
        (0..3).all(|c| (flat_clear[c] - vol_clear[c]).abs() < 3.0),
        "clear layer: flat {flat_clear:?} volumetric {vol_clear:?}"
    );
    let blue = |m: [f32; 3]| m[2] - m[0];
    assert!(
        blue(vol_opaque) + 10.0 < blue(vol_clear),
        "opaque layer: {vol_opaque:?} clear {vol_clear:?}"
    );
}

/// The renderer under the data's sky with a cloud dome (`cloud_depth` all at the far
/// distance), the weather's partly cloudy deck and `look` (weather type 1), and the camera
/// looking up 35° (the sky in the upper half).
fn cloud_dome_sky(look: SkyLook) -> Option<(Renderer, Camera)> {
    use opensh_render::{Weather, WeatherPreset};
    let mut r = renderer()?;
    let mut sky = images(None);
    sky.cloud_rings = vec![(-10.0, 1.0), (0.0, 0.9), (10.0, 0.4), (90.0, 0.01)];
    sky.cloud_depth = vec![(-10.0, 1.0), (90.0, 1.0)];
    r.set_sky_images(Some(&sky)).unwrap();
    r.set_sky_look(Some(SkyLook {
        weather_type: 1.0,
        ..look
    }));
    r.set_weather(Some(&Weather::preset(WeatherPreset::Partly)));
    let up = Camera::look_at(
        Vec3::new(0.0, 10.0, 0.0),
        Vec3::new(0.0, 10.0 + 700.0, -1000.0),
        DEFAULT_FOV_Y,
        0.5,
        100_000.0,
    );
    Some((r, up))
}

fn patterned_volume() -> Option<(Renderer, Camera)> {
    use opensh_render::weather::{CloudQuality, WeatherSettings};
    let (mut r, cam) = cloud_dome_sky(look())?;
    let mut layer = flat(128, 128, [240, 240, 240, 255]);
    for (i, p) in layer.pixels.chunks_exact_mut(4).enumerate() {
        if (i / 32 + i / (128 * 32)) % 2 == 0 {
            p[3] = 0;
        }
    }
    r.set_cloud_layers(&[Some(&layer), Some(&layer), Some(&layer)])
        .unwrap();
    r.set_weather_settings(WeatherSettings {
        clouds: CloudQuality::Volumetric,
        ..WeatherSettings::default()
    });
    Some((r, cam))
}

#[test]
fn gpu_clouds_panning_back_recovers_the_same_data_sky() {
    let Some((mut r, cam)) = patterned_volume() else {
        return;
    };
    let scene = r
        .upload_scene(&SceneDesc {
            lighting: Lighting::daylight(sun_direction(0.0, 30.0), SkyDesc::default()),
            ..Default::default()
        })
        .unwrap();
    // Pan a stationary eye through both block and full marches. Returning to
    // the same direction should recover the original cloud silhouettes.
    r.render_image(&scene.frame(cam), 1024, 576).unwrap();
    let a = r.read_cloud_maps().unwrap().unwrap();
    for angle in [0.5, 1.0, 1.5, 2.0, 4.0, 6.0, 4.0, 2.0, 1.5, 1.0, 0.5, 0.0] {
        let rotation = glam::Quat::from_rotation_y(f32::to_radians(angle)) * cam.rotation;
        r.render_image(&scene.frame(Camera { rotation, ..cam }), 1024, 576)
            .unwrap();
    }
    let b = r.read_cloud_maps().unwrap().unwrap();
    let mean = a
        .picture
        .iter()
        .zip(&b.picture)
        .map(|(x, y)| (x[3] - y[3]).abs())
        .sum::<f32>()
        / a.picture.len() as f32;
    eprintln!("out and back: mean transmittance difference {mean:.4}");
    assert!(mean < 0.025);
}

#[test]
fn gpu_clouds_camera_motion_keeps_the_same_world_columns() {
    let Some((mut r, mut cam)) = patterned_volume() else {
        return;
    };
    // Frozen weather, a patterned layer and a moving eye. Compare fixed sun
    // rays through the volume, so parallax and view history cannot mask a slip.
    render(&mut r, cam);
    let a = r.read_cloud_maps().unwrap().unwrap();
    let n = a.shadow_size as usize;
    assert!(n > 64);
    let shift = 8;
    cam.position.x += shift as f32 * a.shadow_extent_m / n as f32;
    cam.position.y += 300.0;
    render(&mut r, cam);
    let b = r.read_cloud_maps().unwrap().unwrap();
    // Compare the footprint, independent of mean light normalisation.
    let mut shaded = 0;
    let mut changed = 0;
    for y in n / 4..3 * n / 4 {
        for x in n / 4..3 * n / 4 {
            let i = y * n + x;
            let was = a.shadow[i][0] < 0.9;
            shaded += usize::from(was);
            changed += usize::from(was != (b.shadow[i - shift][0] < 0.9));
        }
    }
    let total = n * n / 4;
    eprintln!("fixed rays: {shaded} shaded, {changed}/{total} changed");
    assert!((total / 10..9 * total / 10).contains(&shaded));
    assert!(changed < total / 50, "clouds follow the camera");
}

/// The upper half's mean with the cloud layer of opacity `alpha` and clouds `q`.
fn layer_shot(
    r: &mut Renderer,
    cam: Camera,
    alpha: u8,
    q: opensh_render::weather::CloudQuality,
) -> [f32; 3] {
    use opensh_render::weather::WeatherSettings;
    let layer = flat(16, 16, [235, 235, 235, alpha]);
    r.set_cloud_layers(&[Some(&layer), Some(&layer), Some(&layer)])
        .unwrap();
    r.set_weather_settings(WeatherSettings {
        clouds: q,
        ..WeatherSettings::default()
    });
    mean(&render(r, cam), 0..45)
}

#[test]
fn gpu_data_sky_volumetric_clouds_take_the_data_clouds_fog() {
    // The data's clouds fog (`ds_cloud_fog`) fades the volume as it fades the flat layer
    // (`clouds.wgsl` `cl_layer_fog`): with the fog ends before the dome (all fog, as
    // stock's) the volume's clouds take the tables' `FogColor` (here a red band colour) as
    // the flat layer does; without the data's ends they stay lit (white).
    use opensh_render::weather::CloudQuality;
    let red = SkyLook {
        band_color: Vec3::new(0.8, 0.25, 0.15),
        cloud_fog: Some((0.0, 0.0)),
        ..look()
    };
    let Some((mut r, up)) = cloud_dome_sky(red) else {
        return;
    };
    let flat_fog = layer_shot(&mut r, up, 255, CloudQuality::Flat);
    let vol_fog = layer_shot(&mut r, up, 255, CloudQuality::Volumetric);
    r.set_sky_look(Some(SkyLook {
        weather_type: 1.0,
        cloud_fog: None,
        ..red
    }));
    let vol_lit = layer_shot(&mut r, up, 255, CloudQuality::Volumetric);
    let redness = |m: [f32; 3]| m[0] - m[2];
    assert!(
        redness(flat_fog) > 40.0,
        "flat layer in the data's fog: {flat_fog:?}"
    );
    assert!(
        redness(vol_fog) > 0.6 * redness(flat_fog) && redness(vol_fog) > redness(vol_lit) + 30.0,
        "volume in the data's fog {vol_fog:?}, flat {flat_fog:?}, unfogged volume {vol_lit:?}"
    );
}

#[test]
fn gpu_data_sky_clouds_off_draw_no_data_layer() {
    // Clouds off (`CloudQuality::Off`) draw no clouds from the data's layer either
    // (`Renderer::cloud_layer_uniform`): an opaque layer leaves the sky as a clear one does
    // under the flat clouds.
    use opensh_render::weather::CloudQuality;
    let Some((mut r, up)) = cloud_dome_sky(look()) else {
        return;
    };
    let clear = layer_shot(&mut r, up, 0, CloudQuality::Flat);
    let opaque = layer_shot(&mut r, up, 255, CloudQuality::Flat);
    let off = layer_shot(&mut r, up, 255, CloudQuality::Off);
    let differs =
        |a: [f32; 3], b: [f32; 3]| (0..3).map(|c| (a[c] - b[c]).abs()).fold(0.0, f32::max);
    assert!(
        differs(clear, opaque) > 10.0,
        "the opaque layer shows: clear {clear:?} opaque {opaque:?}"
    );
    assert!(
        differs(clear, off) < 3.0,
        "clouds off: {off:?} against the clear layer {clear:?}"
    );
}

#[test]
fn gpu_data_sky_clouds_off_leave_the_halo_undimmed() {
    // The sun's halo (glare pass) is dimmed by the deck's mean sun transmittance only where
    // a deck is drawn: with the clouds off an overcast weather's deck (not drawn) leaves the
    // halo shown (`Renderer::apply_data_sky`), while the flat deck hides it.
    use opensh_render::weather::{CloudQuality, WeatherSettings};
    use opensh_render::{Weather, WeatherPreset};
    let Some(mut r) = renderer() else { return };
    let sun = sun_direction(0.0, 30.0);
    let cam = Camera::look_at(
        Vec3::new(0.0, 10.0, 0.0),
        Vec3::new(0.0, 10.0, 0.0) + sun * 1000.0,
        DEFAULT_FOV_Y,
        0.5,
        100_000.0,
    );
    r.set_sky_look(Some(SkyLook {
        halo_color: Vec3::splat(0.6),
        halo: 1.0,
        ..look()
    }));
    // The halo added round the sun: the frame with it less the frame without it.
    let halo_added = |r: &mut Renderer, preset: WeatherPreset, q: CloudQuality| {
        r.set_weather(Some(&Weather::preset(preset)));
        r.set_weather_settings(WeatherSettings {
            clouds: q,
            ..WeatherSettings::default()
        });
        let mut sky = images(Some([40, 40, 40, 255]));
        sky.halo = Some(flat(16, 16, [120, 120, 120, 255]));
        r.set_sky_images(Some(&sky)).unwrap();
        let with = mean(&render(r, cam), 30..60);
        sky.halo = None;
        r.set_sky_images(Some(&sky)).unwrap();
        let without = mean(&render(r, cam), 30..60);
        (0..3).map(|c| with[c] - without[c]).sum::<f32>() / 3.0
    };
    let clear_off = halo_added(&mut r, WeatherPreset::Clear, CloudQuality::Off);
    let overcast_off = halo_added(&mut r, WeatherPreset::Overcast, CloudQuality::Off);
    let overcast_flat = halo_added(&mut r, WeatherPreset::Overcast, CloudQuality::Flat);
    println!(
        "halo added: clear off {clear_off}, overcast off {overcast_off}, flat {overcast_flat}"
    );
    assert!(clear_off > 5.0, "the halo shows: {clear_off}");
    // (Dimmed by the deck the overcast's halo was 0; the overcast's own sky brightness and
    // haze still change the frame: 0.66 of the clear one's.)
    assert!(
        overcast_off > 0.5 * clear_off,
        "clouds off: overcast {overcast_off} against clear {clear_off}"
    );
    assert!(
        overcast_flat < 0.3 * overcast_off,
        "the flat deck dims it: {overcast_flat} against {overcast_off}"
    );
}

/// Mean (r, g, b) over `rows` × `cols`.
fn mean_box(img: &RgbaImage, rows: std::ops::Range<u32>, cols: std::ops::Range<u32>) -> [f32; 3] {
    let mut s = [0.0f32; 3];
    let mut n = 0.0;
    for y in rows {
        for x in cols.clone() {
            let p = img.pixel(x, y);
            for c in 0..3 {
                s[c] += f32::from(p[c]);
            }
            n += 1.0;
        }
    }
    s.map(|v| v / n)
}

/// One white cloud bank 1200 units north, 3.3° up (dense, so it shows plainly), reflected
/// in the sea or not, its sphere `sphere`.
fn north_bank(reflected: bool, sphere: f32) -> opensh_render::SkyBanks {
    use opensh_render::{DataBitmap, SkyBank, SkyBanks};
    let puff = DataBitmap {
        max: 300,
        life: 600.0,
        rate: 1.0,
        size: 600.0,
        opacity: 1.0,
        colours: vec![(0.0, Vec3::ONE)],
        direction: Vec3::Y,
        ..Default::default()
    };
    SkyBanks {
        banks: vec![SkyBank {
            position: Vec3::new(0.0, 70.0, -1200.0),
            radius: 300.0,
            cone: 0.0,
            drift: Vec3::ZERO,
            wake_tint: false,
            sphere_radius: sphere,
            reflected,
            aurora: None,
            layers: vec![(0, puff)],
        }],
        textures: vec![TextureData {
            label: "puff".into(),
            width: 64,
            height: 64,
            pixels: (0..64 * 64)
                .flat_map(|i| {
                    let (x, y) = ((i % 64) as f32 / 32.0 - 1.0, (i / 64) as f32 / 32.0 - 1.0);
                    let a = (1.0 - (x * x + y * y)).clamp(0.0, 1.0);
                    [255, 255, 255, (a * 255.0) as u8]
                })
                .collect(),
            color_space: ColorSpace::Srgb,
        }],
    }
}

#[test]
fn gpu_data_sky_banks_in_the_sea() {
    // The data's cloud banks the data reflects (`WaterReflection`) are drawn mirrored for
    // the sea (`ocean.wgsl` `reflected_banks`): a white bank over the bluish sky picture
    // whitens the sea below the horizon under it; a bank the data does not reflect, the
    // clouds off or a bank whose sphere misses the view leave the sea as without banks.
    use opensh_render::weather::{CloudQuality, WeatherSettings};
    let Some(mut r) = renderer() else { return };
    r.set_sky_look(Some(look()));
    r.set_sky_images(Some(&images(None))).unwrap();
    let shot = |r: &mut Renderer, banks: Option<opensh_render::SkyBanks>| {
        r.set_sky_banks(banks.as_ref());
        render(r, sea_camera())
    };
    let none = shot(&mut r, None);
    let mirrored = shot(&mut r, Some(north_bank(true, 3000.0)));
    let unreflected = shot(&mut r, Some(north_bank(false, 3000.0)));
    // (The horizon is near row 40, the bank in the sky at rows 28–37. The sea's mean
    // brightness beside the sun's glitter, which hides the reflection in the middle.)
    let lum = |img: &RgbaImage, rows: std::ops::Range<u32>| {
        let side = |cols| {
            let m = mean_box(img, rows.clone(), cols);
            (m[0] + m[1] + m[2]) / 3.0
        };
        0.5 * (side(20..60) + side(100..140))
    };
    let (sky, sea, far_sea) = (26..38, 44..62, 72..90);
    println!(
        "sky {} / {} / {}, sea {} / {} / {}, far sea {} / {}",
        lum(&none, sky.clone()),
        lum(&mirrored, sky.clone()),
        lum(&unreflected, sky.clone()),
        lum(&none, sea.clone()),
        lum(&mirrored, sea.clone()),
        lum(&unreflected, sea.clone()),
        lum(&none, far_sea.clone()),
        lum(&mirrored, far_sea.clone()),
    );
    // The sky draws both; the sea mirrors the reflected one below the horizon (by the
    // sea's reflectance, a few levels), not the other.
    assert!(lum(&unreflected, sky.clone()) > lum(&none, sky.clone()) + 15.0);
    assert!((lum(&mirrored, sky.clone()) - lum(&unreflected, sky)).abs() < 0.5);
    assert!(
        lum(&mirrored, sea.clone()) > lum(&none, sea.clone()) + 1.5,
        "the bank in the sea"
    );
    assert!((lum(&unreflected, sea.clone()) - lum(&none, sea)).abs() < 0.3);
    // Under the bank's mirror image only: the sea farther down keeps the sky.
    assert!((lum(&mirrored, far_sea.clone()) - lum(&none, far_sea)).abs() < 0.5);
    // `SphereRadius`: a bank just off the right edge whose puffs reach into the view shows
    // with GWX's sphere, not with none (its place alone is out of view).
    let side_bank = |sphere| {
        let mut b = north_bank(false, sphere);
        b.banks[0].position = Vec3::new(850.0, 70.0, -850.0);
        b
    };
    let edge = (26..38, 140..160);
    let right = |img: &RgbaImage| {
        let m = mean_box(img, edge.0.clone(), edge.1.clone());
        (m[0] + m[1] + m[2]) / 3.0
    };
    let held = shot(&mut r, Some(side_bank(3000.0)));
    let culled = shot(&mut r, Some(side_bank(0.0)));
    println!(
        "right edge: none {}, sphere 3000 {}, sphere 0 {}",
        right(&none),
        right(&held),
        right(&culled)
    );
    assert!(right(&held) > right(&none) + 5.0, "the side bank shows");
    assert!(
        (right(&culled) - right(&none)).abs() < 0.5,
        "culled by its sphere"
    );
    // Clouds off: no banks in the sky or the sea.
    r.set_weather_settings(WeatherSettings {
        clouds: CloudQuality::Off,
        ..WeatherSettings::default()
    });
    let off = shot(&mut r, Some(north_bank(true, 3000.0)));
    let off_none = shot(&mut r, None);
    for rows in [0..38, 40..90] {
        assert!(
            (lum(&off, rows.clone()) - lum(&off_none, rows)).abs() < 0.3,
            "clouds off"
        );
    }
}
