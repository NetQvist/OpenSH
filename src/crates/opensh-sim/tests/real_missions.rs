//! Real-data tests (ADR 0004): every single mission of the data sets named by
//! `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX` parses and loads. Ignored by default;
//! run from `src/` with
//! `cargo test -p opensh-sim --release --test real_missions -- --ignored --nocapture`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

use opensh_sim::mission::{self, mis};
use opensh_vfs::Vfs;

/// The configured data sets as (label, VFS). Empty (with a message) if none is set.
/// Relative roots are taken relative to the workspace (`src/`), like `cargo run`.
fn data_sets() -> Vec<(&'static str, Vfs)> {
    let mut out = Vec::new();
    for (label, var) in [
        ("stock", "OPENSH_DATA"),
        ("oae", "OPENSH_DATA_OAE"),
        ("gwx", "OPENSH_DATA_GWX"),
    ] {
        if let Some(root) = std::env::var_os(var) {
            let mut root = PathBuf::from(root);
            if root.is_relative() {
                root = Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../..")
                    .join(root);
            }
            let vfs = Vfs::new([root]).expect("data root readable");
            out.push((label, vfs));
        }
    }
    if out.is_empty() {
        eprintln!("skipped: set OPENSH_DATA (and optionally OPENSH_DATA_OAE/_GWX)");
    }
    out
}

fn single_missions(vfs: &Vfs) -> Vec<String> {
    vfs.files_in("data/SingleMissions")
        .into_iter()
        .filter(|e| e.extension() == "mis")
        .map(|e| e.path.clone())
        .collect()
}

#[test]
#[ignore]
fn real_missions_single_all_load() {
    for (label, vfs) in data_sets() {
        let start = Instant::now();
        let paths = single_missions(&vfs);
        let catalog = opensh_sim::data::UnitCatalog::build(&vfs);
        let (mut spawned, mut skipped, mut with_player) = (0, 0, 0);
        let mut missing: BTreeMap<String, usize> = BTreeMap::new();
        let mut ignored: BTreeMap<String, usize> = BTreeMap::new();
        let (mut unsupported, mut out_of_service, mut delayed, mut malformed) = (0, 0, 0, 0);
        for path in &paths {
            let s = mission::load_mission_with(&vfs, &catalog, path, 1)
                .unwrap_or_else(|e| panic!("{label} {path}: {e}"));
            let r = &s.report;
            spawned += r.spawned;
            skipped += r.skipped();
            unsupported += r.unsupported;
            out_of_service += r.out_of_service;
            delayed += r.delayed;
            malformed += r.malformed;
            for (k, v) in &r.missing_classes {
                *missing.entry(k.clone()).or_default() += v;
            }
            for (k, v) in &r.ignored_sections {
                *ignored.entry(k.clone()).or_default() += v;
            }
            if s.state.player().is_some() {
                with_player += 1;
            }
            assert!(
                s.state.bodies.iter().all(|b| b.position.is_finite()),
                "{label} {path}"
            );
        }
        println!(
            "{label}: {} single missions in {:.2?}; {with_player} with a player boat; units spawned {spawned}, skipped {skipped} (missing class {}, unsupported type {unsupported}, out of service {out_of_service}, delayed {delayed}, malformed {malformed}); {} distinct classes missing; ignored sections {ignored:?}",
            paths.len(),
            start.elapsed(),
            missing.values().sum::<usize>(),
            missing.len(),
        );
        assert!(!paths.is_empty(), "{label}: no single missions");
    }
}

/// Per-mission overview (player class, unit counts by class) for choosing slice missions,
/// plus waypoint statistics behind the loader's rules (speed 0, loop targets).
#[test]
#[ignore]
fn real_missions_single_overview() {
    for (label, vfs) in data_sets() {
        let (mut wps, mut zero_speed, mut loops, mut loop_zero, mut loop_max_eq_count) =
            (0, 0, 0, 0, 0);
        for path in single_missions(&vfs) {
            let f = mis::parse(&vfs.read(&path).unwrap()).unwrap();
            let player = f
                .all_units()
                .find(|u| u.commander)
                .map_or("-", |u| u.class.as_str());
            let mut classes: BTreeMap<&str, usize> = BTreeMap::new();
            for u in f.all_units() {
                *classes.entry(u.class.as_str()).or_default() += 1;
                if (0..200).contains(&u.type_code) {
                    let n = u.waypoints.len() as i64;
                    for w in &u.waypoints {
                        wps += 1;
                        if w.speed_kn <= 0.0 {
                            zero_speed += 1;
                        }
                        if let Some(l) = w.loop_to {
                            loops += 1;
                            if l == 0 {
                                loop_zero += 1;
                            }
                            if l == n {
                                loop_max_eq_count += 1;
                            }
                        }
                    }
                }
            }
            println!(
                "{label} | {path} | {}-{:02} | player {player} | {} units {classes:?} | {} objectives",
                f.header.year,
                f.header.month,
                f.all_units().count(),
                f.objectives.len()
            );
        }
        println!(
            "{label}: ship waypoints {wps}, speed <= 0: {zero_speed}; loops {loops} (to 0: {loop_zero}, to the waypoint count: {loop_max_eq_count})"
        );
    }
}

/// The slice scenario on real data: the player's Type VIIC has its 1941 fit, 4 bow and 1
/// stern tube, all loaded.
#[test]
#[ignore]
fn real_missions_slice_player_tubes() {
    for (label, vfs) in data_sets() {
        let s = mission::slice_scenario(&vfs, 1).unwrap();
        let player = s.state.player().unwrap();
        let tubes = s.state.weapons.tubes(player);
        println!("{label}: slice player tubes {tubes:?}");
        assert_eq!(tubes.len(), 5, "{label}");
        assert_eq!(tubes.iter().filter(|t| t.stern).count(), 1, "{label}");
        assert!(tubes.iter().all(|t| t.loaded.is_some()), "{label}");
    }
}
