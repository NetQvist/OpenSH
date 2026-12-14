//! Real-data test for the ships' bow spray generators (`opensh_app::ship_spray`,
//! `notes/formats/val.md`, "Spray generators"): a stock destroyer's bow generators sit at its
//! stem with a 1 s `Life` and the boat's with 2 s (the renderer's default), and every surface
//! class of each set has a bow group ahead of its origin. Ignored by default; run with
//! `cargo test -p opensh-app --test it real_ship_spray:: -- --ignored --nocapture`.

use std::path::{Path, PathBuf};

use opensh_app::ship_spray;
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

#[test]
#[ignore]
fn real_ship_spray_destroyer_and_boat_bows() {
    let Some(root) = root("OPENSH_DATA") else {
        eprintln!("skipped: OPENSH_DATA not set");
        return;
    };
    let vfs = Vfs::new([root]).expect("data root readable");
    let gens = ship_spray::read(&vfs, "data/Sea/NDD_Fletcher/NDD_Fletcher.dat");
    assert_eq!(gens.len(), 3, "{gens:#?}");
    let bow = ship_spray::bow_spray(&gens).expect("a bow");
    // At the stem on the centre line and the waterline (the hull runs to 57.4 m).
    assert!((bow.position.z + 54.7).abs() < 0.05, "{bow:?}");
    assert!(
        bow.position.x.abs() < 0.05 && bow.position.y.abs() < 0.1,
        "{bow:?}"
    );
    // The pair thrown to port and starboard: 1 s, 1000 a second each.
    assert_eq!((bow.life, bow.rate), (1.0, 2000.0));
    // The stern's own generator is not the bow's.
    assert!(gens.iter().any(|g| g.position.z > 50.0));

    let boat = ship_spray::read(&vfs, "data/Submarine/NSS_Uboat7c/NSS_Uboat7c.dat");
    let bow = ship_spray::bow_spray(&boat).expect("the boat's bow");
    assert!((bow.position.z + 33.0).abs() < 0.05, "{bow:?}");
    // The thrown pair (500 each, 2 s); the foam laid at the stem left out.
    assert_eq!((bow.life, bow.rate), (2.0, 1000.0));
}

#[test]
#[ignore]
fn real_ship_spray_every_surface_class_has_a_bow() {
    for var in ["OPENSH_DATA", "OPENSH_DATA_OAE", "OPENSH_DATA_GWX"] {
        let Some(root) = root(var) else {
            eprintln!("skipped: {var} not set");
            continue;
        };
        let vfs = Vfs::new([root]).expect("data root readable");
        let (mut classes, mut bows) = (0, 0);
        for e in vfs.files_with_extension("val") {
            let lower = e.path.to_ascii_lowercase();
            if !lower.starts_with("data/sea/") {
                continue;
            }
            let dat = format!("{}.dat", &e.path[..e.path.len() - 4]);
            if !vfs.exists(&dat) {
                continue;
            }
            let gens = ship_spray::read(&vfs, &dat);
            if gens.is_empty() {
                continue;
            }
            classes += 1;
            let Some(bow) = ship_spray::bow_spray(&gens) else {
                continue;
            };
            bows += 1;
            assert!(
                bow.life > 0.0 && bow.life <= 4.0 && bow.rate > 0.0,
                "{var}: {bow:?}"
            );
        }
        println!("{var}: {bows} bows of {classes} classes with generators");
        assert!(
            classes > 40 && bows == classes,
            "{var}: {bows} of {classes}"
        );
    }
}
