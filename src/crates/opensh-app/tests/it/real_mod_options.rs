//! Real-data tests for the optional mods (`opensh_app::mod_options`,
//! `documentation/game/front-end.md`, "Mod options"): the GWX catalogue loads for the GWX
//! data, an exclusive group keeps one, and a chosen option's file overrides the data at
//! load. The mod folders are made by the test in the temporary folder (the data sets are
//! read-only and hold no optional-mod folders). Ignored by default; run with
//! `cargo test -p opensh-app --release --test it -- --ignored --nocapture real_mod_options`.

use std::path::{Path, PathBuf};

use opensh_app::mod_options::Catalogue;
use opensh_app::profile::{self, ProfileId, ProfileSettings};
use opensh_vfs::Vfs;

/// The GWX root (relative roots against `src/`).
fn gwx_root() -> Option<PathBuf> {
    let mut root = PathBuf::from(std::env::var_os("OPENSH_DATA_GWX")?);
    if root.is_relative() {
        root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(root);
    }
    Some(root)
}

/// A fresh folder of optional mods in the temporary folder, one mod folder per
/// `(folder, virtual path, bytes)`.
fn mods_folder(tag: &str, mods: &[(&str, &str, &[u8])]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("opensh-mod-options-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for (folder, path, bytes) in mods {
        let file = dir.join(folder).join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, bytes).unwrap();
    }
    dir
}

/// The GWX data with its detected profile's settings (`None`: not set).
fn gwx() -> Option<(Vfs, ProfileSettings)> {
    let Some(root) = gwx_root() else {
        eprintln!("skipped: OPENSH_DATA_GWX not set");
        return None;
    };
    let vfs = Vfs::new([root]).expect("GWX root readable");
    let p = profile::detect(&vfs);
    assert_eq!(p.id, ProfileId::Gwx);
    Some((vfs, ProfileSettings::built_in(p.id)))
}

#[test]
#[ignore]
fn real_mod_options_list_loads_for_gwx() {
    let Some((vfs, settings)) = gwx() else { return };
    let c = Catalogue::load(&settings, vfs.roots(), None);
    println!(
        "GWX: {} options, folders searched {:?}",
        c.options.len(),
        c.searched
    );
    assert_eq!(c.options.len(), 15, "the KC manual's optional mods");
    assert!(c.options.iter().all(|o| !o.description.is_empty()));
    assert!(c.get("Alternative Flotillas").is_some());
    let badges: Vec<&str> = c
        .options
        .iter()
        .filter(|o| o.group.as_deref() == Some("crew badges"))
        .map(|o| o.name.as_str())
        .collect();
    assert_eq!(badges, ["No Medals on Crew", "No Medals or Ranks on Crew"]);
    // The data set has no optional-mod folders: listed, not installed, nothing applied.
    assert!(c.options.iter().all(|o| o.folder.is_none()));
    let mut layered = Vfs::new(vfs.roots().to_vec()).unwrap();
    let applied = c
        .apply(&mut layered, &["No Harbour Lights".to_string()])
        .unwrap();
    assert!(applied.is_empty() && layered.layer_count() == 1);
}

#[test]
#[ignore]
fn real_mod_options_exclusive_group_allows_one() {
    let Some((vfs, settings)) = gwx() else { return };
    let dir = mods_folder(
        "group",
        &[
            ("No Medals on Crew", "data/a.txt", b"a"),
            ("GWX - No Medals or Ranks on Crew", "data/b.txt", b"b"),
        ],
    );
    let c = Catalogue::load(&settings, vfs.roots(), Some(dir.as_path()));
    let both = [
        "No Medals or Ranks on Crew".to_string(),
        "No Medals on Crew".to_string(),
    ];
    let picked: Vec<&str> = c.resolve(&both).iter().map(|o| o.name.as_str()).collect();
    assert_eq!(picked, ["No Medals or Ranks on Crew"]);
    let mut layered = Vfs::new(vfs.roots().to_vec()).unwrap();
    assert_eq!(c.apply(&mut layered, &both).unwrap().len(), 1);
    assert!(layered.exists("data/b.txt") && !layered.exists("data/a.txt"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
#[ignore]
fn real_mod_options_chosen_file_overrides_the_data() {
    let Some((vfs, settings)) = gwx() else { return };
    let path = "data/Cfg/Main.cfg";
    let base = vfs.read(path).expect("GWX has the file");
    let ours: &[u8] = b"; OpenSH test override\n";
    let dir = mods_folder("override", &[("No Harbour Lights", path, ours)]);
    let c = Catalogue::load(&settings, vfs.roots(), Some(dir.as_path()));
    let mut layered = Vfs::new(vfs.roots().to_vec()).unwrap();
    let applied = c
        .apply(&mut layered, &["no harbour lights".to_string()])
        .unwrap();
    assert_eq!(applied, ["No Harbour Lights"]);
    assert_eq!(layered.read(path).unwrap(), ours);
    assert_ne!(base, ours);
    assert_eq!(layered.overrides_of_layer(1).len(), 1);
    let _ = std::fs::remove_dir_all(dir);
}
