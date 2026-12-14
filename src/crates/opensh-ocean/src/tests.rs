//! Cross-module tests: FFT grids vs direct sums, energy, periodicity, determinism.

use crate::spectrum::pierson_moskowitz_hs;
use crate::*;
use glam::DVec2;

fn small_params(wind: f64) -> OceanParams {
    let mut p = OceanParams::new(SeaState::wind(wind, DVec2::new(1.0, 0.3)));
    p.cascades = vec![
        CascadeConfig {
            patch_size: 400.0,
            resolution: 64,
        },
        CascadeConfig {
            patch_size: 47.0,
            resolution: 64,
        },
    ];
    p
}

fn bits(g: &FieldGrids) -> Vec<u32> {
    g.cascades
        .iter()
        .flat_map(|c| c.displacement.iter().chain(&c.derivatives))
        .flatten()
        .map(|v| v.to_bits())
        .collect()
}

#[test]
fn direct_sum_equals_fft_at_grid_nodes() {
    // One cascade, so every node is an exact grid point of the whole field.
    let mut p = small_params(10.0);
    p.cascades.truncate(1);
    let field = WaveField::new(p, 42).unwrap();
    let sampler = SurfaceSampler::new(&field, SamplerBudget::ALL);
    assert!((sampler.kept_fraction() - 1.0).abs() < 1e-12);
    let cell = 400.0 / 64.0;
    for time in [0.0, 13.25, 1.0e7 + 0.5] {
        let grids = field.evaluate(time, 1);
        let at = sampler.at(time);
        let mut worst = [0.0f32; 8];
        for (ix, iz) in [(0, 0), (5, 17), (63, 2), (31, 40), (12, 63), (32, 32)] {
            let i = iz * 64 + ix;
            let (d, g, _) = at.texels(DVec2::new(ix as f64 * cell, iz as f64 * cell));
            let grid = [
                grids.cascades[0].displacement[i],
                grids.cascades[0].derivatives[i],
            ];
            for ch in 0..8 {
                let (a, b) = if ch < 4 {
                    (grid[0][ch], d[ch])
                } else {
                    (grid[1][ch - 4], g[ch - 4])
                };
                worst[ch] = worst[ch].max((a - b).abs());
            }
        }
        // Heights are ~1 m, slopes ~0.1: f32 rounding over ~4000 terms.
        assert!(worst.iter().all(|&w| w < 1e-4), "t {time}: {worst:?}");
    }
}

#[test]
fn grid_variance_matches_parseval_and_spectrum() {
    let field = WaveField::new(OceanParams::new(SeaState::wind(10.0, DVec2::X)), 7).unwrap();
    let time = 3.0;
    let grids = field.evaluate(time, 4);
    let t_frac = (time / field.params().loop_period).rem_euclid(1.0);
    let mut realized = 0.0;
    let mut expected = 0.0;
    for (i, c) in grids.cascades.iter().enumerate() {
        // Parseval: mean h² over the patch equals Σ |h̃(k, t)|².
        let cs = &field.cascades[i];
        let n = cs.n;
        let mut sum = 0.0f64;
        for iz in 0..n {
            for ix in 0..n {
                let (j, k) = (iz * n + ix, ((n - iz) % n) * n + (n - ix) % n);
                let a = std::f64::consts::TAU * f64::from(cs.omega_steps[j]) * t_frac;
                let (s, co) = a.sin_cos();
                let (h, m) = (cs.h0[j], cs.h0[k]);
                let re = f64::from(h.re) * co
                    + f64::from(h.im) * s
                    + f64::from(m.re) * co
                    + f64::from(m.im) * s;
                let im = f64::from(h.im) * co - f64::from(h.re) * s - f64::from(m.im) * co
                    + f64::from(m.re) * s;
                if cs.wave_index(ix).is_some() && cs.wave_index(iz).is_some() {
                    sum += re * re + im * im;
                }
            }
        }
        let v = c.height_variance();
        assert!((v - sum).abs() <= 1e-4 * sum, "cascade {i}: {v} vs {sum}");
        realized += field.cascade_realized_variance(i);
        expected += field.cascade_expected_variance(i);
    }
    let m0 = field.spectrum().variance();
    // Discretisation: the cells reproduce the continuous spectrum within a few per cent.
    assert!(
        (expected / m0 - 1.0).abs() < 0.03,
        "expected {expected} vs m0 {m0}"
    );
    // One random realisation: within 15 %.
    assert!(
        (realized / m0 - 1.0).abs() < 0.15,
        "realized {realized} vs m0 {m0}"
    );
    let hs = 4.0 * realized.sqrt();
    let target = pierson_moskowitz_hs(10.0);
    assert!((hs / target - 1.0).abs() < 0.08, "H_s {hs} vs {target}");
}

/// The observed sea (the game's sea, `Fetch::Observed`) at the observed wind steps: `H_s`
/// and peak wavelength as fitted to the original (`documentation/ocean.md`, "Spectrum";
/// `notes/observed/presentation/sea-state.md`), the spectrum and the drawn field carrying
/// them, and higher and shorter than a fully developed sea of the same wind.
#[test]
fn observed_sea_per_wind_step() {
    for (wind, hs, wavelength) in [(3.0, 0.45, 18.0), (10.0, 3.0, 65.0), (15.0, 5.0, 95.0)] {
        assert!((observed_hs(wind) - hs).abs() < 1e-12, "{wind}");
        assert!(
            (observed_peak_wavelength(wind) - wavelength).abs() < 1e-12,
            "{wind}"
        );
        let sea = SeaState::observed(wind, DVec2::new(0.6, 0.8));
        let spectrum = DirectionalSpectrum::new(&sea);
        assert!(
            (spectrum.significant_height() / hs - 1.0).abs() < 0.01,
            "{wind}"
        );
        let period = spectrum.peak_period().unwrap();
        let lambda = crate::spectrum::deep_water_wavelength(period);
        assert!((lambda / wavelength - 1.0).abs() < 0.01, "{wind}: {lambda}");
        // The drawn field (default cascades), averaged over seeds: within 6 %.
        let mut m = 0.0;
        for seed in 1..=4 {
            let field = WaveField::new(OceanParams::new(sea), seed).unwrap();
            m += (0..field.params().cascades.len())
                .map(|i| field.cascade_realized_variance(i))
                .sum::<f64>();
        }
        let drawn = 4.0 * (m / 4.0).sqrt();
        assert!((drawn / hs - 1.0).abs() < 0.06, "{wind}: drawn H_s {drawn}");
        if wind >= 10.0 {
            assert!(hs > pierson_moskowitz_hs(wind) * 0.95);
            let pm = crate::spectrum::deep_water_wavelength(
                crate::spectrum::pierson_moskowitz_peak_period(wind),
            );
            assert!(wavelength < 0.8 * pm, "{wind}: {wavelength} vs {pm}");
        }
    }
    // Monotone in the wind, calm at none.
    assert_eq!(observed_hs(0.0), 0.0);
    let mut last = (0.0, 0.0);
    for i in 1..=60 {
        let u = f64::from(i) * 0.5;
        let now = (observed_hs(u), observed_peak_wavelength(u));
        assert!(now.0 > last.0 && now.1 >= last.1, "{u}");
        last = now;
    }
}

#[test]
fn field_tiles_in_space_and_time() {
    let field = WaveField::new(small_params(8.0), 3).unwrap();
    let grids = field.evaluate(5.0, 1);
    let c0 = &grids.cascades[0];
    let p = DVec2::new(13.7, 151.2);
    assert_eq!(c0.sample(p), c0.sample(p + DVec2::new(400.0, -800.0)));

    let mut p1 = small_params(8.0);
    p1.cascades.truncate(1);
    let s = SurfaceSampler::new(&WaveField::new(p1, 3).unwrap(), SamplerBudget::ALL);
    let at = s.at(5.0);
    let near = at.sample_reference(p);
    // 50 000 patches away (2·10⁷ m: the far side of the world) the reduction is exact.
    let far = at.sample_reference(p + DVec2::new(400.0 * 50_000.0, 400.0 * 25_000.0));
    assert!((near.height - far.height).abs() < 1e-5);
    assert!((near.displacement - far.displacement).length() < 1e-5);
    // Time loop.
    let later = s.at(5.0 + field.params().loop_period).sample_reference(p);
    assert!((near.height - later.height).abs() < 1e-5);
}

/// The world wraps east-west after 43,200 km (ADR 0014); default patches must tile it so the
/// sea has no seam at the date line.
#[test]
fn default_patches_tile_the_world_wrap() {
    const WORLD_CIRCUMFERENCE_M: f64 = 43_200_000.0;
    let params = OceanParams::default();
    for c in &params.cascades {
        assert_eq!(
            WORLD_CIRCUMFERENCE_M % c.patch_size,
            0.0,
            "{}",
            c.patch_size
        );
    }
    let field = WaveField::new(params, 4).unwrap();
    let at = SurfaceSampler::new(&field, SamplerBudget::default());
    let at = at.at(9.0);
    let east = at.sample_reference(DVec2::new(WORLD_CIRCUMFERENCE_M / 2.0 - 0.3, 1234.5));
    let west = at.sample_reference(DVec2::new(-WORLD_CIRCUMFERENCE_M / 2.0 - 0.3, 1234.5));
    assert!((east.height - west.height).abs() < 1e-4);
}

#[test]
fn evaluation_is_bit_reproducible() {
    let a = WaveField::new(small_params(12.0), 99).unwrap();
    let b = WaveField::new(small_params(12.0), 99).unwrap();
    let one = bits(&a.evaluate(77.7, 1));
    assert_eq!(one, bits(&a.evaluate(77.7, 1)));
    assert_eq!(one, bits(&b.evaluate(77.7, 8)));
    assert_eq!(one, bits(&b.evaluate(77.7, 3)));
    let c = WaveField::new(small_params(12.0), 100).unwrap();
    assert_ne!(one, bits(&c.evaluate(77.7, 1)));
    let p = DVec2::new(1.0e6 + 0.25, -3.0e5);
    let sa = SurfaceSampler::new(&a, SamplerBudget::default())
        .at(77.7)
        .sample(p);
    let sb = SurfaceSampler::new(&b, SamplerBudget::default())
        .at(77.7)
        .sample(p);
    assert_eq!(sa, sb);
}

#[test]
fn sea_state_change_keeps_random_numbers() {
    let mut f = WaveField::new(small_params(6.0), 5).unwrap();
    f.set_sea_state(SeaState::wind(12.0, DVec2::new(1.0, 0.3)));
    let fresh = WaveField::new(small_params(12.0), 5).unwrap();
    assert_eq!(bits(&f.evaluate(1.0, 1)), bits(&fresh.evaluate(1.0, 1)));
}

#[test]
fn choppy_waves_sharpen_crests_and_travel_downwind() {
    for (dir, sign) in [(DVec2::X, -1.0f32), (DVec2::NEG_X, 1.0)] {
        let mut p = small_params(10.0);
        p.sea = SeaState::wind(10.0, dir);
        let field = WaveField::new(p, 11).unwrap();
        let sampler = SurfaceSampler::new(&field, SamplerBudget::ALL);
        let at = sampler.at(20.0);
        let (mut crest_j, mut crest_n, mut trough_j, mut trough_n) = (0.0, 0, 0.0, 0);
        let mut transport = 0.0f32;
        let sigma = field.spectrum().variance().sqrt() as f32;
        for iz in 0..40 {
            for ix in 0..40 {
                let s = at.sample_reference(DVec2::new(ix as f64 * 9.7, iz as f64 * 9.3));
                if s.height > sigma {
                    crest_j += s.jacobian;
                    crest_n += 1;
                } else if s.height < -sigma {
                    trough_j += s.jacobian;
                    trough_n += 1;
                }
                // h(x − ct): ∂h/∂t = −c ∂h/∂x, so the product is negative downwind (+x).
                transport += s.velocity.y * s.slope.x;
            }
        }
        assert!(crest_j / (crest_n as f32) < 1.0, "crests are compressed");
        assert!(trough_j / (trough_n as f32) > 1.0, "troughs are stretched");
        assert!(
            transport * sign > 0.0,
            "waves travel along the wind ({dir})"
        );
    }
}

#[test]
fn inversion_finds_the_point_above_a_position() {
    let field = WaveField::new(small_params(14.0), 1).unwrap();
    let sampler = SurfaceSampler::new(&field, SamplerBudget::default());
    let at = sampler.at(12.0);
    for p in [DVec2::new(3.0, 4.0), DVec2::new(-7.5e6, 2.0e6 + 0.1)] {
        let s = at.sample(p);
        assert!((s.surface_position() - p).length() < 5e-3, "{p}");
        assert!(s.normal.y > 0.5 && s.normal.is_normalized());
    }
}

#[test]
fn four_point_height_and_slope_equal_full_samples_bit_for_bit() {
    let field = WaveField::new(small_params(14.0), 5).unwrap();
    let sampler = SurfaceSampler::new(&field, SamplerBudget::default());
    for time in [0.0, 3.7, 1234.5] {
        let at = sampler.at(time);
        for i in 0..200 {
            let base = DVec2::new(i as f64 * 37.3 - 3000.0, (i * 17 % 500) as f64 * 3.1);
            // Near and far from the origin (ADR 0013), one point repeated.
            let far = DVec2::new(-7.5e6, 2.0e6) + base;
            let points = [base, base + DVec2::new(40.0, -12.5), far, base];
            let four = at.height_slope4(points);
            for (p, (h, slope)) in points.into_iter().zip(four) {
                let s = at.sample_reference(p);
                assert_eq!(s.height.to_bits(), h.to_bits(), "{p} at {time}");
                assert_eq!(s.slope.x.to_bits(), slope.x.to_bits(), "{p}");
                assert_eq!(s.slope.y.to_bits(), slope.y.to_bits(), "{p}");
            }
        }
    }
}

#[test]
fn pruned_sampler_error_matches_dropped_variance() {
    let field = WaveField::new(small_params(10.0), 21).unwrap();
    let full = SurfaceSampler::new(&field, SamplerBudget::ALL);
    let pruned = SurfaceSampler::new(&field, SamplerBudget::default());
    assert!(pruned.kept_fraction() >= 0.99 || pruned.len() == 2048);
    let (fa, pa) = (full.at(4.0), pruned.at(4.0));
    let mut sq = 0.0f64;
    let count = 2000;
    for i in 0..count {
        let p = DVec2::new(i as f64 * 7.31, (i * 13 % 400) as f64 * 1.01);
        let d = fa.sample_reference(p).height - pa.sample_reference(p).height;
        sq += f64::from(d * d);
    }
    let rms = (sq / count as f64).sqrt();
    let predicted = pruned.rms_height_error();
    assert!(
        rms < 1.5 * predicted && rms > 0.5 * predicted,
        "{rms} vs {predicted}"
    );
}

#[test]
fn calm_sea_is_flat() {
    let field = WaveField::new(OceanParams::new(SeaState::wind(0.0, DVec2::X)), 1).unwrap();
    let s = SurfaceSampler::new(&field, SamplerBudget::default());
    assert!(s.is_empty());
    let sample = s.at(10.0).sample(DVec2::new(5.0, 5.0));
    assert_eq!(sample.height, 0.0);
    assert_eq!(sample.normal, glam::Vec3::Y);
    let g = field.evaluate(10.0, 1);
    assert!(g.cascades.iter().all(|c| c.height_variance() == 0.0));
}

#[test]
fn invalid_parameters_are_rejected() {
    let mut p = small_params(5.0);
    p.cascades[1].resolution = 48;
    assert!(matches!(
        WaveField::new(p, 0),
        Err(OceanError::BadResolution { index: 1, .. })
    ));
    let mut p = small_params(5.0);
    p.cascades[1].patch_size = 500.0;
    assert!(matches!(
        WaveField::new(p, 0),
        Err(OceanError::BadPatchSize { index: 1, .. })
    ));
    let mut p = small_params(5.0);
    p.cascades.clear();
    assert_eq!(
        WaveField::new(p, 0).unwrap_err(),
        OceanError::CascadeCount(0)
    );
    let mut p = small_params(5.0);
    p.choppiness = f32::NAN;
    assert!(matches!(
        WaveField::new(p, 0),
        Err(OceanError::BadParameter { .. })
    ));
}
