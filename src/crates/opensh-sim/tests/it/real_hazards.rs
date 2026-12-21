//! Real-data tests for the hazards (`hazards`): the sizes taken from the data's mine, net
//! and lifeboat models; the objects that carry an explosive record, per set; every
//! `[OrdnanceUnit N]` of the missions and campaign layers read into a field (counts as in
//! `notes/formats/mis/sections.md`); and the slice scenario with a boat driven into a
//! minefield and into a net, and a merchant sunk to put out its lifeboats;
//! a survey of point-blank depth charges and mines, surfaced and dived (slow: several
//! minutes in release).
//! Ignored by default; run from `src/` with the three data roots set:
//! `cargo test -p opensh-sim --release --test real_hazards -- --ignored --nocapture`.

use glam::{DVec2, DVec3};
use opensh_sim::crew::{Compartment, CrewCommand};
use opensh_sim::hazards::{self, Field, FieldKind, FieldOwner, FieldPoint, HazardConfig};
use opensh_sim::{Command, Order, SimEvent, SimEventKind, SimState, UnitId, UnitKind, step};
use opensh_testkit::{par_map, par_sets};
use opensh_vfs::Vfs;

#[test]
#[ignore]
fn real_hazards_models() {
    par_sets(|label, vfs| {
        let c = HazardConfig::load(vfs);
        eprintln!(
            "{label}: mine radius {:.2} m, net panel {:.1} m from {:.2} m, top {:.2} m, \
             drop {:.1} m, survivors {}",
            c.mine_radius, c.net_stride, c.net_start, c.net_top, c.net_drop, c.survivors
        );
        // Every set has the mine and net models; only the packs have lifeboats.
        assert!((1.0..3.0).contains(&c.mine_radius), "{label}");
        assert!((50.0..150.0).contains(&c.net_stride), "{label}");
        assert!((20.0..60.0).contains(&c.net_drop), "{label}");
        assert_eq!(c.survivors, label != "stock", "{label}");
        // The mine's own damage record and the minefield's square, from the data.
        let d = c.mine_damage;
        eprintln!(
            "{label}: mine effect {}-{}, radii {} / {} m; square {} m; mine and net drawn \
             under water: {:?} {:?}",
            d.min_effect,
            d.max_effect,
            d.min_radius,
            d.max_radius,
            c.mine_square,
            opensh_sim::hazards::visible_under_water(
                vfs,
                "data/Library/NavalMine.dat",
                "NavalMine"
            ),
            opensh_sim::hazards::visible_under_water(
                vfs,
                "data/Library/AntiSubNet.dat",
                "SteelNet"
            ),
        );
        assert!(
            opensh_sim::hazards::mine_damage(vfs).is_some(),
            "{label}: no mine record"
        );
        assert!(
            d.max_effect >= d.min_effect && d.min_effect > 0.0,
            "{label}"
        );
        assert!(c.mine_square > 0.0, "{label}");
        // Lifeboats: per ship model from the `.val` files; rafts' drift from their movers.
        eprintln!(
            "{label}: {} ship models with lifeboats ({:?} boats); raft drift {:.0} m / {:.0} s, \
             {:.0} m / {:.0} s",
            c.lifeboats.len(),
            {
                let mut n: Vec<u32> = c.lifeboats.iter().map(|l| l.1).collect();
                n.sort_unstable();
                n.dedup();
                n
            },
            c.raft_drift[0].distance,
            c.raft_drift[0].time,
            c.raft_drift[1].distance,
            c.raft_drift[1].time,
        );
        if c.survivors {
            assert!(!c.lifeboats.is_empty(), "{label}");
            assert!(c.raft_drift[0].time > 0.0, "{label}");
        }
    });
}

/// The data's objects that carry an explosive record (an `Explossive` controller in a
/// damage file), per set: stock only the mine; the packs the mine, the aerial bomb's library
/// model and one air-folder class (a land-layer unit, `UnitType` 306). Every record has an
/// effect range and both its effects in the particle library; the explosive objects built
/// from the mine's and the air-folder class's models have a body.
#[test]
#[ignore]
fn real_hazards_explosive_objects_per_set() {
    par_sets(|label, vfs| {
        let library =
            opensh_assets::shared::scene(vfs, opensh_assets::particle_gen::PARTICLE_LIBRARY)
                .expect("particle library");
        let mut found = Vec::new();
        for e in vfs.files_with_extension("zon") {
            let Ok(bytes) = vfs.read(&e.path) else {
                continue;
            };
            if !bytes.windows(10).any(|w| w == b"Explossive") {
                continue;
            }
            let record = hazards::explosive_record(vfs, &e.path)
                .unwrap_or_else(|| panic!("{label}: {} has no readable record", e.path));
            let d = record.damage;
            eprintln!(
                "{label}: {} effect {}-{}, AP {}, radii {} / {} m, effects {:?} {:?}",
                e.path,
                d.min_effect,
                d.max_effect,
                d.penetration,
                d.min_radius,
                d.max_radius,
                record.explosion_effect,
                record.water_effect
            );
            assert!(
                d.max_effect >= d.min_effect && d.min_effect > 0.0,
                "{label}"
            );
            assert!(
                d.max_radius >= d.min_radius && d.max_radius > 0.0,
                "{label}"
            );
            for fx in [record.explosion_effect, record.water_effect] {
                let id = fx.unwrap_or_else(|| panic!("{label}: {} lacks an effect", e.path));
                let gens = opensh_assets::particle_gen::effect(
                    &library,
                    opensh_formats::container::ObjectId(id),
                );
                assert!(!gens.is_empty(), "{label}: effect {id} not in the library");
            }
            found.push(e.path.to_ascii_lowercase());
        }
        found.sort();
        let library_files: Vec<&str> = found
            .iter()
            .map(String::as_str)
            .filter(|p| p.starts_with("data/library/"))
            .collect();
        let air: Vec<&String> = found
            .iter()
            .filter(|p| p.starts_with("data/air/"))
            .collect();
        if label == "stock" {
            assert_eq!(
                found,
                vec!["data/library/navalmine.zon".to_string()],
                "{label}"
            );
        } else {
            assert_eq!(
                library_files,
                vec!["data/library/aerialbomb.zon", "data/library/navalmine.zon"],
                "{label}"
            );
            assert_eq!(air.len(), 1, "{label}: {air:?}");
            assert_eq!(found.len(), 3, "{label}: {found:?}");
        }
        // The objects built from the models: the mine's body as the minefields measure it.
        let mine = hazards::Explosive::from_model(
            vfs,
            "data/Library/NavalMine.dat",
            1,
            "mine",
            DVec3::ZERO,
        )
        .expect("the mine model is an explosive");
        eprintln!("{label}: the mine's body {:.2} m", mine.radius);
        assert!(
            (1.0..3.0).contains(&mine.radius),
            "{label}: {}",
            mine.radius
        );
        for zon in air {
            let model = opensh_vfs::sibling(zon, "dat");
            let e = hazards::Explosive::from_model(vfs, &model, 2, "air", DVec3::ZERO)
                .unwrap_or_else(|| panic!("{label}: {model} gives no explosive"));
            eprintln!("{label}: the air-folder class's body {:.1} m", e.radius);
            // Measured about the model's origin, the cable's anchor: the body hangs some
            // 35 m off it; the whole model reaches over 100 m (up the cable).
            assert!((35.0..45.0).contains(&e.radius), "{label}: {}", e.radius);
        }
    });
}

#[test]
#[ignore]
fn real_hazards_every_ordnance_unit_reads() {
    let counts = par_sets(|label, vfs| {
        let files: Vec<String> = vfs
            .files()
            .into_iter()
            .filter(|e| e.extension() == "mis")
            .map(|e| e.path.clone())
            .collect();
        let origin = opensh_core::coords::WorldPos::from_mission(0.0, 0.0, 0.0);
        let (mut mines, mut nets, mut usable, mut dropped) = (0, 0, 0, 0);
        for path in &files {
            let bytes = vfs.read(path).expect("readable mission");
            for o in hazards::field::parse_ordnance(&bytes) {
                match o.kind() {
                    Some(FieldKind::Mines) => mines += 1,
                    Some(FieldKind::Net) => nets += 1,
                    None => panic!("{label}: {path}: unknown ordnance {}", o.class),
                }
                match Field::from_ordnance(&o, origin, |_| None) {
                    Some(f) => {
                        usable += 1;
                        assert!(f.depth_top <= f.depth_bottom);
                        if f.kind == FieldKind::Net {
                            assert!(f.points.len() >= 2);
                        }
                    }
                    None => dropped += 1,
                }
            }
        }
        eprintln!(
            "{label}: {} files, {mines} minefields, {nets} nets; {usable} usable, {dropped} \
             without a line or density",
            files.len()
        );
        (label, mines, nets, usable)
    });
    for (label, mines, nets, usable) in counts {
        // `notes/formats/mis/sections.md`, `[OrdnanceUnit N]`.
        let expected = match label {
            "stock" => (78, 46),
            "oae" => (285, 218),
            _ => (329, 251),
        };
        assert_eq!((mines, nets), expected, "{label}");
        assert!(usable * 10 >= (mines + nets) * 8, "{label}: {usable}");
    }
}

/// The slice scenario with the boat diving to `keel` m and running north at `speed` m/s.
fn slice_dived(vfs: &Vfs, keel: f64, speed: f64) -> (SimState, UnitId, Vec<SimEvent>) {
    let mut state = opensh_sim::mission::slice_scenario(vfs, 4)
        .expect("slice scenario")
        .state;
    let boat = state.player().expect("player boat");
    alone(&mut state, boat);
    let mut events = Vec::new();
    let orders = [
        Order {
            unit: boat,
            command: Command::Depth(keel),
        },
        Order {
            unit: boat,
            command: Command::Speed(speed),
        },
        Order {
            unit: boat,
            command: Command::Course(0.0),
        },
    ];
    step(&mut state, &orders, &mut events);
    (state, boat, events)
}

/// Runs until `done` holds or `seconds` pass; true if it held.
fn run_until(
    state: &mut SimState,
    events: &mut Vec<SimEvent>,
    seconds: f64,
    done: impl Fn(&SimState, &[SimEvent]) -> bool,
) -> bool {
    for _ in 0..(seconds * 20.0) as usize {
        step(state, &[], events);
        if done(state, events) {
            return true;
        }
    }
    false
}

#[test]
#[ignore]
fn real_hazards_boat_into_a_minefield() {
    par_sets(|label, vfs| {
        let (mut state, boat, mut events) = slice_dived(vfs, 28.0, 3.0);
        let at = state.bodies[boat.index()].position;
        // A dense field (1875 mines a km², 0.75 a 20 m square: a harbour field's 75 read
        // as a share of squares, as before the per-km² reading) across the boat's track
        // 600 m north, mines 18-24 m deep.
        state.hazards.add_field(Field {
            name: "test".into(),
            kind: FieldKind::Mines,
            owner: FieldOwner::Allies,
            points: vec![
                FieldPoint {
                    position: DVec3::new(at.x - 1000.0, 0.0, at.z - 600.0),
                    half_width: 150.0,
                },
                FieldPoint {
                    position: DVec3::new(at.x + 1000.0, 0.0, at.z - 600.0),
                    half_width: 150.0,
                },
            ],
            density: 1875.0,
            depth_top: 18.0,
            depth_bottom: 24.0,
            height: 0.0,
            ..Field::default()
        });
        let hit = run_until(&mut state, &mut events, 900.0, |_, ev| {
            ev.iter()
                .any(|e| matches!(e.kind, SimEventKind::MineDetonated { unit, .. } if unit == boat))
        });
        let integrity = state.damage.integrity(boat);
        eprintln!(
            "{label}: mine set off {hit} at {:.0} s ({} mines), boat integrity {integrity:.2}",
            state.tick.0 as f64 / 20.0,
            state.hazards.detonations()
        );
        assert!(hit, "{label}: the boat crossed the field without a hit");
        // The damage lands in the next tick's damage pass (same tick as the explosion).
        assert!(integrity < 1.0, "{label}");
        // Then three minutes on (still under way, so perhaps more mines).
        let lost = run_until(&mut state, &mut events, 180.0, |s, _| {
            !s.units[boat.index()].alive
        });
        eprintln!(
            "{label}: 3 min later: lost {lost}, {} mines, integrity {:.2}, depth {:.0} m",
            state.hazards.detonations(),
            state.damage.integrity(boat),
            -state.bodies[boat.index()].position.y
        );
    });
}

#[test]
#[ignore]
fn real_hazards_boat_into_a_net() {
    par_sets(|label, vfs| {
        let (mut state, boat, mut events) = slice_dived(vfs, 25.0, 3.0);
        let at = state.bodies[boat.index()].position;
        state.hazards.add_field(Field {
            name: "test".into(),
            kind: FieldKind::Net,
            owner: FieldOwner::Allies,
            points: vec![
                FieldPoint {
                    position: DVec3::new(at.x - 1000.0, 0.0, at.z - 500.0),
                    half_width: 0.0,
                },
                FieldPoint {
                    position: DVec3::new(at.x + 1000.0, 0.0, at.z - 500.0),
                    half_width: 0.0,
                },
            ],
            height: -3.0,
            ..Field::default()
        });
        let caught = run_until(&mut state, &mut events, 900.0, |_, ev| {
            ev.iter()
                .any(|e| matches!(e.kind, SimEventKind::NetContact { unit, .. } if unit == boat))
        });
        assert!(caught, "{label}: the boat was not caught");
        run_until(&mut state, &mut events, 20.0, |_, _| false);
        let p = state.bodies[boat.index()].position;
        let north = at.z - p.z;
        eprintln!(
            "{label}: caught; 20 s on {north:.0} m north of the start, depth {:.0} m, \
             speed {:.2} m/s, integrity {:.2}",
            -p.y,
            state.bodies[boat.index()].speed,
            state.damage.integrity(boat)
        );
        // Held south of the net line, bow at it.
        assert!(north < 500.0 - 25.0, "{label}: {north}");
        assert!(state.hazards.in_net(boat), "{label}");
        let view = hazards::HazardView::capture(&state);
        assert!(!view.nets.is_empty());
        let c = DVec2::new(p.x, p.z);
        assert!(
            view.nets
                .iter()
                .any(|n| DVec2::new(n.position.x, n.position.z).distance(c) < 200.0)
        );
    });
}

#[test]
#[ignore]
fn real_hazards_a_sinking_puts_out_lifeboats() {
    par_sets(|label, vfs| {
        let mut state = opensh_sim::mission::slice_scenario(vfs, 4)
            .expect("slice scenario")
            .state;
        let ship = state
            .ids()
            .find(|&id| state.units[id.index()].kind == UnitKind::Ship)
            .expect("the slice's merchant");
        let mut events = vec![SimEvent {
            tick: state.tick,
            kind: SimEventKind::Explosion {
                position: state.bodies[ship.index()].position - DVec3::Y * 4.0,
                strength: 40_000.0,
            },
        }];
        step(&mut state, &[], &mut events);
        let launched = run_until(&mut state, &mut events, 1800.0, |s, ev| {
            !s.units[ship.index()].alive
                && (!s.hazards.config.survivors
                    || ev
                        .iter()
                        .any(|e| matches!(e.kind, SimEventKind::SurvivorsLaunched { .. })))
        });
        let sunk = !state.units[ship.index()].alive;
        let survivors = state.hazards.survivors().len();
        let boats = state
            .hazards
            .survivors()
            .iter()
            .filter(|s| s.kind == opensh_sim::hazards::SurvivorKind::Lifeboat)
            .count();
        eprintln!(
            "{label}: {} sunk {sunk} after {:.0} s, {survivors} survivors ({boats} lifeboats)",
            state.class_of(ship).model,
            state.tick.0 as f64 / 20.0
        );
        assert!(sunk, "{label}: the merchant did not sink");
        if state.hazards.config.survivors {
            assert!(launched && survivors == boats, "{label}: lifeboats only");
            assert_eq!(
                boats as u32,
                state
                    .hazards
                    .config
                    .lifeboats_of(&state.class_of(ship).model),
                "{label}: the ship's own lifeboat group"
            );
            let start: Vec<DVec3> = state
                .hazards
                .survivors()
                .iter()
                .map(|s| s.position)
                .collect();
            run_until(&mut state, &mut events, 120.0, |_, _| false);
            // Lifeboats drift at their raft's speed (5-9 m in 2 min); men float.
            let moved = state
                .hazards
                .survivors()
                .iter()
                .zip(&start)
                .all(|(s, p)| match s.kind {
                    opensh_sim::hazards::SurvivorKind::Lifeboat => s.position.distance(*p) > 4.0,
                    opensh_sim::hazards::SurvivorKind::Swimmer => true,
                });
            assert!(moved, "{label}: the lifeboats stay put");
            // A stopped ship of the merchant's class and side beside the first lifeboat
            // takes it aboard (*ours*: `hazards::survivors::rescue`).
            let first = state.hazards.survivors()[0].position;
            let (class, side) = {
                let u = &state.units[ship.index()];
                (u.class, u.side)
            };
            let body = opensh_sim::Body {
                position: first,
                heading: state.bodies[ship.index()].heading,
                ..Default::default()
            };
            let rescuer = state.spawn("rescuer", UnitKind::Ship, side, class, false, body);
            let before = state.hazards.survivors().len();
            let rescued = run_until(&mut state, &mut events, 5.0, |_, ev| {
                ev.iter().any(|e| {
                    matches!(e.kind, SimEventKind::SurvivorsRescued { rescuer: r, ship: s, .. }
                        if r == rescuer && s == ship)
                })
            });
            let after = state.hazards.survivors().len();
            eprintln!("{label}: lifeboats {before} -> {after} after the rescue");
            assert!(rescued && after < before, "{label}: nobody was rescued");
            // Counted: put out, taken aboard, still adrift.
            let t = state.hazards.tally_of(ship).expect("counted");
            assert_eq!(
                (t.launched, t.rescued, t.gone, t.adrift()),
                (boats as u32, (before - after) as u32, 0, after as u32),
                "{label}: the tally"
            );
        } else {
            assert_eq!(survivors, 0, "{label}: no lifeboat models, no survivors");
            assert!(
                state.hazards.survivor_tally().is_empty(),
                "{label}: nothing counted"
            );
        }
    });
}

/// Sends every other unit 200 km away (no escort shells or charges the boat).
fn alone(state: &mut SimState, boat: UnitId) {
    for id in state.ids().filter(|&u| u != boat).collect::<Vec<_>>() {
        state.bodies[id.index()].position += DVec3::new(200_000.0, 0.0, 200_000.0);
    }
}

/// What a boat did after a point-blank blast ([`point_blank`]).
#[derive(Debug, Clone, Copy)]
struct Blast {
    /// Integrity right after the blast.
    after: f64,
    /// Lost within the time.
    lost: bool,
    /// Minutes to the loss (or the whole time).
    minutes: f64,
    /// Flooded share of the reserve at the end (or at the loss).
    flooded: f64,
    /// Integrity at the end.
    end: f64,
    /// Damage-control team members at their station when the blast went off.
    team: usize,
}

/// One charge of `record` going off at the boat's centre (point-blank) with the boat at
/// `keel` m (0 = surfaced) on seed `seed`, every other unit sent away; then `minutes` with
/// the captain surfacing at standard speed and manning damage control (`surface`) or
/// holding the depth at 1 m/s with the crew where it is. `second`: a second charge of the same record that many seconds
/// after the first (before any repairs).
#[allow(clippy::too_many_arguments)]
fn point_blank(
    vfs: &Vfs,
    lib: &opensh_sim::asw::AswLibrary,
    seed: u64,
    keel: f64,
    record: opensh_sim::guns::data::AmmoDamage,
    surface: bool,
    second: Option<f64>,
    minutes: f64,
) -> Blast {
    let mut state = opensh_sim::mission::slice_scenario(vfs, seed)
        .expect("slice scenario")
        .state;
    let boat = state.player().expect("player boat");
    alone(&mut state, boat);
    let mut events = Vec::new();
    let orders = [
        Order {
            unit: boat,
            command: Command::Depth(keel),
        },
        Order {
            unit: boat,
            command: Command::Speed(1.0),
        },
    ];
    step(&mut state, &orders, &mut events);
    // Settled at the depth (or on the surface), the damage-control team manned beforehand in
    // every case so surfaced and dived compare fairly; the extra `auto_repair_team` sends it
    // where it is needed most (without it the team stays idle until sent).
    state
        .fidelity
        .set(opensh_sim::fidelity::Switch::AutoRepairTeam, true);
    run_until(&mut state, &mut events, 300.0, |_, _| false);
    let man = [Order {
        unit: boat,
        command: Command::Crew(CrewCommand::Man(Compartment::DamageControl)),
    }];
    step(&mut state, &man, &mut events);
    run_until(&mut state, &mut events, 30.0, |_, _| false);
    let crew = state.crew.get(boat).expect("crew");
    assert_eq!(crew.last_refusal(), None, "manning damage control");
    let team = crew.members_in(Compartment::DamageControl).len();
    let mut params = lib.charges.values().next().expect("a depth charge").clone();
    params.damage = record;
    params.depth_precision = 0.0;
    let escort = state.ids().find(|&u| u != boat).expect("another unit");
    let blast = |state: &mut SimState, events: &mut Vec<SimEvent>| {
        let at = state.bodies[boat.index()].position;
        opensh_sim::asw::launch(state, escort, at, (-at.y).max(2.0), &params, 0, events);
        // Falls with the boat's way under it: put it at the depth at once.
        run_until(state, events, 120.0, |s, _| s.asw.charges().is_empty());
        step(state, &[], events);
    };
    blast(&mut state, &mut events);
    let after = state.damage.integrity(boat);
    if surface {
        // The captain surfaces at standard speed.
        let orders = [
            Order {
                unit: boat,
                command: Command::Telegraph(opensh_sim::EngineOrder::Standard),
            },
            Order {
                unit: boat,
                command: Command::Depth(0.0),
            },
        ];
        step(&mut state, &orders, &mut events);
    }
    let start = state.tick.0;
    let gone = |s: &SimState, _: &[SimEvent]| !s.units[boat.index()].alive;
    let mut lost = false;
    if let Some(t) = second {
        lost = run_until(&mut state, &mut events, t, gone);
        if !lost {
            blast(&mut state, &mut events);
        }
    }
    let left = minutes * 60.0 - (state.tick.0 - start) as f64 / 20.0;
    lost = lost || run_until(&mut state, &mut events, left, gone);
    Blast {
        after,
        lost,
        minutes: (state.tick.0 - start) as f64 / 1200.0,
        flooded: state.damage.flooding(boat),
        end: state.damage.integrity(boat),
        team,
    }
}

/// Point-blank survey (the observer, 2026-12-13: a mine hit is a depth charge at point-blank
/// range): each set's ship charge and its mine, at the surface and dived to 25 and 60 m,
/// the captain surfacing after the hit or holding the depth, four seeds; prints the losses.
#[test]
#[ignore]
fn real_hazards_slow_point_blank_survey() {
    par_sets(|label, vfs| {
        let lib = opensh_sim::asw::AswLibrary::load(vfs);
        let dc = lib
            .charges
            .values()
            .map(|c| c.damage)
            .find(|d| d.max_radius <= 40.0 && d.min_radius > 3.0)
            .expect("a ship charge");
        let mine = hazards::mine_damage(vfs).expect("mine record");
        let cases = [
            (0.0, true),
            (25.0, true),
            (25.0, false),
            (60.0, true),
            (60.0, false),
        ];
        // Every (record, keel, surfacing, second charge, seed) run is independent: run them
        // all at once, then group the seeds of a case in order.
        let mut jobs = Vec::new();
        for (name, record) in [("dc", dc), ("mine", mine)] {
            for (keel, surface) in cases {
                for second in [None, Some(120.0)] {
                    jobs.push((name, record, keel, surface, second));
                }
            }
        }
        let seeds: Vec<(usize, u64)> = (0..jobs.len())
            .flat_map(|j| (1..=4).map(move |seed| (j, seed)))
            .collect();
        let all = par_map(&seeds, |&(j, seed)| {
            let (_, record, keel, surface, second) = jobs[j];
            point_blank(vfs, &lib, seed, keel, record, surface, second, 20.0)
        });
        let mut lines = Vec::new();
        for (&(name, record, keel, surface, second), runs) in jobs.iter().zip(all.chunks(4)) {
            let lost = runs.iter().filter(|b| b.lost).count();
            let fmt = |f: &dyn Fn(&Blast) -> f64| {
                runs.iter()
                    .map(|b| format!("{:.2}", f(b)))
                    .collect::<Vec<_>>()
                    .join(" ")
            };
            lines.push(format!(
                "{label} {name:>4} {:.0}-{:.0} keel {keel:>2} {} {}: lost {lost}/4 (min {}), after {}, end {}, flooded {}, team {}",
                record.min_effect,
                record.max_effect,
                if surface { "surface" } else { "hold   " },
                if second.is_some() { "two" } else { "one" },
                fmt(&|b| b.minutes),
                fmt(&|b| b.after),
                fmt(&|b| b.end),
                fmt(&|b| b.flooded),
                fmt(&|b| b.team as f64),
            ));
        }
        eprintln!("{}", lines.join("\n"));
    });
}
