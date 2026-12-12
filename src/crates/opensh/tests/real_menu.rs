//! The game's front end on the stock data (`#[ignore]`, `OPENSH_DATA`; relative roots are
//! resolved against `src/`): scripted clicks through the original menus start a mission
//! that then runs; the in-game menu resumes; settings survive the file.

use std::path::PathBuf;

use opensh::menu::{FrontEnd, START_FIRST_MISSION, load_launch, parse_script, realism_model};
use opensh::session::{Session, open_vfs};
use opensh_sim::realism::Realism;
use opensh_ui::screens::Action;

fn data_root() -> Option<PathBuf> {
    let root = PathBuf::from(std::env::var_os("OPENSH_DATA")?);
    Some(if root.is_relative() {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(root)
    } else {
        root
    })
}

const SIZE: (u32, u32) = (1600, 900);

/// Main menu → SINGLE MISSION → SINGLE MISSIONS → start: the first mission (sorted by
/// folder name) loads with the menu's realism and runs 5 s.
#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_menu_starts_first_single_mission() {
    let Some(root) = data_root() else {
        eprintln!("OPENSH_DATA not set; skipped");
        return;
    };
    let vfs = open_vfs(std::slice::from_ref(&root)).unwrap();
    let model = realism_model(&vfs);
    let settings = opensh::config::defaults(&model);
    let mut front = FrontEnd::open(&[root], settings.clone(), model, false).unwrap();
    let first = front
        .stack
        .data
        .missions
        .first()
        .cloned()
        .expect("missions");
    let steps = parse_script(START_FIRST_MISSION).unwrap();
    let out = opensh::menu::run_script(&mut front, &steps, SIZE, |_, _| Ok(())).unwrap();
    let launch = out.launch.expect("the script starts a mission");
    assert_eq!(launch.mission.path, first.path);
    assert_eq!(launch.realism, settings.realism);
    assert!(
        front.loading.is_some(),
        "the loading screen follows the launch"
    );
    println!(
        "started {} ({}), boat {:?}",
        launch.mission.name, launch.mission.path, launch.boat
    );
    let loaded = load_launch(&vfs, &launch, 1).unwrap();
    assert_eq!(
        loaded.scenario.state.realism,
        Realism::from_flags(launch.realism)
    );
    let mut session = Session::new(loaded.scenario).unwrap();
    session.run(&[], 5 * 20, |_| 0.0);
    let dump = session.dump();
    assert!(dump.starts_with("tick 100 (5 s)"), "{dump}");
    assert!(dump.contains("\nplayer unit "), "{dump}");
    println!("{}", dump.lines().next().unwrap_or(""));
}

/// The in-game menu: the main menu with GO TO GAME resumes; EXIT asks, Yes quits.
#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_menu_in_game_resume_and_quit() {
    let Some(root) = data_root() else {
        eprintln!("OPENSH_DATA not set; skipped");
        return;
    };
    let vfs = open_vfs(std::slice::from_ref(&root)).unwrap();
    let model = realism_model(&vfs);
    let mut front =
        FrontEnd::open(&[root], opensh::config::defaults(&model), model, false).unwrap();
    // No game: GO TO GAME is hidden.
    assert!(
        front
            .step(&parse_script("click:1").unwrap()[0], SIZE.0, SIZE.1)
            .is_err()
    );
    front.main_menu(true);
    let resume = front
        .step(&parse_script("click:1").unwrap()[0], SIZE.0, SIZE.1)
        .unwrap();
    assert!(resume.contains(&Action::ResumeGame), "{resume:?}");
    let steps = parse_script("click:71; yes").unwrap();
    let out = opensh::menu::run_script(&mut front, &steps, SIZE, |_, _| Ok(())).unwrap();
    assert!(out.quit, "{:?}", out.actions);
}

/// Options → Video settings: toggling "Synchronized" and Apply emit the settings; they
/// survive the settings file.
#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_menu_settings_survive_the_file() {
    let Some(root) = data_root() else {
        eprintln!("OPENSH_DATA not set; skipped");
        return;
    };
    let vfs = open_vfs(std::slice::from_ref(&root)).unwrap();
    let model = realism_model(&vfs);
    let defaults = opensh::config::defaults(&model);
    let mut front = FrontEnd::open(&[root], defaults.clone(), model.clone(), false).unwrap();
    let steps = parse_script("click:7; click:957; click:1932; click:958").unwrap();
    let out = opensh::menu::run_script(&mut front, &steps, SIZE, |_, _| Ok(())).unwrap();
    let changed = out
        .actions
        .iter()
        .rev()
        .find_map(|a| match a {
            Action::SettingsChanged(s) => Some(s.clone()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no settings change in {:?}", out.actions));
    assert_ne!(changed.video.vsync, defaults.video.vsync);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("real_menu");
    let path = dir.join("settings.ini");
    opensh::config::save(&path, &changed).unwrap();
    let back = opensh::config::load(Some(&path), &model);
    assert_eq!(back, changed);
}
