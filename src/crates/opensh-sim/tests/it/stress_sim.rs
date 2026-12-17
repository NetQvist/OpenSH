//! Cost of a whole simulation tick on a real mission, per system (ADR 0013: measure before
//! optimising). Ignored by default; run from `src/` with
//! `cargo test -p opensh-sim --release --test stress_sim -- --ignored --nocapture`
//! (data roots from `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX`; skips when unset).

use std::collections::BTreeMap;
use std::time::Instant;

use opensh_sim::data::UnitCatalog;
use opensh_sim::{SimEventKind, StepProbe, step_probed};
use opensh_testkit::data_sets;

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
/// (`documentation/simulation/performance.md`, "Performance") so that only a regression fails.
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

/// The detail levels (`documentation/simulation/detail-levels.md`, "Detail levels") on a large
/// synthetic convoy (8 × 6 merchants, 12 escorts) 45 km off the player's boat, steaming
/// past her at 12 kn for 75 simulated minutes: out of play (a group) for about the first
/// 50, in sight after. Full detail forced and the detail levels, alternately, twice each:
/// µs per tick by phase and by system.
#[test]
#[ignore]
fn stress_sim_detail_convoy() {
    use opensh_sim::detail::Detail;
    for round in 0..2 {
        for force in [true, false] {
            let mut w = crate::detail::world_sized(11, 45_000.0, force, (8, 6, 12));
            let mut phases: [(Timer, u64); 2] = [(Timer::new(), 0), (Timer::new(), 0)];
            let mut events = Vec::new();
            for _ in 0..20 * 75 * 60 {
                let grouped = w
                    .state
                    .detail
                    .level(opensh_sim::UnitId(1))
                    .eq(&Detail::Group);
                let lod_out = !force && grouped;
                // Phase 0: the convoy out of play (judged on the detail run; the forced run
                // by the same distance: the guide beyond 27 km).
                let far = if force {
                    let v = w.state.convoy.views();
                    v[0].position.length() > 27_000.0
                } else {
                    lod_out
                };
                let (timer, n) = &mut phases[usize::from(!far)];
                events.clear();
                timer.last = Instant::now();
                step_probed(&mut w.state, &[], &mut events, timer);
                *n += 1;
            }
            for (k, (t, n)) in phases.iter().enumerate() {
                let total: f64 = t.totals.values().sum();
                let mut top: Vec<(&str, f64)> = t.totals.iter().map(|(k, v)| (*k, *v)).collect();
                top.sort_by(|a, b| b.1.total_cmp(&a.1));
                let per = |v: f64| v / (*n).max(1) as f64 * 1e6;
                println!(
                    "round {round} {} {}: {n} ticks, {:.1} µs/tick; {}",
                    if force { "full  " } else { "levels" },
                    if k == 0 { "out of play" } else { "in sight   " },
                    per(total),
                    top.iter()
                        .take(6)
                        .map(|(s, v)| format!("{s} {:.1}", per(*v)))
                        .collect::<Vec<_>>()
                        .join(", ")
                );
            }
        }
    }
}

/// Wall-clock budget (µs, release) of a quiet-sea tick, the best 30 s window: the player's
/// boat alone at sea after a long patrol. ×1024 is 20 480 ticks a second, 49 µs each with
/// the streaming; the budget leaves room for a shared machine and catches the rows of
/// removed units costing the tick again (80 µs before `SimState::live_ids`;
/// `documentation/simulation/performance.md`, "Performance").
const QUIET_TICK_BUDGET_US: f64 = 60.0;

/// Rows a long patrol leaves behind: units streamed in and out again (a GWX patrol has
/// some 230 after four days).
const QUIET_REMOVED_ROWS: usize = 230;

/// The convoy mission's boat alone at sea, its own ships streamed out (`remove_units`),
/// with no other rows and with [`QUIET_REMOVED_ROWS`] rows of units streamed in, run a
/// minute and streamed out again (the mission's groups spawned over and over): µs per
/// tick by system over five simulated minutes, and the saved state's fingerprint (to compare
/// two builds). The quiet sea is where ×1024 is asked
/// for; the removed rows must not cost the tick.
#[test]
#[ignore]
fn stress_sim_quiet_sea() {
    for (label, vfs) in data_sets() {
        let catalog = UnitCatalog::build(&vfs);
        let Ok(file) = vfs
            .read(CONVOY)
            .map_err(|_| ())
            .and_then(|b| opensh_sim::mission::mis::parse(&b).map_err(|_| ()))
        else {
            println!("{label}: no convoy mission");
            continue;
        };
        let date = u32::try_from(file.header.date_code()).unwrap_or(0);
        for removed in [0, QUIET_REMOVED_ROWS] {
            let Ok(mut s) = opensh_sim::mission::load_mission_with(&vfs, &catalog, CONVOY, 1)
            else {
                println!("{label}: no convoy mission");
                break;
            };
            let state = &mut s.state;
            state.sea.prepare();
            let mut events = Vec::new();
            let others = |state: &opensh_sim::SimState| -> Vec<opensh_sim::UnitId> {
                state
                    .ids()
                    .filter(|id| {
                        let u = &state.units[id.index()];
                        !u.player && !u.removed
                    })
                    .collect()
            };
            let ours = others(state);
            opensh_sim::mission::remove_units(state, &ours);
            while state.units.len() < 1 + ours.len() + removed {
                for g in &file.groups {
                    opensh_sim::mission::spawn_group(state, &vfs, &catalog, g, date);
                }
                for _ in 0..20 * 60 {
                    opensh_sim::step(state, &[], &mut events);
                    events.clear();
                }
                let gone = others(state);
                opensh_sim::mission::remove_units(state, &gone);
            }
            let rows = state.units.len();
            // Ten windows of 30 s: their mean and the best (a shared machine only ever
            // makes a window slower).
            let (windows, window) = (10u32, 20 * 30);
            let ticks = windows * window;
            let mut best = f64::INFINITY;
            let mut systems: BTreeMap<&'static str, f64> = BTreeMap::new();
            let start = Instant::now();
            for _ in 0..windows {
                let mut timer = Timer::new();
                let w = Instant::now();
                for _ in 0..window {
                    timer.last = Instant::now();
                    step_probed(state, &[], &mut events, &mut timer);
                    events.clear();
                }
                best = best.min(w.elapsed().as_secs_f64() / f64::from(window) * 1e6);
                for (k, t) in timer.totals {
                    let us = t / f64::from(window) * 1e6;
                    let e = systems.entry(k).or_insert(f64::INFINITY);
                    *e = e.min(us);
                }
            }
            let per_tick = start.elapsed().as_secs_f64() / f64::from(ticks) * 1e6;
            // The whole simulation's saved state, to compare two builds' runs (the same
            // run gives the same text).
            let mut doc = opensh_save::SaveDoc::new();
            opensh_sim::save::save(state, &mut doc);
            let text = doc.to_text();
            let fingerprint = text.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
                (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
            });
            println!(
                "{label}: quiet sea, {rows} rows: tick {}, state fingerprint {fingerprint:016x}",
                state.tick.0
            );
            let mut top: Vec<(&str, f64)> =
                systems.into_iter().filter(|(_, us)| *us >= 0.3).collect();
            top.sort_by(|a, b| b.1.total_cmp(&a.1));
            let table: Vec<String> = top.iter().map(|(k, us)| format!("{k} {us:.1}")).collect();
            println!(
                "{label}: quiet sea, {rows} rows ({} removed): {per_tick:.1} µs per tick, best window {best:.1} ({:.0} × real time); by system, best window (µs): {}",
                rows - 1,
                1e6 / 20.0 / best,
                table.join(", ")
            );
            assert!(
                best <= QUIET_TICK_BUDGET_US,
                "{label}: quiet sea with {rows} rows: best window {best:.1} µs per tick over \
                 the budget of {QUIET_TICK_BUDGET_US} µs"
            );
        }
    }
}

/// Rows of units streamed in and out that [`stress_sim_snapshot_long_patrol`] leaves
/// behind: a long career patrol's worth (some 230 after four days of a GWX patrol; this is
/// several such patrols).
const SNAPSHOT_REMOVED_ROWS: usize = 1000;

/// The cost of a snapshot (`Snapshot::capture_with`, the simulation thread's publish, with
/// its cache kept) on the convoy mission with its units in play, and again with
/// [`SNAPSHOT_REMOVED_ROWS`] rows of units streamed in, run a minute and streamed out for
/// good (as `stress_sim_quiet_sea`): µs per capture (dropping the snapshot included), the
/// best of ten windows of 200. The units removed for good are left out of the snapshot,
/// which holds the units in play (`documentation/simulation/performance.md`, "Long
/// patrols").
#[test]
#[ignore]
fn stress_sim_snapshot_long_patrol() {
    use opensh_sim::snapshot::{Snapshot, SnapshotCache};
    for (label, vfs) in data_sets() {
        let catalog = UnitCatalog::build(&vfs);
        let Ok(file) = vfs
            .read(CONVOY)
            .map_err(|_| ())
            .and_then(|b| opensh_sim::mission::mis::parse(&b).map_err(|_| ()))
        else {
            println!("{label}: no convoy mission");
            continue;
        };
        let date = u32::try_from(file.header.date_code()).unwrap_or(0);
        for removed in [0, SNAPSHOT_REMOVED_ROWS] {
            let Ok(mut s) = opensh_sim::mission::load_mission_with(&vfs, &catalog, CONVOY, 1)
            else {
                break;
            };
            let state = &mut s.state;
            state.sea.prepare();
            let mut events = Vec::new();
            let start = state.units.len();
            while state.units.len() < start + removed {
                let before = state.units.len();
                for g in &file.groups {
                    opensh_sim::mission::spawn_group(state, &vfs, &catalog, g, date);
                }
                for _ in 0..20 * 60 {
                    opensh_sim::step(state, &[], &mut events);
                    events.clear();
                }
                let gone: Vec<_> = (before..state.units.len())
                    .map(|i| opensh_sim::UnitId(i as u32))
                    .collect();
                opensh_sim::mission::remove_units(state, &gone);
            }
            let rows = state.units.len();
            let live = state.units.iter().filter(|u| !u.removed).count();
            let mut cache = SnapshotCache::default();
            let mut best = f64::INFINITY;
            let (windows, window) = (10u32, 200u32);
            for _ in 0..windows {
                // A tick between windows (the views of units in play change), then the
                // publishes back to back (a shared machine only ever makes a window slower).
                opensh_sim::step(state, &[], &mut events);
                events.clear();
                let t = Instant::now();
                for _ in 0..window {
                    let snap = Snapshot::capture_with(state, &mut cache);
                    std::hint::black_box(&snap);
                }
                best = best.min(t.elapsed().as_secs_f64());
            }
            println!(
                "{label}: snapshot, {rows} rows ({live} in play): {:.1} µs per capture, best window \
                 (a unit view {} bytes)",
                best / f64::from(window) * 1e6,
                std::mem::size_of::<opensh_sim::snapshot::UnitView>()
            );
        }
    }
}
