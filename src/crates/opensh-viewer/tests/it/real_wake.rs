//! Real-data survey of the wake strips (`documentation/rendering/effects.md`, "Wakes";
//! `notes/formats/val.md`, `ShipWake`): every unit `.val` with a `ShipWake` controller, its
//! strip time against the renderer's fit, and the foam frame the viewer passes to the
//! renderer. `#[ignore]`; reads `OPENSH_DATA` (and `_OAE`, `_GWX`).

use std::path::{Path, PathBuf};
use std::time::Instant;

use opensh_formats::controllers;
use opensh_formats::scene::Scene;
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
fn real_wake_strips() {
    for (label, vfs) in data_sets() {
        let start = Instant::now();
        let (mut files, mut strips, mut foam_named) = (0, 0, 0);
        let mut times = Vec::new();
        for e in vfs.files_with_extension("val") {
            files += 1;
            let Ok(bytes) = vfs.read(&e.path) else {
                continue;
            };
            let Ok(scene) = Scene::parse(&bytes) else {
                continue;
            };
            for c in scene.controllers.iter().filter(|c| c.class == "ShipWake") {
                let Some(tree) = controllers::decode(c).ok().and_then(|b| b.tree().cloned()) else {
                    continue;
                };
                strips += 1;
                if let Some(t) = tree.get("TotalWakeTime").and_then(|v| v.as_f32()) {
                    times.push(t);
                }
                if tree
                    .get("LayerAnimation")
                    .and_then(|v| v.as_strings())
                    .is_some_and(|mut s| s.next().is_some())
                {
                    foam_named += 1;
                }
            }
        }
        times.sort_by(f32::total_cmp);
        let median = times.get(times.len() / 2).copied().unwrap_or(0.0);
        let foam = vfs
            .read("data/Misc/foam01.tga")
            .ok()
            .and_then(|b| opensh_formats::tga::decode(&b).ok());
        println!(
            "{label}: {files} .val, {strips} wake strips ({foam_named} name foam frames), \
             strip time {:.0}..{:.0} s (median {median:.0}), foam01 {:?}, {:.0?}",
            times.first().copied().unwrap_or(0.0),
            times.last().copied().unwrap_or(0.0),
            foam.as_ref().map(|f| (f.width, f.height)),
            start.elapsed()
        );
        assert!(strips > 0, "{label}: no wake strips");
        assert!(foam.is_some(), "{label}: the foam frame decodes");
    }
}
