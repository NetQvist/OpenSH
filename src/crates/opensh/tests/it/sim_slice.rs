//! Headless runs of the game's simulation loop without a window.
//!
//! `sim_slice_*` build a small synthetic scenario (no data needed); `real_game_*` run the
//! built-in slice scenario on the stock data (`#[ignore]`, `OPENSH_DATA`; relative roots are
//! resolved against `src/`).

use glam::DVec3;
use opensh::script;
use opensh::session::{Session, load_scenario, open_vfs};
use opensh_sim::mission::Scenario;
use opensh_sim::physics::{ShipParams, SubmarineParams};
use opensh_sim::state::ClassParams;
use opensh_sim::{Body, Side, SimState, UnitClass, UnitKind};
use opensh_testkit::stock_root;

const SCRIPT: &str = "t=0:telegraph full; t=0:course 90; t=5:periscope; t=20:fire 0; \
                      t=30:rudder 20; t=40:telegraph stop; t=45:surface";

fn synthetic() -> Scenario {
    let mut state = SimState::new(7);
    let boat = state.add_class(UnitClass {
        name: "test boat".into(),
        model: String::new(),
        params: ClassParams::Submarine(SubmarineParams::default()),
    });
    let ship = state.add_class(UnitClass {
        name: "test ship".into(),
        model: String::new(),
        params: ClassParams::Ship(ShipParams::default()),
    });
    state.spawn(
        "Boat",
        UnitKind::Submarine,
        Side::Axis,
        boat,
        true,
        Body::default(),
    );
    state.spawn(
        "Merchant",
        UnitKind::Ship,
        Side::Allies,
        ship,
        false,
        Body {
            position: DVec3::new(0.0, 0.0, -3000.0),
            heading: 90f64.to_radians(),
            ..Body::default()
        },
    );
    Scenario {
        state,
        start_utc: (1941, 6, 1, 12, 0, 0),
        clock_offset_h: 0,
        origin_lat_lon: (50.0, -20.0),
        title: String::new(),
        weather: Default::default(),
        report: Default::default(),
    }
}

#[test]
fn sim_slice_synthetic_60s_runs() {
    let mut session = Session::new(synthetic()).unwrap();
    let script = script::parse(SCRIPT).unwrap();
    session.run(&script, 60 * 20, |_| 0.0);
    assert_eq!(session.state.tick.0, 1200);
    let dump = session.dump();
    assert!(
        dump.starts_with("tick 1200 (60 s), 1941-06-01 12:01:00 UTC"),
        "{dump}"
    );
    assert!(dump.contains("\"Merchant\""), "{dump}");
}

#[test]
fn sim_slice_night_start_is_dark_in_the_headless_loop() {
    // A scenario starting at 01:00 UTC near 50 N 20 W with the loader's daylight clock:
    // the headless session's sensors are at night with nothing set by hand. The window's
    // simulation thread steps the same state with the same `step`, so it sees the same light.
    let mut scenario = synthetic();
    scenario.start_utc = (1941, 6, 1, 1, 0, 0);
    let origin =
        opensh_core::coords::WorldPos::from_geo(opensh_core::coords::GeoPos::new(-20.0, 50.0, 0.0));
    scenario.state.sensors.sky =
        opensh_sim::mission::sky_clock(scenario.start_utc, origin, &scenario.weather);
    let mut session = Session::new(scenario).unwrap();
    session.run(&[], 20, |_| 0.0);
    let night = session.state.sensors.environment.daylight;
    assert!(night < 0.3, "{night}");
    let mut day = Session::new(synthetic()).unwrap();
    day.state.sensors.sky = opensh_sim::mission::sky_clock(
        (1941, 6, 1, 12, 0, 0),
        origin,
        &opensh_sim::mission::Weather::default(),
    );
    day.run(&[], 20, |_| 0.0);
    assert_eq!(day.state.sensors.environment.daylight, 1.0);
}

#[test]
fn sim_slice_runs_are_deterministic() {
    let script = script::parse(SCRIPT).unwrap();
    let run = || {
        let mut s = Session::new(synthetic()).unwrap();
        s.run(&script, 30 * 20, |_| 1.0);
        s.dump()
    };
    assert_eq!(run(), run());
}

/// A headless run looking through the attack periscope keeps it up as the station would:
/// raised at the start, lowered by the data set's periscope speed limit while the boat is
/// faster, raised again once she is slow enough; a scripted periscope order takes over. The
/// rule acts only near periscope depth (twoteam/diving_spec_two_team.md 7.2: from 9 m on the
/// gauge for a boat counted as a VII), so the boat first goes to 14 m; on the surface the
/// rule keeps out.
#[test]
fn sim_slice_station_periscope_follows_the_speed_limit() {
    use opensh_sim::UnitId;
    use opensh_sim::sensors::periscope::Scope;
    let extension = |s: &Session| {
        s.state
            .sensors
            .periscopes
            .mast(UnitId(0), Scope::Attack)
            .unwrap()
            .extension
    };
    let mut scenario = synthetic();
    scenario.state.tuning.periscope_max_speed = Some(2.0);
    let mut session = Session::new(scenario).unwrap();
    // On the surface the speed rule does not act.
    let surface = script::parse("t=0:telegraph full").unwrap();
    session.run(&surface, 60 * 20, |_| 0.0);
    assert!(session.state.bodies[0].speed > 2.0);
    let dive = script::parse("t=60:telegraph stop; t=60:depth 14").unwrap();
    session.run(&dive, 240 * 20, |_| 0.0);
    session.station_scope = Some(Scope::Attack);
    assert!(session.raise_station_scope(&[], true).is_none());
    assert_eq!(
        extension(&session),
        1.0,
        "raised at periscope depth (boat slow)"
    );
    // The synthetic class has no motors: hold her at 5 m/s through the water for a minute.
    for _ in 0..60 * 20 {
        session.state.bodies[0].speed = 5.0;
        session.run(&[], 1, |_| 0.0);
    }
    assert_eq!(extension(&session), 0.0, "lowered while too fast");
    session.run(&[], 240 * 20, |_| 0.0);
    assert!(session.state.bodies[0].speed < 2.0);
    assert_eq!(extension(&session), 1.0, "raised again when slow");
    // The script lowers it: the station's wish ends.
    let down = script::parse("t=600:periscope down").unwrap();
    session.run(&down, 60 * 20, |_| 0.0);
    assert_eq!(session.station_scope, None);
    assert_eq!(extension(&session), 0.0);
}

#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_game_slice_60s() {
    let Some(root) = stock_root() else {
        eprintln!("OPENSH_DATA not set; skipped");
        return;
    };
    let vfs = open_vfs(&[root]).unwrap();
    let start = std::time::Instant::now();
    let mut session = Session::new(load_scenario(&vfs, None, "slice", 1).unwrap()).unwrap();
    let loaded = start.elapsed();
    session.run(&script::parse(SCRIPT).unwrap(), 60 * 20, |s| {
        // Fire along the boat's heading.
        s.player
            .as_ref()
            .and_then(|p| s.unit(p.id))
            .map_or(0.0, |u| u.heading)
    });
    let dump = session.dump();
    println!("{dump}");
    println!("load {loaded:.2?}, total {:.2?}", start.elapsed());
    for u in &session.state.bodies {
        assert!(u.position.is_finite(), "non-finite position in\n{dump}");
    }
    assert_eq!(session.state.tick.0, 1200);
}

#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_game_headless_binary() {
    let Some(root) = stock_root() else {
        eprintln!("OPENSH_DATA not set; skipped");
        return;
    };
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_opensh"))
        .arg("--data")
        .arg(root)
        .args(["--seconds", "60", "--script", SCRIPT])
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{stdout}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(stdout.starts_with("tick 1200 "), "{stdout}");
}

#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_game_academy_navigation_starts_without_fog() {
    // The navigation course has `Fog=0`, no rain and 5 m/s wind: the simulation, the
    // renderer and the HUD's visibility report (via the watch officer's log) all see the
    // clear air's 20 km, and the report reads "no fog" (it once read "Heavy fog": the
    // mods' `Fog_*` report items were taken for stealth-meter levels).
    let Some(root) = stock_root() else {
        eprintln!("OPENSH_DATA not set; skipped");
        return;
    };
    let vfs = open_vfs(&[root]).unwrap();
    let path = vfs
        .files_in("data/NavalAcademy")
        .into_iter()
        .map(|e| e.path.clone())
        .find(|p| p.ends_with("Navigation.mis"))
        .expect("the navigation course");
    let scenario = load_scenario(&vfs, Some(&path), "slice", 1).unwrap();
    assert_eq!(scenario.weather.fog, 0);
    let sim = scenario.state.sensors.environment.visibility;
    let info = opensh::session::MissionInfo::of(&scenario).unwrap();
    let weather = opensh::sea::scenario_weather(scenario.weather, true, None);
    let drawn = opensh::sky::sensor_visibility(&weather, &info, opensh::sky::sea_type(&vfs, &info));
    println!("navigation course: sim {sim:.0} m, drawn {drawn:.0} m");
    assert!((sim - 20_000.0).abs() < 50.0, "{sim}");
    assert!((drawn - sim).abs() < 1.0, "drawn {drawn}, sim {sim}");
    assert_eq!(opensh_ui::hud::fog_level(Some(drawn as f32)), 0, "no fog");
}
