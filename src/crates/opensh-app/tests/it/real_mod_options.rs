//! Real-data tests for the optional mods (`opensh_app::mod_options`,
//! `documentation/game/front-end.md`, "Mod options"): the GWX catalogue loads for the GWX
//! data, an exclusive group keeps one, and a chosen option's file overrides the data at
//! load; for OAE every option alone swaps in its own files, the pack's default (none)
//! leaves the data alone and each exclusive group keeps one; two OAE options that supply the
//! same file show as a conflict whose winner follows the layer order. The mod folders are
//! made by the test in the temporary folder (the data sets are
//! read-only and hold no optional-mod folders). Ignored by default; run with
//! `cargo test -p opensh-app --release --test it -- --ignored --nocapture real_mod_options`.

use std::path::PathBuf;

use opensh_app::mod_options::Catalogue;
use opensh_app::profile::{self, ProfileId, ProfileSettings};
use opensh_vfs::Vfs;

/// The GWX root (relative roots against `src/`).
fn gwx_root() -> Option<PathBuf> {
    opensh_testkit::data_root("OPENSH_DATA_GWX")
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
        .apply(&mut layered, &["No Harbour Lights".to_string()], &[])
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
    let picked: Vec<&str> = c
        .resolve(&both, &[])
        .iter()
        .map(|o| o.name.as_str())
        .collect();
    assert_eq!(picked, ["No Medals or Ranks on Crew"]);
    let mut layered = Vfs::new(vfs.roots().to_vec()).unwrap();
    assert_eq!(c.apply(&mut layered, &both, &[]).unwrap().len(), 1);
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
        .apply(&mut layered, &["no harbour lights".to_string()], &[])
        .unwrap();
    assert_eq!(applied, ["No Harbour Lights"]);
    assert_eq!(layered.read(path).unwrap(), ours);
    assert_ne!(base, ours);
    assert_eq!(layered.overrides_of_layer(1).len(), 1);
    let _ = std::fs::remove_dir_all(dir);
}

/// The OAE data with its detected profile's settings (`None`: not set).
fn oae() -> Option<(Vfs, ProfileSettings)> {
    let Some(root) = opensh_testkit::data_root("OPENSH_DATA_OAE") else {
        eprintln!("skipped: OPENSH_DATA_OAE not set");
        return None;
    };
    let vfs = Vfs::shared([root]).expect("OAE root readable");
    let p = profile::detect(&vfs);
    assert_eq!(p.id, ProfileId::Oae);
    Some((vfs, ProfileSettings::built_in(p.id)))
}

/// Per OAE option: a folder name as the documents spell it and a file of the area the
/// documents say the add-on changes (our stand-ins: the add-ons' own files are not in the
/// data set), `true` when the data set has the file (the add-on replaces it).
const OAE_FILES: [(&str, &str, &str, bool); 23] = [
    (
        "Das Boot Music",
        "Das Boot music",
        "data/Sound/Music/music.cfg",
        true,
    ),
    (
        "Frozen Harbors",
        "Frozen harbors by Onealex",
        "data/Terrain/Forests/Forest_winter.dat",
        true,
    ),
    (
        "Black Sea Campaign",
        "Black Sea campaign",
        "data/Campaigns/Campaign/Campaign_SCR.mis",
        true,
    ),
    (
        "Indian Ocean Campaign",
        "Indian Ocean campaign",
        "data/Campaigns/Campaign/Campaign_SCR.mis",
        true,
    ),
    (
        "Mediterranean Campaign",
        "Mediterranean campaign",
        "data/Campaigns/Campaign/Campaign_SCR.mis",
        true,
    ),
    (
        "Late Sensors Compilation",
        "Late sensors compilation",
        "data/Library/Sensors.dat",
        true,
    ),
    (
        "Late War Sensors Snorkel Antennas",
        "Late war sensors snorkel antennas",
        "data/Library/Sensors 2.dat",
        true,
    ),
    (
        "Music for YouTube",
        "Music for YouTube",
        "data/Sound/Music/music.cfg",
        true,
    ),
    (
        "Negative Buoyancy",
        "Negative buoyancy",
        "data/Submarine/NSS_Uboat7c/NSS_Uboat7c.sim",
        true,
    ),
    (
        "New Water Arctic",
        "New water (Arctic)",
        "data/Env/EnvColors_Arct.dat",
        true,
    ),
    (
        "New Water Atlantic",
        "New water (Atlantic)",
        "data/Env/EnvColors_Atl.dat",
        true,
    ),
    (
        "OneAlex Environment",
        "OneAlex environment",
        "data/Env/Env.cfg",
        true,
    ),
    ("No U-mark", "No U-mark", "data/Misc/UMark.tga", true),
    (
        "U-Boat IXC 40",
        "U-Boat IXC 40",
        "data/Submarine/NSS_Uboat9c/NSS_Uboat9c.dat",
        true,
    ),
    (
        "U-Boat VIIC 41",
        "U-Boat VIIC 41",
        "data/Submarine/NSS_Uboat7c41/NSS_Uboat7c41.dat",
        true,
    ),
    (
        "Units without Ponytails",
        "Units without ponytails",
        "data/Menu/Gui/ContLine.tga",
        true,
    ),
    (
        "Widescreen MaGui modified 1360x768",
        "Widescreen MaGui modified (1360x768)",
        "data/Menu/menu_1024_768.ini",
        true,
    ),
    (
        "Widescreen MaGui modified 1366x768",
        "Widescreen MaGui modified (1366x768)",
        "data/Menu/menu_1024_768.ini",
        true,
    ),
    (
        "U-Jagd Stopwatch",
        "U-Jagd stopwatch",
        "data/Menu/Gui/Chronometer_U_Jagd.tga",
        true,
    ),
    (
        "Engine Room Interior",
        "Engine Room Interior",
        "data/Interior/NSS_Uboat7/NSS_Uboat7_ER.dat",
        false,
    ),
    (
        "Gramophone",
        "Gramophone songs",
        "data/Sound/Gramophone/Gramophone2.mp3",
        false,
    ),
    (
        "Optional O2-Gauges",
        "Optional O2-Gauges",
        "data/Menu/Gui/Layout/indicators.tga",
        true,
    ),
    (
        "Stiebler Turms",
        "ANVART_STIEBLER_TURMSR01R02",
        "data/Objects/Turm7b_1_hd.dat",
        true,
    ),
];

/// The test bytes of `option`'s file.
fn oae_bytes(option: &str) -> Vec<u8> {
    format!("; OpenSH test file of {option}\n").into_bytes()
}

/// A folder of all OAE option folders, each with its file.
fn oae_mods(tag: &str) -> PathBuf {
    let bytes: Vec<Vec<u8>> = OAE_FILES.iter().map(|(o, ..)| oae_bytes(o)).collect();
    let mods: Vec<(&str, &str, &[u8])> = OAE_FILES
        .iter()
        .zip(&bytes)
        .map(|((_, folder, path, _), b)| (*folder, *path, b.as_slice()))
        .collect();
    mods_folder(tag, &mods)
}

#[test]
#[ignore]
fn real_mod_options_oae_each_choice_swaps_its_files() {
    let Some((vfs, settings)) = oae() else { return };
    let dir = oae_mods("oae-each");
    let c = Catalogue::load(&settings, vfs.roots(), Some(dir.as_path()));
    assert_eq!(
        c.options.len(),
        OAE_FILES.len(),
        "every folder is an option's"
    );
    // The pack's default: nothing enabled, the data as it is.
    let mut plain = Vfs::shared(vfs.roots().to_vec()).unwrap();
    assert!(c.apply(&mut plain, &[], &[]).unwrap().is_empty());
    assert_eq!(plain.layer_count(), 1);
    for (option, _, path, replaces) in OAE_FILES {
        assert_eq!(vfs.exists(path), replaces, "{option}: {path} in the data");
        let mut layered = Vfs::shared(vfs.roots().to_vec()).unwrap();
        let applied = c.apply(&mut layered, &[option.to_string()], &[]).unwrap();
        assert_eq!(applied, [option]);
        assert_eq!(layered.read(path).unwrap(), oae_bytes(option), "{option}");
        assert_eq!(layered.overrides_of_layer(1).len(), usize::from(replaces));
        // The other options' files stay the data's (or absent).
        for (other, _, p, _) in OAE_FILES {
            if p != path {
                assert_ne!(
                    layered.read(p).ok(),
                    Some(oae_bytes(other)),
                    "{option}: {other}"
                );
            }
        }
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
#[ignore]
fn real_mod_options_oae_groups_keep_one() {
    let Some((vfs, settings)) = oae() else { return };
    let dir = oae_mods("oae-groups");
    let c = Catalogue::load(&settings, vfs.roots(), Some(dir.as_path()));
    let all: Vec<String> = OAE_FILES.iter().map(|(o, ..)| o.to_string()).collect();
    let picked: Vec<&str> = c
        .resolve(&all, &[])
        .iter()
        .map(|o| o.name.as_str())
        .collect();
    // One per group (the first named): Black Sea, New Water Arctic, 1360x768.
    assert_eq!(picked.len(), OAE_FILES.len() - 2 - 2 - 1);
    for gone in [
        "Indian Ocean Campaign",
        "Mediterranean Campaign",
        "New Water Atlantic",
        "OneAlex Environment",
        "Widescreen MaGui modified 1366x768",
    ] {
        assert!(!picked.contains(&gone), "{gone}");
    }
    let mut layered = Vfs::shared(vfs.roots().to_vec()).unwrap();
    c.apply(&mut layered, &all, &[]).unwrap();
    let campaign = "data/Campaigns/Campaign/Campaign_SCR.mis";
    assert_eq!(
        layered.read(campaign).unwrap(),
        oae_bytes("Black Sea Campaign")
    );
    let layout = "data/Menu/menu_1024_768.ini";
    assert_eq!(
        layered.read(layout).unwrap(),
        oae_bytes("Widescreen MaGui modified 1360x768")
    );
    // Two ungrouped options on one file: the later in layer order wins.
    assert_eq!(
        layered.read("data/Sound/Music/music.cfg").unwrap(),
        oae_bytes("Music for YouTube")
    );
    assert_eq!(
        layered.read("data/Env/EnvColors_Atl.dat").unwrap(),
        vfs.read("data/Env/EnvColors_Atl.dat").unwrap()
    );
    let _ = std::fs::remove_dir_all(dir);
}

/// OAE's tower option is found among its mod folders and holds for the profile's rules
/// (`mod_options::applied`, the fixed forward radar's `[SENSORS] FixedFrontRadarMod`) only
/// once its folder is laid over the data.
#[test]
#[ignore]
fn real_mod_options_oae_tower_option_holds_when_chosen() {
    let Some((vfs, settings)) = oae() else { return };
    let dir = oae_mods("oae-tower");
    let c = Catalogue::load(&settings, vfs.roots(), Some(dir.as_path()));
    let name = settings
        .get("SENSORS", "FixedFrontRadarMod")
        .map(|r| r.value.trim().to_string())
        .expect("OAE names the tower option");
    assert!(
        c.get(&name).and_then(|o| o.folder.as_ref()).is_some(),
        "{name} found"
    );
    assert!(!opensh_app::mod_options::applied(&settings, &vfs, &name));
    let mut layered = Vfs::shared(vfs.roots().to_vec()).unwrap();
    let chosen = std::slice::from_ref(&name);
    assert_eq!(c.apply(&mut layered, chosen, &[]).unwrap(), chosen);
    assert!(opensh_app::mod_options::applied(&settings, &layered, &name));
    // Another option alone does not bring the towers.
    let mut other = Vfs::shared(vfs.roots().to_vec()).unwrap();
    c.apply(&mut other, &["No U-mark".to_string()], &[])
        .unwrap();
    assert!(!opensh_app::mod_options::applied(&settings, &other, &name));
    let _ = std::fs::remove_dir_all(dir);
}

/// OAE's two music options both supply the music list: with both chosen the conflicts list
/// it once, the later layer wins, and the player's order turns it round; the per-layer
/// counts and the data fingerprint follow the layers (`mod_options::conflicts`,
/// `Catalogue::layered`).
#[test]
#[ignore]
fn real_mod_options_oae_conflicts_follow_the_order() {
    use opensh_app::mod_options::conflicts;
    let Some((vfs, settings)) = oae() else { return };
    let dir = oae_mods("oae-conflicts");
    let c = Catalogue::load(&settings, vfs.roots(), Some(dir.as_path()));
    assert_eq!(c.roots, vfs.roots());
    let music = "data/Sound/Music/music.cfg";
    let (boot, youtube) = (
        "Das Boot Music".to_string(),
        "Music for YouTube".to_string(),
    );
    // Catalogue order: the film music first, the streaming music above it.
    let both = [boot.clone(), youtube.clone()];
    let (layered, applied) = c.layered(&both).unwrap();
    assert_eq!(applied, both);
    let first = layered.layer_count() - applied.len();
    assert_eq!(first, vfs.layer_count());
    let found = conflicts(&layered, first);
    println!("OAE music options: {found:?}");
    assert_eq!(found.len(), 1, "only the music list is shared");
    assert!(found[0].path.eq_ignore_ascii_case(music));
    assert_eq!(
        (found[0].winner, found[0].hidden.as_slice()),
        (first + 1, &[first][..])
    );
    assert_eq!(layered.read(music).unwrap(), oae_bytes(&youtube));
    // Both supply the music list; the later wins it, so the lower one has
    // no visible override left (it stays in the file's shadowed list).
    assert_eq!(layered.overrides_of_layer(first).len(), 0);
    assert_eq!(layered.overrides_of_layer(first + 1).len(), 1);
    // The player's order: the film music above; it wins now.
    let turned = [youtube, boot];
    let (swapped, applied) = c.layered(&turned).unwrap();
    assert_eq!(applied, turned);
    assert_eq!(swapped.read(music).unwrap(), oae_bytes(&turned[1]));
    let found = conflicts(&swapped, first);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].winner, first + 1);
    // Two options without a shared file: no conflict.
    let (apart, _) = c
        .layered(&["No U-mark".to_string(), "Gramophone".to_string()])
        .unwrap();
    assert!(conflicts(&apart, first).is_empty());
    let _ = std::fs::remove_dir_all(dir);
}
