use super::*;
use crate::mission::mis::MisHeader;

fn levels(fog: i64, clouds: i64, precip: i64, wind: f64) -> Levels {
    Levels {
        fog,
        clouds,
        precip,
        wind_heading_deg: 90.0,
        wind_speed: wind,
    }
}

fn mission_rules(v: Variation, hours: f64) -> WeatherRules {
    WeatherRules {
        interval_s: interval_seconds(hours),
        fog: v,
        clouds: v,
        precip: v,
        wind: v,
        drift: Drift::Mission,
    }
}

/// A state with only weather (and a modelled sea).
fn state(seed: u64, w: DynamicWeather) -> SimState {
    let mut s = SimState::new(seed);
    s.set_weather(Some(w));
    s
}

/// As [`state`] without the modelled sea: each sea-wind step would rebuild the wave spectrum
/// (about 1 ms per update), which a test of the levels alone need not pay for.
fn state_no_sea(seed: u64, w: DynamicWeather) -> SimState {
    let mut s = state(seed, w);
    s.sea = crate::sea::Sea::default();
    s
}

/// Runs the weather alone for `hours` in steps of `step_s` seconds (a multiple of 1 s);
/// calls `each` after every step.
fn run(s: &mut SimState, hours: f64, step_s: u64, mut each: impl FnMut(&SimState, &[SimEvent])) {
    let step = step_s * u64::from(TICKS_PER_SECOND);
    let end = s.tick.0 + (hours * 3600.0) as u64 * u64::from(TICKS_PER_SECOND);
    let mut events = Vec::new();
    while s.tick.0 < end {
        events.clear();
        update(s, &mut events);
        each(s, &events);
        s.tick = Tick(s.tick.0 + step);
    }
}

#[test]
fn intervals_follow_the_editor_range() {
    let h = |v: f64| MisHeader {
        weather_interval_h: v,
        ..MisHeader::default()
    };
    assert_eq!(WeatherRules::from_header(&h(0.0)).interval_s, 2.0 * 3600.0);
    assert_eq!(WeatherRules::from_header(&h(5.0)).interval_s, 5.0 * 3600.0);
    assert_eq!(
        WeatherRules::from_header(&h(200.0)).interval_s,
        96.0 * 3600.0
    );
    let r = WeatherRules::from_header(&MisHeader {
        weather_rand: [0, 1, 2, 7],
        ..MisHeader::default()
    });
    assert_eq!(
        (r.fog, r.clouds, r.precip, r.wind),
        (
            Variation::None,
            Variation::Small,
            Variation::Large,
            Variation::Large
        )
    );
    assert!(r.changes());
    assert!(!WeatherRules::default().changes());
    assert!(WeatherRules::patrol(PATROL_INTERVAL_H).changes());
}

#[test]
fn conditions_move_at_bounded_rates() {
    let calm = Conditions::settled(&levels(0, 0, 0, 2.0));
    let storm = Conditions::settled(&levels(3, 2, 2, 15.0));
    let mut c = calm;
    let dt = 60.0;
    for _ in 0..600 {
        let before = c;
        c.advance(&storm, dt);
        assert!((c.wind_speed - before.wind_speed).abs() <= WIND_RATE * dt + 1e-12);
        assert!((c.cloud_cover - before.cloud_cover).abs() <= CLOUD_RATE * dt + 1e-12);
        assert!((c.deck - before.deck).abs() <= DECK_RATE * dt + 1e-12);
        assert!((c.precip_intensity - before.precip_intensity).abs() <= PRECIP_RATE * dt + 1e-12);
        let dln = (c.fog_visibility_m.ln() - before.fog_visibility_m.ln()).abs();
        assert!(dln <= FOG_RATE * dt + 1e-9);
        // The sea lags the wind and never overshoots it.
        assert!(c.sea_wind_speed <= c.wind_speed + 1e-9);
    }
    // Ten hours on: everything but the sea has arrived; the sea close behind.
    assert_eq!(c.wind_speed, 15.0);
    assert_eq!(c.cloud_cover, storm.cloud_cover);
    assert!((c.fog_visibility_m - visibility::fog_level_visibility(3)).abs() < 1e-6);
    assert!(c.sea_wind_speed > 12.0 && c.sea_wind_speed < 15.0, "{c:?}");
    // The wind needs (15 − 2) / 2 = 6.5 hours, the sea about three more time constants.
    let mut c = calm;
    c.advance(&storm, 3600.0);
    assert!((c.wind_speed - 4.0).abs() < 1e-9);
    assert!(c.sea_wind_speed < 3.0);
    // Headings turn the short way round.
    let mut c = Conditions::settled(&Levels {
        wind_heading_deg: 350.0,
        ..levels(0, 0, 0, 5.0)
    });
    let target = Conditions::settled(&Levels {
        wind_heading_deg: 10.0,
        ..levels(0, 0, 0, 5.0)
    });
    c.advance(&target, 3600.0);
    assert!(
        (c.wind_heading_deg - 5.0).abs() < 1e-9,
        "{}",
        c.wind_heading_deg
    );
}

#[test]
fn mission_weather_stays_within_its_variation() {
    let start = levels(1, 1, 0, 6.0);
    for (v, seed) in [(Variation::Small, 3), (Variation::Large, 4)] {
        let w = DynamicWeather::new(start, mission_rules(v, 2.0));
        let mut s = state_no_sea(seed, w);
        let mut changes = std::collections::BTreeSet::new();
        run(&mut s, 400.0, 60, |s, _| {
            let l = *s.weather.as_ref().unwrap().levels();
            let r = v.reach();
            assert!((l.fog - start.fog).abs() <= r && (0..=3).contains(&l.fog));
            assert!((l.clouds - start.clouds).abs() <= r && (0..=2).contains(&l.clouds));
            assert!((l.precip - start.precip).abs() <= r && (0..=2).contains(&l.precip));
            assert!((l.wind_speed - start.wind_speed).abs() <= v.wind_reach() + 1e-9);
            assert!((0.0..=MAX_WIND).contains(&l.wind_speed));
            assert_eq!(l.wind_heading_deg, start.wind_heading_deg);
            changes.insert((l.fog, l.clouds, l.precip, (l.wind_speed * 10.0) as i64));
        });
        let w = s.weather.as_ref().unwrap();
        assert_eq!(w.changes(), 199, "{v:?}");
        assert!(changes.len() > 5, "{v:?}: {changes:?}");
    }
}

#[test]
fn fixed_weather_never_changes_nor_overrides() {
    let w = DynamicWeather::new(levels(0, 1, 0, 8.0), WeatherRules::default());
    let mut s = state(1, w);
    s.sensors.environment.visibility = 1234.0;
    let sea = s.sea.sea_state();
    run(&mut s, 30.0, 60, |_, events| assert!(events.is_empty()));
    assert_eq!(s.sensors.environment.visibility, 1234.0);
    assert_eq!(s.sea.sea_state(), sea);
    assert_eq!(s.weather.as_ref().unwrap().changes(), 0);
}

#[test]
fn the_sea_follows_the_wind_in_whole_steps() {
    let mut w = DynamicWeather::new(levels(0, 0, 0, 3.0), WeatherRules::default());
    w.force(Tick(0), levels(0, 2, 1, 14.0));
    let mut s = state(5, w);
    let mut last = s.sea.sea_state().unwrap().wind.speed;
    let mut rebuilds = 0;
    let mut events_seen = 0;
    run(&mut s, 12.0, 10, |s, events| {
        events_seen += events.len();
        let now = s.sea.sea_state().unwrap().wind.speed;
        assert!(now >= last - 1e-12, "the sea only grows here");
        let step = now - last;
        assert!(
            step == 0.0 || (step - SEA_STEP).abs() < 1e-9,
            "{last} -> {now}"
        );
        if now != last {
            rebuilds += 1;
        }
        last = now;
        let c = s.weather.as_ref().unwrap().conditions();
        assert!(c.sea_wind_speed <= c.wind_speed + 1e-9);
    });
    assert!(last > 12.0 && last < 14.0, "{last}");
    assert!(rebuilds >= 30, "{rebuilds}");
    assert_eq!(events_seen, 1, "one worse-weather report");
    // The sensors' visibility follows: rain and spray now.
    assert!(s.sensors.environment.visibility < 13_000.0);
}

#[test]
fn the_packs_cut_fog_and_storms_short() {
    let limit = BadWeatherLimit {
        fog_intervals: 1,
        storm_intervals: 3,
    };
    for seed in 0..12 {
        let w = DynamicWeather::new(levels(1, 1, 0, 13.0), WeatherRules::patrol(5.0))
            .with_region(Some(150), Some(1));
        let mut s = state_no_sea(seed, w);
        s.tuning.bad_weather = Some(limit);
        let (mut fog, mut storm, mut changes) = (1u32, 1u32, 0u64);
        let mut first = None;
        run(&mut s, 24.0 * 20.0, 60, |s, _| {
            let w = s.weather.as_ref().unwrap();
            first = first.or(w.next_change());
            if w.changes() == changes {
                return;
            }
            changes = w.changes();
            let l = w.levels();
            fog = if l.fog > 0 { fog + 1 } else { 0 };
            storm = if is_storm(l) { storm + 1 } else { 0 };
            assert!(fog <= limit.fog_intervals, "seed {seed}: fog {fog}");
            assert!(storm <= limit.storm_intervals, "seed {seed}: storm {storm}");
            assert!((0.0..=MAX_WIND).contains(&l.wind_speed));
        });
        // The timer starts within the first interval.
        assert!(first.unwrap().seconds() <= 5.0 * 3600.0);
    }
}

#[test]
fn patrols_wander_and_are_deterministic() {
    let history = |seed: u64| {
        let w = DynamicWeather::new(levels(0, 0, 0, 5.0), WeatherRules::patrol(5.0))
            .with_region(Some(0), Some(12));
        let mut s = state_no_sea(seed, w);
        let mut out = Vec::new();
        run(&mut s, 24.0 * 30.0, 300, |s, _| {
            let w = s.weather.as_ref().unwrap();
            if out.len() as u64 != w.changes() {
                out.push(*w.levels());
            }
        });
        out
    };
    let a = history(9);
    assert_eq!(a, history(9));
    assert_ne!(a, history(10));
    assert_eq!(a.len(), 143);
    let mean = a.iter().map(|l| l.wind_speed).sum::<f64>() / a.len() as f64;
    // A month of winter patrol: pulled towards the Atlantic winter's 10 m/s.
    assert!((7.0..13.0).contains(&mean), "{mean}");
    let headings: std::collections::BTreeSet<i64> =
        a.iter().map(|l| l.wind_heading_deg as i64).collect();
    assert!(headings.len() > 20);
    assert!(a.iter().any(|l| l.precip > 0) && a.iter().any(|l| l.clouds == 2));
}

#[test]
fn saved_weather_resumes() {
    let w = DynamicWeather::new(levels(0, 1, 0, 6.0), WeatherRules::patrol(2.0));
    let mut s = state(11, w);
    run(&mut s, 7.0, 60, |_, _| {});
    let w = s.weather.clone().unwrap();
    let back = DynamicWeather::restore(*w.rules(), &w.saved());
    assert_eq!(back.saved(), w.saved());
    let mut a = s.clone();
    let mut b = s.clone();
    b.set_weather(Some(back));
    run(&mut a, 10.0, 60, |_, _| {});
    run(&mut b, 10.0, 60, |_, _| {});
    assert_eq!(a.weather.unwrap().saved(), b.weather.unwrap().saved());
}

#[test]
fn snow_in_the_arctic_winter() {
    let w = DynamicWeather::new(levels(0, 2, 2, 5.0), WeatherRules::default())
        .with_region(Some(visibility::ARCTIC_SEA_TYPE), Some(1));
    assert_eq!(w.precipitation(), Precipitation::Snow);
    let w = w.with_region(Some(0), Some(1));
    assert_eq!(w.precipitation(), Precipitation::Rain);
}

#[test]
fn fog_lies_in_patches_that_start_at_the_mission_fog_and_drift() {
    // A fixed foggy mission: one weather everywhere but for the fog patches.
    let mut s = state(
        5,
        DynamicWeather::new(levels(1, 0, 0, 6.0), WeatherRules::default()),
    );
    let mut events = Vec::new();
    update(&mut s, &mut events);
    let w = s.weather.as_ref().expect("weather");
    let fog = visibility::fog_level_visibility(1);
    // Exactly the mission's fog at the player's start.
    assert!((w.conditions_at(0.0, 0.0).fog_visibility_m - fog).abs() < 1e-6);
    let around: Vec<f64> = (0..40)
        .map(|k| {
            w.conditions_at(k as f64 * 1700.0, -(k as f64) * 900.0)
                .fog_visibility_m
        })
        .collect();
    let (lo, hi) = around
        .iter()
        .fold((f64::MAX, 0.0f64), |(lo, hi), &v| (lo.min(v), hi.max(v)));
    assert!(lo < 0.8 * fog && hi > 1.2 * fog, "{lo} {hi}");
    assert!(
        hi <= visibility::fog_level_visibility(0) + 1e-6,
        "never clearer than clear air"
    );
    assert!(w.varies_by_position());
    assert!(w.fog_patches().strength > 0.99);
    // Clear air has no patches.
    let mut clear = state(
        5,
        DynamicWeather::new(levels(0, 0, 0, 6.0), WeatherRules::default()),
    );
    update(&mut clear, &mut events);
    let c = clear.weather.as_ref().expect("weather");
    assert_eq!(c.fog_patches().strength, 0.0);
    assert_eq!(
        c.conditions_at(30_000.0, 5_000.0).fog_visibility_m,
        c.conditions().fog_visibility_m
    );
    // The patches drift over a boat lying still: the fog here changes with time.
    let before = s.weather.as_ref().unwrap().visibility_m();
    run(&mut s, 2.0, 60, |_, _| {});
    let after = s.weather.as_ref().unwrap().visibility_m();
    assert!((after / before - 1.0).abs() > 0.01, "{before} {after}");
    // Held weather: no patches.
    let mut held = s.weather.clone().unwrap();
    held.hold(Some(HeldWeather::default()));
    assert!(!held.varies_by_position());
}
