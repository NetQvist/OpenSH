//! Headless runs of the game's simulation loop without a window.
//!
//! `sim_slice_*` build a small synthetic scenario (no data needed); `real_game_*` run the
//! built-in slice scenario on the stock data (`#[ignore]`, `OPENSH_DATA`; relative roots are
//! resolved against `src/`).

use std::path::PathBuf;

use glam::DVec3;
use opensh::script;
use opensh::session::{Session, load_scenario, open_vfs};
use opensh_sim::mission::Scenario;
use opensh_sim::physics::{ShipParams, SubmarineParams};
use opensh_sim::state::ClassParams;
use opensh_sim::{Body, Side, SimState, UnitClass, UnitKind};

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
fn sim_slice_runs_are_deterministic() {
    let script = script::parse(SCRIPT).unwrap();
    let run = || {
        let mut s = Session::new(synthetic()).unwrap();
        s.run(&script, 30 * 20, |_| 1.0);
        s.dump()
    };
    assert_eq!(run(), run());
}

fn data_root() -> Option<PathBuf> {
    let root = PathBuf::from(std::env::var_os("OPENSH_DATA")?);
    Some(if root.is_relative() {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(root)
    } else {
        root
    })
}

#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_game_slice_60s() {
    let Some(root) = data_root() else {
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
            .and_then(|p| s.units.get(p.id.index()))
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
    let Some(root) = data_root() else {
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
