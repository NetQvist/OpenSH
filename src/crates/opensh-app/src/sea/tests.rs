use super::*;

#[test]
fn water_tables_give_the_look() {
    use glam::Vec3;
    use opensh_world::{EnvColorSet, WaveBand};
    let set = |alt: f32, v: f32| EnvColorSet {
        sun_altitude_deg: alt,
        clouds: Vec3::splat(v),
        fog: Vec3::splat(v),
        underwater_fog: Vec3::ZERO,
        sun: Vec3::ONE,
        sun_halo: Vec3::ONE,
        sun_light: Vec3::ONE,
        sun_reflect: Vec3::ONE,
        ambient_light: Vec3::ONE,
        water_light: Vec3::splat(v * 0.3),
        water_dark: Vec3::splat(v * 0.1),
        underwater_up: (Vec3::ZERO, 1.0),
        underwater_down: (Vec3::ZERO, 1.0),
        wake_above: Vec3::ONE,
        wake_under: Vec3::ONE,
        sun_light_multiplication: 1.0,
    };
    let colors = EnvColors {
        weathers: vec![vec![set(90.0, 0.8), set(0.0, 0.4)]],
    };
    let band = |w: f32, refl: f32| WaveBand {
        wind_speed: w,
        scale: [0.0; 4],
        bump_scale: [0.0; 3],
        fresnel_coef: 5.0,
        refl_intensity: refl,
        sea_speed: 0.0,
        wind_coef: 0.0,
    };
    let sea = SeaConstants {
        light_color: Vec3::ONE,
        dark_color: Vec3::ZERO,
        water_opacity: 255,
        fresnel_coef: 10.0,
        refl_intensity: 1.0,
        refl_bias: 0.0,
        fog: [0.0; 3],
        wave_bands: vec![band(0.0, 0.9), band(8.0, 0.7)],
        underwater: opensh_world::UnderwaterConstants {
            fog: [-4.0, 15.0, 0.0121],
            ..Default::default()
        },
        underwater_fog_z: Vec::new(),
        fog_distances: Vec::new(),
    };
    let t = WaterTables::new(colors.clone(), Some(sea));
    let look = t.look(2, 45.0, 10.0);
    assert!((look.haze.x - 0.6).abs() < 1e-5);
    assert!((look.light.x - 0.18).abs() < 1e-5);
    assert_eq!(look.reflect_max, 0.7);
    assert_eq!(look.fresnel_power, 10.0);
    assert_eq!(look.reflect_min, 0.0);
    // OAE's bias of 0.5 is a tenth of that straight down, not a half-mirror sea.
    let mut biased = t;
    biased.sea.as_mut().unwrap().refl_bias = 0.5;
    let look = biased.look(2, 45.0, 10.0);
    assert!((look.reflect_min - 0.05).abs() < 1e-6);
    // Under water: the fallback extinction in every channel; a black fog colour is lifted
    // to the floor colour's glow (the renderer's `UNDERWATER_FOG_FLOOR`), never none.
    assert_eq!(
        look.underwater.extinction,
        Vec3::splat(UNDERWATER_EXTINCTION)
    );
    assert_eq!(
        look.underwater.albedo,
        UnderwaterLook::from_fog(Vec3::ZERO, UNDERWATER_EXTINCTION).albedo
    );
    assert!(look.underwater.albedo.min_element() > 0.0);
    // The fade from `Underwater.Fog`'s start and end in tens of metres, no light falling
    // with depth, the tint from the set's up and down colours
    // (twoteam/behaviour_spec_two_team.md 5.14).
    assert_eq!(look.underwater.fade, glam::Vec2::new(-40.0, 150.0));
    assert_eq!(look.underwater.light_falloff, Vec3::ZERO);
    assert_eq!(look.underwater.tint_down.w, 1.0);
    // Without the sea constants: the renderer's default reflectance.
    let plain = WaterTables::new(colors, None).look(0, 90.0, 3.0);
    assert_eq!(plain.fresnel_power, WaterLook::default().fresnel_power);
    assert_eq!(weather_type(None), 0);
}

#[test]
fn worker_matches_synchronous_evaluation() {
    let sea = SeaState::wind(8.0, opensh_core::angle::heading_xz(0.5));
    let direct = evaluate(sea, 7, 12.5).unwrap();
    let mut w = SeaWorker::spawn(7).unwrap();
    w.update(sea, 12.5);
    w.wait_first(Duration::from_secs(30));
    let got = w.latest().expect("grids");
    assert_eq!(got.time, 12.5);
    for (a, b) in got.grids.cascades.iter().zip(&direct.grids.cascades) {
        assert!(a.displacement == b.displacement && a.derivatives == b.derivatives);
    }
    // Asking again for the same time sends nothing; a new time does.
    assert!(!w.update(sea, 12.5));
    assert!(!w.pacer.busy());
    w.update(sea, 13.0);
    assert!(w.pacer.busy());
}

#[test]
fn fixed_worker_shows_its_grids_and_asks_for_nothing() {
    let mut params = OceanParams::new(SeaState::default());
    for c in &mut params.cascades {
        c.resolution = 16;
    }
    let field = WaveField::new(params, 7).unwrap();
    let grids = SeaGrids::new(
        4.0,
        SeaState::default(),
        field.evaluate(4.0, 1),
        Duration::ZERO,
    );
    let mut w = SeaWorker::fixed(grids);
    assert_eq!(w.latest().map(|g| g.time), Some(4.0));
    // Any shown time gives the one set (nothing to blend, nothing asked for).
    assert!(!w.present(SeaState::default(), 9.0, 1.0));
    assert_eq!(
        w.latest().map(|g| (g.time, g.is_blend())),
        Some((4.0, false))
    );
    assert!(!w.pacer.busy());
}

#[test]
fn ocean_frame_follows_the_origin() {
    let mut params = OceanParams::new(SeaState::default());
    for c in &mut params.cascades {
        c.resolution = 16;
    }
    let field = WaveField::new(params, 7).unwrap();
    let sea = SeaGrids::new(
        0.0,
        SeaState::default(),
        field.evaluate(0.0, 1),
        Duration::ZERO,
    );
    let f = sea.ocean_frame(DVec3::new(1.0e6, -12.0, -3.0e5));
    assert_eq!(f.origin, DVec2::new(1.0e6, -3.0e5));
    assert_eq!(f.sea_level, 12.0);
    assert!(f.validate().is_ok());
    assert!(sea.height(DVec2::new(3.0, 4.0)).is_finite());
}

/// Fake clock: frames at `fps` ± 15 % (3 % hitches of 30 ms), evaluations taking
/// `cost` ± 50 % (a loaded machine), the shown time running at `rate`. Returns the
/// fraction of frames whose grids are blended at exactly the shown time, and the
/// largest gap (wall seconds) between shown time and the grids' time.
fn fake_sea(fps: f64, cost: f64, rate: f64) -> (f64, f64) {
    let mut seed = 7u64;
    let mut rnd = move || {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (seed >> 11) as f64 / (1u64 << 53) as f64
    };
    let mut pacer = SeaPacer::default();
    let mut times: Vec<f64> = Vec::new();
    let mut running: Option<(f64, f64)> = None; // (done at, time)
    let (mut wall, mut exact, mut frames, mut worst) = (0.0, 0, 0, 0.0f64);
    while wall < 20.0 {
        let mut dt = (0.85 + 0.3 * rnd()) / fps;
        if rnd() < 0.03 {
            dt += 0.03;
        }
        wall += dt;
        let shown = 100.0 + rate * wall;
        if let Some((done, t)) = running
            && done <= wall
        {
            pacer.arrived(wall);
            let at = times.iter().position(|&s| s > t).unwrap_or(times.len());
            times.insert(at, t);
            if times.len() > SEA_SETS {
                times.remove(0);
            }
            while times.len() > 2 && times[1] <= shown {
                times.remove(0);
            }
            running = None;
        }
        if let Some(t) = pacer.request(wall, shown, rate, times.last().copied()) {
            running = Some((wall + cost * (0.5 + rnd()), t));
        }
        if wall < 2.0 {
            continue;
        }
        frames += 1;
        let (i, j, _) = bracket(&times, shown).expect("sets");
        if i != j || times[i] == shown {
            exact += 1;
        } else {
            worst = worst.max((shown - times[i]).abs() / rate);
        }
    }
    (f64::from(exact) / f64::from(frames), worst)
}

#[test]
fn requests_ahead_keep_the_shown_time_between_sets() {
    for fps in [60.0, 144.0] {
        for cost in [0.008, 0.02] {
            for rate in [1.0, 8.0] {
                let (exact, worst) = fake_sea(fps, cost, rate);
                assert!(
                    exact > 0.97,
                    "{fps} Hz, {cost} s, ×{rate}: {exact} exact, worst {worst}"
                );
            }
        }
    }
}

#[test]
fn bracket_and_blend() {
    assert_eq!(bracket(&[], 1.0), None);
    assert_eq!(bracket(&[1.0, 2.0, 4.0], 0.5), Some((0, 0, 0.0)));
    assert_eq!(bracket(&[1.0, 2.0, 4.0], 3.0), Some((1, 2, 0.5)));
    assert_eq!(bracket(&[1.0, 2.0, 4.0], 9.0), Some((2, 2, 0.0)));
    let mut params = OceanParams::new(SeaState::default());
    for c in &mut params.cascades {
        c.resolution = 16;
    }
    let field = WaveField::new(params, 7).unwrap();
    let (a, b) = (field.evaluate(1.0, 1), field.evaluate(1.5, 1));
    let mut out = field.new_grids();
    assert!(blend_grids(&mut out, &a, &b, 0.25));
    let (x, y, o) = (
        a.cascades[1].displacement[5][1],
        b.cascades[1].displacement[5][1],
        out.cascades[1].displacement[5][1],
    );
    assert!((o - (0.75 * x + 0.25 * y)).abs() < 1e-5);
    // A blend shown without blending the grids samples like the blended grids.
    let (sa, sb) = (
        SeaGrids::new(1.0, SeaState::default(), a, Duration::ZERO),
        SeaGrids::new(1.5, SeaState::default(), b, Duration::ZERO),
    );
    let shown = SeaGrids {
        time: 1.125,
        toward: Some((Arc::clone(&sb.grids), 0.25)),
        ..sa.clone()
    };
    assert!(shown.is_blend() && !sa.is_blend());
    for p in [DVec2::new(3.0, 4.0), DVec2::new(-17.5, 260.25)] {
        let (got, want) = (shown.sample_reference(p), out.sample_reference(p));
        assert!((got.height - want.height).abs() < 1e-5);
        assert!((got.normal - want.normal).length() < 1e-5);
    }
    // The displacement and height alone are those of the full sample, to the bit:
    // one set, a blend, and scaled by position.
    let scale = Arc::new(opensh_core::sea_scale::SeaScale::around(
        DVec2::ZERO,
        |p: DVec2| 1.0 + 0.3 * (p.x / 400.0).sin(),
    ));
    let scaled = shown.clone().with_scale(scale);
    for g in [&sa, &shown, &scaled] {
        for p in [DVec2::new(3.0, 4.0), DVec2::new(-17.5, 260.25)] {
            let full = g.sample_reference(p);
            assert_eq!(
                g.displacement_reference(p),
                (full.displacement, full.height)
            );
        }
    }
}
