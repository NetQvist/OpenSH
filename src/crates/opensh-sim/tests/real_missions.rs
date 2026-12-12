//! Real-data tests (ADR 0004): every single mission of the data sets named by
//! `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX` parses and loads. Ignored by default;
//! run from `src/` with
//! `cargo test -p opensh-sim --release --test real_missions -- --ignored --nocapture`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

use opensh_sim::mission::{self, mis};
use opensh_vfs::Vfs;

/// The configured data sets as (label, VFS). Empty (with a message) if none is set.
/// Relative roots are taken relative to the workspace (`src/`), like `cargo run`.
fn data_sets() -> Vec<(&'static str, Vfs)> {
    let mut out = Vec::new();
    for (label, var) in [
        ("stock", "OPENSH_DATA"),
        ("oae", "OPENSH_DATA_OAE"),
        ("gwx", "OPENSH_DATA_GWX"),
    ] {
        if let Some(root) = std::env::var_os(var) {
            let mut root = PathBuf::from(root);
            if root.is_relative() {
                root = Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../..")
                    .join(root);
            }
            let vfs = Vfs::new([root]).expect("data root readable");
            out.push((label, vfs));
        }
    }
    if out.is_empty() {
        eprintln!("skipped: set OPENSH_DATA (and optionally OPENSH_DATA_OAE/_GWX)");
    }
    out
}

fn single_missions(vfs: &Vfs) -> Vec<String> {
    vfs.files_in("data/SingleMissions")
        .into_iter()
        .filter(|e| e.extension() == "mis")
        .map(|e| e.path.clone())
        .collect()
}

#[test]
#[ignore]
fn real_missions_single_all_load() {
    for (label, vfs) in data_sets() {
        let start = Instant::now();
        let paths = single_missions(&vfs);
        let catalog = opensh_sim::data::UnitCatalog::build(&vfs);
        let (mut spawned, mut skipped, mut with_player, mut with_crew) = (0, 0, 0, 0);
        let mut missing: BTreeMap<String, usize> = BTreeMap::new();
        let mut ignored: BTreeMap<String, usize> = BTreeMap::new();
        let (mut unsupported, mut out_of_service, mut delayed, mut malformed) = (0, 0, 0, 0);
        for path in &paths {
            let s = mission::load_mission_with(&vfs, &catalog, path, 1)
                .unwrap_or_else(|e| panic!("{label} {path}: {e}"));
            let r = &s.report;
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
            if let Some(p) = s.state.player() {
                with_player += 1;
                with_crew += usize::from(s.state.crew.get(p).is_some());
            }
            assert!(
                s.state.bodies.iter().all(|b| b.position.is_finite()),
                "{label} {path}"
            );
        }
        println!(
            "{label}: {} single missions in {:.2?}; {with_player} with a player boat ({with_crew} with a crew); units spawned {spawned}, skipped {skipped} (missing class {}, unsupported type {unsupported}, out of service {out_of_service}, delayed {delayed}, malformed {malformed}); {} distinct classes missing; ignored sections {ignored:?}",
            paths.len(),
            start.elapsed(),
            missing.values().sum::<usize>(),
            missing.len(),
        );
        assert!(!paths.is_empty(), "{label}: no single missions");
    }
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
            assert!(added.iter().all(|id| snap.units[id.index()].removed));
            assert!(added.iter().all(|id| snap.units[id.index()].id == *id));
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
