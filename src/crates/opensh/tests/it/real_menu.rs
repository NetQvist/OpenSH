//! The game's front end on the stock data (`#[ignore]`, `OPENSH_DATA`; relative roots are
//! resolved against `src/`): scripted clicks through the original menus start a mission
//! that then runs; the in-game menu resumes; settings survive the file.

use std::path::PathBuf;

use opensh::menu::{
    FrontEnd, Launch, START_ACADEMY, START_CAREER, START_FIRST_MISSION, load_launch, parse_script,
    realism_model,
};
use opensh::profile::SetRules;
use opensh::session::{Session, open_vfs};
use opensh_sim::realism::Realism;
use opensh_testkit::stock_root;
use opensh_ui::screens::Action;

const SIZE: (u32, u32) = (1600, 900);

/// Main menu → SINGLE MISSION → SINGLE MISSIONS → start: the first mission (sorted by
/// folder name) loads with the menu's realism and runs 5 s.
#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_menu_starts_first_single_mission() {
    let Some(root) = stock_root() else {
        eprintln!("OPENSH_DATA not set; skipped");
        return;
    };
    let vfs = open_vfs(std::slice::from_ref(&root)).unwrap();
    let model = realism_model(&vfs);
    let settings = opensh::config::defaults(&model);
    let mut front = FrontEnd::open(
        &[root],
        settings.clone(),
        model,
        false,
        SetRules::detect(&vfs).profile,
    )
    .unwrap();
    let first = front
        .stack
        .data
        .missions
        .first()
        .cloned()
        .expect("missions");
    let steps = parse_script(START_FIRST_MISSION).unwrap();
    let out = opensh::menu::run_script(&mut front, &steps, SIZE, |_, _| Ok(())).unwrap();
    let Some(Launch::Mission(launch)) = out.launch else {
        panic!("the script starts a mission: {:?}", out.actions);
    };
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
    let loaded = load_launch(&vfs, &opensh::profile::SetRules::detect(&vfs), &launch, 1).unwrap();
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

/// Main menu → NAVAL ACADEMY → Navigation → Start: the course mission of the data loads
/// and runs 5 s.
#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_menu_starts_academy_course() {
    let Some(root) = stock_root() else {
        eprintln!("OPENSH_DATA not set; skipped");
        return;
    };
    let vfs = open_vfs(std::slice::from_ref(&root)).unwrap();
    let model = realism_model(&vfs);
    let mut front = FrontEnd::open(
        &[root],
        opensh::config::defaults(&model),
        model,
        false,
        SetRules::detect(&vfs).profile,
    )
    .unwrap();
    let steps = parse_script(START_ACADEMY).unwrap();
    let out = opensh::menu::run_script(&mut front, &steps, SIZE, |_, _| Ok(())).unwrap();
    let Some(launch) = out.launch else {
        panic!("the academy starts a course: {:?}", out.actions);
    };
    let path = launch
        .mission_path()
        .expect("a mission file")
        .to_ascii_lowercase();
    assert!(path.starts_with("data/navalacademy/navigation/"), "{path}");
    println!("academy: {}", launch.describe());
    let loaded = launch.load(&vfs, &SetRules::detect(&vfs), None, 1).unwrap();
    assert!(loaded.scenario.state.player().is_some());
    let mut session = Session::new(loaded.scenario).unwrap();
    session.run(&[], 5 * 20, |_| 0.0);
    assert!(session.dump().starts_with("tick 100 (5 s)"));
}

/// Main menu → CAREER → Accept (profiles) → NEW CAREER → Start → the office's wall map →
/// Start: the first start of the data (stock: 1939, 1st Flotilla, a Type IIA from
/// Wilhelmshaven) becomes a campaign patrol from the base's berth and runs 5 s.
#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_menu_starts_career_patrol() {
    let Some(root) = stock_root() else {
        eprintln!("OPENSH_DATA not set; skipped");
        return;
    };
    let vfs = open_vfs(std::slice::from_ref(&root)).unwrap();
    let model = realism_model(&vfs);
    let mut front = FrontEnd::open(
        &[root],
        opensh::config::defaults(&model),
        model,
        false,
        SetRules::detect(&vfs).profile,
    )
    .unwrap();
    let steps = parse_script(START_CAREER).unwrap();
    let out = opensh::menu::run_script(&mut front, &steps, SIZE, |_, _| Ok(())).unwrap();
    let Some(Launch::Career(career)) = out.launch.clone() else {
        panic!("the career starts a patrol: {:?}", out.actions);
    };
    let s = &career.start;
    println!(
        "career: {}-{:02} flotilla {} {} ({}) from {} heading {:.0}, grid {:?}",
        s.year, s.month, s.flotilla, s.boat, s.class, s.base_name, s.heading, s.grid
    );
    assert!(s.year >= 1939 && s.class.starts_with("SSType"));
    let data = opensh_campaign::career::CareerData::load(&vfs);
    let rules = SetRules::detect(&vfs);
    let profile = opensh::campaign::career::save_profile(&vfs, rules.profile);
    let (c, _) = opensh::menu::career_of(&data, &career, 1, &profile, None).unwrap();
    let patrol = opensh::menu::patrol_of(&c, &data).unwrap();
    // The patrol starts in harbour: at the base's naval base unit (observed at a quay).
    let berth = data.berth(&s.base_name).expect("the base's berth");
    assert!((patrol.at.lat - berth.geo().lat).abs() < 1e-9);
    println!(
        "harbour start {:.4}N {:.4}E heading {:.0}",
        patrol.at.lat, patrol.at.lon, patrol.heading_deg
    );
    let loaded = Launch::Career(career.clone())
        .load(&vfs, &rules, None, 1)
        .unwrap();
    assert!(loaded.patrol.is_some());
    let state = &loaded.scenario.state;
    let player = state.player().expect("the boat loaded");
    let heading = opensh_core::angle::compass_degrees(state.bodies[player.index()].heading);
    assert!(
        (heading - patrol.heading_deg.rem_euclid(360.0)).abs() < 0.5,
        "{heading} vs {}",
        patrol.heading_deg
    );
    let mut session = Session::new(loaded.scenario).unwrap();
    session.run(&[], 5 * 20, |_| 0.0);
    let dump = session.dump();
    assert!(dump.contains("\nplayer unit "), "{dump}");
}

/// The in-game menu: the main menu with GO TO GAME resumes; EXIT asks, Yes quits.
#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_menu_in_game_resume_and_quit() {
    let Some(root) = stock_root() else {
        eprintln!("OPENSH_DATA not set; skipped");
        return;
    };
    let vfs = open_vfs(std::slice::from_ref(&root)).unwrap();
    let model = realism_model(&vfs);
    let mut front = FrontEnd::open(
        &[root],
        opensh::config::defaults(&model),
        model,
        false,
        SetRules::detect(&vfs).profile,
    )
    .unwrap();
    // No game: GO TO GAME is hidden.
    assert!(
        front
            .step(&parse_script("click:1").unwrap()[0], SIZE.0, SIZE.1)
            .is_err()
    );
    front.main_menu(true, None);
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
    let Some(root) = stock_root() else {
        eprintln!("OPENSH_DATA not set; skipped");
        return;
    };
    let vfs = open_vfs(std::slice::from_ref(&root)).unwrap();
    let model = realism_model(&vfs);
    let defaults = opensh::config::defaults(&model);
    let mut front = FrontEnd::open(
        &[root],
        defaults.clone(),
        model.clone(),
        false,
        SetRules::detect(&vfs).profile,
    )
    .unwrap();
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

/// The museum's scene loaded ahead from the main menu (`opensh::modes::ScenePreload`):
/// after a short stay on the menus the museum page finds it ready instead of waiting for
/// the mission's load; a preload dropped at once (a mission started) stops cleanly.
#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_menu_museum_scene_preloads() {
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;
    use std::time::{Duration, Instant};

    use opensh::modes::ScenePreload;
    use opensh::museum_world::SceneStart;
    for (label, vfs) in opensh_testkit::data_sets() {
        // Without the preload: the page waits for the whole load.
        let t = Instant::now();
        SceneStart::load(&vfs, &Arc::new(AtomicBool::new(false))).expect("museum scene");
        let cold = t.elapsed();
        // Dropped at once: cancelled, nothing comes.
        drop(ScenePreload::spawn(&vfs).expect("thread"));
        // From the main menu: the player reaches the museum a few seconds later.
        let preload = ScenePreload::spawn(&vfs).expect("thread");
        std::thread::sleep(cold * 2 + Duration::from_millis(500));
        let t = Instant::now();
        let scene = preload.take(Some(Duration::from_secs(60)));
        let warm = t.elapsed();
        eprintln!("{label}: museum scene wait {cold:.2?} without the preload, {warm:.2?} with it");
        assert!(scene.is_some(), "{label}: preloaded scene");
        assert!(warm < Duration::from_millis(50), "{label}: {warm:?}");
    }
}

/// An academy course's crew is one fixed set-up, the boat type's roster of the course's
/// year (1939), whatever year the course mission carries: OAE's Torpedoes course is dated
/// 1942, a later roster than 1939's (A?).
#[test]
#[ignore = "needs OPENSH_DATA_OAE"]
fn real_academy_crew_follows_the_course_date() {
    let Some(root) = opensh_testkit::data_root("OPENSH_DATA_OAE") else {
        eprintln!("OPENSH_DATA_OAE not set; skipped");
        return;
    };
    let vfs = open_vfs(std::slice::from_ref(&root)).unwrap();
    let path = "data/NavalAcademy/Torpedoes/English/Torpedoes/Torpedoes.mis";
    let bytes = vfs.read(path).expect("the OAE Torpedoes course");
    let mission = opensh_ui::missions::read_entry("Torpedoes", path, &bytes).expect("entry");
    assert_eq!(mission.date.0, 1942, "the course mission's own year");
    let launch = opensh_ui::screens::MissionLaunch {
        mission,
        boat: None,
        realism: [false; opensh_ui::settings::REALISM_OPTIONS],
        exam: None,
        course: Some(3),
    };
    let loaded = load_launch(&vfs, &opensh::profile::SetRules::detect(&vfs), &launch, 1).unwrap();
    let state = &loaded.scenario.state;
    let id = state.player().expect("a player boat");
    let class = state.class_of(id).name.clone();
    let roster = |c: &opensh_sim::crew::Crew| {
        c.members
            .iter()
            .map(|m| (m.crew_type, m.grade))
            .collect::<Vec<_>>()
    };
    let of_1939 = opensh_sim::crew::load_crew_for_year(&vfs, &class, 1939).unwrap();
    let of_1942 = opensh_sim::crew::load_crew_for_year(&vfs, &class, 1942).unwrap();
    assert_ne!(
        roster(&of_1939),
        roster(&of_1942),
        "{class}: the rosters differ"
    );
    let crew = state.crew.get(id).expect("a crew");
    assert_eq!(roster(crew), roster(&of_1939), "{class}: the 1939 roster");
}

/// Navigation and the two gunnery courses sail without a torpedo in every set, tubes and
/// reserves alike; Torpedoes and Convoy Attack have theirs. Every course is one whose
/// sightings open no box (`academy::is_course`) and starts on its mission's own clock, the
/// boat Axis in the war, on her file's side before it.
#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_academy_courses_carry_their_torpedoes() {
    use opensh_ui::screens::academy;
    opensh_testkit::par_sets(|set, vfs| {
        for index in 0..5 {
            let course = academy::load_course(vfs, index, "en", &|_| true);
            let mission = course.mission.expect("the course mission");
            assert!(academy::is_course(&mission.path), "{set}: course {index}");
            let bytes = vfs.read(&mission.path).unwrap();
            let header = opensh_sim::mission::mis::parse(&bytes).unwrap().header;
            let date = mission.date;
            let launch = opensh_ui::screens::MissionLaunch {
                mission,
                boat: None,
                realism: [false; opensh_ui::settings::REALISM_OPTIONS],
                exam: None,
                course: Some(index),
            };
            let loaded =
                load_launch(vfs, &opensh::profile::SetRules::detect(vfs), &launch, 1).unwrap();
            let state = &loaded.scenario.state;
            let id = state.player().expect("a player boat");
            let (_, _, _, hour, minute, _) = loaded.scenario.start_utc;
            let local = (hour as i32 + loaded.scenario.clock_offset_h).rem_euclid(24) as u32;
            assert_eq!(
                (local, minute),
                (header.hour, header.minute),
                "{set} {}: the mission's clock",
                course.folder
            );
            let file = opensh_sim::mission::mis::parse(&bytes).unwrap();
            let own = file.all_units().find(|u| u.commander).unwrap().side;
            let side = match date >= (1939, 9, 1) {
                true => opensh_sim::Side::Axis,
                false => opensh_sim::sides::side_of_code(own),
            };
            assert_eq!(
                state.units[id.index()].side,
                side,
                "{set} {}",
                course.folder
            );
            let w = &state.weapons;
            let tubes = w.tubes(id).len();
            let ready = (0..tubes as u8)
                .filter(|t| w.loaded(id, *t).is_some())
                .count();
            let reserves = w.reserves(id);
            println!(
                "{set} {}: {ready} of {tubes} tubes loaded, reserves {reserves:?}",
                course.folder
            );
            let any = ready > 0 || reserves != (0, 0);
            assert_eq!(any, index >= 3, "{set} {}", course.folder);
        }
    });
}

/// A single mission whose file holds only the boat sails in the campaign's world: ships of
/// the campaign are in play at the start, the script knows their classes' figures, and a
/// save keeps the world.
#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_menu_single_missions_sail_in_the_campaign() {
    opensh_testkit::par_sets(|set, vfs| {
        let rules = SetRules::detect(vfs);
        let alone = opensh_ui::missions::list_single_missions(vfs, "en")
            .into_iter()
            .find(|m| {
                let file = opensh_sim::mission::mis::parse(&vfs.read(&m.path).unwrap()).unwrap();
                file.all_units().count() == 1
            });
        let Some(mission) = alone else {
            return;
        };
        let source = opensh::saves::Source::Mission(mission.path.clone(), None);
        let launch = opensh_ui::screens::MissionLaunch {
            mission,
            boat: None,
            realism: [false; opensh_ui::settings::REALISM_OPTIONS],
            exam: None,
            course: None,
        };
        let loaded = load_launch(vfs, &rules, &launch, 1).unwrap();
        let state = &loaded.scenario.state;
        let world = loaded.patrol.expect("the campaign's world");
        assert!(world.career().is_none(), "{set}: no career");
        assert!(state.units.len() > 1, "{set}: an empty sea");
        let script = state.mission.as_deref().expect("a script");
        assert_eq!(script.class_tonnage.len(), state.classes.len(), "{set}");
        let profile = opensh_save::SaveProfile::new("test");
        let body = opensh::saves::capture(state, Some(&world)).unwrap();
        let text = opensh::saves::compose(&source, "", &body, &profile);
        let file = opensh::saves::parse(&text, &profile).unwrap();
        let again = opensh::saves::rebuild(vfs, &rules, None, &file).unwrap();
        assert!(again.patrol.is_some(), "{set}: the save keeps the world");
        assert_eq!(again.scenario.state.units.len(), state.units.len(), "{set}");
        println!("{set} {}: {} units", launch.mission.name, state.units.len());
    });
}
