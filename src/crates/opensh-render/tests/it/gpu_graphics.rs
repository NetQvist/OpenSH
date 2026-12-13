//! Display quality settings (`opensh_render::graphics`): the compose pass, render scale,
//! gamma, FXAA and anisotropy on a headless frame. Skips without a GPU adapter.

use opensh_render::camera::{DEFAULT_FOV_Y, Orbit};
use opensh_render::exposure::ExposureSettings;
use opensh_render::{
    GraphicsSettings, PostAa, RenderError, Renderer, RendererOptions, RgbaImage, demo,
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

/// Largest channel difference and mean luma of `b` minus `a`.
fn compare(a: &RgbaImage, b: &RgbaImage) -> (u8, f64) {
    let max = a
        .pixels
        .iter()
        .zip(&b.pixels)
        .map(|(x, y)| x.abs_diff(*y))
        .max()
        .unwrap_or(0);
    let sum = |i: &RgbaImage| i.pixels.iter().map(|&v| f64::from(v)).sum::<f64>();
    (max, (sum(b) - sum(a)) / a.pixels.len() as f64)
}

#[test]
fn gpu_graphics_compose_scale_gamma_and_anisotropy() {
    let Some(mut r) = renderer() else { return };
    r.set_exposure_settings(ExposureSettings::MANUAL);
    let scene = r.upload_scene(&demo::demo_scene()).unwrap();
    let cam = Orbit::frame(scene.bounds, 0.3, 0.5, DEFAULT_FOV_Y, 4.0 / 3.0)
        .camera(scene.bounds.radius());
    let frame = scene.frame(cam);
    let (w, h) = (160, 120);
    let base = r.render_image(&frame, w, h).unwrap();
    let defaults = r.graphics();
    assert!(!defaults.needs_compose());

    // Through the compose pass at gamma ≈ 1: the 8-bit hand-over changes at most a step.
    r.set_graphics(GraphicsSettings {
        gamma: 1.002,
        ..defaults
    });
    let composed = r.render_image(&frame, w, h).unwrap();
    let (max, _) = compare(&base, &composed);
    assert!(max <= 3, "compose at gamma 1 changes pixels by {max}");

    // Half scale: the output keeps its size; the picture stays close on average.
    r.set_graphics(GraphicsSettings {
        render_scale: 0.5,
        ..defaults
    });
    let half = r.render_image(&frame, w, h).unwrap();
    assert_eq!((half.width, half.height), (w, h));
    assert!(
        compare(&base, &half).1.abs() < 4.0,
        "half scale shifts the mean"
    );

    // Supersampled with FXAA: still the same picture.
    r.set_graphics(GraphicsSettings {
        render_scale: 2.0,
        post_aa: PostAa::Fxaa,
        ..defaults
    });
    let sharp = r.render_image(&frame, w, h).unwrap();
    assert!(
        compare(&base, &sharp).1.abs() < 4.0,
        "2x + FXAA shifts the mean"
    );

    // Gamma above 1 brightens.
    r.set_graphics(GraphicsSettings {
        gamma: 1.5,
        ..defaults
    });
    let bright = r.render_image(&frame, w, h).unwrap();
    assert!(compare(&base, &bright).1 > 3.0, "gamma 1.5 brightens");

    // New samplers rebind every material; back at the defaults the frame is the same.
    r.set_graphics(GraphicsSettings {
        anisotropy: 1,
        ..defaults
    });
    assert_eq!(r.graphics().anisotropy, 1);
    let flat = r.render_image(&frame, w, h).unwrap();
    assert!(compare(&base, &flat).1.abs() < 2.0);
    r.set_graphics(defaults);
    let again = r.render_image(&frame, w, h).unwrap();
    assert_eq!(base, again, "the defaults draw the frame as before");
}

#[test]
fn gpu_graphics_msaa_counts_are_offered_and_used() {
    let Some(r) = renderer() else { return };
    let offered = r.msaa_supported();
    assert_eq!(offered.first(), Some(&1));
    assert!(offered.contains(&r.msaa_samples()));
    drop(r);
    // An unsupported count falls back to the next lower supported one.
    let r = Renderer::new(RendererOptions {
        msaa_samples: 8,
        ..Default::default()
    })
    .unwrap();
    let best = *offered.iter().filter(|&&n| n <= 8).max().unwrap();
    assert_eq!(r.msaa_samples(), best);
}
