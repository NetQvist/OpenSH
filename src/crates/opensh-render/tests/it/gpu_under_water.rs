//! Under-water looks drawn by passes of their own (`documentation/rendering/under-water.md`):
//! the sun shafts.

use crate::common::{luma, renderer_manual_no_bloom};
use glam::Vec3;
use opensh_render::camera::{Camera, DEFAULT_FOV_Y};
use opensh_render::sky::sun_direction;
use opensh_render::{
    Lighting, OceanCascade, OceanFrame, RgbaImage, SceneDesc, SkyDesc, SunShaftSettings,
};

/// Wave grids of the default cascades (seed 1, t = 60 s).
fn ocean_grids(wind: f64) -> opensh_ocean::FieldGrids {
    let sea = opensh_ocean::SeaState::wind(wind, glam::DVec2::new(0.8, -0.6));
    let field =
        opensh_ocean::WaveField::new(opensh_ocean::OceanParams::new(sea), 1).expect("field");
    field.evaluate(60.0, 4)
}

fn ocean_frame(grids: &opensh_ocean::FieldGrids, wind: f32) -> OceanFrame<'_> {
    OceanFrame {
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
        origin: glam::DVec2::new(2_500_000.0, -700_000.0),
        sea_level: 0.0,
        wind_speed: wind,
    }
}

/// The sea with the sun at `elevation` (degrees) in the south, seen from `eye` looking
/// towards the sun's azimuth and `pitch` degrees up; with and without the shafts.
fn shafts_pair(elevation: f32, eye: Vec3, pitch: f32) -> Option<(RgbaImage, RgbaImage)> {
    let mut r = renderer_manual_no_bloom()?;
    let grids = ocean_grids(6.0);
    r.set_ocean(Some(&ocean_frame(&grids, 6.0))).unwrap();
    let sun = sun_direction(180.0, elevation);
    let scene = r
        .upload_scene(&SceneDesc {
            lighting: Lighting::daylight(sun, SkyDesc::default()),
            ..Default::default()
        })
        .unwrap();
    let flat = Vec3::new(sun.x, 0.0, sun.z)
        .try_normalize()
        .unwrap_or(Vec3::NEG_Z);
    let (s, c) = pitch.to_radians().sin_cos();
    let cam = Camera::look_at(
        eye,
        eye + (flat * c + Vec3::Y * s) * 50.0,
        DEFAULT_FOV_Y,
        0.5,
        10_000.0,
    );
    let (w, h) = (160, 90);
    r.set_sun_shaft_settings(SunShaftSettings::OFF);
    let off = r.render_image(&scene.frame(cam), w, h).unwrap();
    r.set_sun_shaft_settings(SunShaftSettings::HIGH);
    let on = r.render_image(&scene.frame(cam), w, h).unwrap();
    Some((off, on))
}

/// Per pixel luma difference `on − off`.
fn differences(off: &RgbaImage, on: &RgbaImage) -> Vec<f32> {
    (0..off.height)
        .flat_map(|y| (0..off.width).map(move |x| (x, y)))
        .map(|(x, y)| luma(on.pixel(x, y)) - luma(off.pixel(x, y)))
        .collect()
}

#[test]
fn gpu_under_water_sun_shafts_by_day_only() {
    // Daylight at periscope depth, looking up towards the sun: bright and dim columns, the
    // picture's mean nearly kept (the shafts move the water's light about).
    let Some((off, on)) = shafts_pair(55.0, Vec3::new(0.0, -12.0, 0.0), 25.0) else {
        return;
    };
    let d = differences(&off, &on);
    let brighter = d.iter().filter(|v| **v > 1.5).count();
    let darker = d.iter().filter(|v| **v < -1.5).count();
    let mean = d.iter().sum::<f32>() / d.len() as f32;
    let mean_off = (0..off.height)
        .flat_map(|y| (0..off.width).map(move |x| (x, y)))
        .map(|(x, y)| luma(off.pixel(x, y)))
        .sum::<f32>()
        / d.len() as f32;
    eprintln!(
        "shafts: {brighter} brighter, {darker} darker of {}; mean {mean:.2} on {mean_off:.1}",
        d.len()
    );
    assert!(brighter * 10 > d.len(), "too few lit columns: {brighter}");
    assert!(darker * 20 > d.len(), "too few dim gaps: {darker}");
    assert!(mean.abs() < 0.1 * mean_off, "the mean moved: {mean}");

    // At night nothing is drawn: the frames match byte for byte.
    let Some((off, on)) = shafts_pair(-12.0, Vec3::new(0.0, -12.0, 0.0), 25.0) else {
        return;
    };
    assert_eq!(off.pixels, on.pixels, "no shafts at night");

    // Nor above the water.
    let Some((off, on)) = shafts_pair(55.0, Vec3::new(0.0, 15.0, 0.0), -20.0) else {
        return;
    };
    assert_eq!(off.pixels, on.pixels, "no shafts above the water");
}
