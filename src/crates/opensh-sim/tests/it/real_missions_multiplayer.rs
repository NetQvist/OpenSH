//! Real-data tests (ADR 0004, 0025): every multiplayer mission of the data sets named by
//! `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX` loads with 1, 4 and 8 seats taken
//! (fewer where the mission has fewer), each seat a crewed player boat, and runs a few
//! seconds: every mission in the slow test (about two minutes on GWX), the first few of
//! each set in the fast one. Ignored by default; `python tools/test.py area missions`
//! (`--slow` for every mission).

use std::time::Instant;

use opensh_sim::mission::{self, LoadOptions, seats};
use opensh_sim::{SimState, step};
use opensh_testkit::data_sets;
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
    for (label, vfs) in data_sets() {
        let start = Instant::now();
        let mut paths = multi_missions(&vfs);
        paths.truncate(take);
        let catalog = opensh_sim::data::UnitCatalog::build(&vfs);
        let (mut loads, mut most) = (0, 0);
        for path in &paths {
            let bytes = vfs
                .read(path)
                .unwrap_or_else(|e| panic!("{label} {path}: {e}"));
            let text = opensh_formats::text::decode_cp1252(&bytes);
            let n = seats::seat_count(&text);
            assert!(n > 0, "{label} {path}: no seats");
            most = most.max(n);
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
                    &vfs,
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
        }
        println!(
            "{label}: {} multiplayer missions ({loads} seated loads, up to {most} seats) in {:.2?}",
            paths.len(),
            start.elapsed()
        );
    }
}

fn run(state: &mut SimState) {
    let mut events = Vec::new();
    for _ in 0..TICKS {
        events.clear();
        step(state, &[], &mut events);
    }
}
