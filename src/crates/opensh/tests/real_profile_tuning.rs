//! The simulation tuning of each data set (`opensh::profile::load_tuning`, ADR 0019) on the
//! real data (`#[ignore]`; `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX`, relative roots
//! against `src/`): stock keeps the simulation's defaults, OAE reads its disturbance time
//! from its data and takes its profile keys, GWX its profile keys. Run with
//! `cargo test -p opensh --release --test real_profile_tuning -- --ignored --nocapture`.

use std::path::PathBuf;

use opensh::profile::{CompressionLimits, load_tuning};
use opensh_app::profile::{self, ProfileId, ProfileSettings};
use opensh_sim::tuning::Tuning;
use opensh_sim::weapons::KNOT;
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
        // The pack's hsie.ini (data): Val3..Val8 and Val24.
        let p = &t.torpedo.failure_periods;
        assert_eq!(p.len(), 3);
        assert_eq!((p[0].impact_dud, p[0].magnetic_failure), (0.20, 0.35));
        assert_eq!((p[2].impact_dud, p[2].magnetic_failure), (0.05, 0.10));
        assert_eq!(t.storm_reload.unwrap().depth, 16.0);
        assert!(t.silent_seepage.is_some());
        // hsie.ini Val2, Val18, Val19: night visibility, periscope blur and lowering speeds.
        assert_eq!(t.night_visibility, 0.5);
        assert!((t.periscope_blur_speed.unwrap() - 5.0 * KNOT).abs() < 1e-9);
        assert!((t.periscope_max_speed.unwrap() - 7.5 * KNOT).abs() < 1e-9);
        // hsie.ini Val20/21 (snorkel winds), Val9..16 (diesels), Val22/23 (bad weather).
        let w = t.snorkel_wind.expect("snorkel wind limits");
        assert_eq!((w.slow, w.max), (10.0, 13.0));
        let d = t.diesel_overload.expect("diesel overload");
        assert_eq!((d.base, d.floor), (2e-4, 1e-6));
        assert_eq!(
            (d.factor, d.exponent),
            ([1.0, 4.0, 8.0], [200.0, 20.0, 10.0])
        );
        let b = t.bad_weather.expect("bad weather limits");
        assert_eq!((b.fog_intervals, b.storm_intervals), (1, 3));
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
        let p = &t.torpedo.failure_periods;
        assert_eq!(p.len(), 3);
        assert_eq!((p[0].impact_dud, p[0].magnetic_failure), (0.25, 0.15));
        assert_eq!((p[2].impact_dud, p[2].magnetic_failure), (0.03, 0.02));
        assert!(!t.torpedo.wave_depth_failure);
        assert!(!t.hydrophone_deaf_on_snorkel && t.silent_seepage.is_none());
        assert!(t.storm_reload.is_some());
        assert_eq!(t.night_visibility, 0.5);
        assert!((t.periscope_blur_speed.unwrap() - 4.5 * KNOT).abs() < 1e-9);
        assert!((t.periscope_max_speed.unwrap() - 7.0 * KNOT).abs() < 1e-9);
        // hsie.ini Val20/21, Val9..16, Val22/23.
        let w = t.snorkel_wind.expect("snorkel wind limits");
        assert_eq!((w.slow, w.max), (10.0, 15.0));
        let d = t.diesel_overload.expect("diesel overload");
        assert_eq!((d.base, d.floor), (2e-4, 1e-6));
        assert_eq!(
            (d.factor, d.exponent),
            ([1.0, 4.0, 8.0], [200.0, 20.0, 10.0])
        );
        let b = t.bad_weather.expect("bad weather limits");
        assert_eq!((b.fog_intervals, b.storm_intervals), (3, 5));
    }
}
