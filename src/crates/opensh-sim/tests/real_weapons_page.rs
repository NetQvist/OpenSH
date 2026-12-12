//! Real-data group `real_weapons_page`: the stores of every boat (`Basic.cfg` counts,
//! the bow room's extra places) and the storm limit for deck work (`StormConditions`).
//! Run: `OPENSH_DATA=../assets/stock OPENSH_DATA_OAE=../assets/oae
//! OPENSH_DATA_GWX=../assets/gwx cargo test -p opensh-sim --release --test
//! real_weapons_page -- --ignored --nocapture`.

use std::path::{Path, PathBuf};

use opensh_sim::guns::manning::load_storm_limit;
use opensh_sim::weapons::load_submarine_fit;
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

/// The unit folders under `data/Submarine` with their cfg (named like the folder).
fn boats(vfs: &Vfs) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for e in vfs.files_in("data/Submarine") {
        if e.extension() != "cfg" {
            continue;
        }
        let mut parts = e.path.rsplit('/');
        let (Some(file), Some(folder)) = (parts.next(), parts.next()) else {
            continue;
        };
        if file[..file.len() - 4].eq_ignore_ascii_case(folder) {
            out.push((folder.to_string(), e.path.clone()));
        }
    }
    out.sort();
    out
}

#[test]
#[ignore]
fn real_weapons_page_stores_and_storm_limits() {
    for (label, vfs) in data_sets() {
        let mut limits = Vec::new();
        for (unit, model) in boats(&vfs) {
            let storm = load_storm_limit(&vfs, &model);
            let Ok(fit) = load_submarine_fit(&vfs, &unit, 1941) else {
                continue;
            };
            let s = fit.slots;
            if fit.tubes.iter().all(Option::is_none) {
                continue;
            }
            println!(
                "{label} {unit}: places bow {}+{} extra, stern {}, deck {}+{}; loaded bow {}, \
                 stern {}, deck {}+{}; storm {storm:?}",
                s.fore_intern,
                s.fore_extra,
                s.aft_intern,
                s.fore_external,
                s.aft_external,
                fit.fore_reserve.len(),
                fit.aft_reserve.len(),
                fit.fore_external.len(),
                fit.aft_external.len(),
            );
            let storm = storm.unwrap_or_else(|| panic!("{label} {unit}: StormConditions"));
            assert!((5.0..=20.0).contains(&storm.max_wind), "{label} {unit}");
            limits.push(storm.max_wind);
            // The yearly entries fill every place, the extra ones too.
            assert_eq!(
                fit.fore_reserve.len(),
                s.fore_intern + s.fore_extra,
                "{label} {unit}"
            );
            assert_eq!(fit.aft_reserve.len(), s.aft_intern, "{label} {unit}");
        }
        assert!(limits.len() >= 8, "{label}: {} boats", limits.len());
        if label == "stock" {
            // Stock: 7 m/s on every boat.
            assert!(limits.iter().all(|&w| w == 7.0), "{limits:?}");
        }
        let extra = |name: &str| {
            load_submarine_fit(&vfs, name, 1941)
                .unwrap()
                .slots
                .fore_extra
        };
        assert_eq!(extra("NSS_Uboat2A"), 0, "{label}");
        assert_eq!(extra("NSS_Uboat21"), 0, "{label}");
        let vii = load_submarine_fit(&vfs, "NSS_Uboat7c", 1941).unwrap().slots;
        println!("{label} VIIC places: {vii:?}");
        if label == "stock" {
            assert_eq!((vii.fore_intern, vii.fore_extra, vii.aft_intern), (4, 2, 1));
        }
    }
}
