//! Cost of a whole simulation tick on a real mission, per system (ADR 0013: measure before
//! optimising). Ignored by default; run from `src/` with
//! `cargo test -p opensh-sim --release --test stress_sim -- --ignored --nocapture`
//! (data roots from `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX`; skips when unset).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

use opensh_sim::data::UnitCatalog;
use opensh_sim::{SimEventKind, StepProbe, step_probed};
use opensh_vfs::Vfs;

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
            out.push((label, Vfs::new([root]).expect("data root readable")));
        }
    }
    if out.is_empty() {
        eprintln!("skipped: set OPENSH_DATA (and optionally OPENSH_DATA_OAE/_GWX)");
    }
    out
}

/// A convoy single mission present in all three sets (about 40 units).
const CONVOY: &str = "data/SingleMissions/English/Happy Times/happy times.mis";

/// Times each system of a tick (wall clock, outside the simulation).
struct Timer {
    last: Instant,
    totals: BTreeMap<&'static str, f64>,
    order: Vec<&'static str>,
}

impl Timer {
    fn new() -> Self {
        Self {
            last: Instant::now(),
            totals: BTreeMap::new(),
            order: Vec::new(),
        }
    }
}

impl StepProbe for Timer {
    fn after(&mut self, system: &'static str) {
        let now = Instant::now();
        let dt = (now - self.last).as_secs_f64();
        self.last = now;
        let total = self.totals.entry(system).or_insert_with(|| {
            self.order.push(system);
            0.0
        });
        *total += dt;
    }
}

/// Whole-tick budget (µs, release) on the convoy mission; well above the measured cost
/// (`documentation/simulation/core.md`, "Performance") so that only a regression fails.
const TICK_BUDGET_US: f64 = 400.0;

/// The convoy mission, 30 simulated minutes without orders: µs per tick by system, and the
/// contacts gained (a fingerprint of the sensors' behaviour).
#[test]
#[ignore]
fn stress_sim_tick_41_units() {
    for (label, vfs) in data_sets() {
        let catalog = UnitCatalog::build(&vfs);
        let Ok(mut s) = opensh_sim::mission::load_mission_with(&vfs, &catalog, CONVOY, 1) else {
            println!("{label}: no convoy mission");
            continue;
        };
        let state = &mut s.state;
        state.sea.prepare();
        let units = state.units.len();
        let ticks = 30 * 60 * 20;
        let mut events = Vec::new();
        let mut timer = Timer::new();
        let (mut gained, mut lost) = (0usize, 0usize);
        let mut first_gain = None;
        let start = Instant::now();
        for _ in 0..ticks {
            timer.last = Instant::now();
            step_probed(state, &[], &mut events, &mut timer);
            for e in &events {
                match e.kind {
                    SimEventKind::ContactGained { .. } => {
                        gained += 1;
                        first_gain.get_or_insert(e.tick.seconds());
                    }
                    SimEventKind::ContactLost { .. } => lost += 1,
                    _ => {}
                }
            }
            events.clear();
        }
        let per_tick = start.elapsed().as_secs_f64() / f64::from(ticks) * 1e6;
        let table: Vec<String> = timer
            .order
            .iter()
            .map(|k| (k, timer.totals[k] / f64::from(ticks) * 1e6))
            .filter(|(_, us)| *us >= 0.5)
            .map(|(k, us)| format!("{k} {us:.1}"))
            .collect();
        println!(
            "{label}: {units} units, {ticks} ticks: {per_tick:.1} µs per tick ({:.0} × real time); by system (µs): {}; contacts gained {gained}, lost {lost}, first gained at {first_gain:?} s",
            1e6 / 20.0 / per_tick,
            table.join(", ")
        );
        assert!(
            per_tick < TICK_BUDGET_US,
            "{label}: {per_tick:.1} µs per tick over the budget {TICK_BUDGET_US} µs"
        );
    }
}
