//! Real-data tests for unit assembly (`instructions/testing.md`, group `real_units`;
//! `notes/formats/dat.md`, "Assembling a unit"): superstructure under hidden hull halves,
//! paint-scheme textures, equipment materials taken from the host, funnels from the `.sim`.
//! Run: `cargo test -p opensh-assets --release --test real_units -- --ignored --nocapture`
//! with `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX` set (relative to `src/`).

use std::path::{Path, PathBuf};
use std::time::Instant;

use opensh_assets::{AssetCache, UnitOptions, load_unit};
use opensh_formats::scene::Scene;
use opensh_vfs::Vfs;

/// The data sets whose variable is set (relative roots resolve against `src/`).
fn data_sets() -> Vec<(&'static str, Vfs)> {
    let mut out = Vec::new();
    for (name, var) in [
        ("stock", "OPENSH_DATA"),
        ("OAE", "OPENSH_DATA_OAE"),
        ("GWX", "OPENSH_DATA_GWX"),
    ] {
        let Some(root) = std::env::var_os(var) else {
            eprintln!("{name}: skipped, set {var}");
            continue;
        };
        let mut root = PathBuf::from(root);
        if root.is_relative() {
            root = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../..")
                .join(root);
        }
        out.push((name, Vfs::new([root]).expect("data root readable")));
    }
    out
}

/// Unit models: `data/{Sea,Submarine}/<Unit>/<Unit>.dat`.
fn unit_paths(vfs: &Vfs) -> Vec<String> {
    let mut out = Vec::new();
    for dir in ["data/Sea", "data/Submarine"] {
        for e in vfs.files_in(dir) {
            let parts: Vec<&str> = e.path.split('/').collect();
            if let [_, _, folder, file] = parts[..]
                && e.extension() == "dat"
                && file.to_lowercase() == format!("{}.dat", folder.to_lowercase())
            {
                out.push(e.path.clone());
            }
        }
    }
    out
}

/// `obj_Funnel` controllers in the unit's `.sim`.
fn funnel_controllers(vfs: &Vfs, dat: &str) -> usize {
    let sim = format!("{}.sim", dat.trim_end_matches(".dat"));
    let Ok(Ok(scene)) = vfs.read(&sim).map(|d| Scene::parse(&d)) else {
        return 0;
    };
    scene
        .controllers
        .iter()
        .filter(|c| c.class.eq_ignore_ascii_case("obj_Funnel"))
        .count()
}

#[test]
#[ignore]
fn real_units_ships_assemble_fully() {
    for (set, vfs) in data_sets() {
        let t = Instant::now();
        let mut cache = AssetCache::new();
        let (mut units, mut failures, mut parts) = (0, Vec::new(), 0usize);
        let (mut controllers, mut funnels, mut smoke) = (0, 0, 0);
        let (mut materials, mut untextured) = (0, 0);
        for path in unit_paths(&vfs) {
            let model = match load_unit(&vfs, &mut cache, &path, &UnitOptions::default()) {
                Ok(m) => m,
                Err(e) => {
                    failures.push(format!("{path}: {e}"));
                    continue;
                }
            };
            units += 1;
            parts += model.parts.len();
            controllers += funnel_controllers(&vfs, &path);
            funnels += model.funnels().len();
            smoke += model.funnels().iter().filter(|f| f.smoke.is_some()).count();
            for f in model.funnels() {
                assert!(f.outlet.is_finite(), "{path}: {f:?}");
            }
            let used: std::collections::BTreeSet<usize> = model
                .parts
                .iter()
                .flat_map(|p| p.mesh.submeshes.iter().map(|s| s.material))
                .collect();
            materials += used.len();
            untextured += used
                .iter()
                .filter(|&&m| model.materials[m].base_texture.is_none())
                .count();
        }
        println!(
            "{set}: {units} units, {parts} parts; funnels {funnels} of {controllers} obj_Funnel \
             controllers, {smoke} with a smoke effect; {untextured} of {materials} used materials \
             untextured; {} failed; {:?}",
            failures.len(),
            t.elapsed()
        );
        for f in failures.iter().take(10) {
            println!("  {f}");
        }
        assert!(failures.is_empty(), "{set}: units fail to load");
        assert!(funnels * 10 >= controllers * 9, "{set}: funnels resolve");
    }
}

#[test]
#[ignore]
fn real_units_merchant_superstructure_and_paint() {
    let Some((_, vfs)) = data_sets().into_iter().find(|(s, _)| *s == "stock") else {
        return;
    };
    let mut cache = AssetCache::new();
    // A cargo ship whose superstructure hangs under hidden fore/aft hull halves.
    let nkc3 = load_unit(
        &vfs,
        &mut cache,
        "data/Sea/NKC3/NKC3.dat",
        &UnitOptions::default(),
    )
    .unwrap();
    let names: Vec<String> = nkc3.parts.iter().map(|p| p.name.to_lowercase()).collect();
    assert!(names.iter().any(|n| n.ends_with("_cosh")), "funnel drawn");
    assert!(names.iter().any(|n| n.contains("catarg")), "derricks drawn");
    assert!(
        !names
            .iter()
            .any(|n| n.starts_with("shd_") || n.starts_with("reflect_"))
    );
    assert_eq!(nkc3.funnels().len(), 1);
    let f = &nkc3.funnels()[0];
    assert_eq!(f.smoke.as_deref(), Some("#funnel_smoke"));
    // The outlet is on top of the funnel, well above the deck.
    let (lo, hi) = nkc3.bounds().unwrap();
    assert!(
        f.outlet.y > lo.y + 0.6 * (hi.y - lo.y),
        "{f:?} in {lo}..{hi}"
    );

    // The slice merchant: paint-scheme materials (no texture of their own) and texture-less
    // equipment materials both end up textured.
    let mut untextured = Vec::new();
    for variant in [1, 2, 3] {
        let options = UnitOptions {
            texture_variant: Some(variant),
            ..UnitOptions::default()
        };
        let kls = load_unit(&vfs, &mut cache, "data/Sea/NKLS_/NKLS_.dat", &options).unwrap();
        for p in &kls.parts {
            for s in &p.mesh.submeshes {
                let m = &kls.materials[s.material];
                if m.base_texture.is_none() {
                    untextured.push(format!("{variant}: {} ({})", p.name, m.name));
                }
            }
        }
    }
    assert!(untextured.is_empty(), "{untextured:?}");
    assert!(cache.textures.missing().is_empty());
}
