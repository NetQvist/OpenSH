use super::*;

#[test]
fn stock_changes_nothing_and_the_year_softens_the_effects() {
    let f = SensorFactors::default();
    assert!(f.is_empty());
    assert_eq!(f.year_factor(Some(1943)), 1.0);
    assert_eq!(
        AcousticFactors::NONE.ranges(true, true, 10.0, 80.0, Some(20.0)),
        (1.0, 1.0)
    );
    let f = SensorFactors {
        year_effect: vec![(1939, 1.0), (1941, 0.9), (1943, 0.5), (1945, 0.1)],
        ..SensorFactors::default()
    };
    assert_eq!(f.year_factor(Some(1938)), 1.0);
    assert_eq!(f.year_factor(Some(1944)), 0.5);
    let shallow = DepthEffect {
        hydrophone: 0.0,
        sonar: 8.0,
        max_depth: 100.0,
    };
    let a = AcousticFactors {
        year: 1.0,
        shallow_water: Some(shallow),
        ..AcousticFactors::NONE
    };
    // 50 m of water: weight 0.5, sonar range / 5.
    let (h, s) = a.ranges(true, true, 5.0, 40.0, Some(50.0));
    assert_eq!(h, 1.0);
    assert!((s - 0.2).abs() < 1e-12);
    let late = AcousticFactors { year: 0.1, ..a };
    assert!(late.ranges(true, true, 5.0, 40.0, Some(50.0)).1 > 0.6);
}

fn season_region() -> (ThermalLayers, ThermalRegion) {
    let r = ThermalRegion {
        hydrophone: 3.0,
        sonar: 2.5,
        amplitude: 100.0,
        offset: 80.0,
        spread: 250.0,
        k: -0.085,
    };
    let t = ThermalLayers {
        move_days: 1.0,
        interior_attenuation: 0.4,
        season: r,
        ..ThermalLayers::default()
    };
    (t, r)
}

#[test]
fn the_layer_moves_by_season_and_spread_and_quiets_the_interior_below_it() {
    let (t, r) = season_region();
    // Deepest at the end of winter in the north, shallowest half a year later.
    assert!((season_of(60.0, 1.0) - 1.0).abs() < 1e-9);
    assert!(season_of(243.0, 1.0) < 0.01);
    assert!(season_of(243.0, -1.0) > 0.99);
    // Over many moves the layer spreads within ± half the spread around the season's
    // depth, never above the offset.
    let depths: Vec<f64> = (0..200)
        .map(|d| t.layer_depth(&r, 9, f64::from(d) * 86_400.0, 0.0, 1.0))
        .collect();
    assert!(depths.iter().all(|d| (80.0..=180.0 + 125.0).contains(d)));
    assert!(depths.iter().any(|d| *d > 250.0) && depths.iter().any(|d| *d < 120.0));
    // The same day keeps its depth.
    assert_eq!(
        t.layer_depth(&r, 9, 10.0, 0.0, 1.0),
        t.layer_depth(&r, 9, 20_000.0, 0.0, 1.0)
    );
    // Interior ambience: nothing above the layer, up to 40 % well below it.
    assert_eq!(t.interior_quiet(&r, 100.0, 60.0), 0.0);
    let deep = t.interior_quiet(&r, 100.0, 160.0);
    assert!(deep > 0.39 && deep <= 0.4, "{deep}");
    assert!(t.interior_quiet(&r, 100.0, 105.0) < 0.2);
}

#[test]
fn night_fog_follows_moon_level_and_darkness() {
    let n = NightFog {
        full_moon: vec![1.4, 1.35],
        new_moon: vec![1.2, 1.0, 1.0, 1.2],
    };
    // Day: the day's factor; full night: new moon's, a full moon's where it has one.
    assert_eq!(n.factor(0, 1.0, 1.0, 1.0), 1.0);
    assert!((n.factor(0, 0.0, 0.0, 1.0) - 1.2).abs() < 1e-12);
    assert!((n.factor(0, 1.0, 0.0, 1.0) - 1.4).abs() < 1e-12);
    assert!((n.factor(3, 1.0, 0.0, 1.0) - 1.2).abs() < 1e-12);
    // Half dark, half moon at level 1: 1 + 0.5 × (1.175 − 1).
    assert!((n.factor(1, 0.5, 0.5, 1.0) - 1.0875).abs() < 1e-12);
    assert_eq!(fog_level_of(20_000.0), 0);
    assert_eq!(fog_level_of(500.0), 3);
}

#[test]
fn the_moon_passes_the_sky_by_its_class_blended_at_the_limits() {
    let m = Moonlight {
        full_moon_impact: 0.6,
        cloudy_share: 0.6,
        fade_elevation_deg: 50.0,
        light_multiplier: 3.2,
    };
    assert_eq!(m.sky_share(0.0), 1.0);
    assert!((m.sky_share(0.5) - 0.6).abs() < 1e-12);
    assert_eq!(m.sky_share(1.0), 0.0);
    // Halfway through each blend, halfway between the classes; no jump anywhere.
    assert!((m.sky_share(0.3) - 0.8).abs() < 1e-12);
    assert!((m.sky_share(0.85) - 0.3).abs() < 1e-12);
    for i in 0..1000 {
        let c = f64::from(i) / 1000.0;
        assert!(
            (m.sky_share(c + 0.001) - m.sky_share(c)).abs() < 0.02,
            "{c}"
        );
    }
    assert!((m.drawn_light(0.0) - 3.2).abs() < 1e-12);
    assert!((m.weight(1.0, 25.0, 0.0) - 0.5).abs() < 1e-12);
}

#[test]
fn night_fog_distance_scales_the_visibility_by_moon_and_darkness() {
    let d = NightFogDistance {
        full_moon: vec![0.35, 0.30],
        new_moon: vec![0.25, 0.20, 0.15, 0.09],
        new_moon_impact: 1.0,
        day: vec![0.8, 0.45, 0.25, 0.05],
    };
    assert_eq!(d.visibility_scale(0, 1.0, 1.0), 1.0);
    assert!((d.visibility_scale(0, 0.0, 0.0) - 0.3125).abs() < 1e-12);
    assert!((d.visibility_scale(0, 1.0, 0.0) - 0.4375).abs() < 1e-12);
    // Level 3 has no full-moon value: the new moon's, here more than the day's.
    assert!((d.visibility_scale(3, 1.0, 0.0) - 1.8).abs() < 1e-12);
    // Half dark, half moon at level 1: 1 + 0.5 × (0.25 / 0.45 − 1).
    assert!((d.visibility_scale(1, 0.5, 0.5) - (1.0 + 0.5 * (0.25 / 0.45 - 1.0))).abs() < 1e-12);
    // Without the day's values nothing changes.
    let none = NightFogDistance {
        day: Vec::new(),
        ..d.clone()
    };
    assert_eq!(none.visibility_scale(0, 0.0, 0.0), 1.0);
    // The new moon's impact scales the new-moon values.
    let half = NightFogDistance {
        new_moon_impact: 0.5,
        ..d
    };
    assert!((half.visibility_scale(2, 0.0, 0.0) - 0.3).abs() < 1e-12);
}

#[test]
fn random_options_scale_per_patrol_and_only_the_enemy() {
    let f = SensorFactors {
        random_sonar: 0.2,
        random_thermocline: 0.25,
        ..SensorFactors::default()
    };
    assert!(!f.is_empty());
    let scales: Vec<(f64, f64)> = (0..50).map(|s| f.enemy_acoustic_scale(s)).collect();
    assert!(
        scales
            .iter()
            .all(|(h, s)| (0.8..=1.2).contains(h) && (0.8..=1.2).contains(s))
    );
    assert!(scales.iter().any(|(h, _)| *h < 0.9) && scales.iter().any(|(h, _)| *h > 1.1));
    assert_eq!(f.enemy_acoustic_scale(3), f.enemy_acoustic_scale(3));
    assert!((0..50).all(|s| (0.75..=1.25).contains(&f.thermocline_scale(s))));
    assert_eq!(SensorFactors::default().enemy_acoustic_scale(3), (1.0, 1.0));
    assert_eq!(SensorFactors::default().thermocline_scale(3), 1.0);
    let a = AcousticFactors {
        enemy_scale: (0.8, 1.1),
        ..AcousticFactors::NONE
    };
    assert_eq!(a.ranges(true, true, 5.0, 40.0, None), (0.8, 1.1));
    assert_eq!(a.ranges(false, false, 5.0, 40.0, None), (1.0, 1.0));
}
