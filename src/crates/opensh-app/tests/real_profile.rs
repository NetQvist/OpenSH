//! Real-data tests for data profiles and layering (ADR 0019): each data set named by
//! `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX` is detected as its profile, and a
//! synthetic mod layer over the stock root overrides files with provenance. Ignored by
//! default; run with
//! `cargo test -p opensh-app --release -- --ignored --nocapture real_profile`.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use opensh_app::profile::{self, Confidence, GlobalTuning, ProfileId, ProfileSettings, Source};
use opensh_vfs::Vfs;

/// The root an environment variable names (relative roots against `src/`).
fn root(var: &str) -> Option<PathBuf> {
    let mut root = PathBuf::from(std::env::var_os(var)?);
    if root.is_relative() {
        root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(root);
    }
    Some(root)
}

fn check(var: &str, expected: ProfileId, version: Option<&str>) {
    let Some(root) = root(var) else {
        eprintln!("skipped: {var} not set");
        return;
    };
    let vfs = Vfs::new([root]).expect("data root readable");
    let t = Instant::now();
    let p = profile::detect(&vfs);
    println!(
        "{var}: {} ({:?}) in {:.1} ms: {}",
        p.name,
        p.confidence,
        t.elapsed().as_secs_f64() * 1000.0,
        p.evidence.join("; ")
    );
    assert_eq!(p.id, expected);
    assert_eq!(p.confidence, Confidence::Confirmed);
    assert_eq!(p.version.as_deref(), version);

    // The migrated example: stock takes the profile's stand-in, the packs their data.
    let settings = ProfileSettings::built_in(p.id);
    let r = profile::time_compression_limit(&vfs, &settings, "EnemyDetected").unwrap();
    assert_eq!(r.value, 8);
    match expected {
        ProfileId::Stock => assert_eq!(r.source, Source::Profile(ProfileId::Stock)),
        _ => assert!(matches!(r.source, Source::Data(_)), "{:?}", r.source),
    }

    // The global tuning file (found by structure): only OAE ships one; its depth-charge
    // disturbance is 60 s and switched on (notes/content/rules-misc.md).
    let global = GlobalTuning::find(&vfs);
    println!(
        "{var}: global tuning file {}",
        global.as_ref().map_or("none", |g| g.path.as_str())
    );
    match expected {
        ProfileId::Oae => {
            let g = global.expect("OAE tuning file");
            let t = g
                .get_f64("Duration water disturbance of hydrophone and sonar after DC (sec)")
                .unwrap();
            assert_eq!(t.value, 60.0);
            assert!(
                g.get_switch("Switch impact DC Explosions on sensors on or off")
                    .unwrap()
                    .value
            );
        }
        _ => assert!(global.is_none()),
    }
}

#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_profile_stock() {
    check("OPENSH_DATA", ProfileId::Stock, None);
}

#[test]
#[ignore = "needs OPENSH_DATA_OAE"]
fn real_profile_oae() {
    check("OPENSH_DATA_OAE", ProfileId::Oae, Some("1.5"));
}

#[test]
#[ignore = "needs OPENSH_DATA_GWX"]
fn real_profile_gwx() {
    check("OPENSH_DATA_GWX", ProfileId::Gwx, None);
}

/// A synthetic mod layer (our own text, in a temporary folder outside the data) over the
/// stock root: its files win, with provenance; the rest still comes from stock.
#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_profile_mod_layer_over_stock() {
    let Some(stock) = root("OPENSH_DATA") else {
        eprintln!("skipped: OPENSH_DATA not set");
        return;
    };
    let layer = std::env::temp_dir().join(format!("opensh-real-layer-{}", std::process::id()));
    let _ = fs::remove_dir_all(&layer);
    let cfg = layer.join("DATA").join("CFG");
    fs::create_dir_all(&cfg).unwrap();
    fs::write(
        cfg.join("MAIN.CFG"),
        "[TIME COMPRESSION]\r\nEnemyDetected=16\r\n",
    )
    .unwrap();

    let base = Vfs::new([&stock]).unwrap();
    let t = Instant::now();
    let vfs = Vfs::new([&stock, &layer]).unwrap();
    println!(
        "stock + layer: {} files in {:.0} ms",
        vfs.len(),
        t.elapsed().as_secs_f64() * 1000.0
    );
    assert_eq!(vfs.len(), base.len() + 1);
    let p = vfs.provenance("data/Cfg/Main.cfg").unwrap();
    assert_eq!((p.layer, p.shadowed), (1, &[][..]));
    assert_eq!(vfs.provenance("data/Cfg/Basic.cfg").unwrap().layer, 0);
    assert_eq!(vfs.files_from_layer(1).len(), 1);

    // Still stock by its menu layout, but only likely (stock ships no Main.cfg); the
    // layer's value wins over the profile's stand-in.
    let prof = profile::detect(&vfs);
    assert_eq!(
        (prof.id, prof.confidence),
        (ProfileId::Stock, Confidence::Likely)
    );
    let settings = ProfileSettings::built_in(prof.id);
    let r = profile::time_compression_limit(&vfs, &settings, "EnemyDetected").unwrap();
    assert_eq!(r.value, 16);
    fs::remove_dir_all(layer).unwrap();
}
