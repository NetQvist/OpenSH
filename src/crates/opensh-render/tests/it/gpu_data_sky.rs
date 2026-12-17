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
