//! Regression for wake patch edges (`documentation/rendering/effects/README.md`, "Effects"): the bow wave
//! and the trail fade to nothing at their boundaries, so the sea ahead of the stem is
//! untouched by a hull's wake (a straight-edged foam patch there was once reported).
//! Skips cleanly without a GPU adapter.

use glam::{DVec2, Vec3};
use opensh_render::camera::{Camera, DEFAULT_FOV_Y};
use opensh_render::exposure::ExposureSettings;
use opensh_render::sky::sun_direction;
use opensh_render::{
    EffectsFrame, EffectsSettings, Lighting, OceanCascade, OceanFrame, RenderError, Renderer,
    RendererOptions, RgbaImage, SceneDesc, SkyDesc, Wake, WakeKind,
};

fn renderer() -> Option<Renderer> {
    match Renderer::new(RendererOptions::default()) {
        Ok(r) => Some(r),
        Err(RenderError::NoAdapter(why)) => {
            eprintln!("skipping GPU test: {why}");
            None
        }
        Err(e) => panic!("renderer setup failed: {e}"),
    }
}

const HEIGHT: u32 = 216;
const WIDTH: u32 = 384;

fn render(r: &mut Renderer) -> RgbaImage {
    let camera = Camera::look_at(
        Vec3::new(0.0, 60.0, 0.0),
        Vec3::new(0.0, 0.0, -200.0),
        DEFAULT_FOV_Y,
        0.5,
        100_000.0,
    );
    let lighting = Lighting::daylight(sun_direction(160.0, 50.0), SkyDesc::default());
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

/// Screen row of the sea point `d` m ahead of the camera (camera 60 m up, pitched at 200 m).
fn row_at(d: f32) -> f32 {
    let pitch = (60.0f32 / 200.0).atan();
    let below = (60.0f32 / d).atan();
    HEIGHT as f32 * 0.5 * (1.0 + (below - pitch).tan() / (0.5 * DEFAULT_FOV_Y).tan())
}

#[test]
fn gpu_wake_leaves_the_sea_ahead_of_the_stem_untouched() {
    let Some(mut r) = renderer() else { return };
    r.set_exposure_settings(ExposureSettings::MANUAL);
    let sea = opensh_ocean::SeaState::wind(3.0, DVec2::new(0.8, -0.6));
    let field =
        opensh_ocean::WaveField::new(opensh_ocean::OceanParams::new(sea), 1).expect("field");
    let grids = field.evaluate(60.0, 4);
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
        origin: DVec2::new(2_500_000.0, -700_000.0),
        sea_level: 0.0,
        wind_speed: 3.0,
    }))
    .unwrap();
    let without = {
        r.set_effects_settings(EffectsSettings {
            wakes: false,
            ..EffectsSettings::default()
        });
        render(&mut r)
    };
    // Kelvin waves (a slope term spread over the whole sea) are a separate effect.
    r.set_effects_settings(EffectsSettings {
        kelvin_waves: false,
        ..EffectsSettings::default()
    });
    // Hull centre 250 m out, 90 m long heading −Z: the stem is at 295 m.
    let wakes = [Wake {
        position: Vec3::new(0.0, 0.0, -250.0),
        heading: 0.0,
        speed: 9.0,
        beam: 9.0,
        length: 90.0,
        kind: WakeKind::Hull,
        hull_strip: None,
        bow_spray: None,
        trail: &[],
    }];
    r.set_effects(Some(&EffectsFrame {
        time: 10.0,
        wakes: &wakes,
        ..EffectsFrame::default()
    }));
    let with = render(&mut r);
    assert_ne!(without, with, "the wake shows");
    // Rows of the sea more than 0.2 L beyond the stem (313 m and further) are identical,
    //
    let limit = row_at(325.0).max(0.0) as u32;
    assert!(limit > 4, "test geometry: {limit}");
    let mut changed = 0;
    let mut maxd = 0u8;
    let (mut x0, mut x1, mut y0, mut y1) = (u32::MAX, 0, u32::MAX, 0);
    for y in 0..limit {
        for x in 0..WIDTH {
            let (a, b) = (without.pixel(x, y), with.pixel(x, y));
            // One level of rounding noise is allowed (the pipeline differs by a uniform).
            if (0..3).any(|i| a[i].abs_diff(b[i]) > 2) {
                maxd = (0..3).map(|i| a[i].abs_diff(b[i])).fold(maxd, u8::max);
                changed += 1;
                (x0, x1, y0, y1) = (x0.min(x), x1.max(x), y0.min(y), y1.max(y));
            }
        }
    }
    assert_eq!(
        changed, 0,
        "{changed} pixels differ ahead of the stem: x {x0}..{x1}, y {y0}..{y1} of {limit}, max {maxd}"
    );
}

/// The wake's foam seen from under the water (`documentation/rendering/effects/wakes.md`,
/// "Foam from below"): a pale sheet over the dark surface outside Snell's window, in the
/// look's colour from below, a little brighter than the surface round it (not a sheet:
/// `UNDERSIDE_FOAM_COVER`, `UNDERSIDE_FOAM_OVER_WATER`).
#[test]
fn gpu_wake_foam_shows_pale_from_below() {
    let Some(mut r) = renderer() else { return };
    r.set_exposure_settings(ExposureSettings::MANUAL);
    let sea = opensh_ocean::SeaState::wind(3.0, DVec2::new(0.8, -0.6));
    let field =
        opensh_ocean::WaveField::new(opensh_ocean::OceanParams::new(sea), 1).expect("field");
    let grids = field.evaluate(60.0, 4);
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
        origin: DVec2::new(2_500_000.0, -700_000.0),
        sea_level: 0.0,
        wind_speed: 3.0,
    }))
    .unwrap();
    // Six metres down, looking up along the trail at the surface tens of metres off.
    let render_below = |r: &mut Renderer| {
        let camera = Camera::look_at(
            Vec3::new(0.0, -6.0, 0.0),
            Vec3::new(0.0, 0.0, -60.0),
            DEFAULT_FOV_Y,
            0.5,
            100_000.0,
        );
        let lighting = Lighting::daylight(sun_direction(160.0, 50.0), SkyDesc::default());
        let up = r
            .upload_scene(&SceneDesc {
                lighting,
                ..Default::default()
            })
            .unwrap();
        let img = r.render_image(&up.frame(camera), WIDTH, HEIGHT).unwrap();
        r.release_scene(up);
        img
    };
    r.set_effects_settings(EffectsSettings {
        wakes: false,
        ..EffectsSettings::default()
    });
    let without = render_below(&mut r);
    r.set_effects_settings(EffectsSettings {
        kelvin_waves: false,
        ..EffectsSettings::default()
    });
    // A hull 150 m ahead heading away: its trail runs back over the camera.
    let wakes = [Wake {
        position: Vec3::new(0.0, 0.0, -150.0),
        heading: 0.0,
        speed: 8.0,
        beam: 9.0,
        length: 90.0,
        kind: WakeKind::Hull,
        hull_strip: None,
        bow_spray: None,
        trail: &[],
    }];
    r.set_effects(Some(&EffectsFrame {
        time: 10.0,
        wakes: &wakes,
        ..EffectsFrame::default()
    }));
    let with = render_below(&mut r);
    let lum =
        |p: [u8; 4]| 0.2126 * f32::from(p[0]) + 0.7152 * f32::from(p[1]) + 0.0722 * f32::from(p[2]);
    // The middle column band above the horizon line of the view (the surface overhead).
    let (mut brighter, mut darker) = (0, 0);
    for y in 0..HEIGHT / 2 {
        for x in WIDTH * 2 / 5..WIDTH * 3 / 5 {
            let d = lum(with.pixel(x, y)) - lum(without.pixel(x, y));
            // (A subtle mottle: a level or more on a surface of about 17 of 255.)
            if d > 0.9 {
                brighter += 1;
            } else if d < -0.9 {
                darker += 1;
            }
        }
    }
    assert!(
        brighter > 200,
        "the foam shows from below: {brighter} brighter, {darker} darker"
    );
    assert!(brighter > darker, "{brighter} brighter, {darker} darker");
}
