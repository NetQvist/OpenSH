//! Real-data group `real_asw`: depth charges, launchers, acoustic sets and escort fits of
//! every data set, and the slice escort scenario. Run: `OPENSH_DATA=../assets/stock
//! OPENSH_DATA_OAE=../assets/oae OPENSH_DATA_GWX=../assets/gwx cargo test -p opensh-sim
//! --release --test real_asw -- --ignored --nocapture`.

use std::path::{Path, PathBuf};

use opensh_sim::asw::{self, AswLibrary, LauncherKind};
use opensh_sim::sensors::acoustic::{AcousticConfig, AcousticKind};
use opensh_sim::{SimEventKind, step};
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
fn real_asw_library() {
    for (label, vfs) in data_sets() {
        let lib = AswLibrary::load(&vfs);
        let hydro = lib
            .sets
            .values()
            .filter(|s| s.kind == AcousticKind::Hydrophone)
            .count();
        let sonar = lib.sets.len() - hydro;
        println!(
            "{label}: {} charges, {} launchers, {hydro} hydrophones, {sonar} sonars",
            lib.charges.len(),
            lib.launchers.len()
        );
        for c in lib.charges.values() {
            println!(
                "  charge {}: fall {} m/s, depth {} ± {} m, range {} m, impulse {}",
                c.name,
                c.fall_speed,
                c.default_depth,
                c.depth_precision,
                c.explosion_range,
                c.impulse
            );
        }
        for l in lib.launchers.values() {
            println!(
                "  launcher {} {:?}: {} charges, ranges {:?}, reload {} s",
                l.name, l.kind, l.ammo, l.ranges, l.reload
            );
        }
        for s in lib.sets.values() {
            println!(
                "  set {} {:?}: {}..{} m, bearings {:.0}..{:.0}°, elevations {:.0}..{:.0}°",
                s.name,
                s.kind,
                s.min_range,
                s.max_range,
                s.bearings.0.to_degrees(),
                s.bearings.1.to_degrees(),
                s.elevations.0.to_degrees(),
                s.elevations.1.to_degrees()
            );
        }
        assert!(!lib.charges.is_empty() && !lib.launchers.is_empty() && hydro > 0 && sonar > 0);
        let acoustic = AcousticConfig::load(&vfs);
        println!("  acoustic config {acoustic:?}");
        if label == "stock" {
            let dc = lib.charges.values().next().unwrap();
            assert_eq!(
                (
                    dc.fall_speed,
                    dc.default_depth,
                    dc.depth_precision,
                    dc.explosion_range,
                    dc.impulse
                ),
                (3.0, 25.0, 5.0, 40.0, 1000.0)
            );
            let k = &lib.launchers["kgun"];
            assert_eq!(k.kind, LauncherKind::Thrower);
            assert_eq!(k.ranges, vec![50.0, 75.0, 120.0]);
            assert_eq!(lib.launchers["dcrack"].ammo, 40);
            assert_eq!(lib.sets["ai_sonar"].max_range, 4000.0);
            assert_eq!(lib.sets["type128a"].max_range, 1500.0);
            assert_eq!(lib.sets["ghg"].max_range, 20000.0);
            assert_eq!(acoustic, AcousticConfig::default());
        }
    }
}

#[test]
#[ignore]
fn real_asw_slice_escort() {
    for (label, vfs) in data_sets() {
        let scenario = asw::slice_escort_scenario(&vfs, 7).expect("slice escort scenario");
        let mut state = scenario.state;
        let escort = state.ids().last().unwrap();
        let h = state
            .sensors
            .acoustic
            .hydrophone(escort)
            .map(|s| s.name.clone());
        let s = state
            .sensors
            .acoustic
            .sonar_set(escort)
            .map(|s| s.name.clone());
        let launchers: Vec<String> = state
            .asw
            .launchers(escort)
            .iter()
            .map(|l| l.name.clone())
            .collect();
        println!(
            "{label}: escort {} hydrophone {h:?} sonar {s:?} launchers {launchers:?}",
            state.class_of(escort).name
        );
        if label == "stock" {
            assert_eq!(h.as_deref(), Some("Type123P"));
            assert_eq!(s.as_deref(), Some("Type128A"));
            assert_eq!(launchers.iter().filter(|n| *n == "KGun").count(), 2);
            assert_eq!(launchers.iter().filter(|n| *n == "DCRack").count(), 2);
        }
        let mut events = Vec::new();
        for _ in 0..20 * 600 {
            step(&mut state, &[], &mut events);
        }
        let sound = events
            .iter()
            .filter(|e| matches!(e.kind, SimEventKind::SoundContact { .. }))
            .count();
        println!(
            "{label}: 10 min run, {sound} sound reports, {} events",
            events.len()
        );
    }
}
