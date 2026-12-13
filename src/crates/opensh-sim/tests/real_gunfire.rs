//! Real-data group `real_gunfire`: every escort class of each data set (destroyers and
//! destroyer escorts, cfg `UnitType` 3–4) stopped broadside 900 m from a surfaced, stopped
//! Type VIIC, firing for up to two minutes. Each mount's rounds are counted and checked
//! against the most its data allows (`wpn_Cannon` `recoil_time`, `clip_size`,
//! `reload_time`; `documentation/simulation.md`, "Guns"); fittings that fire nothing (the
//! mods' directors, range finders and torpedo-tube props, mounts without a shell) must stay
//! silent. Prints rounds per minute per weapon per ship. `#[ignore]`; roots from
//! `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX` (relative roots resolved against
//! `src/`). Run from `src/` with `cargo test -p opensh-sim --release --test real_gunfire --
//! --ignored --nocapture`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use glam::DVec3;
use opensh_sim::data::UnitCatalog;
use opensh_sim::guns::GunParams;
use opensh_sim::state::ClassParams;
use opensh_sim::{Body, Command, Order, Side, SimEventKind, UnitKind, step};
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

const DATE: u32 = 19420601;
/// Seconds simulated per class.
const SECONDS: f64 = 120.0;

/// The most rounds a mount can fire in `window` seconds by its data: clips of `clip`
/// rounds `round_interval` apart, a clip's reload between clips, plus one clip (the first
/// is loaded at the start).
fn data_ceiling(g: &GunParams, window: f64) -> f64 {
    let clip = f64::from(g.clip.max(1));
    let own = if g.clip <= 1 {
        g.reload.max(g.round_interval)
    } else {
        g.round_interval + g.reload
    };
    let cycle = (clip - 1.0) * g.round_interval + own;
    (window / cycle).floor() * clip + clip
}

#[test]
#[ignore]
fn real_gunfire_escort_rates() {
    for (label, vfs) in data_sets() {
        let catalog = UnitCatalog::build(&vfs);
        let mut total_rounds = 0usize;
        let mut total_seconds = 0.0;
        let mut peak_per_second = 0usize;
        let mut classes = 0;
        for entry in catalog.entries() {
            if entry.kind != UnitKind::Ship {
                continue;
            }
            let Ok(class) = catalog.load(&vfs, &entry.class_name) else {
                continue;
            };
            let ClassParams::Ship(p) = &class.params else {
                continue;
            };
            if !(3..=4).contains(&p.unit_type) {
                continue;
            }
            let Ok(scenario) = opensh_sim::mission::slice_scenario(&vfs, 1) else {
                eprintln!("{label}: no slice scenario");
                break;
            };
            let mut state = scenario.state;
            let boat = state.player().expect("boat");
            for id in state.ids().filter(|&id| id != boat).collect::<Vec<_>>() {
                state.bodies[id.index()].position = DVec3::new(0.0, 0.0, 80_000.0);
            }
            state.bodies[boat.index()].position = DVec3::ZERO;
            state.bodies[boat.index()].heading = 0.0;
            state.bodies[boat.index()].speed = 0.0;
            let c = state.add_class(class.clone());
            let ship = state.spawn(
                "escort",
                UnitKind::Ship,
                Side::Allies,
                c,
                false,
                Body {
                    position: DVec3::new(0.0, 0.0, -900.0),
                    heading: std::f64::consts::FRAC_PI_2,
                    ..Body::default()
                },
            );
            state
                .ai
                .set_route(ship, opensh_sim::ai::Route::new(Vec::new(), 0.0));
            opensh_sim::guns::equip_units(&vfs, &mut state, DATE, &[ship]);
            let mounts: Vec<_> = state
                .guns
                .mounts(ship)
                .iter()
                .map(|m| m.gun.clone())
                .collect();
            if mounts.is_empty() {
                continue;
            }
            classes += 1;
            let mut events = Vec::new();
            let orders = [
                Order {
                    unit: ship,
                    command: Command::Speed(0.0),
                },
                Order {
                    unit: boat,
                    command: Command::Speed(0.0),
                },
            ];
            step(&mut state, &orders, &mut events);
            // Per mount: first round's time and the rounds; per second: rounds of the ship.
            let mut fired: BTreeMap<u8, (f64, usize)> = BTreeMap::new();
            let mut per_second: BTreeMap<u64, usize> = BTreeMap::new();
            let mut end = 0.0;
            for _ in 0..(SECONDS * f64::from(opensh_sim::TICKS_PER_SECOND)) as u64 {
                let first = events.len();
                step(&mut state, &[], &mut events);
                let t = state.tick.seconds();
                end = t;
                for e in &events[first..] {
                    if let SimEventKind::GunFired { unit, mount, .. } = e.kind
                        && unit == ship
                    {
                        let f = fired.entry(mount).or_insert((t, 0));
                        f.1 += 1;
                        *per_second.entry(t as u64).or_default() += 1;
                    }
                }
                if !state.units[boat.index()].alive {
                    break;
                }
            }
            let rounds: usize = fired.values().map(|f| f.1).sum();
            total_rounds += rounds;
            total_seconds += end;
            peak_per_second = peak_per_second.max(per_second.values().copied().max().unwrap_or(0));
            println!(
                "{label} {}: {rounds} rounds in {end:.0} s ({:.0}/min), peak {} in one second",
                class.name,
                rounds as f64 * 60.0 / end.max(1.0),
                per_second.values().copied().max().unwrap_or(0)
            );
            for (mi, g) in mounts.iter().enumerate() {
                let (since, n) = fired.get(&(mi as u8)).copied().unwrap_or((end, 0));
                let window = (end - since).max(0.0);
                let ceiling = data_ceiling(g, window);
                let shells = g.ammo.iter().any(|a| a.shell.is_some());
                println!(
                    "    {mi:>2} {:<26} {:<12} {:>5.2} s/round (data) {n:>5} rounds {:>6.1}/min{}",
                    g.name,
                    format!("{:?}", g.role),
                    g.mean_round_time(),
                    if window > 0.0 {
                        n as f64 * 60.0 / window
                    } else {
                        0.0
                    },
                    if shells { "" } else { "  (no shell: a prop)" }
                );
                assert!(
                    n as f64 <= ceiling,
                    "{label} {} mount {mi} {}: {n} rounds in {window:.1} s, data allows {ceiling}",
                    class.name,
                    g.name
                );
                if !shells {
                    assert_eq!(n, 0, "{label} {}: prop {} fired", class.name, g.name);
                }
            }
        }
        println!(
            "{label}: {classes} escort classes, {total_rounds} rounds in {total_seconds:.0} s \
             ({:.1} rounds/s), peak {peak_per_second} rounds in one second from one ship",
            total_rounds as f64 / total_seconds.max(1.0)
        );
    }
}
