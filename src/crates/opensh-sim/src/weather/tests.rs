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
fn every_mission_changes_at_seasonal_intervals() {
    // Whatever the header says (all `*Rand` keys 0, no interval).
    let r = WeatherRules::from_header(&MisHeader::default());
    assert!(r.changes() && r.drift == Drift::Mission);
    assert!(!WeatherRules::default().changes());
    assert!(WeatherRules::patrol().changes());
    // About four days in mid-winter, about nine hours in mid-summer, never under five.
    assert!((interval_hours(Some(1)) - 96.0).abs() < 1e-9);
    assert!((interval_hours(Some(7)) - 9.0).abs() < 1e-9);
    assert!((1..=12).all(|m| interval_hours(Some(m)) >= MIN_INTERVAL_H));
    assert!(interval_hours(Some(1)) > interval_hours(Some(4)));
    assert!(interval_hours(Some(4)) > interval_hours(Some(7)));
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
    // The wind arrives within minutes (13 m/s in 260 s), the sea hours later.
    let mut c = calm;
    c.advance(&storm, 300.0);
    assert_eq!(c.wind_speed, 15.0);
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
    c.advance(&target, 10.0);
    assert!(
        (c.wind_heading_deg - 356.0).abs() < 1e-9,
        "{}",
        c.wind_heading_deg
    );
}

#[test]
fn changes_are_large_and_the_fog_follows_the_sky() {
    let (mut winds, mut clouds, mut heads) = (Vec::new(), [false; 3], Vec::new());
    for n in 1..400 {
        let r = |salt: u64| roll(3, n, salt);
        let l = change::free_step(WIND_FLOOR, &r);
        assert!((WIND_FLOOR..=MAX_WIND).contains(&l.wind_speed));
        clouds[l.clouds as usize] = true;
        winds.push(l.wind_speed);
        heads.push(l.wind_heading_deg as i64 / 30);
        // Fog by the sky: rain 3, overcast 1-3, otherwise 0-1.
        match (l.precip, l.clouds) {
            (p, _) if p > 0 => assert_eq!(l.fog, 3),
            (_, 2) => assert!((1..=3).contains(&l.fog)),
            _ => assert!((0..=1).contains(&l.fog)),
        }
        assert!(l.precip <= l.clouds);
    }
    assert!(clouds.iter().all(|&c| c));
    assert!(winds.iter().any(|&w| w < 2.0) && winds.iter().any(|&w| w > 13.0));
    assert!(
        heads
            .iter()
            .collect::<std::collections::BTreeSet<_>>()
            .len()
            >= 10
    );
    // The far north's floor.
    let r = |salt: u64| roll(9, 1, salt);
    let floor = wind_floor(Some(visibility::ARCTIC_SEA_TYPE), 7.5);
    assert_eq!(floor, 7.5);
    assert!(change::free_step(floor, &r).wind_speed >= 7.5);
    assert_eq!(wind_floor(Some(0), 7.5), WIND_FLOOR);
}

#[test]
fn a_mission_with_fixed_looking_weather_still_changes() {
    let w = DynamicWeather::new(
        levels(0, 0, 0, 5.0),
        WeatherRules::from_header(&MisHeader::default()),
    )
    .with_region(Some(0), Some(7));
    let mut s = state_no_sea(2, w);
    run(&mut s, 24.0 * 5.0, 300, |_, _| {});
    // Summer: a change every 9 hours.
    let n = s.weather.as_ref().unwrap().changes();
    assert!((11..=14).contains(&n), "{n}");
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
        let w = DynamicWeather::new(levels(1, 1, 0, 13.0), WeatherRules::patrol())
            .with_region(Some(150), Some(1));
        let mut s = state_no_sea(seed, w);
        s.tuning.bad_weather = Some(limit);
        let (mut fog, mut storm, mut changes) = (1u32, 1u32, 0u64);
        let mut first = None;
        run(&mut s, 24.0 * 60.0, 600, |s, _| {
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
        assert!(first.unwrap().seconds() <= interval_hours(Some(1)) * 3600.0);
    }
}

#[test]
fn patrols_wander_and_are_deterministic() {
    let history = |seed: u64| {
        let w = DynamicWeather::new(levels(0, 0, 0, 5.0), WeatherRules::patrol())
            .with_region(Some(0), Some(12));
        let mut s = state_no_sea(seed, w);
        let mut out = Vec::new();
        run(&mut s, 24.0 * 365.0, 3600, |s, _| {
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
    // A year of December weather: an interval of about 3.5 days.
    assert!((80..=130).contains(&a.len()), "{}", a.len());
    let mean = a.iter().map(|l| l.wind_speed).sum::<f64>() / a.len() as f64;
    // Winds drawn over the whole range.
    assert!((5.5..9.5).contains(&mean), "{mean}");
    let headings: std::collections::BTreeSet<i64> =
        a.iter().map(|l| l.wind_heading_deg as i64).collect();
    assert!(headings.len() > 20);
    assert!(a.iter().any(|l| l.precip > 0) && a.iter().any(|l| l.clouds == 2));
}

#[test]
fn saved_weather_resumes() {
    let w = DynamicWeather::new(levels(0, 1, 0, 6.0), WeatherRules::patrol());
    let mut s = state(11, w);
    run(&mut s, 40.0, 60, |_, _| {});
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
fn rain_not_snow_in_the_arctic_winter() {
    let w = DynamicWeather::new(levels(0, 2, 2, 5.0), WeatherRules::default())
        .with_region(Some(visibility::ARCTIC_SEA_TYPE), Some(1));
    assert_eq!(w.precipitation(), Precipitation::Rain);
    let w = w.with_region(Some(0), Some(1));
    assert_eq!(w.precipitation(), Precipitation::Rain);
}

#[test]
fn fog_is_uniform() {
    // A foggy mission: the same fog at every place and time of the day; no patches.
    let mut s = state(
        5,
        DynamicWeather::new(
            levels(1, 0, 0, 6.0),
            WeatherRules::from_header(&MisHeader::default()),
        ),
    );
    let mut events = Vec::new();
    update(&mut s, &mut events);
    let w = s.weather.as_ref().expect("weather");
    let fog = visibility::fog_level_visibility(1);
    for k in 0..40 {
        let c = w.conditions_at(k as f64 * 1700.0, -(k as f64) * 900.0);
        assert!((c.fog_visibility_m - fog).abs() < 1e-6);
    }
    let before = w.visibility_m();
    run(&mut s, 2.0, 60, |_, _| {});
    let after = s.weather.as_ref().unwrap().visibility_m();
    assert!((after / before - 1.0).abs() < 1e-9, "{before} {after}");
}
