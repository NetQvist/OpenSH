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
    // 96 h on 1 January, about 48 h in early April and October, 9 h in midsummer.
    let north = Some(50.0);
    assert_eq!(interval_hours(season_day(1, 1, 0.0), north), 96.0);
    assert_eq!(interval_hours(season_day(4, 1, 0.0), north), 48.0);
    assert!((47.0..=49.0).contains(&interval_hours(season_day(10, 1, 0.0), north)));
    assert_eq!(interval_hours(season_day(6, 20, 0.0), north), 9.0);
    assert_eq!(interval_hours(season_day(7, 2, 0.0), north), 9.0);
    // Mirrored in the south; 9 h all year on the equator; half way between at 10°.
    assert_eq!(interval_hours(season_day(7, 1, 0.0), Some(-40.0)), 96.0);
    assert_eq!(interval_hours(season_day(1, 1, 0.0), Some(-40.0)), 9.0);
    assert_eq!(interval_hours(season_day(1, 1, 0.0), Some(0.0)), 9.0);
    assert_eq!(interval_hours(season_day(1, 1, 0.0), Some(10.0)), 48.0);
    for m in 1..=12 {
        assert!(interval_hours(season_day(m, 15, 0.0), north) >= 9.0);
    }
}

#[test]
fn conditions_move_at_bounded_rates() {
    let calm = Conditions::settled(&levels(0, 0, 0, 2.0));
    let storm = Conditions::settled(&levels(3, 2, 2, 15.0));
    let mut c = calm;
    let rates = ChangeRates::default();
    let dt = 60.0;
    for _ in 0..600 {
        let before = c;
        c.advance(&storm, dt, &rates);
        assert!((c.wind_speed - before.wind_speed).abs() <= WIND_RATE * dt + 1e-12);
        let clouds = CLOUD_RATE * before.wind_speed * dt;
        assert!((c.cloud_cover - before.cloud_cover).abs() <= clouds + 1e-12);
        assert!((c.deck - before.deck).abs() <= DECK_STEPS * clouds + 1e-12);
        assert!((c.precip_intensity - before.precip_intensity).abs() <= PRECIP_RATE * dt + 1e-12);
        let dln = (c.fog_visibility_m.ln() - before.fog_visibility_m.ln()).abs();
        assert!(dln <= fog_span() * FOG_RATE * dt + 1e-9);
        assert!(c.sea_wind_speed <= c.wind_speed + 1e-9);
    }
    assert_eq!(c.wind_speed, 15.0);
    assert_eq!(c.cloud_cover, storm.cloud_cover);
    assert!((c.fog_visibility_m - visibility::fog_level_visibility(3)).abs() < 1e-6);
    // The wind follows at 1 m/s a second (0 to 15 in about 15 s), the sea within minutes.
    let mut c = calm;
    for _ in 0..13 {
        c.advance(&storm, 1.0, &rates);
    }
    assert_eq!(c.wind_speed, 15.0);
    for _ in 0..300 {
        c.advance(&storm, 1.0, &rates);
    }
    assert!(c.sea_wind_speed > 14.0, "{}", c.sea_wind_speed);
    // Headings turn the short way round, a degree a second.
    let mut c = Conditions::settled(&Levels {
        wind_heading_deg: 350.0,
        ..levels(0, 0, 0, 5.0)
    });
    let target = Conditions::settled(&Levels {
        wind_heading_deg: 10.0,
        ..levels(0, 0, 0, 5.0)
    });
    c.advance(&target, 6.0, &rates);
    assert!(
        (c.wind_heading_deg - 356.0).abs() < 1e-9,
        "{}",
        c.wind_heading_deg
    );
}

#[test]
fn changes_walk_and_rain_needs_overcast() {
    let rule = WeatherRule::default();
    let mut from = levels(0, 1, 0, 8.0);
    let mut walk = Walk::default();
    let (mut winds, mut steps, mut heads) = (Vec::new(), Vec::new(), Vec::new());
    for n in 1..2000 {
        let r = |salt: u64| roll(3, n, salt);
        let (l, w) = change::walk_step(&from, walk, &rule, WIND_FLOOR, Tick(n), &r);
        assert!((WIND_FLOOR..=MAX_WIND).contains(&l.wind_speed), "{l:?}");
        // Rain only under overcast; the weather level by the sky.
        match (l.precip, l.clouds) {
            (p, c) if p > 0 => assert!(c == 2 && l.fog == 3, "{l:?}"),
            (_, 2) => assert!((1..=2).contains(&l.fog), "{l:?}"),
            _ => assert!((0..=1).contains(&l.fog), "{l:?}"),
        }
        // Never three rises in a row.
        assert!(w.rises <= RISES_IN_A_ROW, "{w:?}");
        winds.push(l.wind_speed);
        steps.push((l.clouds - from.clouds).abs());
        heads.push(change::signed_angle(
            from.wind_heading_deg,
            l.wind_heading_deg,
        ));
        (from, walk) = (l, w);
    }
    assert!(winds.iter().any(|&w| w < 2.0) && winds.iter().any(|&w| w >= MAX_WIND));
    // The cloud level often stays, often moves.
    let stays = steps.iter().filter(|&&s| s == 0).count() as f64 / steps.len() as f64;
    assert!((0.25..0.7).contains(&stays), "{stays}");
    assert!(heads.iter().all(|h| h.abs() <= HEADING_WALK + 1e-9));
    // The level steps: none a quarter of the time, else -3..3 alike.
    let counts = (0..10_000).fold([0u32; 7], |mut c, k| {
        c[(change::level_step(k as f64 / 10_000.0) + 3) as usize] += 1;
        c
    });
    let near = |n: u32, want: i64| (i64::from(n) - want).abs() <= 1;
    assert!(near(counts[3], 2500), "{counts:?}");
    assert!(
        counts
            .iter()
            .enumerate()
            .all(|(i, &n)| i == 3 || near(n, 1250)),
        "{counts:?}"
    );
    // The floor: far north 7.5 (OAE 5), GWX 3 everywhere.
    assert_eq!(wind_floor(Some(65.0), None, 7.5, None), 7.5);
    assert_eq!(wind_floor(Some(-61.0), None, 5.0, None), 5.0);
    assert_eq!(wind_floor(Some(50.0), None, 7.5, None), WIND_FLOOR);
    assert_eq!(wind_floor(Some(70.0), None, 7.5, Some(3.0)), 3.0);
    assert_eq!(wind_floor(Some(10.0), None, 7.5, Some(3.0)), 3.0);
    assert_eq!(
        wind_floor(None, Some(visibility::ARCTIC_SEA_TYPE), 7.5, None),
        7.5
    );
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
fn the_sea_follows_the_wind_within_minutes() {
    let mut w = DynamicWeather::new(levels(0, 0, 0, 3.0), WeatherRules::default());
    w.force(Tick(0), levels(0, 2, 1, 14.0));
    let mut s = state(5, w);
    let mut events_seen = 0;
    let mut grown = None;
    run(&mut s, 0.5, 10, |s, events| {
        events_seen += events.len();
        let now = s.sea.sea_state().unwrap().wind.speed;
        let c = s.weather.as_ref().unwrap().conditions();
        assert!(c.sea_wind_speed <= c.wind_speed + 1e-9);
        if grown.is_none() && now > 13.0 {
            grown = Some(s.tick.seconds());
        }
    });
    let grown = grown.expect("the sea grew");
    assert!(grown < 600.0, "{grown}");
    assert_eq!(events_seen, 1, "one worse-weather report");
    // The sensors' visibility follows: rain and spray now.
    assert!(s.sensors.environment.visibility < 13_000.0);
}

#[test]
fn the_packs_change_on_their_own_rules() {
    // OAE: every 19 hours in mid-winter as in summer, the first change within the first
    // interval.
    let oae = WeatherRule {
        fixed_interval_h: Some(18.0),
        random_first: true,
        change_at_start: false,
        past_max: WindPastMax::Redraw,
        storm_end: true,
        least_wind: None,
        rates: ChangeRates::default(),
    };
    let w = DynamicWeather::new(levels(0, 1, 0, 8.0), WeatherRules::patrol())
        .with_region(Some(0), Some(1));
    let mut s = state_no_sea(4, w);
    s.tuning.weather = oae;
    let mut changes = Vec::new();
    run(&mut s, 24.0 * 20.0, 600, |s, _| {
        let w = s.weather.as_ref().unwrap();
        if w.changes() as usize != changes.len() {
            changes.push(s.tick.seconds() / 3600.0);
        }
    });
    assert!(changes[0] <= 19.0 + 1e-9, "{changes:?}");
    for d in changes.windows(2) {
        assert!((d[1] - d[0] - 19.0).abs() < 0.2, "{changes:?}");
    }
    // GWX: no wind under 3 m/s but what a fold leaves (the floor comes first).
    let gwx = WeatherRule {
        random_first: true,
        past_max: WindPastMax::Fold,
        least_wind: Some(3.0),
        ..WeatherRule::default()
    };
    let mut from = levels(0, 2, 1, 14.0);
    let mut walk = Walk {
        storm_start: Some(Tick(0)),
        ..Walk::default()
    };
    let mut folded = 0;
    for n in 1..3000 {
        let r = |salt: u64| roll(8, n, salt);
        let now = Tick(n * 3600 * u64::from(TICKS_PER_SECOND));
        let (l, w) = change::walk_step(&from, walk, &gwx, 3.0, now, &r);
        // A fold (a new storm's stamp restarts the count first).
        let fold = w.folds > walk.folds || (w.folds == 1 && w.storm_start != walk.storm_start);
        assert!(
            (fold || l.wind_speed >= 3.0) && l.wind_speed <= MAX_WIND,
            "{l:?}"
        );
        folded += u32::from(fold);
        assert!(w.folds <= STORM_FOLDS);
        (from, walk) = (l, w);
    }
    assert!(folded > 0);
    // OAE's storm end: the second change at the rain level starts calm and clear.
    let mut walk = Walk::default();
    let storm = levels(3, 2, 2, 15.0);
    let r = |salt: u64| roll(1, 1, salt);
    let (_, w) = change::walk_step(&storm, walk, &oae, WIND_FLOOR, Tick(0), &r);
    assert_eq!(w.rain_changes, 1);
    walk = w;
    let (l, w) = change::walk_step(&storm, walk, &oae, WIND_FLOOR, Tick(0), &r);
    assert_eq!(w.rain_changes, 2);
    // The walk starts from a whole 0..3 m/s (plus the overcast wind), the clouds walk from
    // where they stand.
    assert!(l.wind_speed <= STORM_END_WIND + WIND_WALK + OVERCAST_WIND + 1e-9);
}

#[test]
fn round_9_storms_and_the_floor() {
    let oae = WeatherRule {
        storm_end: true,
        past_max: WindPastMax::Redraw,
        ..WeatherRule::default()
    };
    let storm = levels(3, 2, 2, 15.0);
    // OAE: the 2nd to 5th counted rain changes end the storm, the 6th not, the 7th again;
    // a change without rain leaves the count.
    let mut walk = Walk::default();
    let mut ends = Vec::new();
    for n in 1..=7u64 {
        let r = |salt: u64| roll(5, n, salt);
        let (_, w) = change::walk_step(&storm, walk, &oae, WIND_FLOOR, Tick(n), &r);
        ends.push(w.rain_changes);
        walk = w;
    }
    assert_eq!(ends, vec![1, 2, 3, 4, 0, 1, 2]);
    let dry = levels(0, 0, 0, 5.0);
    let r = |salt: u64| roll(5, 9, salt);
    assert_eq!(
        change::walk_step(&dry, walk, &oae, WIND_FLOOR, Tick(9), &r)
            .1
            .rain_changes,
        2
    );
    // The low start keeps the cloud: under a storm's overcast the cloud walks from 2.
    let low_start_clouds: Vec<i64> = (1..400u64)
        .map(|n| {
            let r = |salt: u64| roll(6, n, salt);
            let w = Walk {
                rain_changes: 1,
                ..Walk::default()
            };
            change::walk_step(&storm, w, &oae, WIND_FLOOR, Tick(n), &r)
                .0
                .clouds
        })
        .collect();
    assert!(low_start_clouds.iter().filter(|&&c| c == 2).count() > 100);
    // GWX: the stamp comes one change after the rain came; before it every walk past 15
    // goes to 3 m/s.
    let gwx = WeatherRule {
        past_max: WindPastMax::Fold,
        least_wind: Some(3.0),
        ..WeatherRule::default()
    };
    let r = |salt: u64| roll(7, 1, salt);
    let (_, w) = change::walk_step(&dry, Walk::default(), &gwx, 3.0, Tick(1), &r);
    assert_eq!(w.storm_start, None);
    let (_, w) = change::walk_step(&storm, w, &gwx, 3.0, Tick(2), &r);
    assert_eq!(w.storm_start, Some(Tick(2)));
    let (_, w) = change::walk_step(&storm, w, &gwx, 3.0, Tick(3), &r);
    assert_eq!(w.storm_start, Some(Tick(2)), "stamped once");
    // The floor first, then the overcast wind: a fall far below zero under overcast ends at
    // the floor plus 7.5 (stock).
    let stock = WeatherRule::default();
    for n in 1..2000u64 {
        let r = |salt: u64| roll(8, n, salt);
        let from = levels(1, 2, 0, 0.5);
        let (l, _) = change::walk_step(&from, Walk::default(), &stock, WIND_FLOOR, Tick(n), &r);
        if l.clouds == 2 {
            assert!(l.wind_speed >= WIND_FLOOR + OVERCAST_WIND - 1e-9, "{l:?}");
        }
    }
    // The level step: −4..+4 cut towards zero.
    assert_eq!(change::level_step(0.0), -3);
    assert_eq!(change::level_step(0.13), -2);
    assert_eq!(change::level_step(0.5), 0);
    assert_eq!(change::level_step(0.99), 3);
}

#[test]
fn the_data_sets_how_fast_the_weather_turns() {
    let rates = ChangeRates {
        wind: 0.01,
        heading: 0.01,
        fog: 0.001,
        rain: 0.017,
    };
    // 0.01 m/s and 0.01 degrees per game second (every set's data): 0 to 15 m/s in 1500 s.
    let calm = Conditions::settled(&levels(0, 0, 0, 0.0));
    let storm = Conditions::settled(&levels(0, 0, 0, 15.0));
    let mut c = calm;
    for _ in 0..1499 {
        c.advance(&storm, 1.0, &rates);
    }
    assert!(
        c.wind_speed < 15.0 && c.wind_speed > 14.9,
        "{}",
        c.wind_speed
    );
    c.advance(&storm, 1.0, &rates);
    assert!((c.wind_speed - 15.0).abs() < 1e-9);
    // Rain in a minute (0.017 a second), the thickest fog in 1000 s, the clouds as fast as the
    // wind drives them: 400 s at 10 m/s, never in a dead calm.
    let after = |from: &Levels, to: &Levels, seconds: usize| {
        let (mut c, to) = (Conditions::settled(from), Conditions::settled(to));
        for _ in 0..seconds {
            c.advance(&to, 1.0, &rates);
        }
        c
    };
    let clear = levels(0, 0, 0, 10.0);
    let c = after(&clear, &levels(0, 2, 2, 10.0), 59);
    assert!(c.precip_intensity == 1.0 && c.cloud_cover < 0.2, "{c:?}");
    let c = after(&clear, &levels(0, 2, 2, 10.0), 399);
    assert!(c.cloud_cover < 1.0 && c.deck < 2.0, "{c:?}");
    let c = after(&clear, &levels(0, 2, 2, 10.0), 401);
    assert!(c.cloud_cover == 1.0 && c.deck == 2.0, "{c:?}");
    let thick = visibility::fog_level_visibility(3);
    let c = after(&clear, &levels(3, 0, 0, 10.0), 990);
    assert!(c.fog_visibility_m > thick * 1.01, "{c:?}");
    let c = after(&clear, &levels(3, 0, 0, 10.0), 1001);
    assert!((c.fog_visibility_m - thick).abs() < 1e-6, "{c:?}");
    let c = after(&levels(0, 0, 0, 0.0), &levels(0, 2, 0, 0.0), 5000);
    assert_eq!(c.cloud_cover, 0.0);
}

/// Deep water with a port at the frame's origin, seen from within 15 km.
#[derive(Debug)]
struct Port;

impl crate::seabed::SeabedSource for Port {
    fn depth_at(&self, _x: f64, _z: f64) -> Option<f64> {
        Some(100.0)
    }
    fn port_near(&self, x: f64, z: f64) -> bool {
        x.hypot(z) < 15_000.0
    }
}

#[test]
fn a_port_holds_the_wind() {
    let start = |x: f64, rules: WeatherRules| {
        let mut s = state_no_sea(3, DynamicWeather::new(levels(0, 1, 0, 14.0), rules));
        let class = s.add_class(crate::state::UnitClass {
            name: "Boat".into(),
            model: "boat.dat".into(),
            params: crate::state::ClassParams::Submarine(Default::default()),
        });
        let mut body = crate::state::Body::default();
        body.position.x = x;
        let kind = crate::state::UnitKind::Submarine;
        s.spawn("boat", kind, crate::state::Side::Axis, class, true, body);
        s.set_seabed(Some(std::sync::Arc::new(Port)));
        s.tuning.weather.rates.wind = 0.01;
        s
    };
    let wind = |s: &SimState| {
        let w = s.weather.as_ref().unwrap();
        (w.levels().wind_speed, w.conditions().wind_speed)
    };
    // In port the wind falls to 6 m/s at the data's rate: 8 m/s in 800 s.
    let mut s = start(2_000.0, WeatherRules::patrol());
    run(&mut s, 0.1, 1, |_, _| {});
    let (aim, now) = wind(&s);
    assert!(aim == 6.0 && now < 14.0 && now > 6.0, "{aim} {now}");
    run(&mut s, 0.2, 1, |_, _| {});
    assert_eq!(wind(&s), (6.0, 6.0));
    // At sea again it blows on at that until the next change.
    let boat = s.player().unwrap();
    s.bodies[boat.index()].position.x = 40_000.0;
    run(&mut s, 0.1, 1, |_, _| {});
    assert_eq!(wind(&s), (6.0, 6.0));
    // Out at sea nothing holds it; neither a weather that does not change nor a forced one.
    let mut s = start(40_000.0, WeatherRules::patrol());
    run(&mut s, 0.3, 1, |_, _| {});
    assert_eq!(wind(&s), (14.0, 14.0));
    let mut s = start(2_000.0, WeatherRules::default());
    run(&mut s, 0.3, 1, |_, _| {});
    assert_eq!(wind(&s), (14.0, 14.0));
    let mut s = start(2_000.0, WeatherRules::patrol());
    let w = s.weather.as_mut().unwrap();
    w.force(Tick::from_seconds(60.0), levels(0, 2, 2, 15.0));
    run(&mut s, 0.5, 1, |_, _| {});
    assert_eq!(wind(&s).0, 15.0);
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
    // A year of December weather (no sky clock: the region's month): an interval of 87 h.
    assert!((90..=110).contains(&a.len()), "{}", a.len());
    let mean = a.iter().map(|l| l.wind_speed).sum::<f64>() / a.len() as f64;
    // Winds walked over the whole range.
    assert!((4.0..12.0).contains(&mean), "{mean}");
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

#[test]
fn the_season_counts_whole_days() {
    use crate::sensors::daylight::SkyClock;
    use opensh_core::coords::{GeoPos, WorldPos};
    let origin = WorldPos::from_geo(GeoPos::new(-20.0, 50.0, 0.0));
    let day_at = |hour: u32, minute: u32| {
        let mut s = SimState::new(1);
        s.sensors.sky = SkyClock::from_mission((1941, 6, 1, hour, minute, 0), origin, 0, 0);
        season_place(&s, None).0
    };
    // 1 June: day 5 × 30.5 of the year, the same at 00:10 and at 23:50.
    assert_eq!(day_at(0, 10), 152.5);
    assert_eq!(day_at(23, 50), 152.5);
    assert_eq!(season_day(6, 1, 0.0), 152.5);
    // The next day moves it by one.
    let mut s = SimState::new(1);
    s.sensors.sky = SkyClock::from_mission((1941, 6, 2, 0, 10, 0), origin, 0, 0);
    assert_eq!(season_place(&s, None).0, 153.5);
}

/// OAE's rules with the change at the start.
fn oae_rule() -> WeatherRule {
    WeatherRule {
        fixed_interval_h: Some(18.0),
        random_first: true,
        change_at_start: true,
        past_max: WindPastMax::Redraw,
        storm_end: true,
        ..WeatherRule::default()
    }
}

/// The hours of the first `n` changes of a mission's weather under `rule` with seed `seed`
/// (`prepare` sets the weather up before the first update), stepped a minute at a time.
fn change_hours(
    seed: u64,
    rule: WeatherRule,
    n: usize,
    prepare: impl FnOnce(&mut DynamicWeather),
) -> Vec<f64> {
    let mut w = DynamicWeather::new(
        levels(0, 1, 0, 8.0),
        WeatherRules::from_header(&MisHeader::default()),
    )
    .with_region(Some(0), Some(1));
    prepare(&mut w);
    let mut s = state_no_sea(seed, w);
    s.tuning.weather = rule;
    let mut out = Vec::new();
    run(&mut s, 24.0 * 8.0, 60, |s, _| {
        let w = s.weather.as_ref().unwrap();
        while out.len() < n && out.len() < w.changes() as usize {
            out.push(s.tick.seconds() / 3600.0);
        }
    });
    out
}

#[test]
fn a_redraw_past_the_most_keeps_the_place_floor() {
    // OAE at 65 degrees north: the polar floor (OAE 5 m/s).
    let floor = wind_floor(Some(65.0), None, 5.0, None);
    assert_eq!(floor, 5.0);
    let oae = oae_rule();
    let from = levels(0, 0, 0, 15.0);
    let (mut redrawn, mut raised) = (0, 0);
    for n in 1..4000u64 {
        let r = |salt: u64| roll(12, n, salt);
        let (l, _) = change::walk_step(&from, Walk::default(), &oae, floor, Tick(n), &r);
        assert!(l.wind_speed >= floor, "{l:?}");
        // A rise from 15 m/s passes the most and is redrawn (no overcast wind added).
        if r(7) > 0.5 && l.clouds < 2 {
            let drawn = (r(9) * (MAX_WIND + 1.0)).floor().min(MAX_WIND);
            assert_eq!(l.wind_speed, drawn.max(floor), "{l:?}");
            redrawn += 1;
            raised += u32::from(drawn < floor);
        }
    }
    assert!(redrawn > 500 && raised > 50, "{redrawn} {raised}");
    // Stock and GWX keep their own rules past the most: held at 15, folded.
    let r = |salt: u64| if salt == 7 { 0.9 } else { 0.1 };
    let stock = WeatherRule::default();
    let (l, _) = change::walk_step(&from, Walk::default(), &stock, floor, Tick(1), &r);
    assert_eq!(l.wind_speed, MAX_WIND);
    let gwx = WeatherRule {
        past_max: WindPastMax::Fold,
        least_wind: Some(3.0),
        ..WeatherRule::default()
    };
    let (l, _) = change::walk_step(&from, Walk::default(), &gwx, 3.0, Tick(1), &r);
    assert_eq!(l.wind_speed, STORM_CALM_WIND);
}

#[test]
fn the_storm_end_wind_keeps_the_place_floor() {
    let oae = oae_rule();
    let floor = 5.0;
    let storm = levels(3, 2, 2, 15.0);
    let walk = Walk {
        rain_changes: 1,
        ..Walk::default()
    };
    let mut checked = 0;
    for n in 1..4000u64 {
        let r = |salt: u64| roll(13, n, salt);
        let (l, w) = change::walk_step(&storm, walk, &oae, floor, Tick(n), &r);
        assert_eq!(w.rain_changes, 2);
        assert!(l.wind_speed >= floor, "{l:?}");
        // Under a clear sky the wind is the floored low start plus the walk.
        let by = (2.0 * r(7) - 1.0) * WIND_WALK;
        let low = (r(20) * (STORM_END_WIND + 1.0)).floor().min(STORM_END_WIND);
        if l.clouds < 2 && by > 0.0 && floor + by <= MAX_WIND {
            assert!((l.wind_speed - (low.max(floor) + by)).abs() < 1e-9, "{l:?}");
            checked += 1;
        }
    }
    assert!(checked > 100, "{checked}");
}

#[test]
fn oae_changes_at_the_start_then_after_the_interval() {
    let oae = oae_rule();
    let start = levels(0, 1, 0, 8.0);
    let w = DynamicWeather::new(start, WeatherRules::from_header(&MisHeader::default()))
        .with_region(Some(0), Some(1));
    let mut s = state_no_sea(21, w);
    s.tuning.weather = oae;
    let mut events = Vec::new();
    update(&mut s, &mut events);
    let w = s.weather.as_ref().unwrap();
    assert_eq!(w.changes(), 1, "the first change at tick 0");
    // A normal walk from the starting weather (change number 1).
    let r = |salt: u64| roll(21, 1, salt);
    let (mut want, _) = change::walk_step(&start, Walk::default(), &oae, WIND_FLOOR, Tick(0), &r);
    want.wind_speed = (want.wind_speed * 10.0).round() / 10.0;
    assert_eq!(*w.levels(), want);
    // The first interval (19 h) counts from it, its clock started at a random point.
    let interval = Tick::from_seconds(19.0 * 3600.0).0;
    let next = w.next_change().expect("scheduled").0;
    assert!(next > 0 && next <= interval, "{next}");
    assert_eq!(next, interval - w.walk.first_cut);
    let hours = change_hours(21, oae, 4, |_| {});
    assert_eq!(hours[0], 0.0);
    assert!(hours[1] > 0.0 && hours[1] <= 19.0 + 1e-9, "{hours:?}");
    for d in hours[1..].windows(2) {
        assert!((d[1] - d[0] - 19.0).abs() < 0.02, "{hours:?}");
    }
    // A save in the first interval resumes it.
    let mut s2 = s.clone();
    run(&mut s2, 1.0, 60, |_, _| {});
    let w2 = s2.weather.clone().unwrap();
    let back = DynamicWeather::restore(*w2.rules(), &w2.saved());
    assert_eq!(back.walk.first_cut, w.walk.first_cut);
    // The random first point differs between seeds.
    let firsts: std::collections::BTreeSet<u64> = (30..40u64)
        .map(|seed| (change_hours(seed, oae, 2, |_| {})[1] * 60.0).round() as u64)
        .collect();
    assert!(firsts.len() > 5, "{firsts:?}");
}

#[test]
fn held_or_forced_weather_has_no_change_at_the_start() {
    let oae = oae_rule();
    let held = HeldWeather {
        fog: 2,
        clouds: 2,
        wind_speed: 6.0,
        ..HeldWeather::default()
    };
    let hours = change_hours(22, oae, 3, |w| w.hold(Some(held)));
    assert!(hours[0] > 0.0 && hours[0] <= 19.0 + 1e-9, "{hours:?}");
    // Released later, the start's change does not come late.
    let w = DynamicWeather::new(
        levels(0, 1, 0, 8.0),
        WeatherRules::from_header(&MisHeader::default()),
    );
    let mut s = state_no_sea(22, w);
    s.tuning.weather = oae;
    s.weather.as_mut().unwrap().hold(Some(held));
    let mut events = Vec::new();
    update(&mut s, &mut events);
    assert_eq!(s.weather.as_ref().unwrap().changes(), 0);
    s.weather.as_mut().unwrap().hold(None);
    s.tick = Tick(20);
    update(&mut s, &mut events);
    assert_eq!(s.weather.as_ref().unwrap().changes(), 0);
    // A change forced at the start is kept as the start's weather.
    let fog = levels(2, 2, 0, 4.0);
    let mut w = DynamicWeather::new(
        levels(0, 1, 0, 8.0),
        WeatherRules::from_header(&MisHeader::default()),
    );
    w.force(Tick(0), fog);
    let mut s = state_no_sea(22, w);
    s.tuning.weather = oae;
    update(&mut s, &mut events);
    let w = s.weather.as_ref().unwrap();
    assert_eq!((w.changes(), *w.levels()), (0, fog));
}

#[test]
fn an_oae_patrol_keeps_a_forced_or_held_start() {
    let oae = oae_rule();
    let patrol = |prepare: &dyn Fn(&mut DynamicWeather)| {
        let mut w = DynamicWeather::new(levels(0, 1, 0, 8.0), WeatherRules::patrol())
            .with_region(Some(0), Some(1));
        prepare(&mut w);
        let mut s = state_no_sea(24, w);
        s.tuning.weather = oae;
        s.tuning.random_start_weather = true;
        let mut events = Vec::new();
        update(&mut s, &mut events);
        s.weather.unwrap()
    };
    // A change forced for the start: no random start, no change at the start.
    let fog = levels(2, 2, 0, 4.0);
    let w = patrol(&|w| w.force(Tick(0), fog));
    assert_eq!((w.changes(), *w.levels()), (0, fog));
    // Held: kept, and no change at the start.
    let held = HeldWeather {
        fog: 2,
        clouds: 2,
        wind_speed: 6.0,
        ..HeldWeather::default()
    };
    let w = patrol(&|w| w.hold(Some(held)));
    assert_eq!((w.changes(), w.held()), (0, Some(held.clean())));
    // Neither: the random start, then the change at the start.
    let w = patrol(&|_| {});
    assert_eq!(w.changes(), 1);
}

#[test]
fn stock_and_gwx_have_no_change_at_the_start() {
    // Stock: the first change after a whole interval (96 h on 1 January, no sky clock: the
    // middle of January, 82 h).
    let stock = change_hours(23, WeatherRule::default(), 2, |_| {});
    let first = interval_hours(season_day(1, 15, 0.0), None);
    assert!((stock[0] - first).abs() < 0.02, "{stock:?} {first}");
    // GWX: the first change at a random point of the first interval, never at the start.
    let gwx = WeatherRule {
        random_first: true,
        past_max: WindPastMax::Fold,
        least_wind: Some(3.0),
        ..WeatherRule::default()
    };
    let firsts: Vec<f64> = (40..48u64)
        .map(|seed| change_hours(seed, gwx, 1, |_| {})[0])
        .collect();
    assert!(
        firsts.iter().all(|&h| h > 0.0 && h <= first + 0.02),
        "{firsts:?}"
    );
    assert!(firsts.iter().any(|&h| h < first - 1.0), "{firsts:?}");
}

/// A single mission (1 January, the stock rule) whose file writes `interval_h` and `rand`
/// (fog, clouds, precipitation, wind steps) from `start`, the extra
/// `mission_weather_as_written` set `on`.
fn written_mission(
    seed: u64,
    start: Levels,
    interval_h: f64,
    rand: [i64; 4],
    on: bool,
) -> SimState {
    let h = MisHeader {
        month: 1,
        fog: start.fog,
        clouds: start.clouds,
        precip: start.precip,
        wind_speed: start.wind_speed,
        wind_heading_deg: start.wind_heading_deg,
        weather_interval_h: interval_h,
        weather_rand: rand,
        ..MisHeader::default()
    };
    let w = DynamicWeather::new(start, WeatherRules::from_header(&h)).with_region(Some(0), Some(1));
    let mut s = state_no_sea(seed, w);
    s.fidelity
        .set(crate::fidelity::Switch::MissionWeatherAsWritten, on);
    s
}

/// The hours of every change while running `s` for `hours`, a minute at a time.
fn hours_of_changes(s: &mut SimState, hours: f64) -> Vec<f64> {
    let mut out = Vec::new();
    run(s, hours, 60, |s, _| {
        let n = s.weather.as_ref().unwrap().changes() as usize;
        while out.len() < n {
            out.push(s.tick.seconds() / 3600.0);
        }
    });
    out
}

#[test]
fn the_mission_file_s_variation_is_kept_in_the_rules() {
    let start = levels(1, 2, 1, 7.5);
    let h = MisHeader {
        fog: 1,
        clouds: 2,
        precip: 1,
        wind_speed: 7.5,
        wind_heading_deg: 90.0,
        weather_interval_h: 5.0,
        weather_rand: [1, 0, 2, 1],
        ..MisHeader::default()
    };
    let r = WeatherRules::from_header(&h);
    let v = r.written.expect("the header's variation");
    assert_eq!((v.interval_h, v.rand, v.start), (5.0, [1, 0, 2, 1], start));
    // In force only with the switch, and only in a single mission.
    assert_eq!(r.as_written(true), Some(&v));
    assert_eq!(r.as_written(false), None);
    assert_eq!(WeatherRules::patrol().as_written(true), None);
    assert_eq!(WeatherRules::default().as_written(true), None);
    // The extra is off in Faithful and on in OpenSH+.
    use crate::fidelity::{Fidelity, Profile, Switch};
    assert!(!Fidelity::default().on(Switch::MissionWeatherAsWritten));
    assert!(Fidelity::new(Profile::OpenShPlus).on(Switch::MissionWeatherAsWritten));
    // An unreadable or negative interval is 0: no change by itself.
    for bad in [-3.0, f64::NAN, f64::INFINITY] {
        let v = Variation {
            interval_h: bad,
            ..v
        };
        assert!(v.still() && v.interval_h() == 0.0, "{bad}");
    }
}

#[test]
fn switched_off_a_written_mission_keeps_the_seasonal_interval() {
    // The file's 5 h is ignored: the first change after January's seasonal interval (no
    // sky clock: the middle of January, 82 h).
    let mut s = written_mission(31, levels(0, 1, 0, 8.0), 5.0, [1, 1, 1, 1], false);
    let hours = hours_of_changes(&mut s, 24.0 * 8.0);
    let first = interval_hours(season_day(1, 15, 0.0), None);
    assert_eq!(hours.len(), 2, "{hours:?}");
    assert!((hours[0] - first).abs() < 0.02, "{hours:?} {first}");
}

#[test]
fn as_written_a_mission_changes_at_its_own_interval() {
    let mut s = written_mission(32, levels(0, 1, 0, 8.0), 5.0, [1, 1, 1, 1], true);
    let hours = hours_of_changes(&mut s, 24.0);
    assert_eq!(hours.len(), 4, "{hours:?}");
    for (k, h) in hours.iter().enumerate() {
        let due = 5.0 * (k + 1) as f64;
        assert!((h - due).abs() < 0.02, "{hours:?}");
    }
    // The file's interval also stands in for a set's fixed one (OAE's 19 h).
    let mut s = written_mission(33, levels(0, 1, 0, 8.0), 5.0, [1, 1, 1, 1], true);
    s.tuning.weather = oae_rule();
    let hours = hours_of_changes(&mut s, 24.0);
    // The change at the start, then every 5 h (the first interval cut short).
    assert!((5..=6).contains(&hours.len()), "{hours:?}");
    assert!(
        hours
            .windows(2)
            .skip(1)
            .all(|p| (p[1] - p[0] - 5.0).abs() < 0.02)
    );
}

#[test]
fn a_written_interval_of_zero_never_changes_by_itself() {
    let start = levels(0, 1, 0, 8.0);
    for rule in [WeatherRule::default(), oae_rule()] {
        let mut s = written_mission(34, start, 0.0, [2, 2, 2, 2], true);
        s.tuning.weather = rule;
        let fog = levels(2, 2, 0, 4.0);
        s.weather
            .as_mut()
            .unwrap()
            .force(Tick::from_seconds(2.0 * 3600.0), fog);
        let hours = hours_of_changes(&mut s, 24.0 * 10.0);
        let w = s.weather.as_ref().unwrap();
        assert!(hours.is_empty(), "{hours:?}");
        assert_eq!(w.next_change(), None);
        // The forced change still came.
        assert_eq!(*w.levels(), fog);
    }
    // The debug hold still works.
    let mut s = written_mission(35, start, 0.0, [0, 0, 0, 0], true);
    let held = HeldWeather {
        fog: 3,
        clouds: 2,
        wind_speed: 12.0,
        ..HeldWeather::default()
    };
    s.weather.as_mut().unwrap().hold(Some(held));
    run(&mut s, 1.0, 60, |_, _| {});
    let w = s.weather.as_ref().unwrap();
    assert_eq!(w.here(), held.clean().conditions());
    assert_eq!(w.changes(), 0);
}

#[test]
fn as_written_levels_stay_inside_the_rand_band() {
    // Overcast held, the weather level ±1, rain ±1, the wind ±1 step (5 m/s).
    let mut s = written_mission(36, levels(1, 2, 0, 8.0), 1.0, [1, 0, 1, 1], true);
    let mut seen = Vec::new();
    run(&mut s, 205.0, 60, |s, _| {
        let w = s.weather.as_ref().unwrap();
        if seen.len() < w.changes() as usize {
            seen.push(*w.levels());
        }
    });
    assert!(seen.len() >= 200, "{}", seen.len());
    for l in &seen {
        assert!((0..=2).contains(&l.fog), "{l:?}");
        assert_eq!(l.clouds, 2, "{l:?}");
        assert!((0..=1).contains(&l.precip), "{l:?}");
        assert!((3.0..=13.0).contains(&l.wind_speed), "{l:?}");
    }
    // The band is used, not a fixed weather.
    let any = |f: &dyn Fn(&Levels) -> bool| seen.iter().any(f);
    assert!(any(&|l| l.fog == 1) && any(&|l| l.fog == 2));
    assert!(any(&|l| l.precip == 0) && any(&|l| l.precip == 1));
    assert!(any(&|l| l.wind_speed > 12.9) && any(&|l| l.wind_speed < 11.0));
    // Rand 0 everywhere: the levels and the wind stay the start's.
    let start = levels(1, 1, 0, 8.0);
    let mut s = written_mission(37, start, 1.0, [0, 0, 0, 0], true);
    run(&mut s, 30.0, 60, |s, _| {
        let w = s.weather.as_ref().unwrap();
        let l = w.levels();
        assert_eq!((l.fog, l.clouds, l.precip, l.wind_speed), (1, 1, 0, 8.0));
    });
    assert!(s.weather.as_ref().unwrap().changes() >= 29);
    // The tunable step widens the wind's band.
    let mut s = written_mission(38, start, 1.0, [0, 0, 0, 1], true);
    s.tunables
        .set(crate::tunables::Tunable::WeatherWindRandStep, 2.0)
        .unwrap();
    run(&mut s, 60.0, 60, |s, _| {
        let wind = s.weather.as_ref().unwrap().levels().wind_speed;
        assert!((6.0..=10.0).contains(&wind), "{wind}");
    });
}

#[test]
fn a_written_mission_s_save_resumes_the_same_sequence() {
    let mut s = written_mission(39, levels(1, 1, 0, 8.0), 3.0, [1, 1, 1, 1], true);
    run(&mut s, 20.0, 60, |_, _| {});
    let w = s.weather.clone().unwrap();
    assert!(w.rules().written.is_some() && w.changes() >= 6);
    let mut back = DynamicWeather::default();
    assert_eq!(crate::save::round_trip(&w, &mut back).unwrap(), None);
    assert_eq!(back, w);
    // Resumed, the same changes follow.
    let mut resumed = written_mission(39, levels(1, 1, 0, 8.0), 3.0, [1, 1, 1, 1], true);
    resumed.tick = s.tick;
    resumed.set_weather(Some(back));
    resumed.sea = crate::sea::Sea::default();
    let (mut a, mut b) = (Vec::new(), Vec::new());
    run(&mut s, 30.0, 60, |s, _| {
        a.push(*s.weather.as_ref().unwrap().levels())
    });
    run(&mut resumed, 30.0, 60, |s, _| {
        b.push(*s.weather.as_ref().unwrap().levels())
    });
    assert_eq!(a, b);
    // A save without the mission's variation loads as the seasonal rule.
    let mut value = opensh_save::to_value(&w);
    value["rules"].as_object_mut().unwrap().remove("written");
    let old: DynamicWeather = opensh_save::from_value(&value).unwrap();
    assert_eq!(old.rules().written, None);
    assert_eq!(old.rules().as_written(true), None);
}
