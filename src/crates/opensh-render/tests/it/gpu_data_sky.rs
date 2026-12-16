//! The data's sky on the GPU (`documentation/rendering/sky.md`, "Sky from the data"): the
//! sea reflects the dome's reflection picture (`reflex_*`) where the data gives one, the
//! sky picture and the sun disc come from the one atlas. Skip without a GPU adapter.

use glam::{DVec2, Vec3};
use opensh_render::camera::{Camera, DEFAULT_FOV_Y};
use opensh_render::exposure::ExposureSettings;
use opensh_render::scene::{ColorSpace, TextureData};
use opensh_render::sky::sun_direction;
use opensh_render::{
    Lighting, OceanCascade, OceanFrame, RenderError, Renderer, RendererOptions, RgbaImage,
    SceneDesc, SkyDesc, SkyImages, SkyLook,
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
