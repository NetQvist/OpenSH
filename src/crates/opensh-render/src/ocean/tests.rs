use super::*;

#[test]
fn water_look_sanitizes_and_is_relative_to_the_haze() {
    let bad = WaterLook {
        light: glam::Vec3::splat(f32::NAN),
        reflect_min: 0.8,
        reflect_max: 0.5,
        fresnel_power: 100.0,
        ..WaterLook::default()
    }
    .sanitized();
    assert_eq!(bad.light, WaterLook::default().light);
    assert_eq!((bad.reflect_min, bad.reflect_max), (0.8, 0.5));
    assert_eq!(bad.fresnel_power, 16.0);
    let murky = UnderwaterLook {
        extinction: glam::Vec3::new(f32::NAN, 0.0, 0.0),
        albedo: glam::Vec3::splat(2.0),
        ..UnderwaterLook::default()
    }
    .sanitized();
    assert_eq!(murky.extinction, UnderwaterLook::default().extinction);
    assert_eq!(murky.albedo, glam::Vec3::splat(0.99));
    // The default fade: stock's `Underwater.Fog` (−4, 18 tens of metres): a fifth faded at
    // the eye, half at 70 m, all at 180 m (twoteam/behaviour_spec_two_team.md 5.14 (A)).
    let d = UnderwaterLook::default();
    assert_eq!(d.visibility(), 180.0);
    assert!((d.fade_at(0.0) - 40.0 / 220.0).abs() < 1e-6);
    assert!((d.fade_at(70.0) - 0.5).abs() < 1e-6);
    assert_eq!(d.fade_at(500.0), 1.0);
    assert_eq!(d.with_fade(-4.0, 15.0).visibility(), 150.0);
    // The haze itself is about its own luminance (1); darker water much less.
    let look = WaterLook {
        light: glam::Vec3::splat(0.5),
        haze: glam::Vec3::splat(0.5),
        ..WaterLook::default()
    };
    let (light, dark) = look.relative_body();
    assert!(
        (light - glam::Vec3::ONE).abs().max_element() < 1e-4,
        "{light}"
    );
    assert!(dark.max_element() < 0.1, "{dark}");
    // The wake foam's hue from the data's colour: white by day, blue at night.
    let c = |r: f32, g: f32, b: f32| glam::Vec3::new(r, g, b) / 255.0;
    let day = WaterLook::default().wake_chroma();
    assert!((day - glam::Vec3::ONE).abs().max_element() < 0.06, "{day}");
    let night_look = WaterLook {
        wake: c(50.0, 75.0, 101.0),
        light: c(11.0, 20.0, 21.0),
        ..WaterLook::default()
    };
    let night = night_look.wake_chroma();
    // About ten times the water body's brightness at night, twenty by day.
    let ratio = night_look.wake_over_body();
    assert!(ratio > 8.0 && ratio < 13.0, "{ratio}");
    let day = WaterLook::default().wake_over_body();
    assert!(day > 18.0 && day < 30.0, "{day}");
    assert!(night.z > 1.8 && night.x < 0.6, "{night}");
    let black = WaterLook {
        wake: glam::Vec3::ZERO,
        ..WaterLook::default()
    };
    assert_eq!(black.wake_chroma(), glam::Vec3::ONE);
}

#[test]
fn body_scale_follows_the_horizon_over_the_irradiance() {
    use crate::scene::{Background, Lighting};
    use crate::sky::{SkyDesc, sun_direction};
    let noon = Lighting::daylight(sun_direction(160.0, 60.0), SkyDesc::default());
    let k = body_scale(&noon, glam::Vec3::ZERO, 0.0);
    assert!(k > 0.05 && k < 2.0, "{k}");
    // Low sun: less light on the water relative to the horizon.
    let low = Lighting::daylight(sun_direction(160.0, 5.0), SkyDesc::default());
    assert!(body_scale(&low, glam::Vec3::ZERO, 0.0) > k);
    let flat = Lighting {
        background: Background::Color(glam::Vec3::ONE),
        ..noon
    };
    assert!(body_scale(&flat, glam::Vec3::ZERO, 0.0).is_finite());
    // Under a full deck the horizon is the deck's even light: the scale is 1.
    assert!((body_scale(&low, glam::Vec3::ZERO, 1.0) - 1.0).abs() < 1e-6);
}

#[test]
fn detail_offset_is_reduced_into_the_patch() {
    // The turned copy repeats with the patch: a camera move by a whole patch along the
    // turned, scaled axes leaves the offset unchanged.
    let (s, c) = DETAIL_TURN.sin_cos();
    let step = DVec2::new(c, -s) * (37.5 / DETAIL_SCALE);
    let a = detail_offset(DVec2::new(10.0, -3.0), 37.5, 256);
    let b = detail_offset(DVec2::new(10.0, -3.0) + step, 37.5, 256);
    assert!(
        (a[0] - b[0]).abs() < 1e-5 && (a[1] - b[1]).abs() < 1e-5,
        "{a:?} {b:?}"
    );
    for v in detail_offset(DVec2::new(2.5e6, -1.2e6), 37.5, 256) {
        assert!((0.0..=1.01).contains(&v), "{v}");
    }
}

fn cascade<'a>(n: u32, d: &'a [[f32; 4]], g: &'a [[f32; 4]]) -> OceanCascade<'a> {
    OceanCascade {
        patch_size: 10.0,
        resolution: n,
        displacement: d,
        derivatives: g,
    }
}

#[test]
fn validation() {
    let grid = vec![[0.0f32; 4]; 16];
    let ok = OceanFrame {
        cascades: vec![cascade(4, &grid, &grid)],
        origin: DVec2::new(1e7, -3e6),
        sea_level: 0.0,
        wind_speed: 5.0,
    };
    assert_eq!(ok.validate(), Ok(()));
    let mut bad = ok.clone();
    bad.cascades.clear();
    assert_eq!(bad.validate(), Err(OceanInputError::CascadeCount(0)));
    let mut bad = ok.clone();
    bad.cascades[0].resolution = 8;
    assert!(matches!(
        bad.validate(),
        Err(OceanInputError::GridLength { len: 16, .. })
    ));
    let mut bad = ok.clone();
    bad.cascades.push(cascade(8, &grid, &grid));
    assert!(matches!(
        bad.validate(),
        Err(OceanInputError::Resolution { cascade: 1, .. })
    ));
    let mut bad = ok.clone();
    bad.cascades[0].patch_size = 0.0;
    assert!(bad.validate().is_err());
    let mut bad = ok;
    bad.wind_speed = f32::NAN;
    assert!(bad.validate().is_err());
}

#[test]
fn downsample_averages_blocks() {
    let src: Vec<[f32; 4]> = (0..16).map(|i| [i as f32, 1.0, 0.0, -1.0]).collect();
    let mut dst = Vec::new();
    downsample(4, &src, &mut dst);
    assert_eq!(dst.len(), 4);
    assert_eq!(dst[0], [2.5, 1.0, 0.0, -1.0]); // (0 + 1 + 4 + 5) / 4
    assert_eq!(dst[3][0], 12.5); // (10 + 11 + 14 + 15) / 4
}

#[test]
fn unresolved_variance_grows_to_the_total() {
    // A checkerboard slope: unresolved from level 1 on (it averages to zero).
    let n = 8u32;
    let d = vec![[0.0f32; 4]; 64];
    let g: Vec<[f32; 4]> = (0..64)
        .map(|i| {
            let s = if (i % 8 + i / 8) % 2 == 0 { 0.1 } else { -0.1 };
            [s, 0.0, 0.0, 0.0]
        })
        .collect();
    let mut p = PreparedCascade::default();
    p.prepare(&cascade(n, &d, &g));
    assert_eq!(p.displacement_mips.len(), 3);
    assert_eq!(p.derivative_mips[2].len(), 1);
    assert_eq!(p.unresolved[0], 0.0);
    assert!((p.unresolved[1] - 0.01).abs() < 1e-6);
    assert!((p.total_slope_variance() - 0.01).abs() < 1e-6);
    // A wave as long as the patch stays mostly resolved at level 1.
    let g: Vec<[f32; 4]> = (0..64)
        .map(|i| {
            let x = (i % 8) as f32 / 8.0 * std::f32::consts::TAU;
            [0.1 * x.cos(), 0.0, 0.0, 0.0]
        })
        .collect();
    p.prepare(&cascade(n, &d, &g));
    assert!(p.unresolved[1] < 0.2 * p.total_slope_variance());
    assert!(p.unresolved.windows(2).all(|w| w[0] <= w[1] + 1e-9));
}

#[test]
fn offsets_are_exact_far_away() {
    let near = cascade_offset(DVec2::new(12.5, -2.5), 37.5, 256);
    // The same point one world wrap (43,200 km, a multiple of 37.5 m) further east.
    let far = cascade_offset(DVec2::new(12.5 + 43_200_000.0, -2.5), 37.5, 256);
    assert_eq!(near, far);
    let half = 0.5 / 256.0;
    assert!((near[0] - (12.5 / 37.5 + half)).abs() < 1e-6);
    assert!((near[1] - (35.0 / 37.5 + half)).abs() < 1e-6);
}

#[test]
fn polar_grid_winds_upwards_and_reaches_the_edge() {
    let (v, idx) = polar_grid(64, 1000.0);
    assert!(idx.iter().all(|&i| (i as usize) < v.len()));
    let max_r = v
        .iter()
        .map(|p| (p[0] * p[0] + p[1] * p[1]).sqrt())
        .fold(0.0f32, f32::max);
    assert!((max_r - 1000.0).abs() < 1.0, "{max_r}");
    for t in idx.chunks_exact(3) {
        let [a, b, c] = [v[t[0] as usize], v[t[1] as usize], v[t[2] as usize]];
        let (e1, e2) = ([b[0] - a[0], b[1] - a[1]], [c[0] - a[0], c[1] - a[1]]);
        // y of (e1 × e2) for vectors in the (x, z) plane.
        assert!(
            e1[1] * e2[0] - e1[0] * e2[1] > 0.0,
            "triangle {t:?} faces down"
        );
    }
}

#[test]
fn foam_threshold_matches_coverage() {
    // Jacobian falls linearly from 1 to 0 across the patch along x (via ∂Dx/∂x).
    let n = 64u32;
    let d = vec![[0.0f32; 4]; 64 * 64];
    let g: Vec<[f32; 4]> = (0..64 * 64)
        .map(|i| [0.0, 0.0, -((i % 64) as f32 / 64.0), 0.0])
        .collect();
    let frame = OceanFrame {
        cascades: vec![OceanCascade {
            patch_size: 100.0,
            resolution: n,
            displacement: &d,
            derivatives: &g,
        }],
        origin: DVec2::ZERO,
        sea_level: 0.0,
        wind_speed: 10.0,
    };
    let ramp = foam_ramp(&frame, 0.25);
    // J = 1 − x/64 over the patch: a quarter of the surface lies below about 0.25; the
    // spread (std 0.29) is wider than the widest ramp.
    assert!((ramp.threshold - 0.25).abs() < 0.03, "{ramp:?}");
    assert_eq!(ramp.edge, FOAM_EDGE);
    assert!(foam_ramp(&frame, 0.0).threshold < -100.0);
    // The waves run along x (only ∂Dx/∂x varies).
    assert!(ramp.axis[0].abs() > 0.99, "{ramp:?}");
    assert!((whitecap_coverage(10.0) - 0.04).abs() < 1e-6);
    assert!((whitecap_coverage(15.0) - 0.09).abs() < 1e-6);
    assert!(whitecap_coverage(0.0) == 0.0);
    assert!(whitecap_coverage(2.0) == 0.0 && whitecap_coverage(3.5) == 0.0);
    assert!(whitecap_coverage(5.0) > 0.003);
    assert!(whitecap_coverage(30.0) == 0.13);
    // A set's onset: none up to it, the table's coverage from WHITECAP_ONSET_RAMP above it
    // (stock 9 m/s: still 4 % at 10 m/s).
    assert_eq!(whitecap_coverage_above(9.0, 9.0), 0.0);
    assert_eq!(whitecap_coverage_above(8.0, 9.0), 0.0);
    assert!((whitecap_coverage_above(10.0, 9.0) - 0.04).abs() < 1e-6);
    assert!(whitecap_coverage_above(9.5, 9.0) < whitecap_coverage(9.5));
    assert_eq!(whitecap_coverage_above(5.0, 0.0), whitecap_coverage(5.0));
    assert!(foam_streaks(10.0) == 0.0 && foam_streaks(17.0) == 1.0);
}

#[test]
fn height_probe_follows_displaced_points() {
    // Height h = x (metres) along a 64 m patch, every point shifted 2 m towards +x: the
    // surface above world x = 10 comes from reference point 8, so its height is 8.
    let n = 64u32;
    let d: Vec<[f32; 4]> = (0..64 * 64)
        .map(|i| [2.0, (i % 64) as f32, 0.0, 0.0])
        .collect();
    let g = vec![[0.0f32; 4]; 64 * 64];
    let frame = OceanFrame {
        cascades: vec![OceanCascade {
            patch_size: 64.0,
            resolution: n,
            displacement: &d,
            derivatives: &g,
        }],
        origin: DVec2::ZERO,
        sea_level: 0.0,
        wind_speed: 5.0,
    };
    let mut probe = HeightProbe::default();
    assert_eq!(probe.height_at(DVec2::new(10.0, 3.0)), 0.0);
    probe.update(&frame);
    let h = probe.height_at(DVec2::new(10.0, 3.0));
    assert!((h - 8.0).abs() < 1e-3, "{h}");
}

#[test]
fn foam_ramp_narrows_on_a_calm_sea() {
    // Jacobian within 1 ± 0.01: the ramp shrinks to that spread.
    let n = 64u32;
    let d = vec![[0.0f32; 4]; 64 * 64];
    let g: Vec<[f32; 4]> = (0..64 * 64)
        .map(|i| [0.0, 0.0, 0.01 * (((i % 64) as f32 / 32.0) - 1.0), 0.0])
        .collect();
    let frame = OceanFrame {
        cascades: vec![OceanCascade {
            patch_size: 100.0,
            resolution: n,
            displacement: &d,
            derivatives: &g,
        }],
        origin: DVec2::ZERO,
        sea_level: 0.0,
        wind_speed: 4.0,
    };
    let ramp = foam_ramp(&frame, 0.001);
    assert!(ramp.edge < 0.01, "{ramp:?}");
    assert!(ramp.threshold < 0.991, "{ramp:?}");
}

#[test]
fn cox_munk_and_micro_variance() {
    assert!((cox_munk_slope_variance(10.0) - 0.0542).abs() < 1e-6);
    assert_eq!(micro_slope_variance(5.0, 1.0), MIN_MICRO_SLOPE_VARIANCE);
    assert!((micro_slope_variance(10.0, 0.02) - 0.0342).abs() < 1e-6);
}

#[test]
fn whitecap_foam_uniform_is_clamped() {
    let u = WhitecapFoam {
        use_slope: true,
        angle_min: 0.4,
        angle_max: 0.1,
        texture_scale: 30.0,
        frame_rate: 16.0,
        ..WhitecapFoam::default()
    }
    .uniform();
    assert_eq!(u[0][0], 1.0);
    assert!(u[0][2] >= u[0][1]);
    assert!((u[0][3] - 1.0 / 30.0).abs() < 1e-7);
    assert_eq!(u[1][0], 16.0);
    assert_eq!(WhitecapFoam::default().uniform(), [[0.0; 4]; 2]);
}

#[test]
fn a_black_fog_colour_keeps_a_glow_and_the_eye_gain_undoes_the_depth() {
    let c = |r: f32, g: f32, b: f32| glam::Vec3::new(r, g, b) / 255.0;
    // The stock day's water is used as it is and keys about mid-grey.
    let day = UnderwaterLook::from_fog(c(50.0, 84.0, 103.0), 0.0121);
    let y = luminance(srgb_to_linear_rgb(c(50.0, 84.0, 103.0)));
    assert!((day.display_luminance() - y).abs() < 1e-4, "{day:?}");
    assert!((-0.5..0.0).contains(&day.key_ev()), "{}", day.key_ev());
    // A pack's black or nearly black water takes the floor's brightness: the same glow
    // as the floor colour's own, a few stops under the day's, keyed darker.
    let floor = UnderwaterLook::from_fog(UNDERWATER_FOG_FLOOR, 0.0121);
    for dark in [glam::Vec3::ZERO, c(1.0, 2.0, 3.0)] {
        let look = UnderwaterLook::from_fog(dark, 0.0121);
        let ratio = look.display_luminance() / floor.display_luminance();
        assert!((ratio - 1.0).abs() < 0.02, "{dark}: {ratio}");
        assert!(look.albedo.min_element() > 0.0, "{look:?}");
        assert!(look.key_ev() < day.key_ev() - 2.0, "{}", look.key_ev());
    }
    // Just over the floor: as it is.
    let over = UnderwaterLook::from_fog(c(21.0, 33.0, 43.0), 0.0121);
    let y = luminance(srgb_to_linear_rgb(c(21.0, 33.0, 43.0)));
    assert!((over.display_luminance() - y).abs() < 1e-4, "{over:?}");
    // The eye's gain is the inverse of the glow's fade with depth, 1 at the surface,
    // finite at any depth; the store gain lifts only a dim water.
    let k = luminance(day.light_falloff);
    assert_eq!(day.eye_gain(0.0), 1.0);
    assert_eq!(day.eye_gain(-3.0), 1.0);
    assert!((day.eye_gain(50.0) * (-k * 50.0).exp() - 1.0).abs() < 1e-4);
    assert!(day.eye_gain(1e6).is_finite() && day.eye_gain(f32::NAN) == 1.0);
    assert_eq!(day.store_gain(1e3), 1.0);
    let night = floor.store_gain(0.0);
    assert!((floor.level_glow(0.0) * night - UNDERWATER_STORE_LEVEL).abs() < 1e-5);
    assert!(night > 100.0 && night <= UNDERWATER_STORE_GAIN_MAX);
}

#[test]
fn the_tint_follows_the_depth_out_along_the_line_of_sight() {
    // Stock's day: up 125,152,181 at 0.2, down 2,15,30 at 0.7
    // (twoteam/behaviour_spec_two_team.md 5.14 (A)).
    let c = |r: f32, g: f32, b: f32| glam::Vec3::new(r, g, b) / 255.0;
    let look = UnderwaterLook::default()
        .with_tint((c(125.0, 152.0, 181.0), 0.2), (c(2.0, 15.0, 30.0), 0.7));
    // Looking up near the surface: the up colour; 100 m down or looking steeply down: the
    // down colour; level from 50 m: half way.
    assert_eq!(look.tint_along(5.0, 0.5), look.tint_up);
    assert_eq!(look.tint_along(150.0, 0.0), look.tint_down);
    assert_eq!(look.tint_along(5.0, -1.0), look.tint_down);
    let half = look.tint_along(50.0, 0.0);
    assert!((half.w - 0.45).abs() < 1e-6, "{half}");
    // No tint without the data's colours.
    assert_eq!(UnderwaterLook::default().tint_along(80.0, -0.5).w, 0.0);
}
