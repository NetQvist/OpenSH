//! Deck cargo in the data (`#[ignore]`; group `real_cargo`;
//! `notes/content/units/deck-cargo.md`): which ship models have deck-cargo nodes
//! (`real_cargo_survey`: none in stock; the C3 freighter's bow and stern and a large
//! freighter's stern in both packs), how many cargo-table entries name a model of the set's
//! library, and the cargo mounted on the nodes (`real_cargo_mounts`).
//!
//! Run: `cargo test -p opensh-assets --release --test it real_cargo -- --ignored
//! --nocapture` with `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX` set.

use opensh_assets::cargo::{CargoDef, cargo_node_count, is_cargo_node};
use opensh_assets::unit::library_index;
use opensh_assets::{AssetCache, UnitOptions, load_unit};
use opensh_testkit::{par_map, par_sets};
use opensh_vfs::Vfs;

/// The C3 freighter of the packs (bow and stern cargo nodes).
const C3: &str = "data/Sea/NKC3/NKC3.dat";

/// Every ship model (`data/Sea/<unit>/<unit>.dat`) with its deck-cargo node count, those
/// with nodes only. The file bytes are searched first: only hits are parsed.
fn cargo_models(vfs: &Vfs) -> Vec<(String, usize)> {
    let models: Vec<String> = vfs
        .files_in("data/Sea")
        .into_iter()
        .filter(|e| {
            let parts: Vec<&str> = e.path.split('/').collect();
            e.extension() == "dat"
                && parts.len() == 4
                && parts[3].to_lowercase() == format!("{}.dat", parts[2].to_lowercase())
        })
        .map(|e| e.path.clone())
        .collect();
    let mut found: Vec<(String, usize)> = par_map(&models, |path| {
        let bytes = vfs.read(path).ok()?;
        if !opensh_formats::search::contains_ignore_case(&bytes, b"cargo_parent") {
            return None;
        }
        let scene = opensh_assets::shared::unit_scene(vfs, path).ok()?;
        Some((path.clone(), cargo_node_count(&scene)))
    })
    .into_iter()
    .flatten()
    .collect();
    found.sort();
    found
}

#[test]
#[ignore = "real data (OPENSH_DATA, OPENSH_DATA_OAE, OPENSH_DATA_GWX)"]
fn real_cargo_survey() {
    par_sets(|label, vfs| {
        let def = CargoDef::load(vfs);
        let index = library_index(vfs, &mut AssetCache::new());
        let links: Vec<&str> = def
            .entries
            .iter()
            .flatten()
            .filter_map(|e| e.link.as_deref())
            .collect();
        let missing: Vec<&&str> = links.iter().filter(|l| index.find(l).is_none()).collect();
        let models = cargo_models(vfs);
        println!(
            "{label}: CargoDef {} entries, {} with a model, {} not in the library {missing:?}; models with cargo nodes {models:?}",
            def.entries.len(),
            links.len(),
            missing.len()
        );
        let expect: Vec<(String, usize)> = match label {
            "stock" => Vec::new(),
            _ => vec![
                (C3.to_string(), 2),
                ("data/Sea/NLLS_/NLLS_.dat".to_string(), 1),
            ],
        };
        assert_eq!(models, expect, "{label}");
        let entries = match label {
            "stock" => 9,
            "oae" => 33,
            _ => 23,
        };
        assert_eq!(def.entries.len(), entries, "{label}");
    });
}

#[test]
#[ignore = "real data (OPENSH_DATA, OPENSH_DATA_OAE, OPENSH_DATA_GWX)"]
fn real_cargo_mounts() {
    par_sets(|label, vfs| {
        if label == "stock" {
            return;
        }
        let mut cache = AssetCache::new();
        let options = |cargo: Option<&str>| UnitOptions {
            date: Some(19_420_101),
            geometry_only: true,
            deck_cargo: cargo.map(str::to_string),
            ..UnitOptions::default()
        };
        let bare = load_unit(vfs, &mut cache, C3, &options(None)).expect("C3 loads");
        // GWX's library has every cargo model; OAE's lacks most (the jeep is in).
        let mut mounted = 0;
        for cargo in ["Truc1", "Container", "Jeep"] {
            if library_index(vfs, &mut cache).find(cargo).is_none() {
                println!("{label}: {cargo} not in the library");
                continue;
            }
            mounted += 1;
            let laden = load_unit(vfs, &mut cache, C3, &options(Some(cargo))).expect("C3 loads");
            let roots: Vec<usize> = laden
                .nodes
                .iter()
                .enumerate()
                .filter(|(_, n)| n.name.eq_ignore_ascii_case(cargo))
                .map(|(i, _)| i)
                .collect();
            let fmt = |b: Option<opensh_core::bounds::Aabb>| {
                b.map_or("-".to_string(), |b| format!("{:.1}..{:.1}", b.min, b.max))
            };
            let places: Vec<String> = roots
                .iter()
                .map(|&r| fmt(laden.subtree_bounds(r)))
                .collect();
            println!(
                "{label}: {cargo}: {} parts bare, {} laden, cargo at {places:?}, hull {}",
                bare.parts.len(),
                laden.parts.len(),
                fmt(bare.bounds())
            );
            assert_eq!(roots.len(), 2, "{label} {cargo}: one per cargo node");
            for &r in &roots {
                let parent = laden.nodes[r].parent.expect("hangs on a node");
                assert!(is_cargo_node(&laden.nodes[parent].name), "{label} {cargo}");
                // On deck (the waterline is at 0, the packs' freighters' decks 6 to 10 m
                // up), within the hull's length.
                let opensh_core::bounds::Aabb { min: lo, max: hi } =
                    laden.subtree_bounds(r).expect("cargo geometry");
                assert!(lo.y > 4.0 && hi.y < 25.0, "{label} {cargo}: {lo} .. {hi}");
                assert!(lo.z > -73.0 && hi.z < 78.0, "{label} {cargo}: {lo} .. {hi}");
            }
            assert!(laden.parts.len() > bare.parts.len(), "{label} {cargo}");
            // One forward, one aft (the bow's node hangs in the fore half).
            let z = |r: usize| laden.subtree_bounds(r).map(|b| 0.5 * (b.min.z + b.max.z));
            assert!(
                z(roots[0]).unwrap() * z(roots[1]).unwrap() < 0.0,
                "{label} {cargo}"
            );
        }
        assert!(mounted >= if label == "gwx" { 3 } else { 1 }, "{label}");
    });
}
