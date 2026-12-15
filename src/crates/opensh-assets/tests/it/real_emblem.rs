//! Tower emblems (`#[ignore]`; `notes/formats/dat/unit-assembly.md`, "Emblem slots"): the
//! playable boats of every set, assembled with an emblem, draw the emblem picture on their
//! tower's emblem slot (`cfg#E01`; stock's Type XXI, its tower part of the hull model, has
//! none), and without one leave those faces out (the packs' pictured `cfg#E02` stay).
//!
//! Run: `cargo test -p opensh-assets --release --test it real_emblem -- --ignored
//! --nocapture` with `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX` set.

use opensh_assets::model::is_emblem_slot;
use opensh_assets::{AssetCache, Model, UnitOptions, load_unit};
use opensh_formats::ini::{Comments, Ini};
use opensh_testkit::par_sets;
use opensh_vfs::Vfs;

/// The playable boats' unit models (`HumanPlayable=YES`).
fn playable_boats(vfs: &Vfs) -> Vec<String> {
    vfs.files_in("data/Submarine")
        .into_iter()
        .filter(|e| {
            let parts: Vec<&str> = e.path.split('/').collect();
            e.extension() == "dat"
                && parts.len() == 4
                && parts[3].to_lowercase() == format!("{}.dat", parts[2].to_lowercase())
        })
        .map(|e| e.path.clone())
        .filter(|p| {
            let cfg = format!("{}.cfg", p.rsplit_once('.').map_or(p.as_str(), |(s, _)| s));
            vfs.read(&cfg).is_ok_and(|b| {
                Ini::parse(&b, Comments::Inline).sections.iter().any(|s| {
                    s.get("HumanPlayable")
                        .is_some_and(|v| v.trim().eq_ignore_ascii_case("YES"))
                })
            })
        })
        .collect()
}

/// Triangles drawn with an emblem-slot material whose picture is `picture` (file name;
/// `None`: without a picture).
fn emblem_faces(model: &Model, picture: Option<&str>) -> usize {
    let mut faces = 0;
    for p in &model.parts {
        for s in &p.mesh.submeshes {
            let m = &model.materials[s.material];
            let shows = m.base_texture.as_ref().map(|t| t.name.to_lowercase());
            if is_emblem_slot(&m.name) && shows.as_deref() == picture {
                faces += s.index_count as usize / 3;
            }
        }
    }
    faces
}

#[test]
#[ignore]
fn real_emblem_on_every_playable_tower() {
    par_sets(|set, vfs| {
        let emblem = vfs
            .files_in("data/Emblems/SubEmblems")
            .into_iter()
            .find(|e| e.extension() == "tga")
            .map(|e| e.path.clone())
            .expect("an emblem picture");
        let file = emblem.rsplit('/').next().unwrap().to_lowercase();
        let mut cache = AssetCache::new();
        let boats = playable_boats(vfs);
        assert!(!boats.is_empty(), "{set}: no playable boats");
        let mut bare = Vec::new();
        for path in &boats {
            let with = UnitOptions {
                date: Some(19_420_601),
                emblem: Some(emblem.clone()),
                ..UnitOptions::default()
            };
            let model = load_unit(vfs, &mut cache, path, &with).expect("boat loads");
            let faces = emblem_faces(&model, Some(&file));
            println!("{set}: {path}: {faces} emblem triangles");
            assert_eq!(
                emblem_faces(&model, None),
                0,
                "{set}: {path}: slot drawn bare"
            );
            if faces < 4 {
                bare.push(path.clone());
            }
            let without = UnitOptions {
                emblem: None,
                ..with
            };
            let model = load_unit(vfs, &mut cache, path, &without).expect("boat loads");
            assert_eq!(emblem_faces(&model, Some(&file)), 0, "{set}: {path}");
            assert_eq!(
                emblem_faces(&model, None),
                0,
                "{set}: {path}: slot drawn bare"
            );
        }
        // Only a tower modelled into the hull lacks the slot (stock's Type XXI).
        assert!(bare.len() <= 1, "{set}: no emblem slot on {bare:?}");
    });
}
