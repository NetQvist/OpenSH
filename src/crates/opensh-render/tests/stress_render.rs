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
