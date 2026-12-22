//! The career between patrols on the stock data (`#[ignore]`, `OPENSH_DATA`): a new career
//! from the menus sails a first patrol (ended in base at once), the office's UBOAT page
//! buys a system for renown, and the second patrol's boat carries it (the simulation's fit,
//! the crew of the career's men); the second patrol ends and the fit stays in the save.
//!
//! Saves go to `careers` next to `OPENSH_CONFIG` when that is set (left there for the
//! headless stills of `documentation/ui/README.md`), else to a folder under the system temp folder.

use std::path::{Path, PathBuf};

use opensh::campaign::career::{read_save, save_profile, write_save};
use opensh::campaign::desk;
use opensh::menu::{FrontEnd, Launch, START_CAREER, parse_script, realism_model, run_script};
use opensh::profile::SetRules;
use opensh::session::{Session, open_vfs};
use opensh_campaign::career::CareerData;
use opensh_campaign::refit::{Item, Slot, parse_item};
use opensh_testkit::stock_root;

const SIZE: (u32, u32) = (1600, 900);

fn careers_folder() -> PathBuf {
    match opensh::campaign::career::careers_dir(None)
        .filter(|_| std::env::var_os("OPENSH_CONFIG").is_some())
    {
        Some(d) => d,
        None => std::env::temp_dir().join(format!("opensh-refit-test-{}", std::process::id())),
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

/// Runs a launched patrol a few seconds and ends it in base 20 days after it left.
fn sail(launch: Launch, vfs: &opensh_vfs::Vfs, careers: &Path) -> opensh_sim::SimState {
    let rules = SetRules::detect(vfs);
    let loaded = launch.load(vfs, &rules, Some(careers), 1).unwrap();
    let state = loaded.scenario.state.clone();
    let mut session = Session::new(loaded.scenario).unwrap();
    session.patrol = loaded.patrol;
    session.run(&[], 10 * 20, |_| 0.0);
    let run = session.patrol.as_mut().unwrap().career_mut().unwrap();
    let t = run.tracker.orders.start.plus_minutes(20.0 * 24.0 * 60.0);
    run.end(t, 1.0, false);
    state
}

#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_refit_two_patrols_buy_and_fit() {
    let Some(root) = stock_root() else {
        eprintln!("OPENSH_DATA not set; skipped");
        return;
    };
    let _careers = crate::CAREERS_FOLDER
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let dir = careers_folder();
    let vfs = open_vfs(std::slice::from_ref(&root)).unwrap();
    let profile = save_profile(&vfs, SetRules::detect(&vfs).profile);
    let data = CareerData::load(&vfs);

    // First patrol.
    let mut fe = front(&root, &dir);
    let out = run_script(
        &mut fe,
        &parse_script(START_CAREER).unwrap(),
        SIZE,
        |_, _| Ok(()),
    )
    .unwrap();
    let Some(Launch::Career(l1)) = out.launch else {
        panic!("no career launch: {:?}", out.actions);
    };
    let first = sail(Launch::Career(l1), &vfs, &dir);
    let save = {
        let mut saves: Vec<PathBuf> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .collect();
        saves.sort_by_key(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok());
        saves.pop().expect("a career save")
    };
    let p = first.player().unwrap();
    let crew = first.crew.get(p).expect("the career's crew aboard");
    let mut career = read_save(&save, &profile).unwrap();
    data.complete(&mut career);
    let ids: Vec<u32> = career.barracks.men.iter().map(|m| m.id).collect();
    assert!(
        crew.members.iter().all(|m| ids.contains(&m.roster_slot)),
        "the boat's crew is the career's men"
    );
    assert_eq!(career.patrols.len(), 1);

    // Renown to spend (the first patrol sank nothing).
    career.renown = 1.0e5;
    write_save(&save, &career, &profile).unwrap();
    let view = desk::dockyard(&data, &career);
    let (cat, row, key) = view.tabs[4]
        .iter()
        .enumerate()
        .flat_map(|(c, k)| k.rows.iter().enumerate().map(move |(r, x)| (c, r, x)))
        .find(|(_, _, r)| r.refusal.is_none() && !r.fitted)
        .map(|(c, r, x)| (c, r, x.key.clone()))
        .expect("a system to buy");
    let Some(Item::Equip(bought)) = parse_item(&key) else {
        panic!("{key}");
    };
    println!("buying {key} (equipment category {cat}, row {row})");

    // The office: UBOAT, Equipment, the category and the row, Confirm.
    fe.after_patrol(Some(&save));
    let script = format!(
        "key:escape; click:UBoat; click:Equip; row:List:{cat}; row:ListWeapons:{row}; click:Validate"
    );
    let out = run_script(
        &mut fe,
        &parse_script(&script).unwrap(),
        SIZE,
        |_, _| Ok(()),
    )
    .unwrap();
    assert_eq!(fe.stack.current(), "uboat", "{:?}", out.actions);
    let career = read_save(&save, &profile).unwrap();
    assert!(
        Slot::ALL.iter().any(|s| career.fit.get(*s) == Some(bought)),
        "{key} bought: {:?}",
        career.fit
    );
    assert!(career.renown < 1.0e5);

    // Second patrol: the boat carries it.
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
    let second = sail(Launch::Career(l2), &vfs, &dir);
    let fit = second.fit.as_ref().expect("the career's fit on the boat");
    assert!(Slot::ALL.iter().any(|s| fit.get(*s) == Some(bought)));
    assert_eq!(
        second.snorkel_fitted(second.player().unwrap()),
        fit.has(Slot::Snorkel)
    );
    let career = read_save(&save, &profile).unwrap();
    assert_eq!(career.patrols.len(), 2);
    assert!(Slot::ALL.iter().any(|s| career.fit.get(*s) == Some(bought)));
    println!(
        "two patrols; {} fitted; renown {:.0}; {} log entries",
        bought,
        career.renown,
        career.log.len()
    );
    if std::env::var_os("OPENSH_CONFIG").is_none() {
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// The office's answers in every set: an approved transfer says so in the set's own words; a
/// boat that has lost her officers stays in base, and the men in base who cost nothing make her
/// fit to leave.
#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_refit_the_desk_answers_in_the_sets_words() {
    use opensh_campaign::barracks::Group;
    use opensh_campaign::career::TOP_RANK;
    use opensh_ui::screens::career_desk::{CareerDesk, CrewOrder};
    for (label, vfs) in opensh_testkit::data_sets() {
        let id = SetRules::detect(&vfs).profile;
        let profile = save_profile(&vfs, id);
        let data = CareerData::load(&vfs);
        let menu = vfs.read("data/Menu/en_menu.txt").expect("menu strings");
        let strings = opensh_formats::menu::StringTable::parse(&menu);
        let mut career = data
            .new_career("Test", 0, 0, Vec::new(), 3)
            .expect("a career");
        // The top rank transfers without a waiting period.
        (career.rank, career.renown) = (TOP_RANK, 0.0);
        let to = data.transfer_targets(&career)[0];
        let dir =
            std::env::temp_dir().join(format!("opensh-desk-test-{label}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("desk.career");
        write_save(&path, &career, &profile).unwrap();
        let desk = desk::GameDesk::new(&vfs, id).unwrap();
        let said = desk.transfer(&path, to).expect("approved");
        let text = said.string.and_then(|s| strings.get(s)).unwrap_or_default();
        assert!(
            text.to_lowercase().contains("approved"),
            "{label}: {:?} {text}",
            said.string
        );
        assert_eq!(desk.may_sail(&path), Ok(()), "{label}");
        let mut career = read_save(&path, &profile).unwrap();
        assert_eq!(career.flotilla, to, "{label}");
        career.barracks.men.retain(|m| m.group() != Group::Officer);
        career.sync_crew_count();
        write_save(&path, &career, &profile).unwrap();
        let short = desk.may_sail(&path).unwrap_err();
        assert_eq!(short.string, Some(417), "{label}");
        let ashore = desk.barracks(&path).expect("the barracks").recruits;
        for m in ashore
            .iter()
            .filter(|m| m.group == 2 && m.price == Some(0.0))
        {
            if desk.may_sail(&path).is_err() {
                desk.crew(&path, CrewOrder::Enlist(m.id)).unwrap();
            }
        }
        assert_eq!(desk.may_sail(&path), Ok(()), "{label}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
