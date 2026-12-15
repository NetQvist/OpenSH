//! Dynamic weather on the real data (`#[ignore]`; `OPENSH_DATA`, `OPENSH_DATA_OAE`,
//! `OPENSH_DATA_GWX` set together): a campaign patrol's weather changes every weather
//! interval of the campaign layer and stays within the data's limits (wind at most
//! 15 m/s, the packs' fog and storm lengths from the patch settings file). Run with
//! `python tools/test.py area weather -p opensh`.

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
        let w = scenario
            .state
            .weather
            .clone()
            .expect("a patrol has weather");
        // The campaign layer's `WeatherRndInterval` (5 h in every set), changing freely.
        assert_eq!(w.rules().interval_s, 5.0 * 3600.0, "{set}");
        assert_eq!(w.rules().drift, Drift::Patrol, "{set}");
        let limit = tuning.bad_weather;
        let mut s = SimState::new(7);
        s.set_tuning(tuning);
        s.set_weather(Some(w.with_region(Some(0), Some(12))));
        let step = 60 * 20;
        let end = 30 * 24 * 3600 * 20;
        let mut events = Vec::new();
        let (mut changes, mut fog_run, mut storm_run) = (0u64, 0u32, 0u32);
        let (mut longest_fog, mut longest_storm, mut storms, mut fogs) = (0, 0, 0, 0);
        // The sea from the first update on: OAE draws the patrol's random start weather
        // there (`weather::start`), which the sea takes at once.
        weather::update(&mut s, &mut events);
        let mut sea = s.sea.sea_state().unwrap().wind.speed;
        let mut reports = 0;
        while s.tick.0 < end {
            weather::update(&mut s, &mut events);
            let w = s.weather.as_ref().unwrap();
            let now = s.sea.sea_state().unwrap().wind.speed;
            // The built sea moves in whole steps (`weather::update`).
            let moved = (now - sea).abs();
            assert!(
                moved < 1e-9 || (moved - SEA_STEP).abs() < 1e-9,
                "{set}: sea {sea} -> {now} at tick {}",
                s.tick.0
            );
            sea = now;
            if w.changes() != changes {
                changes = w.changes();
                let l = w.levels();
                assert!((0.0..=MAX_WIND).contains(&l.wind_speed), "{set}: {l:?}");
                fog_run = if l.fog > 0 { fog_run + 1 } else { 0 };
                storm_run = if is_storm(l) { storm_run + 1 } else { 0 };
                fogs += u32::from(l.fog > 0);
                storms += u32::from(is_storm(l));
                longest_fog = longest_fog.max(fog_run);
                longest_storm = longest_storm.max(storm_run);
                if let Some(limit) = limit {
                    assert!(fog_run <= limit.fog_intervals, "{set}: fog {fog_run}");
                    assert!(
                        storm_run <= limit.storm_intervals,
                        "{set}: storm {storm_run}"
                    );
                }
            }
            s.tick = Tick(s.tick.0 + step);
        }
        reports += events.len();
        println!(
            "{set}: {changes} changes, {reports} navigator reports, fog in {fogs} \
             (longest {longest_fog}), storm in {storms} (longest {longest_storm}), \
             limits {limit:?}"
        );
        // Five-hour intervals over 30 days (the packs' timer starts inside the first).
        assert!((143..=144).contains(&changes), "{set}: {changes}");
        assert!(storms > 0, "{set}: a winter month without a storm");
        assert!(reports > 10, "{set}: {reports}");
        (set, changes)
    });
    assert!(!results.is_empty() || std::env::var_os("OPENSH_DATA").is_none());
}
