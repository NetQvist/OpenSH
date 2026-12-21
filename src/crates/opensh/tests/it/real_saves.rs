//! Patrol saves of the game (`opensh::saves`) over real data: a campaign patrol and a
//! single mission, run for a while, saved to text, read back, rebuilt from their source and
//! restored, compared table by table and run on side by side; and a save loaded after its
//! mod layer changed under the same folder name. Ignored by default; run from `src/` with
//! all three of `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX` set:
//! `cargo test -p opensh --profile realtest --test it -- --ignored real_saves`.

use std::path::{Path, PathBuf};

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
    let body = saves::capture(state, patrol.as_ref()).unwrap();
    let text = saves::compose(&source, "", &body, &profile);
    let file = saves::parse(&text, &profile).unwrap_or_else(|e| panic!("{label}: {e}"));
    assert_eq!(file.source, source);
    let rules = opensh::profile::SetRules::detect(vfs);
    let mut loaded =
        saves::rebuild(vfs, &rules, None, &file).unwrap_or_else(|e| panic!("{label}: {e:#}"));
    let b = &mut loaded.scenario.state;
    // The run that goes on meets what a load re-makes on purpose (`documentation/saves.md`).
    state.apply_load_resets();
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
            Source::Mission(path, None),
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
        Source::Mission(mission.path, Some(choice)),
        &mut state,
        None,
        60,
    );
}

/// Saving is never refused for danger: even at the mission's opening it saves.
#[test]
#[ignore]
fn real_saves_never_refused_in_danger() {
    let Some((_, vfs)) = opensh_testkit::first_set() else {
        return;
    };
    let state = opensh_sim::asw::slice_escort_scenario(&vfs, 2)
        .unwrap()
        .state;
    assert!(saves::capture(&state, None).is_ok());
}

/// `cfg` (the data's bytes, read as Latin-1) with every `Length=` line set to `length`.
fn with_length(cfg: &[u8], length: &str) -> Vec<u8> {
    let text: String = cfg.iter().map(|&b| char::from(b)).collect();
    let mut out = String::new();
    let mut found = false;
    for line in text.split_inclusive('\n') {
        let key = line.trim_start();
        let is_length = key
            .get(..6)
            .is_some_and(|k| k.eq_ignore_ascii_case("length"))
            && key
                .get(6..)
                .is_some_and(|r| r.trim_start().starts_with('='));
        if is_length {
            out.push_str(&format!("Length={length}\r\n"));
            found = true;
        } else {
            out.push_str(line);
        }
    }
    assert!(found, "the cfg has a Length line");
    out.chars()
        .map(|c| u8::try_from(c).unwrap_or(b'?'))
        .collect()
}

/// A scratch mod layer `<tmp>/<case>/testmod` (the same folder name in every case) holding
/// `files` (virtual path, bytes). Only the test's temporary folder is written.
fn scratch_layer(tmp: &Path, case: &str, files: &[(String, Vec<u8>)]) -> PathBuf {
    let root = tmp.join(case).join("testmod");
    for (path, bytes) in files {
        let file = root.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, bytes).unwrap();
    }
    root
}

/// A save made on stock with a mod layer, loaded after the layer changed under the same
/// folder name: a layer that changes one ship's hull (so her compartments) is refused with
/// a report naming the ship, the list and both lengths, and the save stays on disk; a layer
/// that changes only a texture loads, adapted, naming the changed layer.
#[test]
#[ignore]
fn real_saves_after_a_layer_changed_under_its_name() {
    let Some(stock) = opensh_testkit::stock_root() else {
        return;
    };
    let tmp = std::env::temp_dir().join(format!("opensh_real_saves_layer_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let marker = ("data/opensh_layer_test.txt".to_string(), b"made".to_vec());
    let open = |layer: PathBuf| {
        let vfs = Vfs::new([stock.clone(), layer]).unwrap();
        let rules = opensh::profile::SetRules::detect(&vfs);
        let profile = opensh::campaign::career::save_profile(&vfs, rules.profile);
        (vfs, rules, profile)
    };
    let (vfs, rules, profile) = open(scratch_layer(&tmp, "made", std::slice::from_ref(&marker)));
    assert_eq!(profile.layers, ["testmod"]);
    assert_eq!(profile.prints.len(), 2, "the base root and the layer");
    // The first single mission with a player boat and a ship of some length.
    let mut paths: Vec<String> = vfs
        .files_in("data/SingleMissions")
        .into_iter()
        .filter(|e| e.extension() == "mis")
        .map(|e| e.path.clone())
        .collect();
    paths.sort();
    let longest_ship = |state: &SimState| {
        state
            .ids()
            .filter(|&id| state.units[id.index()].kind == opensh_sim::UnitKind::Ship)
            .filter_map(|id| match &state.class_of(id).params {
                opensh_sim::state::ClassParams::Ship(p) if p.hull.length >= 40.0 => {
                    Some((id, p.hull.length))
                }
                _ => None,
            })
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(id, _)| id)
    };
    let (path, scenario) = paths
        .into_iter()
        .find_map(|p| {
            let s = opensh::session::load_scenario(&vfs, Some(&p), "slice", 4).ok()?;
            (s.state.player().is_some() && longest_ship(&s.state).is_some()).then_some((p, s))
        })
        .expect("a single mission with a player and a ship");
    let mut state = scenario.state;
    run(&mut state, None, 60);
    let ship = longest_ship(&state).unwrap();
    let ship_name = state.units[ship.index()].name.clone();
    let body = saves::capture(&state, None).unwrap();
    let text = saves::compose(&Source::Mission(path, None), "", &body, &profile);
    let save = tmp.join("layer.patrol");
    saves::write(&save, &text).unwrap();
    // The same layer loads unchanged.
    let (_, changed) = saves::read_with_changes(&save, &profile).unwrap();
    assert!(changed.is_empty(), "{changed:?}");
    saves::load(&vfs, &rules, None, &save).unwrap_or_else(|e| panic!("unchanged: {e:#}"));

    // The ship's cfg with a 6 m hull: three compartments.
    let catalog = opensh_sim::data::UnitCatalog::build(&vfs);
    let class = state.class_of(ship).name.clone();
    let entry = catalog.find(&class).expect("the ship's unit folder");
    let cfg = with_length(&vfs.read(&entry.cfg).unwrap(), "6");
    let (hull, hull_rules, _) = open(scratch_layer(
        &tmp,
        "hull",
        &[marker.clone(), (entry.cfg.clone(), cfg)],
    ));
    let Err(e) = saves::load(&hull, &hull_rules, None, &save) else {
        panic!("the changed hull is refused");
    };
    let e = format!("{e:#}");
    eprintln!("refused: {e}");
    assert!(
        e.contains("layer `testmod` changed since this save was made"),
        "{e}"
    );
    assert!(e.contains(&format!("`{ship_name}`: ")), "{e}");
    assert!(
        e.contains("compartments in the save") && e.contains(".flooded`)"),
        "{e}"
    );
    assert!(save.exists(), "a refused load keeps the save");

    // A layer that changes only a texture: loaded, adapted.
    let texture = (
        "data/Textures/TNormal/tex/opensh_layer_test.tga".to_string(),
        vec![0u8; 64],
    );
    let (textured, textured_rules, textured_profile) =
        open(scratch_layer(&tmp, "texture", &[marker, texture]));
    let (_, changed) = saves::read_with_changes(&save, &textured_profile).unwrap();
    assert_eq!(changed, ["layer `testmod`"]);
    let loaded = saves::load(&textured, &textured_rules, None, &save)
        .unwrap_or_else(|e| panic!("a texture change loads: {e:#}"));
    assert_eq!(loaded.scenario.state.tick, state.tick);
    let _ = std::fs::remove_dir_all(&tmp);
}
