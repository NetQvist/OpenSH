//! Torpedo-tube doors of every boat with a torpedo system in the stock, OAE and GWX data
//! (`#[ignore]`; group `real_doors`; `notes/formats/dat/unit-assembly.md`, "Torpedo-tube doors").
//!
//! - Every tube the `.sim` lists (`wpn_SubTorpedoSys.Tubes`) has its shutter and its cap
//!   found in the model with a keyframe track, both name rules agreeing with the `.sim`'s
//!   roles; no exceptions in the three sets (the GWX VIIF `.sim` names its nodes with the VIIA
//!   prefix: found by the name from `door` on).
//! - Every door opens in 5 s, closed at time 0; the mouths lie inside the hull's bounds,
//!   near its bow or stern end; both leaves move.
//!
//! Run: `cargo test -p opensh-assets --release --test it real_doors -- --ignored
//! --nocapture` with `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX` set.

use glam::{Mat4, Vec3};
use opensh_assets::{
    AssetCache, UnitOptions, door_part_of_name, load_unit, torpedo_system, tube_doors,
};
use opensh_testkit::par_sets;

/// Tubes with a door missing or without a track, as `set folder tube` (none found).
const EXCEPTIONS: [&str; 0] = [];

#[test]
#[ignore]
fn real_doors_every_tube_of_every_boat() {
    par_sets(|set, vfs| {
        let mut cache = AssetCache::new();
        let options = UnitOptions {
            geometry_only: true,
            ..UnitOptions::default()
        };
        let mut summary = Vec::new();
        let mut missing = Vec::new();
        for e in vfs.files_in("data/Submarine") {
            let parts: Vec<&str> = e.path.split('/').collect();
            let [_, _, folder, file] = parts[..] else {
                continue;
            };
            if e.extension() != "dat"
                || file.to_lowercase() != format!("{}.dat", folder.to_lowercase())
            {
                continue;
            }
            let system = torpedo_system(vfs, &mut cache, &e.path);
            if system.tubes.is_empty() {
                continue;
            }
            assert_eq!(system.auto_open, Some(true), "{set} {folder}");
            let model = load_unit(vfs, &mut cache, &e.path, &options).expect("model");
            let doors = tube_doors(vfs, &mut cache, &e.path, &model, &system);
            let opensh_core::bounds::Aabb { min: lo, max: hi } = model.bounds().expect("bounds");
            for t in 0..system.tubes.len() {
                let label = format!("{set} {folder} {t}");
                let door = doors.iter().find(|d| d.tube == t);
                let complete = door.is_some_and(|d| d.leaves.len() == 2);
                if !complete {
                    missing.push(label.clone());
                    continue;
                }
                let d = door.unwrap();
                assert_eq!(d.duration, 5.0, "{label}");
                for leaf in &d.leaves {
                    let name = &model.nodes[leaf.node].name;
                    assert_eq!(door_part_of_name(name), Some(leaf.part), "{label} {name}");
                    assert!(
                        leaf.transform(0.0).abs_diff_eq(Mat4::IDENTITY, 1e-4),
                        "{label} {name}: closed at 0"
                    );
                    let open = leaf.transform(f64::from(d.duration));
                    assert!(open.is_finite(), "{label}");
                    assert!(
                        !open.abs_diff_eq(Mat4::IDENTITY, 1e-3),
                        "{label} {name}: does not move"
                    );
                }
                let m = d.mouth;
                assert!(
                    m.cmpge(lo - Vec3::splat(0.5)).all() && m.cmple(hi + Vec3::splat(0.5)).all(),
                    "{label}: mouth {m} outside {lo}..{hi}"
                );
                let end = if d.stern { hi.z } else { lo.z };
                assert!(
                    (m.z - end).abs() < 0.25 * (hi.z - lo.z),
                    "{label}: mouth {m} far from its end {end}"
                );
            }
            let bow = doors.iter().filter(|d| !d.stern).count();
            summary.push(format!("{folder} {bow}+{}", doors.len() - bow));
            // The VIIC: how far the shutter's and the cap's middles move when open.
            if folder.eq_ignore_ascii_case("NSS_Uboat7c") {
                for d in doors.iter().filter(|d| d.tube == 0 || d.stern) {
                    for leaf in &d.leaves {
                        let centre = leaf_centre(&model, leaf.node);
                        let moved = leaf.transform(5.0).transform_point3(centre) - centre;
                        println!(
                            "{set} VIIC tube {} {:?}: middle {centre:.2} moves {moved:.2}",
                            d.tube, leaf.part
                        );
                    }
                }
            }
        }
        let expected: Vec<String> = EXCEPTIONS
            .iter()
            .filter(|x| x.starts_with(set))
            .map(|x| x.to_string())
            .collect();
        assert_eq!(missing, expected, "{set}: tubes without both doors");
        println!(
            "{set}: boats (bow+stern tubes with doors) {}",
            summary.join(", ")
        );
        assert!(summary.len() >= 8, "{set}: {} boats", summary.len());
    });
}

/// The middle of the geometry under `node` (model space).
fn leaf_centre(model: &opensh_assets::Model, node: usize) -> Vec3 {
    let (lo, hi) = model
        .parts
        .iter()
        .filter(|p| model.is_descendant(p.node, node))
        .flat_map(|p| {
            p.mesh
                .positions
                .iter()
                .map(|&v| p.transform.transform_point3(v))
        })
        .fold(
            (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)),
            |(lo, hi), v| (lo.min(v), hi.max(v)),
        );
    0.5 * (lo + hi)
}
