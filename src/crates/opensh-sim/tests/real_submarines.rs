//! Submarine classes from the real data: the `.sim` and cfg speeds side by side and the
//! rule for a mismatch (`documentation/simulation.md`, "Unit data"). `#[ignore]`; roots
//! from `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX`.

use std::path::{Path, PathBuf};

use opensh_sim::UnitKind;
use opensh_sim::data::UnitCatalog;
use opensh_sim::physics::KNOT;
use opensh_sim::state::ClassParams;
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

#[test]
#[ignore]
fn real_submarine_speeds() {
    for (label, vfs) in data_sets() {
        let catalog = UnitCatalog::build(&vfs);
        for entry in catalog.entries() {
            if entry.kind != UnitKind::Submarine {
                continue;
            }
            let Ok(class) = catalog.load(&vfs, &entry.class_name) else {
                continue;
            };
            let ClassParams::Submarine(p) = &class.params else {
                continue;
            };
            let (surf, sub) = (p.ship.max_speed() / KNOT, p.electric.max_speed / KNOT);
            let cfg = p.cfg_speeds.map(|(s, e)| (s / KNOT, e / KNOT));
            let differs = cfg.is_some_and(|(s, e)| (s - surf).abs() > 0.5 || (e - sub).abs() > 0.5);
            println!(
                "{label} {}: used {surf:.1} / {sub:.1} kt, cfg {:?}{}",
                entry.class_name,
                cfg.map(|(s, e)| format!("{s:.1} / {e:.1}")),
                if differs { "  MISMATCH" } else { "" }
            );
            // Every boat runs at its cfg speeds within half a knot.
            assert!(!differs, "{label} {}", entry.class_name);
            if label == "stock" && entry.class_name == "SSTypeIXD2" {
                assert!((surf - 19.3).abs() < 0.05 && (sub - 6.9).abs() < 0.05);
            }
        }
    }
}
