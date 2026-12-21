use super::*;

/// Midnight UTC of a date as a Julian day.
fn day(y: i32, m: u8, d: u8) -> JulianDay {
    UtcDateTime::midnight(y, m, d).unwrap().julian_day()
}

#[test]
fn stock_changes_nothing_and_the_year_runs_by_the_hour() {
    let f = SensorFactors::default();
    assert!(f.is_empty());
    assert_eq!(f.year_factor(Some(day(1943, 7, 1))), 1.0);
    // OAE's table (*data*).
    let f = SensorFactors {
        year_effect: vec![
            (1939, 1.0),
            (1940, 1.0),
            (1941, 0.9),
            (1942, 0.8),
            (1943, 0.5),
            (1944, 0.3),
            (1945, 0.1),
        ],
        ..SensorFactors::default()
    };
    assert_eq!(f.year_value(1938), 1.0);
    assert_eq!(f.year_value(1944), 0.3);
    assert_eq!(f.year_factor(None), 1.0);
    // 1 January: this year's value; 1 July 1943 (hour 4344 of 8760): about halfway from
    // 0.5 to 0.3.
    assert!((f.year_factor(Some(day(1943, 1, 1))) - 0.5).abs() < 1e-12);
    let july = f.year_factor(Some(day(1943, 7, 1)));
    assert!(
        (july - (0.5 - 0.2 * 4344.0 / 8760.0)).abs() < 1e-9,
        "{july}"
    );
    assert!((july - 0.40).abs() < 0.005);
    // The last entry holds after the table.
    assert!((f.year_factor(Some(day(1945, 9, 1))) - 0.1).abs() < 1e-12);
    // It rises nowhere it should fall: 1942 → 1943 falls smoothly through the year.
    let late = f.year_factor(Some(day(1942, 12, 31)));
    assert!(late > 0.5 && late < 0.502, "{late}");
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
}

/// OAE's night light keys (*data*: the global tuning file's night block).
fn oae_night_light() -> NightLight {
    NightLight {
        night: [1.4; 4],
        threshold_tan: -0.25,
        full_moon_impact: 0.6,
        cloudy_share: 0.6,
        fade_elevation_deg: 50.0,
    }
}

const CLEAR: [f64; 4] = [1.0, 0.0, 0.0, 0.0];

/// OAE's day weight: the reciprocal of `Sim.cfg`'s light factor 1.3 (*data*).
const DAY: f64 = 1.0 / 1.3;

#[test]
fn the_night_light_ramps_in_the_suns_tangent_to_the_weathers_reciprocal() {
    let n = oae_night_light();
    assert_eq!(light_weight(1.3), Some(DAY));
    assert_eq!(light_weight(0.0), None);
    let night = n.night_value(&CLEAR, DAY);
    assert!((night - 1.0 / 1.4).abs() < 1e-12);
    // Sun at the horizon: the day's weight; halfway down the tangent: halfway; at the
    // threshold and below: the night's.
    assert_eq!(n.ramp(DAY, night, 0.0), DAY);
    let half = n.ramp(DAY, night, -0.125);
    assert!((half - 0.5 * (DAY + 1.0 / 1.4)).abs() < 1e-12, "{half}");
    assert!((n.ramp(DAY, night, -0.25) - night).abs() < 1e-12);
    assert!((n.ramp(DAY, night, -0.6) - night).abs() < 1e-12);
    // In full dark without a moon the eyes divide by the file's night factor itself.
    assert!((eye_light_factor(night) - 1.4).abs() < 1e-12);
    // A plain linear ramp: the same tangent gives the same value every time, it does not
    // drift back towards the day's.
    assert_eq!(n.ramp(DAY, night, -0.2), n.ramp(DAY, night, -0.2));
    // The sun up keeps the day's value whatever the moon.
    let day_sky = NightSky {
        sun_elevation_deg: 10.0,
        classes: CLEAR,
        moon_brightness: 1.0,
        moon_elevation_deg: 60.0,
        northern_lights: 0.0,
    };
    assert_eq!(n.value(DAY, &day_sky, MOON_ALBEDO), DAY);
    assert!((eye_light_factor(DAY) - 1.3).abs() < 1e-12);
    // The weather's factors blend by the classes' shares (their reciprocals); a class at 0
    // keeps the day's weight.
    let mixed = NightLight {
        night: [2.0, 4.0, 0.0, 1.0],
        ..n
    };
    let v = mixed.night_value(&[0.5, 0.5, 0.0, 0.0], DAY);
    assert!((v - (0.25 + 0.125)).abs() < 1e-12);
    assert!((mixed.night_value(&[0.0, 0.0, 1.0, 0.0], DAY) - DAY).abs() < 1e-12);
}

#[test]
fn the_moon_share_is_the_cube_of_the_phase_faded_low_and_clouded() {
    let n = oae_night_light();
    // Full, half and new moon high in a clear sky.
    assert!((n.moon_share(1.0, 60.0, &CLEAR, MOON_ALBEDO) - 1.0).abs() < 1e-12);
    assert!((n.moon_share(0.5, 60.0, &CLEAR, MOON_ALBEDO) - 0.125).abs() < 1e-12);
    assert_eq!(n.moon_share(0.0, 60.0, &CLEAR, MOON_ALBEDO), 0.0);
    // At 25 degrees, half its height's fade; below the horizon none.
    assert!((n.moon_share(1.0, 25.0, &CLEAR, MOON_ALBEDO) - 0.5).abs() < 1e-12);
    assert_eq!(n.moon_share(1.0, -1.0, &CLEAR, MOON_ALBEDO), 0.0);
    // Cloudy passes the cloudy share, overcast and rain none.
    assert!((n.moon_share(1.0, 60.0, &[0.0, 1.0, 0.0, 0.0], MOON_ALBEDO) - 0.6).abs() < 1e-12);
    assert_eq!(
        n.moon_share(1.0, 60.0, &[0.0, 0.0, 1.0, 0.0], MOON_ALBEDO),
        0.0
    );
    assert_eq!(
        n.moon_share(1.0, 60.0, &[0.0, 0.0, 0.0, 1.0], MOON_ALBEDO),
        0.0
    );
    // The multiplier is capped at 1 after it.
    assert!((n.moon_share(1.0, 60.0, &CLEAR, 3.0) - 1.0).abs() < 1e-12);
    // The phase's brightness from the illuminated fraction: linear in the phase angle.
    assert!((phase_brightness(1.0) - 1.0).abs() < 1e-12);
    assert!((phase_brightness(0.5) - 0.5).abs() < 1e-12);
    assert!(phase_brightness(0.0).abs() < 1e-12);
    // A clear full moon high at full dark: the weight 0.714 / 0.4 = 1.79, so the eyes
    // divide by 1.4 × 0.4 = 0.56 (the file's example: the factor less impact × factor).
    let sky = NightSky {
        sun_elevation_deg: -30.0,
        classes: CLEAR,
        moon_brightness: 1.0,
        moon_elevation_deg: 60.0,
        northern_lights: 0.0,
    };
    let v = n.value(DAY, &sky, MOON_ALBEDO);
    assert!((v - 1.0 / 1.4 / 0.4).abs() < 1e-9, "{v}");
    assert!((eye_light_factor(v) - 0.56).abs() < 1e-9);
    // A half moon lowers it by an eighth as much, a new moon not at all.
    let half = NightSky {
        moon_brightness: 0.5,
        ..sky
    };
    let h = eye_light_factor(n.value(DAY, &half, MOON_ALBEDO));
    assert!((h - 1.4 * (1.0 - 0.6 * 0.125)).abs() < 1e-9, "{h}");
    assert!(eye_light_factor(v) < h && h < 1.4);
    // The northern lights add the night's base × their share after the moon's divisor.
    let lit = NightSky {
        northern_lights: 0.1,
        ..sky
    };
    assert!((n.value(DAY, &lit, MOON_ALBEDO) - v - 0.1 / 1.4).abs() < 1e-12);
    // No weight: no sight by the light.
    assert_eq!(eye_light_factor(0.0), f64::INFINITY);
}

#[test]
fn the_northern_lights_raise_the_night_light_beside_the_moon() {
    use crate::sensors::aurora::NorthernLights;
    let n = oae_night_light();
    // OAE's northern lights (*data*).
    let aurora = NorthernLights {
        light_multiplier: 5.0,
        opacity_multiplier: 0.6,
        max_interval_s: 12.0 * 3600.0,
        max_duration_s: 2.0 * 3600.0,
        impact: 0.15,
        threshold_tan: -0.25,
        start_zone_m: 6_500_000.0,
        end_zone_m: 7_000_000.0,
    };
    // At full dark without a moon, strength 0.5: the night's 1 / 1.4 gains
    // (1 / 1.4) × 0.5 / (1 − 0.15 × 0.5).
    let dark = NightSky {
        sun_elevation_deg: -30.0,
        classes: CLEAR,
        moon_brightness: 0.0,
        moon_elevation_deg: -10.0,
        northern_lights: aurora.share(0.5),
    };
    let base = 1.0 / 1.4;
    let v = n.value(DAY, &dark, MOON_ALBEDO);
    assert!((v - (base + base * 0.5 / 0.925)).abs() < 1e-12, "{v}");
    // A lower factor than the moonless night's 1.4: the aurora helps the enemy see.
    assert!(eye_light_factor(v) < 1.4);
    // The term rides beside the moon's, before the one conversion: a clear full moon
    // divides the base, the aurora still adds base × share.
    let moon = NightSky {
        moon_brightness: 1.0,
        moon_elevation_deg: 60.0,
        ..dark
    };
    let m = n.value(DAY, &moon, MOON_ALBEDO);
    assert!((m - (base / 0.4 + base * 0.5 / 0.925)).abs() < 1e-12, "{m}");
    // By day nothing: the day's value stands.
    let day = NightSky {
        sun_elevation_deg: 10.0,
        ..dark
    };
    assert_eq!(n.value(DAY, &day, MOON_ALBEDO), DAY);
    // Through the state: a night at 68° N in an episode lowers the enemy's factor (more
    // sight) and draws the aurora; stock has none.
    let mut state = moonlit_night(SensorFactors {
        night_light: Some(n),
        northern_lights: Some(aurora),
        ..SensorFactors::default()
    });
    if let Some(c) = state.sensors.sky.as_mut() {
        c.origin = opensh_core::coords::WorldPos(glam::DVec3::new(0.0, 0.0, -68.0 * 120_000.0));
    }
    let t = (0..20_000)
        .map(|k| f64::from(k) * 60.0)
        .find(|&t| aurora.episode_at(state.seed, t).is_some())
        .expect("an episode");
    state.tick = crate::time::Tick((t * f64::from(crate::time::TICKS_PER_SECOND)) as u64);
    assert!((northern_lights_share(&state) - 1.0 / 0.85).abs() < 1e-12);
    let without = SensorFactors {
        northern_lights: None,
        ..state.tuning.sensor_factors.clone()
    };
    let mut plain = state.clone();
    plain.tuning.sensor_factors = without;
    let lifted = enemy_light_factor(&state, 1.3).unwrap();
    let before = enemy_light_factor(&plain, 1.3).unwrap();
    assert!(lifted < before, "{lifted} {before}");
    let look = night_look(&state);
    assert!((look.aurora_light - 5.0).abs() < 1e-12);
    assert!((look.aurora_opacity - 0.6).abs() < 1e-12);
    assert_eq!(night_look(&plain).aurora_opacity, 0.0);
}

#[test]
fn the_moon_divisor_falls_back_to_one_when_not_positive() {
    let n = oae_night_light();
    assert!((n.moon_divisor(1.0) - 0.4).abs() < 1e-12);
    assert_eq!(n.moon_divisor(0.0), 1.0);
    let whole = NightLight {
        full_moon_impact: 1.0,
        ..n
    };
    assert_eq!(whole.moon_divisor(1.0), 1.0);
    let over = NightLight {
        full_moon_impact: 1.5,
        ..n
    };
    assert_eq!(over.moon_divisor(0.8), 1.0);
}

#[test]
fn the_sky_classes_sum_to_one_and_rain_takes_its_share() {
    for i in 0..=100 {
        let c = f64::from(i) / 100.0;
        for r in [0.0, 0.3, 1.0] {
            let w = sky_classes(c, r);
            assert!((w.iter().sum::<f64>() - 1.0).abs() < 1e-12);
            assert!((w[3] - r).abs() < 1e-12);
        }
    }
    assert_eq!(sky_classes(0.0, 0.0), [1.0, 0.0, 0.0, 0.0]);
    assert_eq!(sky_classes(1.0, 0.0), [0.0, 0.0, 1.0, 0.0]);
    assert_eq!(rain_share(0.0), 0.0);
    assert_eq!(rain_share(0.25), 0.5);
    assert_eq!(rain_share(1.0), 1.0);
}

#[test]
fn the_night_light_reads_its_keys_outside_the_crew_visuals_switch() {
    let keys = |k: &str| -> Option<f64> {
        match k {
            "Night light factor clear"
            | "Night light factor cloudy"
            | "Night light factor overcast"
            | "Night light factor overcast rain mist" => Some(1.4),
            "Night light threshold sun under horizon" => Some(-0.25),
            "Impact full moon on light factor" => Some(0.6),
            "Moon light intensity cloudy as % from clear wheather" => Some(0.6),
            "Start fading Moonlight degree above horizon" => Some(50.0),
            "Moon light multiplier" => Some(3.2),
            _ => None,
        }
    };
    let mut f = SensorFactors::default();
    f.read_night(&keys, false);
    assert_eq!(f.night_light, Some(oae_night_light()));
    // Without the switch the player's moon keeps only its drawn light.
    assert_eq!(f.moonlight.map(|m| m.full_moon_impact), Some(0.0));
    assert!(f.night_fog.is_none());
    let mut on = SensorFactors::default();
    on.read_night(&keys, true);
    assert_eq!(on.moonlight.map(|m| m.full_moon_impact), Some(0.6));
    assert_eq!(on.night_light, f.night_light);
    // No night light keys: none.
    let mut none = SensorFactors::default();
    none.read_night(&|_| None, true);
    assert!(none.night_light.is_none() && none.is_empty());
}

/// A state at full dark (sun 30 degrees down) under a full moon 60 degrees up in a clear
/// sky, with `factors`.
fn moonlit_night(factors: SensorFactors) -> crate::state::SimState {
    use crate::sensors::daylight::{Light, SkyClock};
    let mut state = crate::state::SimState::new(1);
    state.tuning.sensor_factors = factors;
    let mut clock = SkyClock::new(day(1941, 1, 15), Default::default(), 0.0);
    clock.light = Some(Light {
        sun_elevation_deg: -30.0,
        moon_elevation_deg: 60.0,
        moon_illuminated: 1.0,
        lux: 0.25,
        daylight: 0.2,
    });
    state.sensors.sky = Some(clock);
    state.sensors.environment.daylight = 0.2;
    state
}

fn oae_moonlight() -> Moonlight {
    Moonlight {
        full_moon_impact: 0.6,
        cloudy_share: 0.6,
        fade_elevation_deg: 50.0,
        light_multiplier: 3.2,
    }
}

#[test]
fn the_enemys_factor_moves_at_night_while_stock_and_the_player_side_stay() {
    use crate::sensors::{TargetLight, pass};
    // Stock: no night light; the day's factor stands and the enemy's eyes see what they
    // saw before.
    let stock = moonlit_night(SensorFactors::default());
    assert_eq!(enemy_light_factor(&stock, 1.0), None);
    let (env, cfg, _) = pass::light(&stock);
    assert_eq!(cfg.light_factor, stock.sensors.visual.light_factor);
    assert_eq!(env.daylight, 0.2);
    // OAE: the enemy's factor follows the night light (a clear full moon high: 1.4 × 0.4).
    let oae = moonlit_night(SensorFactors {
        moonlight: Some(oae_moonlight()),
        night_light: Some(oae_night_light()),
        ..SensorFactors::default()
    });
    let f = enemy_light_factor(&oae, 1.3).expect("night light");
    assert!((f - 0.56).abs() < 1e-9, "{f}");
    let mut oae_day = oae.clone();
    oae_day.sensors.visual.light_factor = 1.3;
    let (env, cfg, _) = pass::light(&oae_day);
    assert!((cfg.light_factor - f).abs() < 1e-12);
    // The environment's daylight stays the sky's: the moon acts by who looks.
    assert_eq!(env.daylight, 0.2);
    // The night's fog distance is handed on for the player's side alone: the environment's
    // visibility, which the enemy's eyes read, stays the weather's.
    let mut foggy = oae_day;
    foggy.tuning.sensor_factors.night_fog_distance = Some(NightFogDistance {
        full_moon: vec![0.35],
        new_moon: vec![0.25],
        new_moon_impact: 1.0,
        day: vec![0.8],
    });
    let (env, _, scale) = pass::light(&foggy);
    assert_eq!(env.visibility, foggy.sensors.environment.visibility);
    assert!(scale < 1.0, "{scale}");
    // The light on a target: the player's side keeps the moon's darkness scaling, the
    // enemy's eyes see the sky's light where the night light carries the moon, and every
    // eye keeps it in a set without the night light.
    let m = oae_moonlight();
    let target = |moon_for_enemy: bool| TargetLight {
        ambient: 0.2,
        sun: 0.0,
        sun_azimuth: 0.0,
        sun_altitude: 0.0,
        moonlit: Some((m, 1.0)),
        moon_for_enemy,
        lamp: 0.0,
        beams: Default::default(),
        flash: 0.0,
    };
    let lit = m.lit(0.2, 1.0);
    assert!(lit > 0.2);
    assert_eq!(target(false).towards(90.0, false), lit);
    assert_eq!(target(true).towards(90.0, false), lit);
    assert_eq!(target(false).towards(90.0, true), 0.2);
    assert_eq!(target(true).towards(90.0, true), lit);
    assert!(!pass::moon_reaches_enemy(&oae));
    assert!(pass::moon_reaches_enemy(&stock));
}
