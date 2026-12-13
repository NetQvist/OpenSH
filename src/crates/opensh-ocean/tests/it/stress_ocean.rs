//! Perf group `stress_ocean_*` (ADR 0015): FFT evaluation and direct sampling timings.
//! Run: `cargo test -p opensh-ocean --release -- --ignored --nocapture stress_ocean`.

use glam::DVec2;
use opensh_ocean::{
    CascadeConfig, OceanParams, SamplerBudget, SeaState, SurfaceSampler, WaveField,
};
use std::time::{Duration, Instant};

/// Best of `reps` runs of `f`, divided by `per` (min filters out load from other processes).
fn best(reps: usize, per: u32, mut f: impl FnMut()) -> Duration {
    (0..reps)
        .map(|_| {
            let t0 = Instant::now();
            f();
            t0.elapsed() / per
        })
        .min()
        .unwrap_or_default()
}

fn params(resolution: usize) -> OceanParams {
    let mut p = OceanParams::new(SeaState::wind(10.0, DVec2::new(1.0, 0.4)));
    for c in &mut p.cascades {
        *c = CascadeConfig { resolution, ..*c };
    }
    p
}

fn time_evaluate(resolution: usize) {
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    let t0 = Instant::now();
    let field = WaveField::new(params(resolution), 1).unwrap();
    let build = t0.elapsed();
    let mut grids = field.new_grids();
    for &th in &[1, threads] {
        let mut f = 0.0;
        let per = best(30, 1, || {
            f += 1.0 / 60.0;
            field.evaluate_into(f, &mut grids, th);
        });
        println!(
            "stress_ocean {resolution}²×{} cascades: build {build:?}, evaluate {per:?}/frame with {th} thread(s)",
            field.params().cascades.len()
        );
    }
}

#[test]
#[ignore]
fn stress_ocean_fft_256() {
    time_evaluate(256);
}

#[test]
#[ignore]
fn stress_ocean_fft_512() {
    time_evaluate(512);
}

#[test]
#[ignore]
fn stress_ocean_direct_sampling() {
    let field = WaveField::new(params(256), 1).unwrap();
    for budget in [
        SamplerBudget::default(),
        SamplerBudget {
            variance_fraction: 0.95,
            max_components: 256,
        },
    ] {
        let t0 = Instant::now();
        let sampler = SurfaceSampler::new(&field, budget);
        let build = t0.elapsed();
        let points = 1000;
        let at = sampler.at(123.4);
        let mut acc = 0.0f32;
        let per = best(10, points, || {
            for i in 0..points {
                acc += at
                    .sample(DVec2::new(f64::from(i) * 3.7, f64::from(i) * 1.3))
                    .height;
            }
        });
        let per_ref = best(10, points, || {
            for i in 0..points {
                acc += at
                    .sample_reference(DVec2::new(f64::from(i) * 3.7, f64::from(i) * 1.3))
                    .height;
            }
        });
        println!(
            "stress_ocean direct: {} components ({:.2} % variance, RMS error {:.3} m), build {build:?}, sample {per:?}/point (with inversion), {per_ref:?}/point at a reference point [{acc:.1}]",
            sampler.len(),
            100.0 * sampler.kept_fraction(),
            sampler.rms_height_error()
        );
    }
}

#[test]
#[ignore]
fn stress_ocean_sampler_budget_table() {
    for wind in [3.0, 5.0, 10.0, 15.0] {
        let mut p = OceanParams::new(SeaState::wind(wind, DVec2::X));
        p.choppiness = 1.0;
        let field = WaveField::new(p, 1).unwrap();
        let hs = field.spectrum().significant_height();
        let row: Vec<String> = [256, 512, 1024, 2048, 4096]
            .iter()
            .map(|&max_components| {
                let s = SurfaceSampler::new(
                    &field,
                    SamplerBudget {
                        variance_fraction: 1.0,
                        max_components,
                    },
                );
                format!(
                    "{max_components}: {:.1} % / {:.1} % H_s",
                    100.0 * s.kept_fraction(),
                    100.0 * s.rms_height_error() / hs
                )
            })
            .collect();
        println!(
            "stress_ocean budget wind {wind} m/s (H_s {hs:.2} m): {}",
            row.join(", ")
        );
    }
}
