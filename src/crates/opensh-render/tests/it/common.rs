//! Helpers shared by the modules of this binary: the headless renderer (skipping without an
//! adapter) and pixel measures.

use opensh_render::{
    BloomSettings, ExposureSettings, RenderError, Renderer, RendererOptions, RgbaImage,
};

/// A default renderer, or `None` (with a message) when no GPU adapter is available.
pub fn renderer() -> Option<Renderer> {
    renderer_with(|_| {})
}

/// As [`renderer`], with a fixed (manual) exposure: frames compare pixel for pixel, whatever
/// came before.
pub fn renderer_manual() -> Option<Renderer> {
    renderer_with(|r| r.set_exposure_settings(ExposureSettings::MANUAL))
}

/// As [`renderer_manual`] and with no glare: what changes in a frame is only what the test
/// changed, not bloom spill.
pub fn renderer_manual_no_bloom() -> Option<Renderer> {
    renderer_with(|r| {
        r.set_exposure_settings(ExposureSettings::MANUAL);
        r.set_bloom_settings(BloomSettings::OFF);
    })
}

fn renderer_with(setup: impl FnOnce(&mut Renderer)) -> Option<Renderer> {
    match Renderer::new(RendererOptions::default()) {
        Ok(mut r) => {
            setup(&mut r);
            Some(r)
        }
        Err(RenderError::NoAdapter(why)) => {
            eprintln!("skipping GPU test: {why}");
            None
        }
        Err(e) => panic!("renderer setup failed: {e}"),
    }
}

/// Rec. 709 luma of an RGBA pixel (0..255).
pub fn luma(p: [u8; 4]) -> f32 {
    0.2126 * f32::from(p[0]) + 0.7152 * f32::from(p[1]) + 0.0722 * f32::from(p[2])
}

/// Mean luma of the pixels `x0..x1` by `y0..y1`.
pub fn mean_luminance(img: &RgbaImage, x0: u32, y0: u32, x1: u32, y1: u32) -> f32 {
    let mut sum = 0.0;
    for y in y0..y1 {
        for x in x0..x1 {
            sum += luma(img.pixel(x, y));
        }
    }
    sum / ((x1 - x0) * (y1 - y0)) as f32
}

/// Mean luma of the whole image.
pub fn mean_luma(img: &RgbaImage) -> f32 {
    mean_luminance(img, 0, 0, img.width, img.height)
}
