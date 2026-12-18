use super::view::{March, Since};
use super::*;

/// A `const NAME: f32|i32 = value;` of a shader source.
fn wgsl_const(source: &str, name: &str) -> f32 {
    let at = source
        .find(&format!("const {name}:"))
        .unwrap_or_else(|| panic!("no const {name}"));
    let line = source[at..].lines().next().unwrap();
    let value = line.split('=').nth(1).unwrap().trim().trim_end_matches(';');
    value.parse().unwrap_or_else(|_| panic!("{line}"))
}

#[test]
fn uniforms_are_whole_vec4s() {
    assert_eq!(std::mem::size_of::<CloudsUniforms>() % 16, 0);
    assert_eq!(std::mem::size_of::<CloudsUniforms>(), 4 * 16 + 8 * 16);
}

#[test]
fn scattering_octaves_keep_their_energy() {
    // `clouds.wgsl` `cl_direct`: octave i scales the light by a^i and the optical depth by
    // b^i, so it is a medium of albedo (a / b)^i: no more scattered than taken out needs
    // a <= b. And the octaves' light a deep slab sends down (lit from above, seen from
    // below along the light, isotropic phase) stays under the diffuse light such a slab
    // lets through (the deck's two-stream rule, `weather.wgsl` `wx_cloud_shade`).
    let src = include_str!("../../../shaders/clouds.wgsl");
    let (a, b) = (wgsl_const(src, "CL_MS_A"), wgsl_const(src, "CL_MS_B"));
    let octaves = wgsl_const(src, "CL_MS_OCTAVES") as i32;
    assert!(a <= b, "a {a} > b {b}: an octave would gain light");
    assert!((1..=8).contains(&octaves));
    for tau in [0.5f32, 2.0, 8.0, 24.0, 60.0, 180.0] {
        // ∫ a^i e^(-b^i t) e^(-(tau - t)) dt over the slab, per octave.
        let down: f32 = (0..octaves)
            .map(|i| {
                let (ai, bi) = (a.powi(i), b.powi(i));
                if (1.0 - bi).abs() < 1e-6 {
                    ai * tau * (-tau).exp()
                } else {
                    ai * ((-bi * tau).exp() - (-tau).exp()) / (1.0 - bi)
                }
            })
            .sum();
        // Radiance per unit illuminance with the isotropic phase, as flux over a hemisphere.
        let flux = down / (4.0 * std::f32::consts::PI) * std::f32::consts::PI;
        let two_stream = 1.0 / (1.0 + 0.1125 * tau);
        assert!(
            flux <= two_stream,
            "tau {tau}: octaves {flux}, slab {two_stream}"
        );
    }
}

#[test]
fn shadow_depth_is_the_shaders() {
    let weather = include_str!("../../../shaders/weather.wgsl");
    assert_eq!(wgsl_const(weather, "WX_SHADOW_DEPTH"), shadow::SHADOW_DEPTH);
}

#[test]
fn a_cut_or_a_jump_marches_afresh() {
    let still = Since {
        turn_cos: 1.0,
        moved_m: 0.0,
        jumped: false,
    };
    // No picture yet: every pixel, no history.
    assert_eq!(March::of(None, true), March::Fresh);
    // A steady view marches by blocks (where the view may), else in full.
    assert_eq!(March::of(Some(still), true), March::Blocks);
    assert_eq!(March::of(Some(still), false), March::Full);
    // A slow pan keeps the blocks; a fast turn or move marches every pixel again.
    let pan = Since {
        turn_cos: 0.3f32.to_radians().cos(),
        ..still
    };
    assert_eq!(March::of(Some(pan), true), March::Blocks);
    let fast = Since {
        turn_cos: 3.0f32.to_radians().cos(),
        ..still
    };
    assert_eq!(March::of(Some(fast), true), March::Full);
    let run = Since {
        moved_m: 200.0,
        ..still
    };
    assert_eq!(March::of(Some(run), true), March::Full);
    // A cut (a turn or a move beyond the cut rule) or a jump of the weather drops the
    // history.
    for cut in [
        Since {
            turn_cos: 40.0f32.to_radians().cos(),
            ..still
        },
        Since {
            moved_m: 5000.0,
            ..still
        },
        Since {
            jumped: true,
            ..still
        },
    ] {
        assert_eq!(March::of(Some(cut), true), March::Fresh, "{cut:?}");
    }
}

#[test]
fn slow_inputs_creep_but_jumps_are_seen() {
    let a = Slow {
        clouds: [0.5, 1500.0, 10.0, 0.0],
        layer: [1.0, 0.0, 0.2, 1.0],
        light_dir: Vec3::new(0.3, 0.9, 0.1).normalize(),
        light: 100_000.0,
        offset: DVec2::new(0.25, 0.75),
        tile: 13_000.0,
        thickness: 700.0,
        storm: 0.0,
    };
    // A frame's drift and a weather change at its rate (cover 0.5 an hour) are no jump.
    let mut b = a;
    b.offset.x += 0.5 / 13_000.0;
    b.clouds[0] += 0.5 / 3600.0 / 60.0;
    assert!(!a.jumped(&b));
    // The drift wraps with the tile.
    let mut wrapped = a;
    wrapped.offset = DVec2::new(0.999_99, 0.0);
    let mut over = wrapped;
    over.offset = DVec2::new(0.000_01, 0.0);
    assert!(!wrapped.jumped(&over));
    // Another weather, light or clock is.
    for change in [
        |s: &mut Slow| s.clouds[0] = 1.0,
        |s: &mut Slow| s.clouds[1] = 700.0,
        |s: &mut Slow| s.clouds[3] = 1.0,
        |s: &mut Slow| s.layer[0] = 2.0,
        |s: &mut Slow| s.light_dir = Vec3::Y,
        |s: &mut Slow| s.light = 1000.0,
        |s: &mut Slow| s.offset.x += 0.2,
        |s: &mut Slow| s.storm = 1.0,
    ] {
        let mut c = a;
        change(&mut c);
        assert!(a.jumped(&c), "{c:?}");
    }
}
