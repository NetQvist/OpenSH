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

/// The shared library index (`opensh_assets::unit::library_index`, the one pass over the
/// library its users share) answers as a scan of every library `.dat` did: every named
/// node by name (ASCII case ignored; files and nodes in order, roots marked) and the first
/// file of every node id.
#[test]
#[ignore = "needs OPENSH_DATA (and optionally OPENSH_DATA_OAE/_GWX)"]
fn real_assets_library_index_matches_a_scan() {
    use opensh_formats::container::ObjectId;
    use opensh_formats::scene::Scene;
    use std::collections::HashMap;
    opensh_testkit::par_sets(|set, vfs| {
        let index = opensh_assets::unit::library_index(vfs, &mut AssetCache::new());
        let mut by_name: HashMap<String, Vec<(String, ObjectId, bool)>> = HashMap::new();
        let mut first: HashMap<ObjectId, String> = HashMap::new();
        for e in vfs.files_in("data/Library") {
            if e.extension() != "dat" {
                continue;
            }
            let Ok(scene) = vfs.read(&e.path).map(|b| Scene::parse(&b)) else {
                continue;
            };
            let Ok(scene) = scene else { continue };
            for n in &scene.nodes {
                first.entry(n.id).or_insert_with(|| e.path.clone());
                if let Some(name) = scene.name(n.id) {
                    let root = n.parent.is_none() || scene.node(n.parent).is_none();
                    by_name.entry(name.to_ascii_lowercase()).or_default().push((
                        e.path.clone(),
                        n.id,
                        root,
                    ));
                }
            }
        }
        for (name, scanned) in &by_name {
            let indexed: Vec<(String, ObjectId, bool)> = index
                .nodes_named(&name.to_ascii_uppercase())
                .map(|(f, id, root)| (f.to_string(), id, root))
                .collect();
            assert_eq!(&indexed, scanned, "{set}: nodes named {name}");
        }
        for (id, file) in &first {
            assert_eq!(
                index.file_of(*id),
                Some(file.as_str()),
                "{set}: node {id:?}"
            );
        }
        println!(
            "{set}: {} names, {} node ids as scanned",
            by_name.len(),
            first.len()
        );
    });
}
