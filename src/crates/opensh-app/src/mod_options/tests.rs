use super::*;

/// The OAE tower option holds only when its folder is a layer over the data.
#[test]
fn an_option_holds_only_when_laid_over_the_data() {
    let s = ProfileSettings::built_in(crate::profile::ProfileId::Oae);
    let base = std::env::temp_dir().join(format!("opensh-modopt-{}", std::process::id()));
    let data = base.join("oae");
    let tower = base.join("MODS").join("ANVART_STIEBLER_TURMSR01R02");
    let other = base.join("MODS").join("No U-mark");
    for d in [&data, &tower, &other] {
        std::fs::create_dir_all(d).unwrap();
    }
    let mut vfs = Vfs::new([&data]).unwrap();
    assert!(!applied(&s, &vfs, "Stiebler Turms"), "nothing chosen");
    vfs.add_root(other).unwrap();
    assert!(!applied(&s, &vfs, "Stiebler Turms"), "another option");
    assert!(applied(&s, &vfs, "No U-mark"));
    vfs.add_root(tower).unwrap();
    assert!(applied(&s, &vfs, "stiebler turms"));
    // The data root never counts as an option, whatever its name.
    let only = Vfs::new([base.join("MODS").join("ANVART_STIEBLER_TURMSR01R02")]).unwrap();
    assert!(!applied(&s, &only, "Stiebler Turms"));
    assert!(!applied(&s, &vfs, "Unknown Option"));
    let _ = std::fs::remove_dir_all(base);
}

fn entries() -> Vec<(String, String)> {
    [
        ("Alpha Fix", "- | first"),
        ("No Medals", "badges | none"),
        ("No Medals or Ranks", "badges | none at all"),
    ]
    .iter()
    .map(|(a, b)| (a.to_string(), b.to_string()))
    .collect()
}

#[test]
fn folders_match_entries_and_groups_keep_one() {
    let folders = vec![
        PathBuf::from("m/GWX - No Medals or Ranks"),
        PathBuf::from("m/no_medals"),
        PathBuf::from("m/Zeta Extra"),
    ];
    let c = Catalogue::build(&entries(), folders, vec![]);
    assert_eq!(c.options.len(), 4);
    assert!(c.get("Alpha Fix").unwrap().folder.is_none());
    assert_eq!(
        c.get("no medals").unwrap().folder,
        Some(PathBuf::from("m/no_medals"))
    );
    assert_eq!(
        c.get("No Medals or Ranks").unwrap().folder,
        Some(PathBuf::from("m/GWX - No Medals or Ranks"))
    );
    assert_eq!(c.get("Zeta Extra").unwrap().description, "");
    assert_eq!(c.get("No Medals").unwrap().group.as_deref(), Some("badges"));
    // One per group (the first named), not-installed and unknown names skipped, layer
    // order from the catalogue.
    let chosen: Vec<String> = [
        "Zeta Extra",
        "No Medals or Ranks",
        "No Medals",
        "Alpha Fix",
        "x",
    ]
    .map(String::from)
    .to_vec();
    let names: Vec<&str> = c
        .resolve(&chosen, &[])
        .iter()
        .map(|o| o.name.as_str())
        .collect();
    assert_eq!(names, ["No Medals or Ranks", "Zeta Extra"]);
    // The player's order decides; options it leaves out follow in catalogue order.
    let order = ["Zeta Extra".to_string()];
    let names: Vec<&str> = c
        .resolve(&chosen, &order)
        .iter()
        .map(|o| o.name.as_str())
        .collect();
    assert_eq!(names, ["Zeta Extra", "No Medals or Ranks"]);
}

#[test]
fn an_entry_may_name_the_options_it_loads_after() {
    let entries: Vec<(String, String)> = [
        ("Base Pack", "- | the base"),
        ("Patch", "- | fixes | for the base | AFTER Base Pack, Other"),
        ("Plain", "- | a | b"),
    ]
    .iter()
    .map(|(a, b)| (a.to_string(), b.to_string()))
    .collect();
    let c = Catalogue::build(&entries, Vec::new(), Vec::new());
    let patch = c.get("patch").unwrap();
    assert_eq!(patch.after, ["Base Pack", "Other"]);
    assert_eq!(patch.description, "fixes | for the base");
    let plain = c.get("Plain").unwrap();
    assert!(plain.after.is_empty());
    assert_eq!(plain.description, "a | b");
    assert!(c.get("Base Pack").unwrap().after.is_empty());
}

/// A fresh folder under the temporary folder with `files` (`(layer, path)`): each
/// layer a data root of its own.
fn layers(tag: &str, files: &[(&str, &str)]) -> (PathBuf, Vec<PathBuf>) {
    let base = std::env::temp_dir().join(format!("opensh-modconf-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let mut roots: Vec<PathBuf> = Vec::new();
    for (layer, path) in files {
        let root = base.join(layer);
        let file = root.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, layer.as_bytes()).unwrap();
        if !roots.contains(&root) {
            roots.push(root);
        }
    }
    (base, roots)
}

#[test]
fn conflicts_list_files_two_option_layers_supply() {
    let (base, roots) = layers(
        "two",
        &[
            ("data", "data/a.cfg"),
            ("data", "data/b.cfg"),
            ("first", "data/a.cfg"),
            ("first", "data/c.cfg"),
            ("first", "data/D.cfg"),
            ("second", "data/A.cfg"),
            ("second", "data/d.cfg"),
            ("second", "data/b.cfg"),
        ],
    );
    let vfs = Vfs::new(roots.iter().cloned()).unwrap();
    // The data root is layer 0: its files never make a conflict on their own.
    let found = conflicts(&vfs, 1);
    let paths: Vec<String> = found.iter().map(|c| c.path.to_lowercase()).collect();
    assert_eq!(paths, ["data/a.cfg", "data/d.cfg"]);
    assert!(found.iter().all(|c| c.winner == 2 && c.hidden == [1]));
    // With the data root counted, the second layer's b.cfg over the data's is one too.
    let all = conflicts(&vfs, 0);
    assert_eq!(all.len(), 3);
    let a = &all[0];
    assert_eq!((a.winner, a.hidden.as_slice()), (2, &[0, 1][..]));
    // Swapping the two options swaps the winner.
    let swapped = Vfs::new([&roots[0], &roots[2], &roots[1]]).unwrap();
    let found = conflicts(&swapped, 1);
    assert_eq!(found.len(), 2);
    assert!(found.iter().all(|c| c.winner == 2 && c.hidden == [1]));
    let _ = std::fs::remove_dir_all(base);
}

#[test]
fn layered_lays_the_options_in_the_order_given() {
    let (base, roots) = layers(
        "layered",
        &[
            ("data", "data/a.cfg"),
            ("mods/Alpha Fix", "data/a.cfg"),
            ("mods/Zeta Extra", "data/a.cfg"),
        ],
    );
    let c = Catalogue::load(
        &ProfileSettings::built_in(crate::profile::ProfileId::Stock),
        &roots[..1],
        Some(base.join("mods").as_path()),
    );
    assert_eq!(c.roots, roots[..1]);
    let order = ["Zeta Extra".to_string(), "Alpha Fix".to_string()];
    let (vfs, applied) = c.layered(&order).unwrap();
    assert_eq!(applied, order);
    assert_eq!(vfs.read("data/a.cfg").unwrap(), b"mods/Alpha Fix");
    let found = conflicts(&vfs, vfs.layer_count() - applied.len());
    assert_eq!(found.len(), 1);
    assert_eq!((found[0].winner, found[0].hidden.as_slice()), (2, &[1][..]));
    let _ = std::fs::remove_dir_all(base);
}

/// The OAE catalogue (`profiles/oae.ini`): the documents' folder names find their
/// options, and each exclusive group keeps one.
#[test]
fn oae_catalogue_matches_the_documents_folder_names() {
    let s = ProfileSettings::built_in(crate::profile::ProfileId::Oae);
    assert_eq!(s.get(SECTION, "Folder").unwrap().value.trim(), "MODS");
    let entries = s.section_pairs(LIST_SECTION);
    assert_eq!(entries.len(), 23);
    let folders = [
        "New water (Arctic)",
        "Widescreen MaGui modified (1366x768)",
        "ANVART_STIEBLER_TURMSR01R02",
        "Optional O2-Gauges",
        "No U-mark",
        "Late war sensors snorkel antennas",
    ]
    .map(|f| PathBuf::from("MODS").join(f))
    .to_vec();
    let c = Catalogue::build(&entries, folders, vec![]);
    assert_eq!(c.options.len(), 23, "every folder found its option");
    for (name, folder) in [
        ("New Water Arctic", "New water (Arctic)"),
        (
            "Widescreen MaGui modified 1366x768",
            "Widescreen MaGui modified (1366x768)",
        ),
        ("Stiebler Turms", "ANVART_STIEBLER_TURMSR01R02"),
        ("Optional O2-Gauges", "Optional O2-Gauges"),
        ("No U-mark", "No U-mark"),
        (
            "Late War Sensors Snorkel Antennas",
            "Late war sensors snorkel antennas",
        ),
    ] {
        assert_eq!(
            c.get(name).unwrap().folder,
            Some(PathBuf::from("MODS").join(folder)),
            "{name}"
        );
    }
    assert!(c.get("Late Sensors Compilation").unwrap().folder.is_none());
    let group = |g: &str| -> Vec<&str> {
        c.options
            .iter()
            .filter(|o| o.group.as_deref() == Some(g))
            .map(|o| o.name.as_str())
            .collect()
    };
    assert_eq!(group("campaign").len(), 3);
    assert_eq!(group("environment").len(), 3);
    assert_eq!(group("screen layout").len(), 2);
    assert!(c.options.iter().all(|o| !o.description.is_empty()));
}
