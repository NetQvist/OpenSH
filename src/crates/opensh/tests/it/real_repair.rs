//! Real-data group `real_repair`: repairs on the slice's Type VIIC with its data crew, on
//! the stock, OAE and GWX data sets. The equipment factor is read from the data (the
//! packs' `hsie.ini` `Val1`, through `opensh::profile::load_tuning`); a damaged main pump
//! (equipment) takes the owner's time × that factor, the command room's structure (hull)
//! the stock time in every set (the owner, 2026-12-12; `documentation/simulation.md`,
//! "Damage control"). `#[ignore]`; roots from `OPENSH_DATA`, `OPENSH_DATA_OAE`,
//! `OPENSH_DATA_GWX` (relative roots resolved against `src/`). Run from `src/` with
//! `cargo test -p opensh --release --test real_repair -- --ignored --nocapture`.

use std::path::{Path, PathBuf};

use glam::DVec3;
use opensh::profile::{CompressionLimits, load_tuning};
use opensh_app::hsie::Hsie;
use opensh_app::profile::{self, ProfileSettings};
use opensh_sim::crew::Compartment;
use opensh_sim::damage::repair;
use opensh_sim::{SimEvent, SimEventKind, SimState, UnitId, mission, step};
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

/// Slot of the main pump (command room) and the command room's hull index.
const PUMP: u16 = 7;
const COMMAND_ROOM: usize = 4;

/// The slice with the data set's tuning, realistic repair off, the merchant sent far away.
fn scenario(vfs: &Vfs) -> (SimState, UnitId) {
    let mut s = mission::slice_scenario(vfs, 1).expect("slice").state;
    let settings = ProfileSettings::built_in(profile::detect(vfs).id);
    let limits = CompressionLimits::load(vfs, &settings);
    s.set_tuning(load_tuning(vfs, &settings, &limits));
    s.realism.realistic_repair_time = false;
    let boat = s.player().expect("player boat");
    for id in s.ids().filter(|&id| id != boat).collect::<Vec<_>>() {
        s.bodies[id.index()].position = DVec3::new(0.0, 0.0, -200_000.0);
    }
    (s, boat)
}

/// Seconds until `done` sees its event (`None` after `limit`).
fn run_until(s: &mut SimState, limit: f64, done: impl Fn(&SimEventKind) -> bool) -> Option<f64> {
    let start = s.tick.seconds();
    let mut events: Vec<SimEvent> = Vec::new();
    while s.tick.seconds() - start < limit {
        events.clear();
        step(s, &[], &mut events);
        if events.iter().any(|e| done(&e.kind)) {
            return Some(s.tick.seconds() - start);
        }
    }
    None
}

#[test]
#[ignore]
fn real_repair_equipment_and_hull_by_data_set() {
    for (label, vfs) in data_sets() {
        // The factor from the data: the packs' `hsie.ini` Val1, stock none (1).
        let data_factor = Hsie::find(&vfs)
            .and_then(|h| h.repair_factor)
            .unwrap_or(1.0);
        let (mut s, boat) = scenario(&vfs);
        assert_eq!(s.tuning.equipment_repair_factor, data_factor, "{label}");
        let crew = s.crew.get(boat).expect("data crew");
        let strength = crew.strength(Compartment::CommandRoom);
        let team = crew.strength(Compartment::DamageControl);
        // Equipment: the main pump at 30 % damage. The owner: 45 s with a full fresh
        // compartment crew, × the factor.
        s.damage.set_equipment_health(boat, PUMP, 0.7);
        let mut ev = Vec::new();
        step(&mut s, &[], &mut ev);
        let view = repair::view(&s, boat).expect("damage page");
        let estimate = view
            .equipment
            .iter()
            .find(|e| e.slot == PUMP)
            .and_then(|e| e.repair_time)
            .expect("pump estimate");
        let expected = 45.0 * data_factor / repair::work_speed(strength, Some(team));
        println!(
            "{label}: factor {data_factor}, command room strength {strength:.2}, team \
             {team:.2}; pump at 30 %: estimate {estimate:.0} s (expected {expected:.0} s)"
        );
        assert!((estimate - expected).abs() <= 0.01 * expected, "{label}");
        assert!((strength - 1.0).abs() < 0.05, "{label}: a fresh data crew");
        if data_factor == 1.0 {
            let took = run_until(&mut s, 120.0, |k| {
                matches!(k, SimEventKind::EquipmentRepaired { slot: PUMP, .. })
            })
            .expect("pump repaired");
            println!("{label}: pump repaired after {took:.1} s");
            assert!((took - estimate).abs() <= 0.05 * estimate + 0.5, "{label}");
        }
        // Hull: the command room's structure at 30 %, the stock 45 s in every set.
        let (mut s, boat) = scenario(&vfs);
        s.damage.set_compartment_damage(boat, COMMAND_ROOM, 0.3);
        let took = run_until(&mut s, 300.0, |k| {
            matches!(k, SimEventKind::CompartmentRepaired { compartment: 4, .. })
        })
        .expect("structure repaired");
        let expected = 45.0 / repair::work_speed(strength, Some(team));
        println!("{label}: command room structure from 30 % repaired after {took:.1} s");
        assert!((took - expected).abs() <= 0.05 * expected + 0.5, "{label}");
    }
}
