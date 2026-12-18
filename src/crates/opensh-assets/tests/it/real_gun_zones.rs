//! The collision spheres of `.zon` files (`#[ignore]`; group `real_gun_zones`;
//! `notes/formats/zon.md`, "Gun collision spheres"): the parser finds spheres in the
//! unit files that have them, and no library gun file of any set carries one, so a destroyed
//! gun is never a loose piece (`twoteam/behaviour_spec_two_team.md` 7.4).
//!
//! Run: `cargo test -p opensh-assets --release --test it real_gun_zones -- --ignored
//! --nocapture` with `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX` set.

use opensh_assets::unit::gun_zones::collision_spheres;
use opensh_testkit::data_sets;

#[test]
#[ignore = "real data (OPENSH_DATA, OPENSH_DATA_OAE, OPENSH_DATA_GWX)"]
fn real_gun_zones_guns_have_none_and_other_files_parse() {
    for (set, vfs) in data_sets() {
        let (mut gun_files, mut with_spheres, mut spheres) = (0, 0, 0);
        for e in vfs.files_in("data/Library") {
            if e.extension() != "dat" || !e.path.to_lowercase().contains("gun") {
                continue;
            }
            gun_files += 1;
            let found = collision_spheres(&vfs, &e.path);
            assert!(
                found.is_empty(),
                "{set} {}: {} spheres",
                e.path,
                found.len()
            );
        }
        // A unit file with collision spheres parses to sane ones.
        for folder in [
            "data/Sea",
            "data/Air",
            "data/Submarine",
            "data/Objects",
            "data/Land",
        ] {
            for e in vfs.files_in(folder) {
                if e.extension() != "dat" {
                    continue;
                }
                let found = collision_spheres(&vfs, &e.path);
                if found.is_empty() {
                    continue;
                }
                with_spheres += 1;
                spheres += found.len();
                for s in &found {
                    assert!(
                        s.radius.is_finite() && s.radius.abs() < 200.0,
                        "{} {s:?}",
                        e.path
                    );
                    assert!(s.centre.is_finite() && s.centre.abs().max_element() < 1000.0);
                }
            }
        }
        println!(
            "{set}: {gun_files} gun files, none with spheres; {with_spheres} unit files with {spheres} collision spheres"
        );
        assert!(
            with_spheres > 0,
            "{set}: no collision sphere found anywhere"
        );
    }
}
