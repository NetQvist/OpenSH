//! `image-diff`: how two stills differ, in numbers and as a picture
//! (`documentation/rendering/frame-capture.md`, "Comparing two stills").

use std::path::Path;

use anyhow::{Context, Result, ensure};
use image::RgbaImage;

/// How two pictures of one size differ (levels 0..255, the largest channel of a pixel).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Diff {
    /// Mean over all pixels.
    pub mean: f64,
    /// Largest.
    pub max: u8,
    /// Pixels that differ by more than the threshold.
    pub changed: usize,
    /// Share of those.
    pub changed_share: f64,
    /// Their bounds (x, y, width, height).
    pub bounds: Option<[u32; 4]>,
    /// Mean change of brightness, second minus first (Rec. 709 luma).
    pub luma_shift: f64,
}

/// Compares `a` and `b`; `threshold`: the largest difference that counts as none.
pub fn compare(a: &RgbaImage, b: &RgbaImage, threshold: u8) -> Result<Diff> {
    ensure!(
        a.dimensions() == b.dimensions(),
        "the pictures' sizes differ: {:?} and {:?}",
        a.dimensions(),
        b.dimensions()
    );
    let mut d = Diff::default();
    let (mut sum, mut luma) = (0u64, 0.0f64);
    let (mut lo, mut hi) = ((u32::MAX, u32::MAX), (0, 0));
    for ((x, y, p), q) in a.enumerate_pixels().zip(b.pixels()) {
        let m = level(p, q);
        sum += u64::from(m);
        d.max = d.max.max(m);
        for (c, w) in [0.2126, 0.7152, 0.0722].into_iter().enumerate() {
            luma += w * (f64::from(q.0[c]) - f64::from(p.0[c]));
        }
        if m > threshold {
            d.changed += 1;
            lo = (lo.0.min(x), lo.1.min(y));
            hi = (hi.0.max(x), hi.1.max(y));
        }
    }
    let n = (a.width() as f64 * f64::from(a.height())).max(1.0);
    d.mean = sum as f64 / n;
    d.luma_shift = luma / n;
    d.changed_share = d.changed as f64 / n;
    d.bounds = (d.changed > 0).then(|| [lo.0, lo.1, hi.0 - lo.0 + 1, hi.1 - lo.1 + 1]);
    Ok(d)
}

fn level(p: &image::Rgba<u8>, q: &image::Rgba<u8>) -> u8 {
    (0..3).map(|c| p.0[c].abs_diff(q.0[c])).max().unwrap_or(0)
}

/// The differences times `gain` over the darkened first picture: red where the second is
/// darker, green where it is brighter, blue where only the colour changed.
fn picture(a: &RgbaImage, b: &RgbaImage, gain: f32) -> RgbaImage {
    RgbaImage::from_fn(a.width(), a.height(), |x, y| {
        let (p, q) = (a.get_pixel(x, y), b.get_pixel(x, y));
        let sum = |v: &image::Rgba<u8>| v.0[..3].iter().map(|&c| i32::from(c)).sum::<i32>();
        let ground = (sum(p) / 12) as u8;
        let mut out = [ground, ground, ground, 255];
        let m = level(p, q);
        if m > 0 {
            let c = match (sum(q) - sum(p)).signum() {
                -1 => 0,
                1 => 1,
                _ => 2,
            };
            out[c] = out[c].max((f32::from(m) * gain).min(255.0) as u8);
        }
        image::Rgba(out)
    })
}

/// The command: prints the difference as one JSON line, writes the picture to `output`, and
/// fails when the mean difference passes `max_mean`.
pub fn run(
    (first, second): (&Path, &Path),
    output: Option<&Path>,
    gain: f32,
    threshold: u8,
    max_mean: Option<f64>,
) -> Result<()> {
    let open = |p: &Path| -> Result<RgbaImage> {
        Ok(image::open(p)
            .with_context(|| format!("reading {}", p.display()))?
            .to_rgba8())
    };
    let (a, b) = (open(first)?, open(second)?);
    let d = compare(&a, &b, threshold)?;
    println!(
        "{}",
        serde_json::json!({
            "mean": d.mean, "max": d.max, "changed": d.changed,
            "changed_share": d.changed_share, "bounds": d.bounds, "luma_shift": d.luma_shift,
        })
    );
    if let Some(out) = output {
        picture(&a, &b, gain)
            .save(out)
            .with_context(|| format!("writing {}", out.display()))?;
    }
    if let Some(max) = max_mean {
        ensure!(d.mean <= max, "mean difference {:.4} over {max}", d.mean);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_changed_pixel_is_found_and_placed() {
        let a = RgbaImage::from_pixel(4, 2, image::Rgba([10, 20, 30, 255]));
        assert_eq!(compare(&a, &a, 0).unwrap(), Diff::default());
        let mut b = a.clone();
        b.put_pixel(2, 1, image::Rgba([10, 60, 30, 255]));
        let d = compare(&a, &b, 0).unwrap();
        assert_eq!((d.max, d.changed, d.bounds), (40, 1, Some([2, 1, 1, 1])));
        assert!((d.mean - 5.0).abs() < 1e-9 && d.luma_shift > 0.0);
        assert_eq!(compare(&a, &b, 40).unwrap().changed, 0);
        // Brighter: green.
        let p = picture(&a, &b, 4.0);
        assert_eq!(p.get_pixel(2, 1).0[1], 160);
        assert!(compare(&a, &RgbaImage::new(2, 2), 0).is_err());
    }
}
