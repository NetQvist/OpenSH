//! Headless visual check (ADR 0015): writes the summed height field and a normal map of the
//! default cascades as PNGs.
//!
//! `cargo run -p opensh-ocean --release --example ocean_png -- <out dir> [wind m/s] [time s]`
//! (e.g. `../tools/local/ocean`).

use glam::DVec2;
use opensh_ocean::{OceanParams, SeaState, WaveField};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    let out = std::path::PathBuf::from(args.get(1).map_or("ocean-out", String::as_str));
    let wind: f64 = args.get(2).map_or(Ok(10.0), |s| s.parse())?;
    let time: f64 = args.get(3).map_or(Ok(0.0), |s| s.parse())?;
    std::fs::create_dir_all(&out)?;
    let field = WaveField::new(
        OceanParams::new(SeaState::wind(wind, DVec2::new(1.0, 0.3))),
        1,
    )?;
    let grids = field.evaluate(time, 8);
    // A 512 m × 512 m window at 0.5 m per pixel, all cascades summed (bilinear).
    let (size, step) = (1024u32, 0.5);
    let samples: Vec<_> = (0..size * size)
        .map(|i| {
            let p = DVec2::new(f64::from(i % size), f64::from(i / size)) * step;
            grids.sample_reference(p)
        })
        .collect();
    let hs = field.spectrum().significant_height() as f32;
    let height = image::GrayImage::from_fn(size, size, |x, y| {
        let h = samples[(y * size + x) as usize].height;
        image::Luma([((0.5 + h / (1.2 * hs)).clamp(0.0, 1.0) * 255.0) as u8])
    });
    let normal = image::RgbImage::from_fn(size, size, |x, y| {
        let s = &samples[(y * size + x) as usize];
        let n = s.normal * 0.5 + 0.5;
        let foam = if s.jacobian < 0.3 { 255 } else { 0 };
        image::Rgb([
            (n.x * 255.0) as u8,
            (n.z * 255.0) as u8,
            foam.max((n.y * 120.0) as u8),
        ])
    });
    height.save(out.join(format!("height_{wind}ms.png")))?;
    normal.save(out.join(format!("normal_{wind}ms.png")))?;
    let folded = samples.iter().filter(|s| s.jacobian < 0.0).count();
    println!(
        "wind {wind} m/s: H_s {hs:.2} m, T_p {:.2} s, folded {:.3} %; wrote {}",
        field.spectrum().peak_period().unwrap_or(0.0),
        100.0 * folded as f64 / samples.len() as f64,
        out.display()
    );
    Ok(())
}
