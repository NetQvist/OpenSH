//! A career cycle on the stock data (`#[ignore]`, `OPENSH_DATA`; relative roots are
//! resolved against `src/`): the menus start a new career, the patrol runs headless, the
//! boat is moved to the patrol grid (arrival), patrols it, is moved back to the base (the
//! end), the report and the next orders are saved; the front end then shows the report and
//! the office, and the office starts the next patrol from the save; CONTINUE and SAVED
//! CAREER find it.
//!
//! Saves go to `careers` next to `OPENSH_CONFIG` when that is set, else to a folder under
//! the system temp folder (never the user's own settings folder).

use std::path::{Path, PathBuf};

use opensh::campaign::career::{PatrolBoard, SharedBoard, read_save, save_profile};
use opensh::menu::{FrontEnd, Launch, START_CAREER, parse_script, realism_model, run_script};
use opensh::profile::SetRules;
use opensh::session::{Session, open_vfs};
use opensh_campaign::career::PatrolPhase;
use opensh_core::coords::{GeoPos, WorldPos};
use opensh_testkit::stock_root;
use opensh_ui::screens::career::read_saved;

const SIZE: (u32, u32) = (1600, 900);

/// Moves the player's boat to `at` (surface).
fn teleport(session: &mut Session, at: GeoPos) {
    let s = &mut session.state;
    let p = s.player().expect("player");
    let origin = s.mission_origin.unwrap_or(WorldPos::ORIGIN);
    let d = origin.delta_to(WorldPos::from_geo(at));
    let b = &mut s.bodies[p.index()];
    b.position.x = d.x;
    b.position.z = d.z;
}

fn board(b: &SharedBoard) -> PatrolBoard {
    b.lock().unwrap().clone()
}

fn careers_folder() -> PathBuf {
    match opensh::campaign::career::careers_dir(None)
        .filter(|_| std::env::var_os("OPENSH_CONFIG").is_some())
    {
        Some(d) => d,
        None => std::env::temp_dir().join(format!("opensh-career-test-{}", std::process::id())),
    }
}

fn front(root: &Path, careers: &Path) -> FrontEnd {
    let vfs = open_vfs(&[root.to_path_buf()]).unwrap();
    let model = realism_model(&vfs);
    let mut fe = FrontEnd::open(
        &[root.to_path_buf()],
        opensh::config::defaults(&model),
        model,
        false,
        SetRules::detect(&vfs).profile,
    )
    .unwrap();
    fe.stack.data.careers_dir = Some(careers.to_path_buf());
    fe
}

#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_career_patrol_cycle() {
    let Some(root) = stock_root() else {
        eprintln!("OPENSH_DATA not set; skipped");
        return;
    };
    let _careers = crate::CAREERS_FOLDER
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let dir = careers_folder();
    println!("careers folder {}", dir.display());
    let vfs = open_vfs(std::slice::from_ref(&root)).unwrap();
    let rules = SetRules::detect(&vfs);

    // New career from the menus.
    let mut fe = front(&root, &dir);
    let out = run_script(
        &mut fe,
        &parse_script(START_CAREER).unwrap(),
        SIZE,
        |_, _| Ok(()),
    )
    .unwrap();
    let Some(launch @ Launch::Career(_)) = out.launch else {
        panic!("no career launch: {:?}", out.actions);
    };
    let loaded = launch.load(&vfs, &rules, Some(&dir), 1).unwrap();
    let mut patrol = loaded.patrol.expect("patrol");
    let run = patrol.career().expect("career run");
    let save = run.save_path().expect("saved at the start").to_path_buf();
    assert!(save.exists());
    let orders = run.tracker.orders.clone();
    println!(
        "patrol {} to {} from {} ({})",
        orders.number, orders.grid, orders.base_name, orders.boat_name
    );
    let shared = patrol.board().unwrap();
    let goal = board(&shared).goal.expect("goal");
    // The time on station is shortened to one hour for the test (the data's patrol is 24).
    patrol.career_mut().unwrap().tracker.orders.station_hours = 1;
    let mut session = Session::new(loaded.scenario).unwrap();
    session.patrol = Some(patrol);
    session.run(&[], 20 * 20, |_| 0.0);
    assert_eq!(board(&shared).phase, PatrolPhase::Outbound);

    // Fast-forward: to the patrol grid.
    teleport(&mut session, goal.centre());
    session.run(&[], 5 * 20, |_| 0.0);
    let b = board(&shared);
    assert_eq!(b.phase, PatrolPhase::OnStation, "{:?}", b.objectives);
    assert!(b.objectives[0].1, "reached: {:?}", b.objectives);
    let t = std::time::Instant::now();
    session.run(&[], 3700 * 20, |_| 0.0);
    println!("an hour on station simulated in {:.2?}", t.elapsed());
    let b = board(&shared);
    assert_eq!(b.phase, PatrolPhase::Returning, "{:?}", b.objectives);
    assert!(b.objectives.iter().all(|(_, d)| *d));
    for (t, line) in b.radio.iter() {
        println!("radio {t}: {line}");
    }
    assert!(b.radio.iter().any(|(_, l)| l.contains("Return to")));

    // Back to the base: the patrol ends when the captain opens the end page, which offers
    // "Dock at" the base within 25 km (the request it sends, as the simulation thread hands
    // it over after a tick; twoteam/behaviour_spec_two_team.md 4.4 (A): ending is always
    // the player's choice, arriving alone ends nothing), and the career is saved with the
    // next orders.
    teleport(&mut session, orders.departure_geo());
    session.run(&[], 5 * 20, |_| 0.0);
    assert!(board(&shared).ended.is_none(), "ended without the end page");
    if let Some(p) = session.patrol.as_mut() {
        p.after_tick(
            &mut session.state,
            &[],
            &[opensh_hud::game_hud::PatrolRequest::LeaveAtSea],
        );
    }
    let b = board(&shared);
    let end = b.ended.expect("the patrol ended in base");
    println!("{}", end.record.report());
    assert_eq!(end.record.objectives, (true, true));
    // Stock and OAE reward the patrol's objectives with renown; GWX's `Basic.cfg` gives them
    // none, and no ship is sunk here, so only "not negative" holds for every set.
    assert!(end.record.renown >= 0.0);
    let career = read_save(&save, &save_profile(&vfs, rules.profile)).unwrap();
    assert_eq!(career.patrols.len(), 1);
    let next = career.orders.clone().expect("next orders");
    assert_eq!(next.number, 2);
    assert!(next.start > orders.start);
    println!(
        "next patrol {} on {} to {}; renown {:.0}",
        next.number, next.start, next.grid, career.renown
    );

    // The front end after the patrol: report, Back to the office, the wall map to the
    // orders, Start: the second patrol from the save.
    fe.after_patrol(Some(&save));
    assert_eq!(fe.stack.current(), "patrol history");
    let out = run_script(
        &mut fe,
        &parse_script("key:escape; click:Mission; click:4010").unwrap(),
        SIZE,
        |_, _| Ok(()),
    )
    .unwrap();
    let Some(Launch::Career(l2)) = out.launch else {
        panic!("the office starts the next patrol: {:?}", out.actions);
    };
    assert_eq!(l2.career.as_deref(), Some(save.as_path()));
    let loaded = Launch::Career(l2)
        .load(&vfs, &rules, Some(&dir), 1)
        .unwrap();
    let run = loaded.patrol.as_ref().unwrap().career().unwrap();
    assert_eq!(run.tracker.orders.number, 2);
    assert_eq!(run.career.patrols.len(), 1);

    // CONTINUE and SAVED CAREER find it.
    let mut fe = front(&root, &dir);
    let out = run_script(
        &mut fe,
        &parse_script("click:3; click:212; click:899").unwrap(),
        SIZE,
        |_, _| Ok(()),
    )
    .unwrap();
    assert_eq!(fe.stack.current(), "career office", "{:?}", out.actions);
    let mut fe = front(&root, &dir);
    run_script(
        &mut fe,
        &parse_script("click:3; click:212; click:901; click:1716").unwrap(),
        SIZE,
        |_, _| Ok(()),
    )
    .unwrap();
    assert_eq!(fe.stack.current(), "career office");
    let saved =
        read_saved(&fe.stack.data, &save).expect("the saved career, read by the game's desk");
    assert_eq!(saved.patrols.len(), 1);
    if std::env::var_os("OPENSH_CONFIG").is_none() {
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// The original's careers found (`OPENSH_IMPORT_CAREERS`, the documents folder) import
/// on the stock data: each gives a career save with orders that reads back
/// (`documentation/campaign/career-import.md`). Skipped without data or careers.
#[test]
#[ignore = "needs OPENSH_DATA and careers of the original"]
fn real_career_import() {
    let Some(root) = stock_root() else {
        eprintln!("OPENSH_DATA not set; skipped");
        return;
    };
    let found = opensh::campaign::import::original_careers();
    if found.is_empty() {
        eprintln!("no career of the original found; skipped");
        return;
    }
    let vfs = open_vfs(&[root]).unwrap();
    let profile = save_profile(&vfs, SetRules::detect(&vfs).profile);
    let data = opensh_campaign::career::CareerData::load(&vfs);
    let dir = std::env::temp_dir().join(format!("opensh-career-import-{}", std::process::id()));
    for folder in &found {
        let (path, report) =
            opensh::campaign::import::import_into(&data, &profile, folder, &dir, Vec::new())
                .unwrap_or_else(|e| panic!("{}: {e:#}", folder.display()));
        let c = read_save(&path, &profile).unwrap();
        assert!(!c.captain.is_empty());
        let o = c.orders.as_ref().expect("orders");
        assert!(!o.grid.is_empty() && !o.base_name.is_empty());
        assert!(!c.barracks.men.is_empty(), "a crew");
        eprintln!(
            "imported {} patrols, {} men; {} report lines",
            c.patrols.len(),
            c.barracks.men.len(),
            report.lines().len()
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}
