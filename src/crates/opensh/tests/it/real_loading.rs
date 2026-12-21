//! Loading pictures of the stock, OAE and GWX data (`#[ignore]`; `OPENSH_DATA`,
//! `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX`): every mission picture shows an empty bar frame that
//! the detector finds. And the debug mode's hot reload of an unchanged data tree: reading
//! every table of a running mission again changes nothing.

use std::path::PathBuf;

use opensh::loading::{LOADING_DIR, detect_frame};
use opensh::session::open_vfs;
use opensh_formats::tga;
use opensh_sim::data::DataReload;
use opensh_sim::debug::DebugCommand;
use opensh_sim::{Command, Order, SimState, step};
use opensh_testkit::par_sets;

fn root(var: &str) -> Option<PathBuf> {
    opensh_testkit::data_root(var)
}

/// Prints the frame of every loading picture of one data set and returns how many of the
/// mission pictures (the single missions', the museum's and the map) had none. The start-up
/// picture is no mission picture: the OAE one has tick marks in its bar and finds none.
fn check(var: &str) -> usize {
    let Some(root) = root(var) else {
        eprintln!("{var} not set; skipped");
        return 0;
    };
    let vfs = open_vfs(std::slice::from_ref(&root)).unwrap();
    let mut missing = 0;
    for e in vfs.files_in(LOADING_DIR) {
        let Ok(img) = tga::decode(&vfs.read(&e.path).unwrap()) else {
            continue;
        };
        let frame = detect_frame(&img.rgba, img.width, img.height);
        println!(
            "{var} {} {}x{}: {frame:?}",
            e.path.rsplit('/').next().unwrap_or(""),
            img.width,
            img.height
        );
        let name = e.path.to_ascii_lowercase();
        let mission = ["singlemissions.tga", "museum.tga", "map.tga"]
            .iter()
            .any(|n| name.ends_with(n));
        if mission && frame.is_none() {
            missing += 1;
        }
    }
    missing
}

#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_stock_loading_pictures_have_frames() {
    assert_eq!(check("OPENSH_DATA"), 0);
}

#[test]
#[ignore = "needs OPENSH_DATA_OAE"]
fn real_oae_loading_pictures_have_frames() {
    assert_eq!(check("OPENSH_DATA_OAE"), 0);
}

#[test]
#[ignore = "needs OPENSH_DATA_GWX"]
fn real_gwx_loading_pictures_have_frames() {
    assert_eq!(check("OPENSH_DATA_GWX"), 0);
}

/// Runs `state` for `seconds` (the boat ahead standard from the first second).
fn run(state: &mut SimState, seconds: u64, first: &[Order]) {
    let tps = u64::from(opensh_sim::TICKS_PER_SECOND);
    let end = state.tick.0 + seconds * tps;
    let mut events = Vec::new();
    let mut orders = first.to_vec();
    if let Some(boat) = state.player()
        && state.tick.0 < tps
    {
        orders.push(Order {
            unit: boat,
            command: Command::Telegraph(opensh_sim::EngineOrder::Standard),
        });
    }
    while state.tick.0 < end {
        events.clear();
        step(state, &orders, &mut events);
        orders.clear();
    }
}

/// The first single mission with a player boat runs a minute; then every file of the
/// simulation's tables is read again as if it had changed (unit classes, damage zones,
/// sensors, the tuning) and applied at a tick: the classes, the sensors and the state stay
/// what they were, and the run goes on exactly as one without the reload. The data roots'
/// walk finds nothing changed.
#[test]
#[ignore = "needs OPENSH_DATA, OPENSH_DATA_OAE, OPENSH_DATA_GWX"]
fn real_hot_reload_of_unchanged_data_changes_nothing() {
    par_sets(|set, vfs| {
        let mut paths: Vec<String> = vfs
            .files_in("data/SingleMissions")
            .into_iter()
            .filter(|e| e.extension() == "mis")
            .map(|e| e.path.clone())
            .collect();
        paths.sort();
        let Some((path, scenario)) = paths.into_iter().find_map(|p| {
            let s = opensh::session::load_scenario(vfs, Some(&p), "slice", 4).ok()?;
            s.state.player().is_some().then_some((p, s))
        }) else {
            eprintln!("{set}: no single mission with a player");
            return;
        };
        let profile = opensh::profile::SetRules::detect(vfs).profile;
        let tuning = opensh::session::data_tuning(vfs, profile, None);
        let mut state = scenario.state;
        opensh::profile::install_tuning(&mut state, &tuning);
        run(&mut state, 60, &[]);
        let mut walked = vfs.clone();
        assert!(walked.rescan().unwrap().is_empty(), "{set}: a file changed");
        let all: Vec<String> = vfs
            .files()
            .into_iter()
            .filter(|e| opensh_sim::data::sim_table(&e.path).is_some())
            .map(|e| e.path.clone())
            .collect();
        let mut reload = DataReload::read(vfs, &state, &all);
        assert!(
            reload.refused.is_empty(),
            "{set} {path}: {:?}",
            reload.refused
        );
        assert!(!reload.is_empty(), "{set} {path}: nothing read");
        reload.tuning = Some(tuning);
        println!("{set} {path}: {} tables", reload.changes.len());
        let (mut a, mut b) = (state.clone(), state);
        let ticket = opensh_sim::debug::stage(reload);
        let order = Order {
            unit: a.player().unwrap(),
            command: Command::Debug(DebugCommand::DataChanged(ticket)),
        };
        run(&mut a, 1, &[order]);
        run(&mut b, 1, &[]);
        for (i, (ca, cb)) in a.classes.iter().zip(&b.classes).enumerate() {
            assert_eq!(
                format!("{:?}", ca.params),
                format!("{:?}", cb.params),
                "{set}: class {i} `{}`",
                ca.name
            );
        }
        for id in a.ids() {
            assert_eq!(
                a.sensors.acoustic.hydrophone(id),
                b.sensors.acoustic.hydrophone(id),
                "{set}: unit {id:?}"
            );
            assert_eq!(
                a.sensors.acoustic.sonar_set(id),
                b.sensors.acoustic.sonar_set(id),
                "{set}: unit {id:?}"
            );
        }
        assert_eq!(a.tuning, b.tuning, "{set}");
        run(&mut a, 120, &[]);
        run(&mut b, 120, &[]);
        assert_eq!(
            opensh::replay::state_hash(&a),
            opensh::replay::state_hash(&b),
            "{set} {path}"
        );
        assert_eq!(
            opensh::replay::full_hash(&a, None),
            opensh::replay::full_hash(&b, None),
            "{set} {path}"
        );
    });
}
