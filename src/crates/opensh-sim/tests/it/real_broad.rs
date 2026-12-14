//! The spatial broad phase of the pairwise queries against a test of every pair
//! (`SimState::set_brute_force_pairs`) on the convoy single mission: alone (about 40
//! units, 5 simulated minutes) and with three copies of its ships 4 km apart (about 160
//! units, 1 minute). Same events in the same order every tick, same state at the end.
//! `#[ignore]`; data roots from `OPENSH_DATA` (and `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX`).

use opensh_sim::data::UnitCatalog;
use opensh_sim::state::UnitKind;
use opensh_sim::{SimEventKind, SimState, step};
use opensh_testkit::par_sets;

/// A convoy single mission present in all three sets.
const CONVOY: &str = "data/SingleMissions/English/Happy Times/happy times.mis";

/// Adds `copies` copies of every AI ship, each `k` × 4 km east (and some south).
fn widen(state: &mut SimState, copies: usize) {
    let base: Vec<_> = state
        .ids()
        .filter(|id| {
            let u = &state.units[id.index()];
            !u.player && u.kind == UnitKind::Ship
        })
        .collect();
    for k in 1..=copies {
        for &id in &base {
            let u = state.units[id.index()].clone();
            let mut b = state.bodies[id.index()];
            b.position.x += 4000.0 * k as f64;
            b.position.z += 2500.0 * (k % 3) as f64;
            state.spawn(format!("{}#{k}", u.name), u.kind, u.side, u.class, false, b);
        }
    }
}

/// Runs the mission twice side by side, `ticks` ticks; returns the contacts gained.
fn compare(label: &str, vfs: &opensh_vfs::Vfs, copies: usize, ticks: u32) -> usize {
    let catalog = UnitCatalog::build(vfs);
    let load = || {
        let mut s = opensh_sim::mission::load_mission_with(vfs, &catalog, CONVOY, 1)
            .expect("convoy mission")
            .state;
        widen(&mut s, copies);
        s.sea.prepare();
        s
    };
    let (mut brute, mut broad) = (load(), load());
    brute.set_brute_force_pairs(true);
    let (mut ea, mut eb) = (Vec::new(), Vec::new());
    let mut gained = 0;
    for k in 0..ticks {
        step(&mut brute, &[], &mut ea);
        step(&mut broad, &[], &mut eb);
        assert!(ea == eb, "{label}: events differ at tick {k}");
        gained += ea
            .iter()
            .filter(|e| matches!(e.kind, SimEventKind::ContactGained { .. }))
            .count();
        ea.clear();
        eb.clear();
    }
    assert_eq!(
        opensh_sim::save::differences(&brute, &broad),
        Vec::<String>::new(),
        "{label}"
    );
    println!(
        "{label}: {} units, {ticks} ticks: identical, {gained} contacts gained",
        broad.units.len()
    );
    gained
}

#[test]
#[ignore]
fn real_broad_phase_matches_every_pair_on_a_convoy() {
    par_sets(|label, vfs| {
        assert!(compare(label, vfs, 0, 5 * 60 * 20) > 0, "{label}");
        assert!(compare(label, vfs, 3, 60 * 20) > 0, "{label}");
    });
}
