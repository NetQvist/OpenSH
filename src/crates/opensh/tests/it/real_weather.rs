//! Dynamic weather on the real data (`#[ignore]`; `OPENSH_DATA`, `OPENSH_DATA_OAE`,
//! `OPENSH_DATA_GWX` set together): a campaign patrol's weather changes at the set's
//! intervals (stock and GWX seasonal, OAE every 19 h) and keeps the set's rules (wind at
//! most 15 m/s, GWX never under 3 m/s; twoteam/behaviour_spec_two_team.md 5.1 (A)). Run
//! with `python tools/test.py area weather -p opensh`.

use opensh::campaign::{PatrolStart, patrol_scenario};
use opensh::profile::{CompressionLimits, load_tuning};
use opensh_app::profile::{self, ProfileSettings};
use opensh_sim::weather::{self, Drift, MAX_WIND, SEA_STEP, is_storm};
use opensh_sim::{SimState, Tick};

/// Thirty days of winter patrol weather south of Iceland, the weather alone stepped a
/// minute at a time (the rest of the simulation does not feed it).
#[test]
#[ignore = "needs OPENSH_DATA, OPENSH_DATA_OAE, OPENSH_DATA_GWX"]
fn real_weather_patrol_changes_within_the_data_limits() {
    let results = opensh_testkit::par_sets(|set, vfs| {
        let p = profile::detect(vfs);
        let settings = ProfileSettings::built_in(p.id);
        let tuning = load_tuning(vfs, &settings, &CompressionLimits::load(vfs, &settings));
        let start = PatrolStart::parse("1942-12-01T12:00", "57N,25W", "SSTypeVIIC", 20.0).unwrap();
        let (scenario, _) = patrol_scenario(vfs, &start, 7, Default::default()).unwrap();
        let w = scenario.state.weather.expect("a patrol has weather");
        // Changing freely at the set's intervals (stock and GWX: 87 h in mid-December
        // without the sky clock; OAE every 19 h).
        assert_eq!(w.rules().drift, Drift::Patrol, "{set}");
        let rule = tuning.weather;
        let mut s = SimState::new(7);
        s.set_tuning(tuning);
        s.set_weather(Some(w.with_region(Some(0), Some(12))));
        let step = 60 * 20;
        let end = 30 * 24 * 3600 * 20;
        let mut events = Vec::new();
        let mut changes = 0u64;
        let (mut storms, mut fogs) = (0, 0);
        // The sea from the first update on: OAE draws the patrol's random start weather
        // there (`weather::start`), which the sea takes at once.
        weather::update(&mut s, &mut events);
        let mut reports = 0;
        while s.tick.0 < end {
            weather::update(&mut s, &mut events);
            let w = s.weather.as_ref().unwrap();
            let now = s.sea.sea_state().unwrap().wind.speed;
            // The built sea keeps within a step of the sea's wind, which follows the wind
            // within minutes (`weather::update`; a minute's step may take several at once).
            let follows = w.conditions().sea_wind_speed;
            assert!(
                (now - follows).abs() < SEA_STEP + 1e-9,
                "{set}: sea {now} against {follows} at tick {}",
                s.tick.0
            );
            if w.changes() != changes {
                changes = w.changes();
                let l = w.levels();
                assert!((0.0..=MAX_WIND).contains(&l.wind_speed), "{set}: {l:?}");
                if let Some(least) = rule.least_wind {
                    assert!(l.wind_speed >= least - 1e-9, "{set}: {l:?}");
                }
                // Rain only under overcast.
                assert!(!is_storm(l) || l.clouds == 2, "{set}: {l:?}");
                fogs += u32::from(l.fog > 0);
                storms += u32::from(is_storm(l));
            }
            s.tick = Tick(s.tick.0 + step);
        }
        reports += events.len();
        println!(
            "{set}: {changes} changes, {reports} navigator reports, fog in {fogs}, rain in \
             {storms}, rule {rule:?}"
        );
        let expected = if rule.fixed_interval_h.is_some() {
            35..=39
        } else {
            7..=10
        };
        assert!(expected.contains(&changes), "{set}: {changes}");
        let _ = (storms, reports);
        (set, changes)
    });
    assert!(!results.is_empty() || opensh_testkit::data_root("OPENSH_DATA").is_none());
}
