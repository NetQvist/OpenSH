//! Real-data tests: every single mission of the data sets named by
//! `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX` parses and loads. Ignored by default;
//! run from `src/` with
//! `cargo test -p opensh-sim --release --test real_missions -- --ignored --nocapture`.

use std::collections::BTreeMap;
use std::time::Instant;

use opensh_sim::mission::{self, mis};
use opensh_testkit::data_sets;
use opensh_vfs::Vfs;

fn single_missions(vfs: &Vfs) -> Vec<String> {
    vfs.files_in("data/SingleMissions")
        .into_iter()
        .filter(|e| e.extension() == "mis")
        .map(|e| e.path.clone())
        .collect()
}

#[test]
#[ignore]
fn real_missions_slow_single_all_load() {
    opensh_testkit::par_sets(|label, vfs| {
        let start = Instant::now();
        let paths = single_missions(vfs);
        let catalog = opensh_sim::data::UnitCatalog::build(vfs);
        let (mut spawned, mut skipped, mut with_player, mut with_crew) = (0, 0, 0, 0);
        let mut missing: BTreeMap<String, usize> = BTreeMap::new();
        let mut ignored: BTreeMap<String, usize> = BTreeMap::new();
        let (mut unsupported, mut out_of_service, mut delayed, mut malformed) = (0, 0, 0, 0);
        let loads = opensh_testkit::par_map(&paths, |path| {
            let s = mission::load_mission_with(vfs, &catalog, path, 1)
                .unwrap_or_else(|e| panic!("{label} {path}: {e}"));
            assert!(
                s.state.bodies.iter().all(|b| b.position.is_finite()),
                "{label} {path}"
            );
            let player = s.state.player();
            let crewed = player.is_some_and(|p| s.state.crew.get(p).is_some());
            (s.report, player.is_some(), crewed)
        });
        for (r, has_player, crewed) in &loads {
            spawned += r.spawned;
            skipped += r.skipped();
            unsupported += r.unsupported;
            out_of_service += r.out_of_service;
            delayed += r.delayed;
            malformed += r.malformed;
            for (k, v) in &r.missing_classes {
                *missing.entry(k.clone()).or_default() += v;
            }
            for (k, v) in &r.ignored_sections {
                *ignored.entry(k.clone()).or_default() += v;
            }
            if *has_player {
                with_player += 1;
                with_crew += usize::from(*crewed);
            }
        }
        println!(
            "{label}: {} single missions in {:.2?}; {with_player} with a player boat ({with_crew} with a crew); units spawned {spawned}, skipped {skipped} (missing class {}, unsupported type {unsupported}, out of service {out_of_service}, delayed {delayed}, malformed {malformed}); {} distinct classes missing; ignored sections {ignored:?}",
            paths.len(),
            start.elapsed(),
            missing.values().sum::<usize>(),
            missing.len(),
        );
        assert!(!paths.is_empty(), "{label}: no single missions");
    });
}

/// Per-mission overview (player class, unit counts by class) for choosing slice missions,
/// plus waypoint statistics behind the loader's rules (speed 0, loop targets).
#[test]
#[ignore]
fn real_missions_single_overview() {
    for (label, vfs) in data_sets() {
        let (mut wps, mut zero_speed, mut loops, mut loop_zero, mut loop_max_eq_count) =
            (0, 0, 0, 0, 0);
        for path in single_missions(&vfs) {
            let f = mis::parse(&vfs.read(&path).unwrap()).unwrap();
            let player = f
                .all_units()
                .find(|u| u.commander)
                .map_or("-", |u| u.class.as_str());
            let mut classes: BTreeMap<&str, usize> = BTreeMap::new();
            for u in f.all_units() {
                *classes.entry(u.class.as_str()).or_default() += 1;
                if (0..200).contains(&u.type_code) {
                    let n = u.waypoints.len() as i64;
                    for w in &u.waypoints {
                        wps += 1;
                        if w.speed_kn <= 0.0 {
                            zero_speed += 1;
                        }
                        if let Some(l) = w.loop_to {
                            loops += 1;
                            if l == 0 {
                                loop_zero += 1;
                            }
                            if l == n {
                                loop_max_eq_count += 1;
                            }
                        }
                    }
                }
            }
            println!(
                "{label} | {path} | {}-{:02} | player {player} | {} units {classes:?} | {} objectives",
                f.header.year,
                f.header.month,
                f.all_units().count(),
                f.objectives.len()
            );
        }
        println!(
            "{label}: ship waypoints {wps}, speed <= 0: {zero_speed}; loops {loops} (to 0: {loop_zero}, to the waypoint count: {loop_max_eq_count})"
        );
    }
}

/// The slice scenario on real data: the player's Type VIIC has its 1941 fit, 4 bow and 1
/// stern tube, all loaded.
#[test]
#[ignore]
fn real_missions_slice_player_tubes() {
    for (label, vfs) in data_sets() {
        let s = mission::slice_scenario(&vfs, 1).unwrap();
        let player = s.state.player().unwrap();
        let tubes = s.state.weapons.tubes(player);
        println!("{label}: slice player tubes {tubes:?}");
        assert_eq!(tubes.len(), 5, "{label}");
        assert_eq!(tubes.iter().filter(|t| t.stern).count(), 1, "{label}");
        assert!(tubes.iter().all(|t| t.loaded.is_some()), "{label}");
    }
}

/// The loading steps after spawning (`mission::finish_scenario`): the slice player gets a
/// crew, the data's Normal realism preset and its sensor fit; prints the crew efficiency per
/// system and the preset's realism percentage.
#[test]
#[ignore]
fn real_missions_slice_wired() {
    use opensh_sim::crew::{self, System};
    use opensh_sim::realism::{Preset, RealismSettings};
    for (label, vfs) in data_sets() {
        let s = mission::slice_scenario(&vfs, 1).unwrap();
        let state = &s.state;
        let player = state.player().unwrap();
        assert!(
            state.crew.get(player).is_some(),
            "{label}: slice player crew"
        );
        assert!(
            state.sensors.acoustic.hydrophone(player).is_some(),
            "{label}: hydrophone fitted"
        );
        let settings = RealismSettings::load(&vfs).unwrap();
        assert_eq!(state.realism, settings.preset(Preset::Normal), "{label}");
        let systems = [
            System::Propulsion,
            System::Diving,
            System::Steering,
            System::BowReload,
            System::SternReload,
            System::Lookouts,
            System::Hydrophone,
            System::Repair,
        ];
        let eff: Vec<_> = systems
            .iter()
            .map(|&sys| (sys, crew::efficiency(state, player, sys)))
            .collect();
        println!(
            "{label}: slice crew efficiency {eff:?}; Normal realism {} % (Hard {} %, Realistic {} %)",
            settings
                .preset(Preset::Normal)
                .percentage(&settings.weights),
            settings.preset(Preset::Hard).percentage(&settings.weights),
            settings
                .preset(Preset::Realistic)
                .percentage(&settings.weights),
        );
        let c = state.crew.get(player).unwrap();
        for comp in opensh_sim::crew::Compartment::ALL {
            println!(
                "{label}:   {comp:?} slots {} men {} {:?}",
                c.layout.capacity(comp),
                c.members_in(comp).len(),
                c.status(comp)
            );
        }
        // The boat can move and steer at the start. Torpedo rooms and the damage-control
        // team may start below Minimal (OAE rosters keep the torpedo men in the quarters):
        // the player mans them.
        for (sys, e) in &eff {
            if matches!(sys, System::Propulsion | System::Diving | System::Steering) {
                assert!(*e > 0.0, "{label}: {sys:?} unmanned at the start");
            }
        }
        let snap = opensh_sim::Snapshot::capture(state);
        let p = snap.player.unwrap();
        assert!(p.tubes.iter().all(|t| t.guidance.is_some()), "{label}");
        assert_eq!(p.realism, state.realism);
        let mut run = s.state.clone();
        let mut ev = Vec::new();
        for _ in 0..60 * 20 {
            opensh_sim::step(&mut run, &[], &mut ev);
        }
        // The start watch stays on the bridge (the roster also mans the guns) and sights
        // the merchant 3 km off.
        assert!(
            crew::efficiency(&run, player, System::Lookouts) > 0.0,
            "{label}"
        );
        assert_eq!(run.sensors.contacts_of(player).len(), 1, "{label}");
        let escort = opensh_sim::asw::slice_escort_scenario(&vfs, 1).unwrap();
        let ep = escort.state.player().unwrap();
        assert!(
            escort.state.crew.get(ep).is_some(),
            "{label}: escort slice crew"
        );
    }
}

/// Campaign streaming: a mission's groups added to a running scenario (`spawn_group`) get
/// new ids after the existing ones, routes and fits; removing them (`remove_units`) keeps
/// every id stable and the run deterministic.
#[test]
#[ignore]
fn real_missions_spawn_and_remove_groups() {
    for (set, vfs) in data_sets() {
        let catalog = opensh_sim::data::UnitCatalog::build(&vfs);
        let Some((path, file)) = single_missions(&vfs).into_iter().find_map(|p| {
            let f = mis::parse(&vfs.read(&p).ok()?).ok()?;
            (!f.groups.is_empty()).then_some((p, f))
        }) else {
            continue;
        };
        let date = u32::try_from(file.header.date_code()).unwrap();
        let run = || {
            let mut sc = mission::load_mission_with(&vfs, &catalog, &path, 5).unwrap();
            let before = sc.state.units.len();
            let mut added = Vec::new();
            for g in &file.groups {
                let (ids, _) = mission::spawn_group(&mut sc.state, &vfs, &catalog, g, date);
                added.extend(ids);
            }
            assert!(added.iter().all(|id| id.index() >= before));
            let mut events = Vec::new();
            for _ in 0..200 {
                opensh_sim::step(&mut sc.state, &[], &mut events);
            }
            mission::remove_units(&mut sc.state, &added);
            for _ in 0..200 {
                opensh_sim::step(&mut sc.state, &[], &mut events);
            }
            let snap = opensh_sim::Snapshot::capture(&sc.state);
            assert!(added.iter().all(|id| snap.unit(*id).is_none()));
            assert!(!events.iter().any(|e| matches!(e.kind,
                opensh_sim::SimEventKind::Sunk { unit } if added.contains(&unit))));
            (before, added.len(), format!("{:?}", sc.state.bodies))
        };
        let (before, added, a) = run();
        let (_, _, b) = run();
        eprintln!("{set}: {path}: {before} units, {added} more from its groups; deterministic");
        assert!(added > 0);
        assert_eq!(a, b);
    }
}

/// The `Loadout` key of every single mission and campaign layer unit: how many units of
/// each kind name one, how many aircraft loadouts the class has (case-insensitive name
/// match) and the most common values.
#[test]
#[ignore]
fn real_missions_loadouts() {
    for (label, vfs) in data_sets() {
        let catalog = opensh_sim::data::UnitCatalog::build(&vfs);
        let mut paths = single_missions(&vfs);
        paths.extend(
            vfs.files_in("data/Campaigns")
                .into_iter()
                .filter(|e| e.extension() == "mis")
                .map(|e| e.path.clone()),
        );
        let mut by_kind: BTreeMap<&str, usize> = BTreeMap::new();
        let mut values: BTreeMap<String, usize> = BTreeMap::new();
        let (mut air_matched, mut air_unmatched) = (0, 0);
        let mut unmatched: BTreeMap<String, usize> = BTreeMap::new();
        let mut classes: BTreeMap<String, Option<opensh_sim::UnitClass>> = BTreeMap::new();
        for path in &paths {
            let Ok(bytes) = vfs.read(path) else { continue };
            let Ok(file) = mis::parse(&bytes) else {
                continue;
            };
            for u in file.all_units() {
                let Some(l) = &u.loadout else { continue };
                let kind = match u.type_code {
                    0..=199 => "ship",
                    200..=299 => "submarine",
                    300..=399 => "aircraft",
                    _ => "land/other",
                };
                *by_kind.entry(kind).or_default() += 1;
                *values.entry(format!("{kind}: {l}")).or_default() += 1;
                if kind != "aircraft" {
                    continue;
                }
                let class = classes
                    .entry(u.class.clone())
                    .or_insert_with(|| catalog.load(&vfs, &u.class).ok());
                let found = matches!(
                    class.as_ref().map(|c| &c.params),
                    Some(opensh_sim::state::ClassParams::Aircraft(p)) if p.loadout_named(l).is_some()
                );
                if found {
                    air_matched += 1;
                } else {
                    air_unmatched += 1;
                    *unmatched.entry(format!("{} / {l}", u.class)).or_default() += 1;
                }
            }
        }
        let mut top: Vec<(&String, &usize)> = values.iter().collect();
        top.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
        println!(
            "{label}: {} files; units with a Loadout by kind {by_kind:?}; {} distinct values; aircraft loadouts found in the class {air_matched}, not found {air_unmatched}",
            paths.len(),
            values.len()
        );
        for (v, n) in top.iter().take(25) {
            println!("  {n:5}  {v}");
        }
        for (v, n) in unmatched.iter().take(15) {
            println!("  not in class: {n:4}  {v}");
        }
        assert!(
            air_matched >= air_unmatched,
            "{label}: most aircraft loadouts resolve"
        );
    }
}

/// Every playable mission file with a script: single missions, the academy courses and the
/// multiplayer missions.
fn scripted_missions(vfs: &Vfs) -> Vec<String> {
    [
        "data/SingleMissions",
        "data/NavalAcademy",
        "data/MultiMissions",
    ]
    .iter()
    .flat_map(|root| vfs.files_in(root))
    .filter(|e| e.extension() == "mis")
    .map(|e| e.path.clone())
    .collect()
}

/// Every mission of every set loads with its script; every trigger, objective and event
/// kind is understood (the only unknown is listed: one multiplayer trigger with
/// `ObjState=-1`); names that resolve to nothing are listed, not fatal. Prints the kinds
/// with counts (`notes/formats/mis/overview.md`, "Mission script").
#[test]
#[ignore]
fn real_missions_slow_script_kinds() {
    use opensh_sim::mission::mis::{EventAction, ObjectiveKind, TriggerKind};
    opensh_testkit::par_sets(|label, vfs| {
        let catalog = opensh_sim::data::UnitCatalog::build(vfs);
        let paths = scripted_missions(vfs);
        let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
        let mut unknown: BTreeMap<String, usize> = BTreeMap::new();
        let mut unresolved: BTreeMap<String, usize> = BTreeMap::new();
        let mut dormant = 0;
        let per_mission = opensh_testkit::par_map(&paths, |path| {
            let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
            let f = mis::parse(&vfs.read(path).unwrap()).unwrap();
            for t in &f.triggers {
                let k = match &t.kind {
                    TriggerKind::ReachZone { .. } => "trigger 0 reach zone".to_string(),
                    TriggerKind::Time { .. } => "trigger 1 time".into(),
                    TriggerKind::Objective { state, .. } => {
                        format!("trigger 2 objective state {state}")
                    }
                    TriggerKind::UnitDestroyed { .. } => "trigger 3 unit destroyed".into(),
                    TriggerKind::ClassDestroyed { .. } => "trigger 4 class destroyed".into(),
                    TriggerKind::Tonnage { .. } => "trigger 5 tonnage".into(),
                    TriggerKind::Other(c) => format!("trigger {c} unknown"),
                };
                *kinds.entry(k).or_default() += 1;
            }
            for e in &f.events {
                let k = match &e.action {
                    EventAction::Message { .. } => "event 0 message".to_string(),
                    EventAction::Objective { command, .. } => {
                        format!("event 1 objective cmd {command}")
                    }
                    EventAction::Instance { command, .. } => {
                        format!("event 2 instance cmd {command}")
                    }
                    EventAction::Other(c) => format!("event {c} unknown"),
                };
                *kinds.entry(k).or_default() += 1;
            }
            for o in &f.objectives {
                let k = match &o.kind {
                    ObjectiveKind::DestroyClass { .. } => "objective 0 destroy class",
                    ObjectiveKind::ReachZone { .. } => "objective 1 reach zone",
                    ObjectiveKind::SinkTonnage { .. } => "objective 2 tonnage",
                    ObjectiveKind::Other(_) => "objective unknown",
                };
                *kinds
                    .entry(format!("{k}, type {}", o.importance))
                    .or_default() += 1;
            }
            let s = mission::load_mission_with(vfs, &catalog, path, 1)
                .unwrap_or_else(|e| panic!("{label} {path}: {e}"));
            let script = s.state.mission.as_deref().expect("a mission has a script");
            (
                kinds,
                script.dormant.len(),
                script.report.unknown_kinds.clone(),
                script.report.unresolved.clone(),
            )
        });
        for (k, d, unk, unres) in per_mission {
            for (name, n) in k {
                *kinds.entry(name).or_default() += n;
            }
            dormant += d;
            for (k, v) in &unk {
                *unknown.entry(k.clone()).or_default() += v;
            }
            for u in &unres {
                *unresolved.entry(u.clone()).or_default() += 1;
            }
        }
        println!(
            "{label}: {} missions with scripts; kinds {kinds:#?}",
            paths.len()
        );
        println!("{label}: dormant units/groups {dormant}; unknown {unknown:?}");
        println!("{label}: unresolved names {unresolved:#?}");
        assert!(
            unknown.keys().all(|k| k == "Trigger ObjState=-1"),
            "{label}: unknown kinds {unknown:?}"
        );
    });
}

/// Explosion hits from the player's torpedo on `target` until it sinks or `limit` seconds
/// pass; returns the mission events.
fn torpedo_until_sunk(
    state: &mut opensh_sim::SimState,
    target: opensh_sim::UnitId,
    limit: f64,
) -> Vec<opensh_sim::SimEvent> {
    use opensh_sim::{SimEvent, SimEventKind};
    let player = state.player().unwrap();
    let mut out = Vec::new();
    let mut events: Vec<SimEvent> = Vec::new();
    let end = state.tick.seconds() + limit;
    while state.tick.seconds() < end && state.units[target.index()].alive {
        events.clear();
        if state.tick.0.is_multiple_of(20 * 20) {
            let body = state.bodies[target.index()];
            let position = body.position + glam::DVec3::new(0.0, -4.0, 0.0);
            let tick = state.tick;
            let torpedo = player;
            for kind in [
                SimEventKind::TorpedoFired {
                    shooter: player,
                    torpedo,
                    tube: 0,
                    aimed: None,
                },
                SimEventKind::TorpedoHit {
                    torpedo,
                    target,
                    position,
                },
                SimEventKind::Explosion {
                    position,
                    strength: 2000.0,
                },
            ] {
                events.push(SimEvent { tick, kind });
            }
        }
        opensh_sim::step(state, &[], &mut events);
        out.extend(events.drain(..).filter(|e| {
            matches!(
                e.kind,
                SimEventKind::ObjectiveChanged { .. }
                    | SimEventKind::MissionStatusChanged { .. }
                    | SimEventKind::MissionMessage { .. }
            )
        }));
    }
    for _ in 0..20 {
        opensh_sim::step(state, &[], &mut events);
    }
    out
}

/// Two stock-mission games played headless: the battleship mission won by sinking the
/// objective's battleship with scripted torpedo hits, and lost by the boat being sunk.
/// Prints the debriefings.
#[test]
#[ignore]
fn real_missions_scripted_win_and_loss() {
    use opensh_sim::mission::debrief::Debriefing;
    use opensh_sim::mission::mis::ObjectiveKind;
    use opensh_sim::mission::script::{EndReason, MissionStatus, ObjectiveStatus};
    let path = "data/SingleMissions/English/Barham/Barham.mis";
    let mut played = 0;
    for (label, vfs) in data_sets() {
        if !vfs.exists(path) {
            println!("{label}: no {path}");
            continue;
        }
        // Win.
        let mut s = mission::load_mission(&vfs, path, 3).unwrap();
        let script = s.state.mission.as_deref().unwrap();
        let ObjectiveKind::DestroyClass { class, .. } = script.objectives[0].kind.clone() else {
            panic!("{label}: the battleship objective")
        };
        let target = s
            .state
            .ids()
            .find(|id| s.state.class_of(*id).name.eq_ignore_ascii_case(&class))
            .expect("the objective's battleship is in the mission");
        let ev = torpedo_until_sunk(&mut s.state, target, 3600.0);
        let d = Debriefing::of(&s.state, Some(EndReason::Quit)).unwrap();
        println!("{label} win:\n{}events {ev:?}", d.to_text());
        assert_eq!(d.status, MissionStatus::Accomplished, "{label}");
        assert_eq!(d.objectives[0].status, ObjectiveStatus::Complete);
        assert!(
            d.kills.iter().any(|k| k.unit == target),
            "{label}: credited"
        );
        assert!(
            d.player_tonnage() > 10_000.0,
            "{label}: a battleship's tons"
        );

        // Loss.
        let mut s = mission::load_mission(&vfs, path, 3).unwrap();
        let player = s.state.player().unwrap();
        let mut events = Vec::new();
        let mut n: u32 = 0;
        while s.state.units[player.index()].alive && n < 20 * 600 {
            if n.is_multiple_of(200) {
                let position = s.state.bodies[player.index()].position;
                events.push(opensh_sim::SimEvent {
                    tick: s.state.tick,
                    kind: opensh_sim::SimEventKind::Explosion {
                        position,
                        strength: 4000.0,
                    },
                });
            }
            opensh_sim::step(&mut s.state, &[], &mut events);
            n += 1;
        }
        opensh_sim::step(&mut s.state, &[], &mut events);
        let d = Debriefing::of(&s.state, None).unwrap();
        println!(
            "{label} loss after {:.0} s:\n{}",
            s.state.tick.seconds(),
            d.to_text()
        );
        assert_eq!(d.status, MissionStatus::BoatLost, "{label}");
        assert_eq!(d.end, Some(EndReason::BoatLost));
        played += 1;
    }
    if played == 0 {
        eprintln!("skipped: no data set with the mission");
    }
}

/// The stock air-cover mission: its time trigger (5 minutes) spawns the held-back air
/// groups; the units enter then and not before.
#[test]
#[ignore]
fn real_missions_spawn_event_enters_air_groups() {
    use opensh_sim::SimEventKind;
    let path = "data/SingleMissions/English/Malta/Malta.mis";
    for (label, vfs) in data_sets() {
        if !vfs.exists(path) {
            continue;
        }
        let mut s = mission::load_mission(&vfs, path, 1).unwrap();
        let held: usize = s
            .state
            .mission
            .as_deref()
            .unwrap()
            .dormant
            .iter()
            .map(|d| d.units.len())
            .sum();
        assert!(held > 0, "{label}: held-back units");
        let mut events = Vec::new();
        let mut entered = Vec::new();
        for _ in 0..(20 * 60 * 6) {
            events.clear();
            opensh_sim::step(&mut s.state, &[], &mut events);
            for e in &events {
                if let SimEventKind::MissionUnitsEntered { units } = &e.kind {
                    entered.push((e.tick.seconds(), units.len()));
                }
            }
        }
        println!("{label}: {held} units held back; entered {entered:?}");
        assert!(!entered.is_empty(), "{label}");
        assert!(
            entered.iter().all(|(t, _)| (*t - 300.0).abs() < 0.1),
            "{label}"
        );
    }
}

/// The English course mission of academy course `folder` (`Navigation`, ...), if the set
/// has it.
fn academy_course(vfs: &Vfs, folder: &str) -> Option<String> {
    vfs.files_in(&format!("data/NavalAcademy/{folder}/English"))
        .into_iter()
        .find(|e| e.extension() == "mis")
        .map(|e| e.path.clone())
}

/// The navigation course of every set played headless: the boat is put into each
/// objective's zone in turn; every objective completes in order, the course is
/// accomplished and its objectives' renown is the course's top `Basic.cfg` level (500);
/// the course's messages arrive. A second run loses the boat.
#[test]
#[ignore]
fn real_missions_academy_navigation_win_and_loss() {
    use opensh_sim::mission::debrief::Debriefing;
    use opensh_sim::mission::mis::ObjectiveKind;
    use opensh_sim::mission::script::{EndReason, MissionStatus, ObjectiveStatus};
    let mut played = 0;
    for (label, vfs) in data_sets() {
        let Some(path) = academy_course(&vfs, "Navigation") else {
            println!("{label}: no navigation course");
            continue;
        };
        let mut s = mission::load_mission(&vfs, &path, 1).unwrap();
        let player = s.state.player().expect("the course's boat");
        let zones: Vec<(usize, String)> = s
            .state
            .mission
            .as_deref()
            .unwrap()
            .objectives
            .iter()
            .enumerate()
            .filter_map(|(i, o)| match &o.kind {
                ObjectiveKind::ReachZone { zone } => Some((i, zone.clone())),
                _ => None,
            })
            .collect();
        assert!(!zones.is_empty(), "{label}: zone objectives");
        let mut events = Vec::new();
        for (i, zone) in &zones {
            let (centre, radius, heights) = s.state.mission.as_deref().unwrap().zone(zone).unwrap();
            assert!(radius > 0.0, "{label}: zone {zone}");
            // Inside the zone's height band (the submerged legs: -22..-6 m and deeper).
            let y = heights.map(|(lo, hi)| (lo.max(-100.0) + hi.min(100.0)) * 0.5);
            for _ in 0..40 {
                let body = &mut s.state.bodies[player.index()];
                body.position.x = centre.x;
                body.position.z = centre.z;
                if let Some(y) = y {
                    body.position.y = y;
                }
                events.clear();
                opensh_sim::step(&mut s.state, &[], &mut events);
            }
            let o = &s.state.mission.as_deref().unwrap().objectives[*i];
            assert_eq!(o.status, ObjectiveStatus::Complete, "{label}: {}", o.name);
        }
        // Let waiting messages arrive (surfaced: the boat can listen).
        for _ in 0..200 {
            events.clear();
            opensh_sim::step(&mut s.state, &[], &mut events);
        }
        let script = s.state.mission.as_deref().unwrap();
        let d = Debriefing::of(&s.state, Some(EndReason::Quit)).unwrap();
        println!(
            "{label} {path}: {} messages, events {:?}\n{}",
            script.messages.len(),
            script.events_run(),
            d.to_text()
        );
        assert_eq!(d.status, MissionStatus::Accomplished, "{label}");
        assert_eq!(d.renown, 500.0, "{label}: the course's top level");
        assert!(!script.messages.is_empty(), "{label}: the course talks");

        // Loss: the boat sunk by explosions on it.
        let mut s = mission::load_mission(&vfs, &path, 1).unwrap();
        let mut n: u32 = 0;
        while s.state.units[player.index()].alive && n < 20 * 600 {
            events.clear();
            if n.is_multiple_of(200) {
                let position = s.state.bodies[player.index()].position;
                events.push(opensh_sim::SimEvent {
                    tick: s.state.tick,
                    kind: opensh_sim::SimEventKind::Explosion {
                        position,
                        strength: 4000.0,
                    },
                });
            }
            opensh_sim::step(&mut s.state, &[], &mut events);
            n += 1;
        }
        events.clear();
        opensh_sim::step(&mut s.state, &[], &mut events);
        let d = Debriefing::of(&s.state, None).unwrap();
        assert_eq!(d.status, MissionStatus::BoatLost, "{label}");
        assert_eq!(d.end, Some(EndReason::BoatLost), "{label}");
        played += 1;
    }
    if played == 0 {
        eprintln!("skipped: no data set with the course");
    }
}

/// The convoy course of every set: every ship of the convoy sunk by scripted torpedo hits.
/// The objectives complete, every kill is the player's and carries its class renown;
/// in stock the objectives' renown and the kills' add up to the course's top
/// `Basic.cfg` level, 1645 (the evidence for the exam score,
/// `notes/content/rules/career.md`).
#[test]
#[ignore]
fn real_missions_academy_convoy_sunk() {
    use opensh_sim::mission::debrief::Debriefing;
    use opensh_sim::mission::script::{EndReason, ObjectiveStatus};
    use opensh_sim::state::{Side, UnitKind};
    for (label, vfs) in data_sets() {
        let Some(path) = academy_course(&vfs, "Convoy Attack") else {
            continue;
        };
        let mut s = mission::load_mission(&vfs, &path, 1).unwrap();
        let targets: Vec<opensh_sim::UnitId> = s
            .state
            .ids()
            .filter(|&id| {
                let u = &s.state.units[id.index()];
                // Neutral where the course is dated before the war.
                u.kind == UnitKind::Ship && u.side != Side::Axis && !u.player
            })
            .collect();
        // Every ship hit at once, every 20 s, until all are down or 30 minutes pass.
        let t0 = Instant::now();
        let player = s.state.player().unwrap();
        let mut events: Vec<opensh_sim::SimEvent> = Vec::new();
        let end = s.state.tick.seconds() + 1800.0;
        while s.state.tick.seconds() < end && targets.iter().any(|t| s.state.units[t.index()].alive)
        {
            events.clear();
            if s.state.tick.0.is_multiple_of(20 * 20) {
                let tick = s.state.tick;
                for &target in &targets {
                    if !s.state.units[target.index()].alive {
                        continue;
                    }
                    let position =
                        s.state.bodies[target.index()].position + glam::DVec3::new(0.0, -4.0, 0.0);
                    for kind in [
                        opensh_sim::SimEventKind::TorpedoFired {
                            shooter: player,
                            torpedo: player,
                            tube: 0,
                            aimed: None,
                        },
                        opensh_sim::SimEventKind::TorpedoHit {
                            torpedo: player,
                            target,
                            position,
                        },
                        opensh_sim::SimEventKind::Explosion {
                            position,
                            strength: 2000.0,
                        },
                    ] {
                        events.push(opensh_sim::SimEvent { tick, kind });
                    }
                }
            }
            opensh_sim::step(&mut s.state, &[], &mut events);
        }
        for _ in 0..20 {
            events.clear();
            opensh_sim::step(&mut s.state, &[], &mut events);
        }
        let d = Debriefing::of(&s.state, Some(EndReason::Quit)).unwrap();
        let awards: f64 = d.kill_awards.iter().sum();
        println!(
            "{label} {path}: {} ships, {} sunk by the player in {:.1?}; objectives {:.0} + kills {:.0} = {:.0}\n{}",
            targets.len(),
            d.kills.len(),
            t0.elapsed(),
            d.renown,
            awards,
            d.renown + awards,
            d.to_text()
        );
        assert!(!d.kills.is_empty(), "{label}");
        assert_eq!(d.kills.len(), d.kill_awards.len());
        assert!(
            d.kill_awards.iter().all(|a| *a > 0.0),
            "{label}: class renown"
        );
        assert!(
            d.objectives
                .iter()
                .filter(|o| o.primary)
                .all(|o| o.status == ObjectiveStatus::Complete),
            "{label}: primaries"
        );
        if label == "stock" && d.kills.len() == targets.len() {
            assert_eq!(d.renown + awards, 1645.0, "{label}: the course's top level");
        }
    }
}

/// A player submarine that starts submerged starts at her `Height` on the gauge (the
/// keel): the stock single mission with `Height=-12` starts the boat at about 12 m on the
/// gauge, and her helm holds that depth.
#[test]
#[ignore]
fn real_missions_submerged_start_on_the_gauge() {
    let Some((_, vfs)) = data_sets().into_iter().find(|(l, _)| *l == "stock") else {
        return;
    };
    let catalog = opensh_sim::data::UnitCatalog::build(&vfs);
    let mut seen = 0;
    for path in single_missions(&vfs) {
        let Ok(s) = mission::load_mission_with(&vfs, &catalog, &path, 1) else {
            continue;
        };
        let Some(id) = s.state.player() else { continue };
        let body = s.state.bodies[id.index()];
        let opensh_sim::state::ClassParams::Submarine(p) =
            &s.state.classes[s.state.units[id.index()].class.0 as usize].params
        else {
            continue;
        };
        if body.position.y > -0.5 {
            continue;
        }
        let keel = p.keel_depth(&body);
        let bytes = vfs.read(&path).expect("mission");
        let file = mis::parse(&bytes).expect("parse");
        let heights: Vec<f64> = file
            .groups
            .iter()
            .flat_map(|g| g.units.iter())
            .chain(file.units.iter())
            .filter(|u| u.height < 0.0)
            .map(|u| -u.height)
            .collect();
        assert!(
            heights.iter().any(|h| (h - keel).abs() < 0.01),
            "keel {keel:.2} m, heights {heights:?}"
        );
        seen += 1;
    }
    println!("{seen} missions start the player submerged");
    assert!(seen > 0);
}

/// Every mission file of every set except the campaign layers (single missions, academy
/// courses, multiplayer missions, the museum's and the menus' scenes).
fn every_mission(vfs: &Vfs) -> Vec<String> {
    vfs.files_in("data")
        .into_iter()
        .filter(|e| e.extension() == "mis")
        .map(|e| e.path.clone())
        .filter(|p| !p.to_ascii_lowercase().starts_with("data/campaigns/"))
        .collect()
}

/// Every mission of all three sets parses and loads with every key and section either
/// taken by the loader or listed with its reason in `mis::UNAPPLIED` (none left
/// unexplained). Prints per set: the keys taken but not applied, the script's parts by
/// kind (all handled), the triggers no event waits for, names that resolve to nothing,
/// and the units placed by a random radius, leaving at their last waypoint or waiting for
/// their entry time (`notes/formats/mis/sections.md`, "Mission script survey").
#[test]
#[ignore]
fn real_missions_slow_keys_explained() {
    opensh_testkit::par_sets(|label, vfs| {
        let catalog = opensh_sim::data::UnitCatalog::build(vfs);
        let paths = every_mission(vfs);
        let mut explained: BTreeMap<String, usize> = BTreeMap::new();
        let mut unexplained: BTreeMap<String, usize> = BTreeMap::new();
        let mut unreferenced = 0;
        let mut unresolved = 0;
        let mut unknown = 0;
        let (mut scattered, mut leaving, mut delayed) = (0, 0, 0);
        let mut parts: BTreeMap<&str, usize> = BTreeMap::new();
        let per_mission = opensh_testkit::par_map(&paths, |path| {
            let f = mis::parse(&vfs.read(path).unwrap()).unwrap_or_else(|e| panic!("{path}: {e}"));
            let keys: Vec<(String, usize)> = f
                .unread_keys
                .iter()
                .chain(&f.ignored)
                .map(|(k, n)| (k.clone(), *n))
                .collect();
            let counts = [
                f.objectives.len(),
                f.zones.len(),
                f.triggers.len(),
                f.events.len(),
            ];
            let s = mission::load_mission_with(vfs, &catalog, path, 1)
                .unwrap_or_else(|e| panic!("{label} {path}: {e}"));
            let script = s.state.mission.as_deref().expect("a mission has a script");
            (
                keys,
                counts,
                [s.report.scattered, s.report.leave_at_end, s.report.delayed],
                [
                    script.report.unreferenced_triggers.len(),
                    script.report.unresolved.len(),
                    script.report.unknown_kinds.values().sum::<usize>(),
                ],
            )
        });
        for (keys, counts, loaded, script) in per_mission {
            for (k, n) in keys {
                let into = if mis::unapplied_reason(&k).is_some() {
                    &mut explained
                } else {
                    &mut unexplained
                };
                *into.entry(k).or_default() += n;
            }
            *parts.entry("objectives").or_default() += counts[0];
            *parts.entry("zones").or_default() += counts[1];
            *parts.entry("triggers").or_default() += counts[2];
            *parts.entry("events").or_default() += counts[3];
            scattered += loaded[0];
            leaving += loaded[1];
            delayed += loaded[2];
            unreferenced += script[0];
            unresolved += script[1];
            unknown += script[2];
        }
        println!(
            "{label}: {} missions; parts {parts:?}; unknown kinds {unknown}; unresolved names {unresolved}; triggers no event waits for {unreferenced}",
            paths.len()
        );
        println!(
            "{label}: units placed by a radius {scattered}, leaving at their last waypoint {leaving}, held back (delay, spawn event, entry time) {delayed}"
        );
        println!("{label}: known, not applied here {explained:#?}");
        assert!(!paths.is_empty(), "{label}: no missions");
        assert!(
            unexplained.is_empty(),
            "{label}: keys or sections not explained {unexplained:?}"
        );
    });
}

/// Every mission of the three sets: the AI units carry their `CfgDate` as their fit date,
/// brought up to at most 180 days before the start, the player's boat never; the wingmen of
/// air groups
/// (`Category=1`) without waypoints of their own fly their leader's route
/// (`documentation/simulation/missions.md`, "Fit date" and "Air groups").
#[test]
#[ignore]
fn real_missions_slow_fit_dates_and_air_groups() {
    opensh_testkit::par_sets(|label, vfs| {
        let catalog = opensh_sim::data::UnitCatalog::build(vfs);
        let (mut dated, mut earlier, mut ai, mut wingmen, mut flying) = (0, 0, 0, 0, 0);
        let paths = every_mission(vfs);
        let per_mission = opensh_testkit::par_map(&paths, |path| {
            let (mut dated, mut earlier, mut ai, mut wingmen, mut flying) = (0, 0, 0, 0, 0);
            let f = mis::parse(&vfs.read(path).unwrap()).unwrap();
            let s = mission::load_mission_with(vfs, &catalog, path, 1)
                .unwrap_or_else(|e| panic!("{label} {path}: {e}"));
            let st = &s.state;
            let date = f.header.year as u32 * 10_000 + f.header.month * 100 + f.header.day;
            let day = |d: u32| {
                opensh_core::calendar::days_from_civil(
                    i64::from(d / 10_000),
                    d / 100 % 100,
                    d % 100,
                )
            };
            for id in st.ids() {
                let u = &st.units[id.index()];
                if u.player {
                    assert_eq!(u.fit_date, None, "{label} {path}: the player's boat");
                    continue;
                }
                ai += 1;
                let d = u.fit_date.expect("every AI unit's fit is dated");
                let own = f
                    .all_units()
                    .any(|m| m.name == u.name && m.cfg_date == Some(d));
                dated += usize::from(own);
                earlier += usize::from(d < date);
                assert!(
                    own || (d >= 19_380_101 && (0..=180).contains(&(day(date) - day(d)))),
                    "{label} {path}: {} fitted for {d}, neither its CfgDate nor in the half \
                     year before the start",
                    u.name
                );
                assert!(
                    day(date) - day(d) <= 180,
                    "{label} {path}: {} fitted for {d}",
                    u.name
                );
            }
            for g in f.groups.iter().filter(|g| g.category == mis::AIR_CATEGORY) {
                let lead = g.command_index();
                if g.units[lead].waypoints.is_empty() {
                    continue;
                }
                for (i, m) in g.units.iter().enumerate() {
                    if i == lead || !m.waypoints.is_empty() {
                        continue;
                    }
                    let Some(id) = st.ids().find(|id| st.units[id.index()].name == m.name) else {
                        continue;
                    };
                    if st.units[id.index()].kind != opensh_sim::UnitKind::Aircraft {
                        continue;
                    }
                    wingmen += 1;
                    flying +=
                        usize::from(st.air.route(id).is_some_and(|r| !r.waypoints.is_empty()));
                }
            }
            [dated, earlier, ai, wingmen, flying]
        });
        for m in per_mission {
            dated += m[0];
            earlier += m[1];
            ai += m[2];
            wingmen += m[3];
            flying += m[4];
        }
        println!(
            "{label}: of {ai} AI units {dated} are fitted for their own CfgDate, the rest for a \
             day of the half year before the start ({earlier} before the start day); air-group wingmen without waypoints: {flying}/{wingmen} fly the \
             leader's route"
        );
        assert_eq!(flying, wingmen, "{label}: a wingman left without a route");
    });
}

/// Real missions with random radii load the same for one seed and differently for
/// another, inside the radii: the GWX missions with `RandStartRadius` and waypoint
/// `Radius`, the stock and OAE ones with waypoint radii (aircraft search patterns).
#[test]
#[ignore]
fn real_missions_random_radii_follow_the_seed() {
    opensh_testkit::par_sets(|label, vfs| {
        let catalog = opensh_sim::data::UnitCatalog::build(vfs);
        let paths = single_missions(vfs);
        let checked: usize = opensh_testkit::par_map(&paths, |path| {
            let f = mis::parse(&vfs.read(path).unwrap()).unwrap();
            let radius = f
                .all_units()
                .any(|u| u.start_radius_km > 0.0 || u.waypoints.iter().any(|w| w.radius > 0.0));
            if !radius {
                return 0;
            }
            let a = mission::load_mission_with(vfs, &catalog, path, 1).unwrap();
            let b = mission::load_mission_with(vfs, &catalog, path, 1).unwrap();
            let c = mission::load_mission_with(vfs, &catalog, path, 2).unwrap();
            assert!(a.report.scattered > 0, "{label} {path}");
            let at = |s: &mission::Scenario| -> Vec<glam::DVec3> {
                s.state.bodies.iter().map(|b| b.position).collect()
            };
            let routes = |s: &mission::Scenario| -> String {
                format!("{:?}", s.state.air)
                    + &format!(
                        "{:?}",
                        (0..s.state.units.len())
                            .map(|i| s
                                .state
                                .ai
                                .helmsman(opensh_sim::UnitId(i as u32))
                                .map(|h| h.route.waypoints.clone()))
                            .collect::<Vec<_>>()
                    )
            };
            assert_eq!(at(&a), at(&b), "{label} {path}: one seed, one placement");
            assert_eq!(routes(&a), routes(&b), "{label} {path}");
            assert!(
                at(&a) != at(&c) || routes(&a) != routes(&c),
                "{label} {path}: another seed, another placement"
            );
            1
        })
        .into_iter()
        .sum();
        println!("{label}: {checked} single missions with random radii");
        assert!(checked > 0, "{label}: no mission with a radius");
    });
}

/// A unit whose exit date and time fall during play leaves then: in stock's battleship
/// mission (start 27 May 1941 09:00) the battleship's exit is 23:00 the same day, 14 h in.
#[test]
#[ignore]
fn real_missions_exit_time_during_play() {
    let Some((_, vfs)) = data_sets().into_iter().find(|(l, _)| *l == "stock") else {
        return;
    };
    let path = "data/SingleMissions/English/Bismarck/Bismarck.mis";
    let s = mission::load_mission(&vfs, path, 1).unwrap();
    let ship = s
        .state
        .units
        .iter()
        .position(|u| u.name == "Bismarck")
        .map(|i| opensh_sim::state::UnitId(i as u32))
        .expect("the battleship");
    let script = s.state.mission.as_ref().expect("a script");
    let exit = script
        .exits
        .iter()
        .find(|e| e.units.contains(&ship))
        .expect("an exit during play");
    assert_eq!(
        exit.at.0,
        (14 * 3600 + 60) * u64::from(opensh_sim::TICKS_PER_SECOND),
        "14 h after the start, and the minute after (the first minute later than 23:00)"
    );
    assert!(s.report.exit_in_play >= 1);
    assert!(
        script
            .exited_by(opensh_sim::time::Tick(exit.at.0 - 1))
            .is_empty()
    );
}

/// The Narvik single mission of every set starts at 12:25 with the British entering at
/// 12:00 and the German destroyers at 11:50..11:55: both are under way by then, the
/// battle is joined at the start, and the nearest British ship is about 2 km from the boat
/// (the original OAE showed 1.9 km; observed by the observer, 2026-12-19) instead of the
/// 9.8 km of the entry positions (`documentation/simulation/missions.md`, "Head start").
#[test]
#[ignore]
fn real_missions_narvik_starts_with_the_ships_under_way() {
    use opensh_sim::state::{Side, UnitKind};
    opensh_testkit::par_sets(|label, vfs| {
        let Some(path) = single_missions(vfs)
            .into_iter()
            .find(|p| p.to_ascii_lowercase().ends_with("/narvik.mis"))
        else {
            return;
        };
        let catalog = opensh_sim::data::UnitCatalog::build(vfs);
        let s = mission::load_mission_with(vfs, &catalog, &path, 1)
            .unwrap_or_else(|e| panic!("{label} {path}: {e}"));
        assert!(s.report.under_way > 0, "{label}: no unit under way");
        let st = &s.state;
        let boat = st.bodies[st.player().expect("player").index()].position;
        let nearest = |side: Side| {
            st.ids()
                .filter(|id| {
                    let u = &st.units[id.index()];
                    u.side == side && u.alive && !u.player && u.kind == UnitKind::Ship
                })
                .map(|id| {
                    let p = st.bodies[id.index()].position - boat;
                    p.x.hypot(p.z)
                })
                .fold(f64::INFINITY, f64::min)
        };
        let (allied, axis) = (nearest(Side::Allies), nearest(Side::Axis));
        println!("{label}: nearest Allied {allied:.0} m, Axis {axis:.0} m");
        assert!(
            (1_500.0..2_600.0).contains(&allied),
            "{label}: Allied {allied:.0} m"
        );
        assert!(axis < 14_000.0, "{label}: Axis {axis:.0} m");
    });
}

/// `bytes` (a mission file) with its `[Mission]` start moved to `hour:minute`.
fn with_start(bytes: &[u8], hour: u32, minute: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    let mut in_header = false;
    for line in bytes.split_inclusive(|&b| b == b'\n') {
        let text = line.trim_ascii();
        if text.starts_with(b"[") {
            in_header = text.eq_ignore_ascii_case(b"[Mission]");
        }
        let key = |k: &[u8]| text.len() > k.len() && text[..k.len()].eq_ignore_ascii_case(k);
        if in_header && key(b"Hour=") {
            out.extend_from_slice(format!("Hour={hour}\r\n").as_bytes());
        } else if in_header && key(b"Minute=") {
            out.extend_from_slice(format!("Minute={minute}\r\n").as_bytes());
        } else {
            out.extend_from_slice(line);
        }
    }
    out
}

/// A time trigger whose time falls on the next day fires at its minute, never at the first
/// check after the start, never a tick early, and its event runs. Per set: the single
/// mission with the shortest time trigger (at least a minute) that an event waits on alone,
/// else (a set with no time trigger) the first single mission with such a trigger and a
/// message added; started at 23:59, so the trigger's time lands after midnight. Also lists
/// the missions whose time triggers fall on a later day as written.
#[test]
#[ignore]
fn real_missions_day_crossing_time_trigger() {
    use opensh_sim::mission::mis::TriggerKind;
    use opensh_sim::mission_info::MissionInfo;
    const ADDED: &str = "\r\n[Trigger 900]\r\nTrigName=Day check\r\nType=1\r\nTime=5\r\n\
        \r\n[Event 900]\r\nEventName=Day check event\r\nType=0\r\nTriggersNo=1\r\n\
        Trigger1=Day check\r\nMessage=Day check\r\nRepeatedUntilReceived=false\r\n\
        Critical=false\r\n";
    opensh_testkit::par_sets(|label, vfs| {
        let mut paths = scripted_missions(vfs);
        paths.sort();
        let mut crossing = Vec::new();
        // (path, trigger, event, minutes) of the shortest time trigger an event waits on alone.
        let mut pick: Option<(String, String, String, f64)> = None;
        for path in &paths {
            let f = mis::parse(&vfs.read(path).unwrap()).unwrap();
            let start = f64::from(f.header.hour * 60 + f.header.minute);
            for t in &f.triggers {
                let TriggerKind::Time { minutes } = t.kind else {
                    continue;
                };
                if start + minutes >= 24.0 * 60.0 {
                    crossing.push(format!("{path}: '{}' at {minutes} min", t.name));
                }
                let single = path.starts_with("data/SingleMissions");
                let shorter = pick.as_ref().is_none_or(|p| minutes < p.3);
                if single
                    && minutes >= 1.0
                    && shorter
                    && let Some(e) = f.events.iter().find(|e| e.triggers == [t.name.clone()])
                {
                    pick = Some((path.clone(), t.name.clone(), e.name.clone(), minutes));
                }
            }
        }
        println!("{label}: time triggers on a later day as written: {crossing:?}");
        let (path, trigger, event, minutes, mut bytes) = match pick {
            Some((path, trigger, event, minutes)) => {
                let bytes = vfs.read(&path).unwrap();
                (path, trigger, event, minutes, bytes)
            }
            None => {
                let path = single_missions(vfs)
                    .into_iter()
                    .min()
                    .expect("a single mission");
                let mut bytes = vfs.read(&path).unwrap();
                bytes.extend_from_slice(ADDED.as_bytes());
                let (t, e) = ("Day check".to_string(), "Day check event".to_string());
                (path, t, e, 5.0, bytes)
            }
        };
        bytes = with_start(&bytes, 23, 59);
        let catalog = opensh_sim::data::UnitCatalog::build(vfs);
        let mut s = mission::load_mission_bytes(
            vfs,
            &catalog,
            &path,
            &bytes,
            1,
            mission::LoadOptions::default(),
        )
        .unwrap_or_else(|e| panic!("{label} {path}: {e}"));
        let info = MissionInfo::of(&s).unwrap();
        assert_eq!((info.start.hour, info.start.minute), (23, 59), "{label}");
        let t0 = s.state.tick.0;
        let tps = u64::from(opensh_sim::TICKS_PER_SECOND);
        let due = t0 + (minutes * 60.0 * tps as f64).round() as u64;
        let fired = |state: &opensh_sim::SimState| {
            state
                .mission
                .as_deref()
                .unwrap()
                .fired_triggers()
                .into_iter()
                .find(|(n, _)| *n == trigger)
                .map(|(_, at)| at)
        };
        let mut events = Vec::new();
        while s.state.tick.0 < due {
            events.clear();
            opensh_sim::step(&mut s.state, &[], &mut events);
            assert_eq!(fired(&s.state), None, "{label} {path}: early");
        }
        events.clear();
        opensh_sim::step(&mut s.state, &[], &mut events);
        assert_eq!(
            fired(&s.state),
            Some(opensh_sim::Tick(due)),
            "{label} {path}"
        );
        let script = s.state.mission.as_deref().unwrap();
        assert!(
            script.events_run().contains(&event.as_str()),
            "{label} {path}: event '{event}' did not run"
        );
        let at = info.time_at((due - t0) as f64 / tps as f64);
        assert_ne!(at.day, info.start.day, "{label}: due on the next day");
        println!(
            "{label}: {path} '{trigger}' ({minutes} min) fired at {:02}:{:02} the next day; '{event}' ran",
            at.hour, at.minute
        );
    });
}

/// Every mission of the three sets: the units, the player's boat included, are on their
/// countries' sides of the start date (`documentation/simulation/missions.md`, "Sides");
/// only the academy's courses are dated before the war with a boat of a warring side, and
/// they keep their files' sides. Prints the missions that start without an enemy.
#[test]
#[ignore]
fn real_missions_slow_sides_follow_the_countries() {
    use opensh_sim::Side;
    use opensh_sim::sides::{SideTable, side_of_code};
    opensh_testkit::par_sets(|label, vfs| {
        let catalog = opensh_sim::data::UnitCatalog::build(vfs);
        let table = SideTable::load(vfs);
        let paths = every_mission(vfs);
        let per_mission = opensh_testkit::par_map(&paths, |path| {
            let f = mis::parse(&vfs.read(path).unwrap()).unwrap();
            let s = mission::load_mission_with(vfs, &catalog, path, 1)
                .unwrap_or_else(|e| panic!("{label} {path}: {e}"));
            let st = &s.state;
            let date = u32::try_from(f.header.date_code()).unwrap();
            let boat = st.player().expect("a player");
            let own = f.all_units().find(|u| u.commander).expect("a boat").side;
            let exercise = date < 19_390_901 && own != 0;
            assert!(
                !exercise || path.to_ascii_lowercase().contains("navalacademy"),
                "{path}"
            );
            assert_eq!(st.sides.is_none(), exercise, "{label} {path}");
            let mut changed = 0;
            for id in st.ids() {
                let u = &st.units[id.index()];
                let country = u.country.as_deref().unwrap_or_default();
                let file = f
                    .all_units()
                    .find(|m| m.name == u.name && m.origin == country)
                    .map(|m| side_of_code(m.side));
                let dated = table.code(country, date).filter(|_| !exercise);
                match dated.map(side_of_code) {
                    Some(side) => assert_eq!(u.side, side, "{label} {path}: {}", u.name),
                    None => assert_eq!(Some(u.side), file, "{label} {path}: {}", u.name),
                }
                changed += usize::from(file.is_some_and(|f| f != u.side));
            }
            let side = st.units[boat.index()].side;
            let peace = date < 19_390_901 && !exercise;
            assert_eq!(side == Side::Neutral, peace, "{label} {path}");
            let foes = st
                .ids()
                .filter(|&o| opensh_sim::asw::hostile_units(st, boat, o))
                .count();
            (changed, foes, date)
        });
        let with = per_mission.iter().filter(|m| m.0 > 0).count();
        let units: usize = per_mission.iter().map(|m| m.0).sum();
        println!(
            "{label}: {units} units of {with} of {} missions are on another side than their file's",
            paths.len()
        );
        for (path, (_, foes, date)) in paths.iter().zip(&per_mission) {
            if *foes == 0 {
                println!("{label}: {path} ({date}) starts without an enemy");
            }
        }
    });
}
