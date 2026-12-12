//! The simulation tuning of each data set (`opensh::profile::load_tuning`, ADR 0019) on the
//! real data (`#[ignore]`; `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX`, relative roots
//! against `src/`): stock keeps the simulation's defaults, OAE reads its disturbance time
//! from its data and takes its profile keys, GWX its profile keys. Run with
//! `cargo test -p opensh --release --test real_profile_tuning -- --ignored --nocapture`.

use std::path::PathBuf;

use opensh::profile::{CompressionLimits, load_tuning};
use opensh_app::profile::{self, ProfileId, ProfileSettings};
use opensh_sim::tuning::Tuning;
use opensh_vfs::Vfs;

fn root(var: &str) -> Option<PathBuf> {
    let root = PathBuf::from(std::env::var_os(var)?);
    Some(if root.is_relative() {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(root)
    } else {
        root
    })
}

fn tuning(var: &str, expected: ProfileId) -> Option<Tuning> {
    let Some(root) = root(var) else {
        eprintln!("skipped: {var} not set");
        return None;
    };
    let vfs = Vfs::new([root]).expect("data root readable");
    let p = profile::detect(&vfs);
    assert_eq!(p.id, expected);
    let settings = ProfileSettings::built_in(p.id);
    let limits = CompressionLimits::load(&vfs, &settings);
    let t = load_tuning(&vfs, &settings, &limits);
    println!("{var}: {t:?}");
    Some(t)
}

#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_profile_tuning_stock_is_unchanged() {
    if let Some(t) = tuning("OPENSH_DATA", ProfileId::Stock) {
        assert_eq!(t, Tuning::default());
    }
}

#[test]
#[ignore = "needs OPENSH_DATA_OAE"]
fn real_profile_tuning_oae() {
    if let Some(t) = tuning("OPENSH_DATA_OAE", ProfileId::Oae) {
        // The data's tuning file: 60 s.
        assert_eq!(t.disturbance_time, 60.0);
        assert_eq!(t.equipment_repair_factor, 60.0);
        assert!(t.hydrophone_deaf_on_snorkel && t.torpedo.wave_depth_failure);
        assert_eq!(t.torpedo.failure_periods.len(), 3);
        assert!(t.storm_reload.is_some());
        assert!(t.silent_seepage.is_some());
        // Main.cfg's caps.
        assert_eq!(t.attention.enemy_detected, 8);
        assert_eq!(t.attention.order_completed, 8);
    }
}

#[test]
#[ignore = "needs OPENSH_DATA_GWX"]
fn real_profile_tuning_gwx() {
    if let Some(t) = tuning("OPENSH_DATA_GWX", ProfileId::Gwx) {
        assert_eq!(t.disturbance_time, Tuning::default().disturbance_time);
        assert_eq!(t.equipment_repair_factor, 60.0);
        assert!(!t.torpedo.wave_depth_failure && t.torpedo.failure_periods.is_empty());
        assert!(!t.hydrophone_deaf_on_snorkel && t.silent_seepage.is_none());
        assert!(t.storm_reload.is_some());
    }
}
