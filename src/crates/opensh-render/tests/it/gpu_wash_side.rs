//! Regression for the hull wash seen broadside from the waterline (`documentation/rendering/effects.md`,
//! "Effects", "Wakes", "Hull wash"): the white water heaped against a fast hull reads as a
//! ragged low bank, not a picket fence of thin upright streaks. Once every stretched quad
//! came out shorter than it was wide (its on-screen axis pointed backwards), so side-on the
//! wash was a row of tall grey slivers along the hull and behind the stern. No hull model is
//! drawn: the particles over the sea are measured (with the wash minus without). Skips
//! cleanly without a GPU adapter.

use glam::{DVec2, Vec3, Vec4};
use opensh_render::camera::{Camera, DEFAULT_FOV_Y};
use opensh_render::exposure::ExposureSettings;
use opensh_render::sky::sun_direction;
use opensh_render::{
    EffectsFrame, EffectsSettings, Lighting, OceanCascade, OceanFrame, RenderError, Renderer,
    RendererOptions, RgbaImage, SceneDesc, SkyDesc, Wake, WakeKind,
};

const WIDTH: u32 = 1024;
const HEIGHT: u32 = 384;
/// A 67 m boat with a 6.2 m beam at 15 kn, centre at the origin, heading north (−Z).
const LENGTH: f32 = 67.0;
const BEAM: f32 = 6.2;
const SPEED: f32 = 7.7;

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

/// Broadside from the starboard side, eye 1.5 m above the sea, 45 m off the hull.
fn camera() -> Camera {
    Camera::look_at(
        Vec3::new(45.0, 1.5, 10.0),
        Vec3::new(0.0, 1.5, 10.0),
        DEFAULT_FOV_Y,
        0.5,
        100_000.0,
    )
}

fn render(r: &mut Renderer) -> RgbaImage {
    let lighting = Lighting::daylight(sun_direction(200.0, 35.0), SkyDesc::default());
    let up = r
        .upload_scene(&SceneDesc {
            lighting,
            ..Default::default()
        })
        .unwrap();
    let img = r.render_image(&up.frame(camera()), WIDTH, HEIGHT).unwrap();
    r.release_scene(up);
    img
}

/// Screen row of the point at height `y` over the hull's starboard waterline.
fn row_of(y: f32) -> f32 {
    let clip = camera().view_projection(WIDTH as f32 / HEIGHT as f32)
        * Vec4::new(0.5 * BEAM, y, 10.0, 1.0);
    let ndc = clip.truncate() / clip.w;
    (0.5 - ndc.y * 0.5) * HEIGHT as f32
}

fn luma(p: [u8; 4]) -> f32 {
    0.2126 * f32::from(p[0]) + 0.7152 * f32::from(p[1]) + 0.0722 * f32::from(p[2])
}

#[test]
fn gpu_wash_seen_broadside_is_no_picket_fence() {
    let Some(mut r) = renderer() else { return };
    r.set_exposure_settings(ExposureSettings::MANUAL);
    // A light breeze: a well-defined waterline.
    let sea = opensh_ocean::SeaState::wind(4.0, DVec2::new(0.6, 0.8));
    let field =
        opensh_ocean::WaveField::new(opensh_ocean::OceanParams::new(sea), 3).expect("field");
    let grids = field.evaluate(40.0, 4);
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
        origin: DVec2::new(1_200_000.0, -300_000.0),
        sea_level: 0.0,
        wind_speed: 4.0,
    }))
    .unwrap();
    let wakes = [Wake {
        position: Vec3::ZERO,
        heading: 0.0,
        speed: SPEED,
        beam: BEAM,
        length: LENGTH,
        kind: WakeKind::Hull,
        trail: &[],
    }];
    r.set_effects(Some(&EffectsFrame {
        time: 40.0,
        wakes: &wakes,
        ..EffectsFrame::default()
    }));
    r.set_effects_settings(EffectsSettings {
        particles: false,
        ..EffectsSettings::default()
    });
    let without = render(&mut r);
    r.set_effects_settings(EffectsSettings::default());
    let with = render(&mut r);

    // Above the waterline band (from 0.6 m up), per column: how many rows the wash
    // brightens clearly, and the summed brightening.
    let top = row_of(8.0).max(0.0) as u32;
    let band = row_of(0.6) as u32;
    assert!(
        top + 20 < band && band < HEIGHT,
        "test geometry: {top} {band}"
    );
    let mut extent = vec![0.0f32; WIDTH as usize];
    for x in 0..WIDTH {
        for y in top..band {
            if luma(with.pixel(x, y)) - luma(without.pixel(x, y)) > 12.0 {
                extent[x as usize] += 1.0;
            }
        }
    }
    let covered = extent.iter().filter(|&&e| e > 0.0).count();
    assert!(
        covered > 100,
        "the wash shows above the waterline: {covered} columns"
    );

    // A thin upright streak is a column far taller than the columns a few pixels to
    // either side. Count such isolated peaks.
    let w = WIDTH as usize;
    let mean = |a: usize, b: usize| extent[a..b].iter().sum::<f32>() / (b - a) as f32;
    let peaks: Vec<usize> = (10..w - 10)
        .filter(|&i| {
            let e = extent[i];
            e >= 6.0 && mean(i - 9, i - 3) < 0.4 * e && mean(i + 4, i + 10) < 0.4 * e
        })
        .collect();
    eprintln!(
        "wash above the band: {covered} columns, tallest {:.0} px, {} isolated peaks",
        extent.iter().fold(0.0f32, |m, &e| m.max(e)),
        peaks.len()
    );
    assert!(
        peaks.len() * 100 <= covered,
        "{} thin upright streaks over {covered} columns (first at {:?})",
        peaks.len(),
        &peaks[..peaks.len().min(8)]
    );
}
