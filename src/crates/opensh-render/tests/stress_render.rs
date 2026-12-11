//! Render timings (`instructions/testing.md`, tier "stress"): `#[ignore]`, run with
//! `cargo test -p opensh-render --release --test stress_render -- --ignored --nocapture`.
//! Skips without a GPU adapter.

use std::time::Instant;

use opensh_render::camera::{DEFAULT_FOV_Y, Orbit};
use opensh_render::exposure::ExposureSettings;
use opensh_render::{RenderError, Renderer, RendererOptions, demo};

/// Average frame + readback time of the demo at 1920×1080, manual vs auto exposure (the
/// difference is the cost of the histogram and reduction passes).
#[test]
#[ignore]
fn stress_render_exposure_cost() {
    let mut r = match Renderer::new(RendererOptions::default()) {
        Ok(r) => r,
        Err(RenderError::NoAdapter(why)) => {
            eprintln!("skipping: {why}");
            return;
        }
        Err(e) => panic!("{e}"),
    };
    let scene = r.upload_scene(&demo::demo_scene()).unwrap();
    let cam = Orbit::frame(scene.bounds, 0.3, 0.5, DEFAULT_FOV_Y, 16.0 / 9.0)
        .camera(scene.bounds.radius());
    let frame = scene.frame(cam);
    let time = |r: &mut Renderer, settings: ExposureSettings| {
        r.set_exposure_settings(settings);
        r.render_image(&frame, 1920, 1080).unwrap();
        let n = 100;
        let t = Instant::now();
        for _ in 0..n {
            r.render_image(&frame, 1920, 1080).unwrap();
        }
        t.elapsed().as_secs_f64() * 1e3 / f64::from(n)
    };
    // Interleaved rounds against drift; the best round of each counts.
    let (mut manual, mut auto) = (f64::MAX, f64::MAX);
    for _ in 0..3 {
        manual = manual.min(time(&mut r, ExposureSettings::MANUAL));
        auto = auto.min(time(&mut r, ExposureSettings::AUTO));
    }
    eprintln!(
        "1920x1080 demo, frame + readback: manual {manual:.3} ms, auto {auto:.3} ms \
         (exposure passes ≈ {:.3} ms)",
        auto - manual
    );
}

/// Ocean cost at 1920×1080: frame + readback with and without the sea (looking over it
/// from 10 m at noon), per grid quality, and the per-frame `set_ocean` cost (CPU mips,
/// foam threshold and texture upload of 3 × 256² × 2 grids).
#[test]
#[ignore]
fn stress_render_ocean_cost() {
    use glam::{DVec2, Vec3};
    use opensh_render::camera::Camera;
    use opensh_render::sky::sun_direction;
    use opensh_render::{Lighting, OceanCascade, OceanFrame, OceanSettings, SceneDesc, SkyDesc};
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
        origin: DVec2::new(1.0e6, 2.0e5),
        sea_level: 0.0,
        wind_speed: 10.0,
    };
    let scene = r
        .upload_scene(&SceneDesc {
            lighting: Lighting::daylight(sun_direction(160.0, 60.0), SkyDesc::default()),
            ..Default::default()
        })
        .unwrap();
    let cam = Camera::look_at(
        Vec3::new(0.0, 10.0, 0.0),
        Vec3::new(0.0, 8.0, -100.0),
        DEFAULT_FOV_Y,
        0.5,
        100_000.0,
    );
    let desc = scene.frame(cam);
    let time = |r: &mut Renderer| {
        r.render_image(&desc, 1920, 1080).unwrap();
        let n = 50;
        let t = Instant::now();
        for _ in 0..n {
            r.render_image(&desc, 1920, 1080).unwrap();
        }
        t.elapsed().as_secs_f64() * 1e3 / f64::from(n)
    };
    let mut off = f64::MAX;
    let mut on = [f64::MAX; 3];
    let qualities = [256, 512, 1024];
    for _ in 0..3 {
        r.set_ocean(None).unwrap();
        off = off.min(time(&mut r));
        r.set_ocean(Some(&frame)).unwrap();
        for (i, segments) in qualities.iter().enumerate() {
            r.set_ocean_settings(OceanSettings {
                segments: *segments,
                ..Default::default()
            });
            on[i] = on[i].min(time(&mut r));
        }
    }
    let triangles = r.last_frame_stats().ocean_triangles;
    let n = 50;
    let t = Instant::now();
    for _ in 0..n {
        r.set_ocean(Some(&frame)).unwrap();
    }
    let upload = t.elapsed().as_secs_f64() * 1e3 / f64::from(n);
    eprintln!(
        "1920x1080 sea, frame + readback: no ocean {off:.3} ms; ocean 256 segments {:.3} ms, \
         512 {:.3} ms, 1024 {:.3} ms ({triangles} triangles at 1024); set_ocean {upload:.3} ms \
         ({:?})",
        on[0],
        on[1],
        on[2],
        r.ocean_texture_format()
    );
}
