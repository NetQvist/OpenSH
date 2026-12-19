//! Patrol saves of the simulation over real data (`opensh_sim::save`): a scenario run for a
//! while, saved to text, restored into the same scenario rebuilt, compared table by table
//! and run on side by side. Ignored by default; run from `src/` with
//! `cargo test -p opensh-sim --release --test real_save -- --ignored --nocapture` (all three
//! of `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX` set).

use std::time::Instant;

use opensh_save::SaveDoc;
use opensh_sim::command::{Command, EngineOrder, Order};
use opensh_sim::data::UnitCatalog;
use opensh_sim::mission::{self, mis};
use opensh_sim::save::{self, RestoreData};
use opensh_sim::sensors::periscope::Scope;
use opensh_sim::{SimState, Snapshot, UnitId, step};
use opensh_testkit::par_sets;
use opensh_vfs::Vfs;

/// The player's orders by second: ahead standard, a turn, periscope depth and the
/// periscope up, a torpedo, flank speed, a crash dive (so physics, crew orders, weapons,
/// a torpedo in the water, sensors and the AI's reactions all have state).
fn orders_at(second: u64, boat: UnitId) -> Vec<Order> {
    let c = match second {
        1 => vec![Command::Telegraph(EngineOrder::Standard)],
        20 => vec![Command::Course(1.0)],
        40 => vec![Command::Depth(12.0)],
        90 => vec![Command::Periscope {
            scope: Scope::Attack,
            extension: 1.0,
        }],
        120 => vec![Command::Fire {
            tube: 0,
            course: 0.8,
            depth: 3.0,
            speed_setting: 0,
        }],
        150 => vec![Command::Telegraph(EngineOrder::Flank)],
        200 => vec![Command::CrashDive],
        _ => Vec::new(),
    };
    c.into_iter()
        .map(|command| Order {
            unit: boat,
            command,
        })
        .collect()
}

/// Runs `seconds` more with the scripted orders.
fn run(state: &mut SimState, seconds: u64) {
    let mut events = Vec::new();
    let tps = u64::from(opensh_sim::TICKS_PER_SECOND);
    let end = state.tick.0 + seconds * tps;
    while state.tick.0 < end {
        let orders = match state.player() {
            Some(boat) if state.tick.0.is_multiple_of(tps) => orders_at(state.tick.0 / tps, boat),
            _ => Vec::new(),
        };
        step(state, &orders, &mut events);
    }
}

/// Saves `a`, restores into `rebuild()`, checks every table, runs both `after` seconds
/// and compares the snapshots. Returns the save's size in bytes.
fn check(
    label: &str,
    a: &mut SimState,
    rebuild: impl FnOnce() -> SimState,
    data: &RestoreData,
    after: u64,
) -> usize {
    let t = Instant::now();
    let mut doc = SaveDoc::new();
    save::save(a, &mut doc);
    let text = doc.to_text();
    let saved = t.elapsed();
    let mut b = rebuild();
    let t = Instant::now();
    let doc = SaveDoc::parse(&text).unwrap();
    let parsed = t.elapsed();
    save::restore(&mut b, &doc, Some(data)).unwrap_or_else(|e| panic!("{label}: {e}"));
    let restored = t.elapsed();
    // The run that goes on meets what a load re-makes on purpose (`documentation/saves.md`).
    a.apply_load_resets();
    let diff = save::differences(a, &b);
    assert!(
        diff.is_empty(),
        "{label}: restored state differs:\n{}",
        diff.join("\n")
    );
    // A save of the restored state is a save of the one that goes on, both past the
    // load's resets (the sweeping beams and the crush-depth spread are saved for a load in
    // step, `save::restore_in_step`).
    let mut again = SaveDoc::new();
    save::save(&b, &mut again);
    let mut reset = SaveDoc::new();
    save::save(a, &mut reset);
    assert!(
        again.to_text() == reset.to_text(),
        "{label}: a save of the restored state is not the same text"
    );
    run(a, after);
    run(&mut b, after);
    let diff = save::differences(a, &b);
    assert!(
        diff.is_empty(),
        "{label}: the runs part after the load:\n{}",
        diff.join("\n")
    );
    assert_eq!(
        format!("{:?}", Snapshot::capture(a)),
        format!("{:?}", Snapshot::capture(&b)),
        "{label}: snapshots differ"
    );
    eprintln!(
        "{label}: {} units, save {} KB in {saved:.1?}, restored in {restored:.1?} (parsed in {parsed:.1?})",
        a.units.len(),
        text.len() / 1024
    );
    text.len()
}

/// The built-in escort scenario (the boat, a merchant, a corvette): the boat fires on the
/// merchant and crash-dives; saved at 360 s, submerged, with the escort hunting it (where
/// saves broke in the original, the observer 2026-12-13), then run 180 s more.
#[test]
#[ignore]
fn real_save_escort_scenario_resumes_identically() {
    par_sets(|set, vfs| {
        let catalog = UnitCatalog::build(vfs);
        let build = || {
            opensh_sim::asw::slice_escort_scenario(vfs, 11)
                .unwrap()
                .state
        };
        let mut a = build();
        run(&mut a, 360);
        let boat = a.player().unwrap();
        let depth = a.bodies[boat.index()].depth();
        let hunting = a
            .ids()
            .filter_map(|id| a.asw.escort(id))
            .any(|e| e.mode != opensh_sim::asw::EscortMode::Patrol);
        eprintln!("{set} escort at the save: depth {depth:.0} m, escort hunting {hunting}");
        assert!(depth > 5.0, "{set}: the boat should be submerged");
        let data = RestoreData {
            vfs,
            catalog: &catalog,
            date: 19410601,
        };
        check(&format!("{set} escort"), &mut a, build, &data, 180);
    });
}

/// The first single mission with groups: loaded, its groups added after 60 s (as the
/// campaign streams traffic in), run to 300 s, saved and restored (the added units and
/// their classes come back through the catalogue), run 120 s more.
#[test]
#[ignore]
fn real_save_single_mission_with_joined_groups_resumes_identically() {
    par_sets(|set, vfs| {
        let catalog = UnitCatalog::build(vfs);
        let Some((path, file)) = single_missions(vfs).into_iter().find_map(|p| {
            let f = mis::parse(&vfs.read(&p).ok()?).ok()?;
            (!f.groups.is_empty() && f.all_units().any(|u| u.commander)).then_some((p, f))
        }) else {
            eprintln!("{set}: no single mission with groups and a player");
            return;
        };
        let date = u32::try_from(file.header.date_code()).unwrap_or(0);
        let build = || {
            mission::load_mission_with(vfs, &catalog, &path, 3)
                .unwrap()
                .state
        };
        let mut a = build();
        run(&mut a, 60);
        for g in &file.groups {
            mission::spawn_group(&mut a, vfs, &catalog, g, date);
        }
        run(&mut a, 240);
        let data = RestoreData {
            vfs,
            catalog: &catalog,
            date,
        };
        check(&format!("{set} {path}"), &mut a, build, &data, 120);
    });
}

/// Groups that join long after the scenario's date (a patrol's traffic streams in days
/// later) carry the fit of their joining date; the restore into a scenario of the start date
/// rebuilds the same fits (the date is saved with the unit). The group is one of the
/// missions' whose guns differ between the two dates (OAE has such classes).
#[test]
#[ignore]
fn real_save_groups_joined_at_a_later_date_keep_their_fit() {
    const EARLY: u32 = 19400601;
    const LATE: u32 = 19440601;
    par_sets(|set, vfs| {
        let catalog = UnitCatalog::build(vfs);
        let missions = single_missions(vfs);
        let Some((path, _)) = missions.iter().find_map(|p| {
            let f = mis::parse(&vfs.read(p).ok()?).ok()?;
            (!f.groups.is_empty() && f.all_units().any(|u| u.commander)).then_some((p.clone(), f))
        }) else {
            return;
        };
        let build = || {
            mission::load_mission_with(vfs, &catalog, &path, 3)
                .unwrap()
                .state
        };
        // The first group whose mounts differ between the two dates.
        let mut probe = build();
        let mut found = None;
        'scan: for m in &missions {
            let Some(f) = vfs.read(m).ok().and_then(|b| mis::parse(&b).ok()) else {
                continue;
            };
            for g in &f.groups {
                let (a, _) = mission::spawn_group(&mut probe, vfs, &catalog, g, EARLY);
                let (b, _) = mission::spawn_group(&mut probe, vfs, &catalog, g, LATE);
                // A unit without a `CfgDate` (none, or stamped by `spawn_group`) joined with its joining date's fit.
                let undated = |ids: &[UnitId], d: u32| {
                    ids.iter()
                        .map(|i| probe.units[i.index()].fit_date.is_none_or(|f| f == d))
                        .collect::<Vec<_>>()
                };
                let differs = a.len() == b.len()
                    && (0..a.len()).any(|k| {
                        undated(&a, EARLY)[k]
                            && undated(&b, LATE)[k]
                            && probe.guns.mounts(a[k]).len() != probe.guns.mounts(b[k]).len()
                    });
                if differs {
                    found = Some(g.clone());
                    break 'scan;
                }
            }
        }
        let Some(group) = found else {
            // OAE's classes have dated gun sets.
            assert_ne!(set, "oae", "no group whose guns follow the joining date");
            return;
        };
        let mut a = build();
        run(&mut a, 30);
        mission::spawn_group(&mut a, vfs, &catalog, &group, LATE);
        run(&mut a, 30);
        let data = RestoreData {
            vfs,
            catalog: &catalog,
            date: EARLY,
        };
        check(&format!("{set} {path}"), &mut a, build, &data, 30);
    });
}

fn single_missions(vfs: &Vfs) -> Vec<String> {
    let mut v: Vec<String> = vfs
        .files_in("data/SingleMissions")
        .into_iter()
        .filter(|e| e.extension() == "mis")
        .map(|e| e.path.clone())
        .collect();
    v.sort();
    v
}

/// The busiest single mission (most units, its groups joined at once, a convoy in every
/// set): run 300 s, saved and restored, the save's size and times printed (the figures in
/// `documentation/saves.md`, "Size and speed"), run 60 s more side by side.
#[test]
#[ignore]
fn real_save_busy_convoy_size_and_time() {
    par_sets(|set, vfs| {
        let catalog = UnitCatalog::build(vfs);
        let Some((path, file)) = single_missions(vfs)
            .into_iter()
            .filter_map(|p| {
                let f = mis::parse(&vfs.read(&p).ok()?).ok()?;
                let player = f.all_units().any(|u| u.commander);
                player.then_some((p, f))
            })
            .max_by_key(|(_, f)| f.all_units().count())
        else {
            return;
        };
        let date = u32::try_from(file.header.date_code()).unwrap_or(0);
        let build = || {
            mission::load_mission_with(vfs, &catalog, &path, 5)
                .unwrap()
                .state
        };
        let mut a = build();
        for g in &file.groups {
            mission::spawn_group(&mut a, vfs, &catalog, g, date);
        }
        run(&mut a, 300);
        let data = RestoreData {
            vfs,
            catalog: &catalog,
            date,
        };
        check(&format!("{set} busiest {path}"), &mut a, build, &data, 60);
    });
}
