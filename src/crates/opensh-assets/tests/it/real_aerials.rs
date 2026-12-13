//! Turning radar aerials (`#[ignore]`; group `real_aerials`; `notes/formats/dat/unit-assembly.md`,
//! "Radar aerials"): the packs' revolving tower sets turn their aerial node on the radar
//! beam (stock's sets do not revolve), and the packs' ships with a radar keyframe loop turn
//! it (stock's ships have none).
//!
//! Run: `cargo test -p opensh-assets --profile realtest --test it real_aerials -- --ignored
//! --nocapture` with `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX` set.

use opensh_assets::aerials::{AerialDrive, SENSORS_LIBRARY, radar_aerials};
use opensh_assets::{AssetCache, UnitOptions, load_unit};
use opensh_testkit::par_sets;

/// A pack ship whose radar turns on a keyframe loop (in OAE and GWX).
const LOOP_SHIP: &str = "data/Sea/NCA_Tuscaloosa/NCA_Tuscaloosa.dat";

#[test]
#[ignore = "needs OPENSH_DATA (and optionally OPENSH_DATA_OAE/_GWX)"]
fn real_aerials_turn_in_the_packs_only() {
    par_sets(|set, vfs| {
        let mut cache = AssetCache::new();
        let options = UnitOptions {
            geometry_only: true,
            ..UnitOptions::default()
        };
        let sets = load_unit(vfs, &mut cache, SENSORS_LIBRARY, &options).expect("sensor library");
        let beams = radar_aerials(vfs, &mut cache, SENSORS_LIBRARY, &sets);
        let names: Vec<&str> = beams
            .iter()
            .filter(|a| a.drive == AerialDrive::Beam)
            .map(|a| sets.nodes[a.node].name.as_str())
            .collect();
        println!("{set}: tower aerials on the beam: {names:?}");
        let loops = if vfs.exists(LOOP_SHIP) {
            let ship = load_unit(vfs, &mut cache, LOOP_SHIP, &options).expect("ship");
            radar_aerials(vfs, &mut cache, LOOP_SHIP, &ship)
                .iter()
                .filter(|a| matches!(a.drive, AerialDrive::Loop { .. }))
                .count()
        } else {
            0
        };
        println!("{set}: ship radar loops: {loops}");
        if set == "stock" {
            assert!(names.is_empty(), "stock: {names:?}");
            assert_eq!(loops, 0);
        } else {
            assert!(names.len() >= 3, "{set}: {names:?}");
            assert!(loops >= 1, "{set}: no ship radar loop");
        }
    });
}
