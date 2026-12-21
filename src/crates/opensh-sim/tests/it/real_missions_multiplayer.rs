//! Real-data tests: every multiplayer mission of the data sets named by
//! `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX` loads with 1, 4 and 8 seats taken
//! (fewer where the mission has fewer), each seat a crewed player boat, and runs a few
//! seconds: every mission in the slow test (about two minutes on GWX), the first few of
//! each set in the fast one; the same seated mission loaded twice with the same seed runs
//! to the same state (what every machine of a battle relies on). Ignored by default;
//! `python tools/test.py area missions` (`--slow` for every mission).

use std::time::Instant;

use opensh_sim::mission::{self, LoadOptions, seats};
use opensh_sim::{SimState, step};
use opensh_vfs::Vfs;

fn multi_missions(vfs: &Vfs) -> Vec<String> {
    vfs.files_in("data/MultiMissions")
        .into_iter()
        .filter(|e| e.extension() == "mis")
        .map(|e| e.path.clone())
        .collect()
}

/// Ticks each seated scenario runs (5 s).
const TICKS: u64 = 100;

/// Missions per set the fast test takes.
const SAMPLE: usize = 3;

#[test]
#[ignore]
fn real_missions_multiplayer_seats_load_and_run() {
    seats_load_and_run(SAMPLE);
}

#[test]
#[ignore]
fn real_missions_slow_multiplayer_every_mission_seated() {
    seats_load_and_run(usize::MAX);
}

/// Loads the first `take` multiplayer missions of each set with 1, 4 and 8 seats and runs
/// each [`TICKS`].
fn seats_load_and_run(take: usize) {
    opensh_testkit::par_sets(|label, vfs| {
        let start = Instant::now();
        let mut paths = multi_missions(vfs);
        paths.truncate(take);
        let catalog = opensh_sim::data::UnitCatalog::build(vfs);
        let per_mission = opensh_testkit::par_map(&paths, |path| {
            let mut loads = 0;
            let bytes = vfs
                .read(path)
                .unwrap_or_else(|e| panic!("{label} {path}: {e}"));
            let text = opensh_formats::text::decode_cp1252(&bytes);
            let n = seats::seat_count(&text);
            assert!(n > 0, "{label} {path}: no seats");
            let mut counts: Vec<usize> = [1, 4, 8].iter().map(|&k| k.min(n)).collect();
            counts.dedup();
            for k in counts {
                let choice: Vec<seats::SeatChoice> = (0..k)
                    .map(|seat| seats::SeatChoice { seat, class: None })
                    .collect();
                let seated = seats::apply_seats(&text, &choice)
                    .unwrap_or_else(|e| panic!("{label} {path} {k} seats: {e}"));
                assert_eq!(seats::seat_count(&seated), k, "{label} {path}");
                let options = LoadOptions {
                    seated: true,
                    ..LoadOptions::default()
                };
                let mut s = mission::load_mission_bytes(
                    vfs,
                    &catalog,
                    path,
                    &seats::mission_bytes(&seated),
                    1,
                    options,
                )
                .unwrap_or_else(|e| panic!("{label} {path} {k} seats: {e}"));
                let map = seats::seat_units(&s.state, &choice)
                    .unwrap_or_else(|e| panic!("{label} {path} {k} seats: {e}"));
                for &(_, id) in &map {
                    assert!(
                        s.state.crew.get(id).is_some(),
                        "{label} {path}: seat unit {id:?} has no crew"
                    );
                }
                run(&mut s.state);
                assert!(
                    s.state.bodies.iter().all(|b| b.position.is_finite()),
                    "{label} {path} {k} seats"
                );
                loads += 1;
            }
            (loads, n)
        });
        let loads: usize = per_mission.iter().map(|m| m.0).sum();
        let most = per_mission.iter().map(|m| m.1).max().unwrap_or(0);
        println!(
            "{label}: {} multiplayer missions ({loads} seated loads, up to {most} seats) in {:.2?}",
            paths.len(),
            start.elapsed()
        );
    });
}

/// The first few multiplayer missions of each set seated for up to four players, loaded
/// twice with the same seed (two machines' rebuilds of one battle) and run [`TICKS`]: every
/// body ends at the same place, bit for bit.
#[test]
#[ignore]
fn real_missions_multiplayer_two_machines_build_the_same_battle() {
    opensh_testkit::par_sets(|label, vfs| {
        let mut paths = multi_missions(vfs);
        paths.truncate(SAMPLE);
        let catalog = opensh_sim::data::UnitCatalog::build(vfs);
        for path in &paths {
            let bytes = vfs.read(path).unwrap();
            let text = opensh_formats::text::decode_cp1252(&bytes);
            let k = seats::seat_count(&text).min(4);
            let choice: Vec<seats::SeatChoice> = (0..k)
                .map(|seat| seats::SeatChoice { seat, class: None })
                .collect();
            let seated = seats::apply_seats(&text, &choice).unwrap();
            let build = || {
                let mut s = mission::load_mission_bytes(
                    vfs,
                    &catalog,
                    path,
                    &seats::mission_bytes(&seated),
                    7,
                    LoadOptions {
                        seated: true,
                        ..LoadOptions::default()
                    },
                )
                .unwrap_or_else(|e| panic!("{label} {path}: {e}"));
                run(&mut s.state);
                s.state
            };
            let (a, b) = (build(), build());
            assert_eq!(a.tick, b.tick, "{label} {path}");
            assert_eq!(a.bodies.len(), b.bodies.len(), "{label} {path}");
            for (x, y) in a.bodies.iter().zip(&b.bodies) {
                assert_eq!(
                    (x.position.to_array().map(f64::to_bits), x.heading.to_bits()),
                    (y.position.to_array().map(f64::to_bits), y.heading.to_bits()),
                    "{label} {path}: the two machines' battles differ"
                );
            }
        }
        println!("{label}: {} seated missions built alike", paths.len());
    });
}

fn run(state: &mut SimState) {
    let mut events = Vec::new();
    for _ in 0..TICKS {
        events.clear();
        step(state, &[], &mut events);
    }
}
