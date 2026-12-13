//! Real-data group `real_damage_control`: every boat type's equipment table (`Basic.cfg`
//! `[SUBMARINEn]` with `Zones.cfg` hit points) loads on the stock, OAE and GWX data sets,
//! covers the aggregate systems, and the stock Type VII matches the built-in table.
//! `#[ignore]`; roots from `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX` (relative
//! roots resolved against `src/`).

use std::path::{Path, PathBuf};

use opensh_sim::damage::{BoatEquipment, BoatSystem};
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

/// One class per boat type (the version names of `[SUBMARINE0..3]`).
const CLASSES: [&str; 4] = ["SSTypeIIA", "SSTypeVIIC", "SSTypeIXC", "SSTypeXXI"];

#[test]
#[ignore]
fn real_damage_control_equipment_loads() {
    for (label, vfs) in data_sets() {
        for (t, class) in CLASSES.into_iter().enumerate() {
            let eq =
                BoatEquipment::load(&vfs, class).unwrap_or_else(|e| panic!("{label} {class}: {e}"));
            assert_eq!(eq.type_index, t, "{label} {class}");
            let locations = eq.locations();
            eprintln!(
                "{label} {class}: {} items in {} locations; recovery classes {:?}; \
                 destructible {:?}",
                eq.items.len(),
                locations.len(),
                {
                    let mut r: Vec<u8> = eq.items.iter().map(|i| i.recovery).collect();
                    r.sort_unstable();
                    r.dedup();
                    r
                },
                eq.items
                    .iter()
                    .filter(|i| i.destructible)
                    .map(|i| i.name.as_str())
                    .collect::<Vec<_>>()
            );
            assert!(eq.items.len() >= 20, "{label} {class}");
            for i in &eq.items {
                assert!(i.hit_points > 0.0, "{label} {class} {}", i.name);
                assert!((1..=3).contains(&i.recovery), "{label} {class} {}", i.name);
            }
            // Every boat has engines, motors, batteries, pumps, planes, rudder,
            // propellers and bow tubes.
            for s in [
                BoatSystem::Diesels,
                BoatSystem::ElectricMotors,
                BoatSystem::Batteries,
                BoatSystem::Pumps,
                BoatSystem::BowPlanes,
                BoatSystem::SternPlanes,
                BoatSystem::Rudder,
                BoatSystem::Propellers,
                BoatSystem::BowTubes,
            ] {
                assert!(
                    eq.items.iter().any(|i| i.system == Some(s)),
                    "{label} {class}: no {s:?}"
                );
            }
        }
    }
}

#[test]
#[ignore]
fn real_damage_control_type_vii_matches_the_built_in_table() {
    for (label, vfs) in data_sets() {
        if label != "stock" {
            continue;
        }
        let eq = BoatEquipment::load(&vfs, "SSTypeVIIC").expect("Type VII");
        let built_in = BoatEquipment::type_vii();
        for b in &built_in.items {
            let d = eq
                .items
                .iter()
                .find(|i| i.slot == b.slot)
                .unwrap_or_else(|| panic!("slot {} {} missing", b.slot, b.name));
            assert_eq!(
                (d.location, d.hit_points, d.destructible, d.recovery),
                (b.location, b.hit_points, b.destructible, b.recovery),
                "slot {} {}",
                b.slot,
                b.name
            );
        }
        assert_eq!(eq.items.len(), built_in.items.len(), "{label}");
    }
}
