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

#[test]
fn gpu_graphics_interface_filters_and_crisp_text() {
    use opensh_render::mipmap::MipLevel;
    use opensh_render::{UiCommand, UiFilter, UiFrame, UiRect, ui2d};
    let Some(mut r) = renderer() else { return };
    // An 8×8 white disc with an anti-aliased rim (coverage in alpha), drawn 6× magnified.
    let n = 8u32;
    let pixels: Vec<u8> = (0..n * n)
        .flat_map(|i| {
            let (x, y) = ((i % n) as f32 + 0.5 - 4.0, (i / n) as f32 + 0.5 - 4.0);
            let a = (3.0 - (x * x + y * y).sqrt() + 0.5).clamp(0.0, 1.0);
            [255, 255, 255, (a * 255.0).round() as u8]
        })
        .collect();
    let tex = r
        .add_ui_texture(&[MipLevel {
            width: n,
            height: n,
            pixels,
        }])
        .unwrap();
    let (w, h) = (64, 64);
    let cmds = [UiCommand::Image {
        texture: tex,
        src: UiRect::new(0.0, 0.0, n as f32, n as f32),
        dst: UiRect::new(8.0, 8.0, 48.0, 48.0),
        tint: [255; 4],
        clip: None,
    }];
    let draw = |r: &mut Renderer, g: GraphicsSettings| {
        r.set_graphics(g);
        r.set_ui(Some(&UiFrame {
            width: w,
            height: h,
            commands: &cmds,
        }))
        .unwrap();
        r.render_image(&ui2d::blank_frame(), w, h).unwrap()
    };
    // Partly covered pixels (neither black nor full white) on the rim.
    let soft = |img: &RgbaImage| {
        img.pixels
            .chunks_exact(4)
            .filter(|p| p[0] > 20 && p[0] < 235)
            .count()
    };
    let d = GraphicsSettings::default();
    let smooth = draw(&mut r, d);
    let edges = draw(
        &mut r,
        GraphicsSettings {
            ui_filter: UiFilter::Edges,
            ..d
        },
    );
    let pixels = draw(
        &mut r,
        GraphicsSettings {
            ui_filter: UiFilter::Pixels,
            ..d
        },
    );
    // The filters agree on the picture, differ at the rim.
    let (max, mean) = compare(&smooth, &edges);
    assert!(max > 0 && mean.abs() < 2.0, "edges: max {max}, mean {mean}");
    // Sharp bilinear squares off the small disc: a few levels darker on average.
    let (max, mean) = compare(&smooth, &pixels);
    assert!(
        max > 0 && mean.abs() < 10.0,
        "pixels: max {max}, mean {mean}"
    );
    // Crisp text only for a texture marked as a font atlas: then the rim is about one
    // pixel wide instead of about the magnification.
    let crisp = GraphicsSettings {
        crisp_text: true,
        ..d
    };
    assert_eq!(
        soft(&draw(&mut r, crisp)),
        soft(&smooth),
        "unmarked: unchanged"
    );
    assert!(r.set_ui_texture_text(tex, true));
    let sharp = draw(&mut r, crisp);
    assert!(
        soft(&sharp) * 2 < soft(&smooth),
        "crisp rim {} vs soft {}",
        soft(&sharp),
        soft(&smooth)
    );
    // Sharpening needs the compose pass and leaves a UI-only frame's interface alone.
    let sharpened = draw(&mut r, GraphicsSettings { sharpen: 1.0, ..d });
    let (max, _) = compare(&smooth, &sharpened);
    assert!(max <= 3, "the interface is not sharpened (max {max})");
}
