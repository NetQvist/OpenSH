//! Shared helpers of the interface tests: GPU-vs-CPU comparison here, data sets in [`data`].

pub mod data;

use opensh_render::{RenderError, Renderer, RendererOptions, RgbaImage};

/// A headless renderer with deterministic settings, or `None` (with a message) without
/// a GPU adapter.
pub fn renderer() -> Option<Renderer> {
    match Renderer::new(RendererOptions::default()) {
        Ok(mut r) => {
            r.set_bloom_settings(opensh_render::BloomSettings::OFF);
            r.set_exposure_settings(opensh_render::ExposureSettings::MANUAL);
            Some(r)
        }
        Err(RenderError::NoAdapter(why)) => {
            eprintln!("skipping GPU test: {why}");
            None
        }
        Err(e) => panic!("renderer setup failed: {e}"),
    }
}

/// Writes a rendered image as PNG or JPEG (by extension), creating the folder.
pub fn save_image(path: &std::path::Path, img: &RgbaImage) -> Result<(), impl std::fmt::Debug> {
    opensh_testkit::save_image(path, img.width, img.height, &img.pixels)
}

/// Differences of two same-sized images over RGB.
#[derive(Debug, Clone, Copy)]
pub struct Diff {
    /// Mean absolute difference (0–255).
    pub mean: f64,
    /// Largest difference of one channel.
    pub max: u8,
    /// Share of pixels with a channel off by more than 2.
    pub off: f64,
    /// Peak signal-to-noise ratio in dB (infinite when identical).
    pub psnr: f64,
}

/// Compares two images over RGB.
pub fn diff(a: &RgbaImage, b: &RgbaImage) -> Diff {
    assert_eq!((a.width, a.height), (b.width, b.height));
    let (mut sum, mut sq, mut max, mut off) = (0u64, 0u64, 0u8, 0usize);
    for (p, q) in a.pixels.chunks_exact(4).zip(b.pixels.chunks_exact(4)) {
        let mut worst = 0;
        for c in 0..3 {
            let d = p[c].abs_diff(q[c]);
            sum += u64::from(d);
            sq += u64::from(d) * u64::from(d);
            worst = worst.max(d);
        }
        max = max.max(worst);
        off += usize::from(worst > 2);
    }
    let n = (a.width as usize * a.height as usize) as f64;
    let mse = sq as f64 / (n * 3.0);
    Diff {
        mean: sum as f64 / (n * 3.0),
        max,
        off: off as f64 / n,
        psnr: if mse == 0.0 {
            f64::INFINITY
        } else {
            10.0 * (255.0f64 * 255.0 / mse).log10()
        },
    }
}
