//! Real-data tests for asset building (`instructions/testing.md`, group `real_assets`).
//! Run: `cargo test -p opensh-assets --release -- --ignored --nocapture real_assets`.

use std::path::{Path, PathBuf};
use std::time::Instant;

use opensh_assets::{AssetCache, UnitOptions, load_unit};
use opensh_vfs::Vfs;

/// The stock data set (relative roots resolve against `src/`), or `None` with a message.
fn stock() -> Option<Vfs> {
    let Some(root) = std::env::var_os("OPENSH_DATA") else {
        eprintln!("skipped: set OPENSH_DATA");
        return None;
    };
    let mut root = PathBuf::from(root);
    if root.is_relative() {
        root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(root);
    }
    Some(Vfs::new([root]).expect("data root readable"))
}

#[test]
#[ignore]
fn real_assets_type_viic_unit() {
    let Some(vfs) = stock() else { return };
    let mut cache = AssetCache::new();
    let t = Instant::now();
    let options = UnitOptions {
        date: Some(19410601),
        ..UnitOptions::default()
    };
    let model = load_unit(
        &vfs,
        &mut cache,
        "data/Submarine/NSS_Uboat7c/NSS_Uboat7c.dat",
        &options,
    )
    .unwrap();
    let (lo, hi) = model.bounds().unwrap();
    println!(
        "VIIC: {} parts, {} triangles, {} materials, {} textures, missing {:?}, bounds {lo} .. {hi}, {:?}",
        model.parts.len(),
        model.triangle_count(),
        model.materials.len(),
        cache.textures.decoded_count(),
        cache.textures.missing(),
        t.elapsed()
    );
    // notes/formats/dat/README.md: hull 6.74 units long (67 m), bow at original +Z = engine −Z.
    let length = hi.z - lo.z;
    assert!((60.0..80.0).contains(&length), "length {length} m");
    assert!(lo.z < -30.0 && hi.z > 25.0, "bow/stern extents {lo} {hi}");
    // Tower and deck gun are mounted from the .eqp: more parts than the bare hull file.
    let names: Vec<String> = model.parts.iter().map(|p| p.name.to_lowercase()).collect();
    println!("parts: {names:?}");
    assert!(names.iter().any(|n| n.contains("88mm")), "deck gun mounted");
    assert!(
        names.iter().any(|n| n.starts_with("turm7c")),
        "tower mounted"
    );
    assert!(
        !names
            .iter()
            .any(|n| n.starts_with("shd_") || n.contains("snk"))
    );
    assert!(cache.textures.missing().is_empty());
}

#[test]
#[ignore]
fn real_assets_all_stock_units() {
    let Some(vfs) = stock() else { return };
    let mut cache = AssetCache::new();
    let t = Instant::now();
    let (mut ok, mut empty, mut triangles) = (0, 0, 0);
    let mut failures = Vec::new();
    for dir in ["data/Sea", "data/Submarine"] {
        for e in vfs.files_in(dir) {
            if e.extension() != "dat" {
                continue;
            }
            // Unit models are named like their folder: data/<Type>/<Unit>/<Unit>.dat.
            let parts: Vec<&str> = e.path.split('/').collect();
            let [_, _, folder, file] = parts[..] else {
                continue;
            };
            if !file.to_lowercase().starts_with(&folder.to_lowercase()) {
                continue;
            }
            match load_unit(&vfs, &mut cache, &e.path, &UnitOptions::default()) {
                Ok(m) if m.parts.is_empty() => empty += 1,
                Ok(m) => {
                    ok += 1;
                    triangles += m.triangle_count();
                }
                Err(err) => failures.push(format!("{}: {err}", e.path)),
            }
        }
    }
    println!(
        "units: {ok} built ({triangles} triangles), {empty} without parts, {} failed, \
         {} textures decoded, {} missing, {:?}",
        failures.len(),
        cache.textures.decoded_count(),
        cache.textures.missing().len(),
        t.elapsed()
    );
    for f in &failures {
        println!("  {f}");
    }
    println!("missing textures: {:?}", cache.textures.missing());
    assert!(failures.is_empty());
}
