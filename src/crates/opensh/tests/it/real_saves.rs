//! Patrol saves of the game (`opensh::saves`) over real data: a campaign patrol and a
//! single mission, run for a while, saved to text, read back, rebuilt from their source and
//! restored, compared table by table and run on side by side. Ignored by default; run
//! from `src/` with all three of `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX` set:
//! `cargo test -p opensh --profile realtest --test it -- --ignored real_saves`.

use opensh::campaign::{PatrolStart, PatrolStreamer};
use opensh::saves::{self, Source};
use opensh_save::SaveProfile;
use opensh_sim::{Order, SimState, Snapshot, step};
use opensh_testkit::par_sets;
use opensh_vfs::Vfs;

/// The boat's orders: ahead standard at once, a dive to 30 m after 5 minutes.
fn orders(state: &SimState) -> Vec<Order> {
    let Some(boat) = state.player() else {
        return Vec::new();
    };
    let tps = u64::from(opensh_sim::TICKS_PER_SECOND);
    let command = match state.tick.0 {
        t if t == tps => opensh_sim::Command::Telegraph(opensh_sim::EngineOrder::Standard),
        t if t == 300 * tps => opensh_sim::Command::Depth(30.0),
        _ => return Vec::new(),
    };
    vec![Order {
        unit: boat,
        command,
    }]
}

fn run(state: &mut SimState, patrol: Option<&mut PatrolStreamer>, seconds: u64) {
    let mut patrol = patrol;
    let mut events = Vec::new();
    let end = state.tick.0 + seconds * u64::from(opensh_sim::TICKS_PER_SECOND);
    while state.tick.0 < end {
        let o = orders(state);
        events.clear();
        step(state, &o, &mut events);
        if let Some(p) = patrol.as_deref_mut() {
            p.after_tick(state, &events, &[]);
        }
    }
}

/// Saves the running game, reads the text back and rebuilds it; checks every table, runs
/// both `after` seconds and compares again.
fn check(
    label: &str,
    vfs: &Vfs,
    source: Source,
    state: &mut SimState,
    mut patrol: Option<PatrolStreamer>,
    after: u64,
) {
    let profile = SaveProfile::new("test");
    let body = saves::capture(state, patrol.as_ref(), true).unwrap();
    let text = saves::compose(&source, "", &body, &profile);
    let file = saves::parse(&text, &profile).unwrap_or_else(|e| panic!("{label}: {e}"));
    assert_eq!(file.source, source);
    let rules = opensh::profile::SetRules::detect(vfs);
    let mut loaded =
        saves::rebuild(vfs, &rules, None, &file).unwrap_or_else(|e| panic!("{label}: {e:#}"));
    let b = &mut loaded.scenario.state;
    let diff = opensh_sim::save::differences(state, b);
    assert!(
        diff.is_empty(),
        "{label}: restored state differs:\n{}",
        diff.join("\n")
    );
    if let (Some(p), Some(q)) = (&patrol, &loaded.patrol) {
        assert_eq!(p.stats(), q.stats(), "{label}: streaming");
    }
    run(state, patrol.as_mut(), after);
    run(b, loaded.patrol.as_mut(), after);
    let diff = opensh_sim::save::differences(state, b);
    assert!(
        diff.is_empty(),
        "{label}: the runs part:\n{}",
        diff.join("\n")
    );
    assert_eq!(
        format!("{:?}", Snapshot::capture(state)),
        format!("{:?}", Snapshot::capture(b)),
        "{label}"
    );
    eprintln!(
        "{label}: {} units, save {} KB; resumed identically for {after} s",
        state.units.len(),
        text.len() / 1024
    );
}

/// A free campaign patrol off Brest: 20 minutes (traffic streams in and out), save, 10
/// minutes more.
#[test]
#[ignore]
fn real_saves_campaign_patrol_resumes_identically() {
    par_sets(|set, vfs| {
        let start =
            PatrolStart::parse("1941-06-01T12:00", "47.5N,5W", "SSTypeVIIC", 200.0).unwrap();
        let world = opensh::profile::SetRules::detect(vfs).world;
        let (scenario, patrol) = opensh::campaign::patrol_scenario(vfs, &start, 9, world).unwrap();
        let (mut state, mut patrol) = (scenario.state, Some(patrol));
        run(&mut state, patrol.as_mut(), 1200);
        check(
            &format!("{set} campaign"),
            vfs,
            Source::Campaign(start),
            &mut state,
            patrol,
            600,
        );
    });
}

/// The first single mission with a player boat: 6 minutes, save, 3 minutes more.
#[test]
#[ignore]
fn real_saves_single_mission_resumes_identically() {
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
        let mut state = scenario.state;
        run(&mut state, None, 360);
        check(
            &format!("{set} {path}"),
            vfs,
            Source::Mission(path.clone(), None),
            &mut state,
            None,
            180,
        );
    });
}

/// The XXI mission with another boat chosen (a VIIC/41 of 1943): 2 minutes, save, the
/// rebuild takes the same boat, 1 minute more.
#[test]
#[ignore]
fn real_saves_chosen_boat_resumes_identically() {
    let Some((set, vfs)) = opensh_testkit::first_set() else {
        return;
    };
    let boats = opensh_ui::missions::list_boats(&vfs);
    let choice = boats
        .iter()
        .find(|b| b.name == "VIIC/41" && b.year == 1943)
        .cloned()
        .expect("a VIIC/41 of 1943");
    let mission = opensh_ui::missions::list_single_missions(&vfs, "en")
        .into_iter()
        .find(|m| m.name == "XXI")
        .expect("the XXI mission");
    let scenario =
        opensh::session::load_scenario_as(&vfs, Some(&mission.path), "slice", 4, Some(&choice))
            .unwrap();
    let mut state = scenario.state;
    let player = state.player().unwrap();
    assert_eq!(state.class_of(player).name, "SSTypeVIIC");
    run(&mut state, None, 120);
    check(
        &format!("{set} XXI as {}", choice.label()),
        &vfs,
        Source::Mission(mission.path.clone(), Some(choice)),
        &mut state,
        None,
        60,
    );
}

/// Saving waits for the opening and refuses a running torpedo; with `anywhere` it saves.
#[test]
#[ignore]
fn real_saves_refused_in_danger() {
    let Some((_, vfs)) = opensh_testkit::first_set() else {
        return;
    };
    let mut state = opensh_sim::asw::slice_escort_scenario(&vfs, 2)
        .unwrap()
        .state;
    let refused = saves::capture(&state, None, false).unwrap_err();
    assert_eq!(
        refused,
        saves::Refused::Danger(opensh_sim::save::SaveBlock::Opening)
    );
    assert!(saves::capture(&state, None, true).is_ok());
    run(&mut state, None, 130);
    eprintln!(
        "after the opening: {:?}",
        opensh_sim::save::save_block(&state)
    );
}
