//! Real-data group `real_damage_control`: every boat type's equipment table (`Basic.cfg`
//! `[SUBMARINEn]` with `Zones.cfg` hit points) loads on the stock, OAE and GWX data sets,
//! covers the aggregate systems, and the stock Type VII matches the built-in table.
//! `#[ignore]`; roots from `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX` (relative
//! roots resolved against `src/`).

use opensh_sim::damage::{BoatEquipment, BoatSystem};
use opensh_testkit::data_sets;

/// One class per boat type (the version names of `[SUBMARINE0..3]`).
const CLASSES: [&str; 4] = ["SSTypeIIA", "SSTypeVIIC", "SSTypeIXC", "SSTypeXXI"];

#[test]
#[ignore]
fn real_damage_control_equipment_loads() {
    for (label, vfs) in data_sets() {
        for (t, class) in CLASSES.into_iter().enumerate() {
            let eq =
                BoatEquipment::load(&vfs, class).unwrap_or_else(|e| panic!("{label} {class}: {e}"));
            assert_eq!(eq.type_index, t, "{label} {class}");
            let locations = eq.locations();
            eprintln!(
                "{label} {class}: {} items in {} locations; recovery classes {:?}; \
                 destructible {:?}",
                eq.items.len(),
                locations.len(),
                {
                    let mut r: Vec<u8> = eq.items.iter().map(|i| i.recovery).collect();
                    r.sort_unstable();
                    r.dedup();
                    r
                },
                eq.items
                    .iter()
                    .filter(|i| i.destructible)
                    .map(|i| i.name.as_str())
                    .collect::<Vec<_>>()
            );
            assert!(eq.items.len() >= 20, "{label} {class}");
            for i in &eq.items {
                assert!(i.hit_points > 0.0, "{label} {class} {}", i.name);
                assert!((1..=3).contains(&i.recovery), "{label} {class} {}", i.name);
            }
            // Every boat has engines, motors, batteries, pumps, planes, rudder,
            // propellers and bow tubes.
            for s in [
                BoatSystem::Diesels,
                BoatSystem::ElectricMotors,
                BoatSystem::Batteries,
                BoatSystem::Pumps,
                BoatSystem::BowPlanes,
                BoatSystem::SternPlanes,
                BoatSystem::Rudder,
                BoatSystem::Propellers,
                BoatSystem::BowTubes,
            ] {
                assert!(
                    eq.items.iter().any(|i| i.system == Some(s)),
                    "{label} {class}: no {s:?}"
                );
            }
        }
    }
}

#[test]
#[ignore]
fn real_damage_control_type_vii_matches_the_built_in_table() {
    for (label, vfs) in data_sets() {
        if label != "stock" {
            continue;
        }
        let eq = BoatEquipment::load(&vfs, "SSTypeVIIC").expect("Type VII");
        let built_in = BoatEquipment::type_vii();
        for b in &built_in.items {
            let d = eq
                .items
                .iter()
                .find(|i| i.slot == b.slot)
                .unwrap_or_else(|| panic!("slot {} {} missing", b.slot, b.name));
            assert_eq!(
                (d.location, d.hit_points, d.destructible, d.recovery),
                (b.location, b.hit_points, b.destructible, b.recovery),
                "slot {} {}",
                b.slot,
                b.name
            );
        }
        assert_eq!(eq.items.len(), built_in.items.len(), "{label}");
    }
}

/// The boat classes of each set with their compartment sets (`damage::BOAT_COMPARTMENTS`
/// order, stern torpedo room first): the Type II and XXI have seven, without the stern
/// torpedo room; the VII and IX eight.
const SETS: [(&str, bool); 8] = [
    ("SSTypeIIA", false),
    ("SSTypeIID", false),
    ("SSTypeVIIB", true),
    ("SSTypeVIIC", true),
    ("SSTypeIXB", true),
    ("SSTypeIXC", true),
    ("SSTypeIXD2", true),
    ("SSTypeXXI", false),
];

/// A boat of `class` alone, submerged at `depth` m, with her equipment and layout loaded.
fn boat(
    vfs: &opensh_vfs::Vfs,
    class: &str,
    depth: f64,
) -> (opensh_sim::SimState, opensh_sim::UnitId) {
    use opensh_sim::{Body, Side, SimState, UnitKind};
    let mut state = SimState::new(3);
    let c = state.add_class(opensh_sim::data::load_unit_class(vfs, class).expect(class));
    let boat = state.spawn(
        "boat",
        UnitKind::Submarine,
        Side::Axis,
        c,
        true,
        Body {
            position: glam::DVec3::new(0.0, -depth, 0.0),
            ..Body::default()
        },
    );
    opensh_sim::damage::load_equipment(vfs, &mut state, boat).expect("equipment");
    (state, boat)
}

/// Every class's compartments from its data (`[SUBMARINEn]` `Comp<k>` and the class
/// `.zon` boxes), in all three sets: the II and XXI seven (no stern torpedo room), the VII
/// and IX eight, in the `.zon`'s order along the hull; the crew layout, the damage page's
/// locations and the floodable volumes agree.
#[test]
#[ignore]
fn real_damage_control_compartment_sets() {
    use opensh_sim::crew::{BoatLayout, Compartment};
    use opensh_sim::damage::equipment::{hull_index, location_of_hull};
    use opensh_sim::damage::repair;
    for (label, vfs) in data_sets() {
        let basic = opensh_formats::ini::Ini::parse(
            &vfs.read("data/Cfg/Basic.cfg").expect("Basic.cfg"),
            opensh_formats::ini::Comments::Inline,
        );
        for (class, stern_room) in SETS {
            let (mut state, id) = boat(&vfs, class, 30.0);
            let spans = state.damage.compartment_spans(id);
            let present: Vec<usize> = (0..spans.len()).filter(|&c| spans[c].is_some()).collect();
            let order = {
                let mut v = present.clone();
                v.sort_by(|&a, &b| spans[a].unwrap()[0].total_cmp(&spans[b].unwrap()[0]));
                v.into_iter()
                    .filter_map(location_of_hull)
                    .map(|c| format!("{c:?}"))
                    .collect::<Vec<_>>()
            };
            eprintln!(
                "{label} {class}: {} compartments, stern to bow {order:?}",
                present.len()
            );
            assert_eq!(
                present.len(),
                if stern_room { 8 } else { 7 },
                "{label} {class}"
            );
            assert_eq!(spans[0].is_some(), stern_room, "{label} {class}");
            // The crew layout has the same hull compartments.
            let layout = BoatLayout::for_class(&basic, class);
            for c in Compartment::ALL {
                if let Some(k) = hull_index(c) {
                    assert_eq!(layout.has(c), spans[k].is_some(), "{label} {class} {c:?}");
                }
            }
            // The damage page shows only hers; the lacking room holds no water.
            let view = repair::view(&state, id).expect("damage view");
            assert_eq!(
                view.locations
                    .iter()
                    .any(|l| l.location == Compartment::SternTorpedo),
                stern_room,
                "{label} {class}"
            );
            let rooms = state.damage.compartment_views(id);
            assert_eq!(rooms.len(), 8);
            // Bow torpedo room forward of everything, as the data places it.
            let bow = spans[7].expect("bow room");
            for &c in &present {
                assert!(spans[c].unwrap()[0] <= bow[0], "{label} {class} {c}");
            }
            // A hit at the stern lands in a compartment she has.
            let aft = state.damage.compartment_at_share(id, -0.45).expect("aft");
            assert!(spans[aft].is_some(), "{label} {class}");
            if !stern_room {
                assert_eq!(
                    opensh_sim::crew::apply_command(
                        &mut state,
                        id,
                        opensh_sim::crew::CrewCommand::Repair(Some(Compartment::SternTorpedo))
                    ),
                    Err(opensh_sim::crew::CrewRefusal::NotAccessible),
                    "{label} {class}"
                );
            }
        }
    }
}

/// A Type IIA's bow torpedo room holed under water floods by the zones' rule (it fills, its
/// neighbours stay dry, the page reports it), in each set; the room she lacks never takes
/// water.
#[test]
#[ignore]
fn real_damage_control_type_ii_compartment_floods() {
    use opensh_sim::crew::Compartment;
    use opensh_sim::damage::repair;
    for (label, vfs) in data_sets() {
        let (mut state, id) = boat(&vfs, "SSTypeIIA", 30.0);
        state.damage.add_breach(id, 7, 0.3);
        let mut events = Vec::new();
        for _ in 0..(60 * opensh_sim::TICKS_PER_SECOND) {
            events.clear();
            opensh_sim::step(&mut state, &[], &mut events);
        }
        let rooms = state.damage.compartment_views(id);
        let view = repair::view(&state, id).expect("view");
        let bow = view
            .locations
            .iter()
            .find(|l| l.location == Compartment::BowTorpedo)
            .expect("bow room");
        eprintln!(
            "{label} IIA: bow room {:.2} full after 60 s ({:?}), quarters {:.2}",
            rooms[7].flooding, bow.flood_level, rooms[6].flooding
        );
        assert!(rooms[7].flooding > 0.05, "{label}");
        assert!(bow.leaking, "{label}");
        assert_eq!(rooms[6].flooding, 0.0, "{label}");
        assert_eq!(rooms[0].flooding, 0.0, "{label}");
        assert!(!state.damage.has_compartment(id, 0), "{label}");
    }
}

/// The slice (its Type VIIC with the data crew, surfaced, realistic repair on as the
/// Normal preset), every other unit sent far away, the gun crews below as they start and as in the
/// shelling runs (nobody on the deck casing, at
/// the flak, in the electric room or the stern quarters).
fn slice_alone(vfs: &opensh_vfs::Vfs) -> (opensh_sim::SimState, opensh_sim::UnitId) {
    use opensh_sim::crew::{Compartment, CrewCommand};
    let mut s = opensh_sim::mission::slice_scenario(vfs, 1)
        .expect("slice")
        .state;
    let boat = s.player().expect("player");
    for id in s.ids().filter(|&id| id != boat).collect::<Vec<_>>() {
        s.bodies[id.index()].position = glam::DVec3::new(0.0, 0.0, -200_000.0);
    }
    // The gun crews start below (`RosterEntry::start_compartment`).
    let crew = s.crew.get(boat).expect("data crew");
    assert_eq!(
        crew.status(Compartment::DeckGun).men + crew.status(Compartment::Flak).men,
        0
    );
    // The packs' rosters hold more gun crew than their bow quarters: the rest start in the
    // stern quarters (not observed in the original); sent to the manned rooms with room,
    // as the stock boat's observed pattern has the stern quarters empty.
    for member in crew.members_in(Compartment::SternQuarters) {
        for to in [
            Compartment::BowTorpedo,
            Compartment::DieselEngines,
            Compartment::CommandRoom,
        ] {
            let command = CrewCommand::MoveMember { member, to };
            if opensh_sim::crew::apply_command(&mut s, boat, command).is_ok() {
                break;
            }
        }
    }
    (s, boat)
}

/// Long-lasting damage (stock, realism 29 %):
/// small damage in the manned rooms (bow torpedo room, the hydrophone in the radio room,
/// command room) is repaired within about 10 s, while the electric engines, the
/// compressor, the stern quarters and the deck casing stay damaged for 9 minutes and more
/// because nobody is there to work, and the hull is not repaired at sea. Each set's own
/// crew, equipment and zones.
///
/// A room's 3 % follows its crew bar: `base_time(0.03)` × the realistic factor / bar, plus
/// the 1 s work step (*our fit*). Measured at start: command room and tower bar 1.0 in
/// every set (8.05–9.05 s, bound 10 s); bow torpedo room 12 men, bar 0.867 in stock and
/// GWX (10.05 s, bound 11.4 s), but 6 men, bar 0.544 in OAE (16.05 s, bound 17.5 s): OAE's
/// data roster starts the other bow-room men in its larger bow quarters. The observed
/// 8–11 s is checked on stock, the set it was observed in.
#[test]
#[ignore]
fn real_damage_control_long_lasting_damage_where_nobody_works() {
    use opensh_sim::crew::Compartment;
    use opensh_sim::{SimEventKind, step};
    const HYDROPHONE: u16 = 4;
    const PORT_MOTOR: u16 = 12;
    const COMPRESSOR: u16 = 13;
    const AFT_BATTERIES: u16 = 17;
    const SNORKEL: u16 = 25;
    const STERN_QUARTERS: usize = 3;
    const ELECTRIC: usize = 1;
    const COMMAND: usize = 4;
    const BOW_ROOM: usize = 7;
    opensh_testkit::par_sets(|label, vfs| {
        let (mut s, boat) = slice_alone(vfs);
        assert!(
            s.realism.realistic_repair_time,
            "{label}: the Normal preset"
        );
        let crew = s.crew.get(boat).expect("data crew");
        for c in [
            Compartment::ElectricEngines,
            Compartment::SternQuarters,
            Compartment::DeckGun,
            Compartment::Flak,
        ] {
            assert_eq!(crew.status(c).men, 0, "{label} {c:?} manned");
        }
        // The bound of a room's 3 % at its bar: the realistic pace plus the 1 s work step.
        let slow = s.tuning.realistic_repair_factor;
        let bound_at = |room: Compartment| {
            let bar = crew.bar(room);
            assert!(bar > 0.0, "{label}: {room:?} has no bar");
            1.0 + opensh_sim::damage::repair::base_time(0.03) * slow / bar
        };
        let bounds = [
            (
                format!("compartment {COMMAND}"),
                bound_at(Compartment::CommandRoom),
            ),
            (
                format!("compartment {BOW_ROOM}"),
                bound_at(Compartment::BowTorpedo),
            ),
            // The tower (location 8).
            ("compartment 8".to_string(), bound_at(Compartment::Bridge)),
            // The hydrophone in the radio room (observed at most 11 s).
            (format!("slot {HYDROPHONE}"), 11.0),
        ];
        eprintln!("{label}: bounds {bounds:?}");
        let hull = s.damage.integrity(boat);
        // Light damage where men are (3 %: about 9 s at the observed pace, realistic
        // repair on), heavier where nobody is.
        // One item per room: a room's crew repairs one at a time.
        s.damage.set_equipment_health(boat, HYDROPHONE, 0.97);
        s.damage.set_compartment_damage(boat, COMMAND, 0.03);
        s.damage.set_compartment_damage(boat, BOW_ROOM, 0.03);
        for slot in [PORT_MOTOR, COMPRESSOR, AFT_BATTERIES, SNORKEL] {
            s.damage.set_equipment_health(boat, slot, 0.7);
        }
        s.damage.set_compartment_damage(boat, ELECTRIC, 0.1);
        s.damage.set_compartment_damage(boat, STERN_QUARTERS, 0.1);
        // The tower with its watch and the empty forward deck (observed: "Forward Deck"
        // stayed damaged).
        s.damage
            .set_location_damage(boat, Compartment::Bridge, 0.03);
        s.damage
            .set_location_damage(boat, Compartment::DeckGun, 0.1);
        let mut events = Vec::new();
        let mut quick: Vec<(String, f64)> = Vec::new();
        let start = s.tick.seconds();
        while s.tick.seconds() - start < 540.0 {
            events.clear();
            step(&mut s, &[], &mut events);
            let t = s.tick.seconds() - start;
            for e in &events {
                match e.kind {
                    SimEventKind::EquipmentRepaired { slot, .. } => {
                        quick.push((format!("slot {slot}"), t))
                    }
                    SimEventKind::CompartmentRepaired { compartment, .. } => {
                        quick.push((format!("compartment {compartment}"), t))
                    }
                    _ => {}
                }
            }
        }
        eprintln!("{label}: repaired {quick:?}");
        for (what, bound) in &bounds {
            let t = quick
                .iter()
                .find(|(w, _)| w == what)
                .map(|(_, t)| *t)
                .unwrap_or_else(|| panic!("{label}: {what} not repaired"));
            assert!(
                t <= *bound,
                "{label}: {what} took {t:.1} s (bound {bound:.1} s at its bar)"
            );
            if label == "stock" {
                assert!(
                    t <= 11.0,
                    "{label}: {what} took {t:.1} s (observed at most 8–11 s)"
                );
            }
        }
        for slot in [PORT_MOTOR, COMPRESSOR, AFT_BATTERIES, SNORKEL] {
            let h = s.damage.equipment_health(boat, slot);
            assert!((h - 0.7).abs() < 1e-9, "{label}: slot {slot} at {h:.3}");
        }
        let rooms = s.damage.compartment_views(boat);
        for c in [ELECTRIC, STERN_QUARTERS] {
            assert!((rooms[c].damage - 0.1).abs() < 1e-9, "{label}: {c}");
        }
        let casing = s.damage.location_damage(boat, Compartment::DeckGun);
        assert!(
            (casing - 0.1).abs() < 1e-9,
            "{label}: forward deck {casing}"
        );
        assert_eq!(s.damage.integrity(boat), hull, "{label}: hull");
    });
}

/// "Realistic vulnerability" on each set's slice boat: a torpedo-sized explosion 15 m off
/// takes `damage::REALISTIC_VULNERABILITY` times the hull's share with the switch and the
/// OpenSH extra `realistic_damage_factors` on.
#[test]
#[ignore]
fn real_damage_control_realistic_vulnerability() {
    use opensh_sim::{SimEvent, SimEventKind, step};
    let k = opensh_sim::damage::REALISTIC_VULNERABILITY;
    opensh_testkit::par_sets(|label, vfs| {
        let hull_damage = |on: bool| {
            let (mut s, boat) = slice_alone(vfs);
            s.realism.realistic_vulnerability = on;
            s.fidelity
                .set(opensh_sim::fidelity::Switch::RealisticDamageFactors, true);
            let at = s.bodies[boat.index()].position + glam::DVec3::new(15.0, -2.0, 0.0);
            let mut events = vec![SimEvent {
                tick: s.tick,
                kind: SimEventKind::Explosion {
                    position: at,
                    strength: 2000.0,
                },
            }];
            step(&mut s, &[], &mut events);
            1.0 - opensh_sim::damage::repair::view(&s, boat)
                .expect("view")
                .hull
        };
        let (off, on) = (hull_damage(false), hull_damage(true));
        eprintln!("{label}: hull damage off {off:.4}, on {on:.4}");
        assert!(off > 0.0 && k * off < 1.0, "{label}: {off}");
        assert!((on - k * off).abs() < 1e-6, "{label}: {on} vs {off}");
    });
}

/// The damage page's sensor marks (`[SUBS<slot>]` with `Nb` variants of the Type VII's
/// damage cfg) name the slice boat's fitted sets: each sensor slot's fitted set
/// (`damage::equipment::fit_slot`, the boat's fit) is one of the cfg's `NameIdx`, so the
/// page draws that variant (`opensh-ui` `hud::damage`).
#[test]
#[ignore]
fn real_damage_control_sensor_variants_name_the_fit() {
    use opensh_formats::ini::{Comments, Ini};
    opensh_testkit::par_sets(|label, vfs| {
        let (s, boat) = slice_alone(vfs);
        let fit = s.fit.clone().expect("the slice's fit");
        let cfg = Ini::parse(
            &vfs.read("data/Menu/cfg/game/damage_1.cfg")
                .expect("damage cfg"),
            Comments::Inline,
        );
        let mut checked = 0;
        for e in s.damage.equipment(boat) {
            let Some(slot) = opensh_sim::damage::equipment::fit_slot(&e.name) else {
                continue;
            };
            let Some(fitted) = fit.get(slot) else {
                continue;
            };
            let Some(sec) = cfg.section(&format!("SUBS{}", e.slot)) else {
                continue;
            };
            let names: Vec<u32> = (0..8)
                .filter_map(|i| sec.get_i64(&format!("NameIdx{i}")))
                .map(|v| v as u32)
                .collect();
            if names.is_empty() {
                continue;
            }
            eprintln!("{label}: {} fitted {fitted}, variants {names:?}", e.name);
            assert!(names.contains(&fitted), "{label} {}: {fitted}", e.name);
            checked += 1;
        }
        assert!(checked >= 2, "{label}: {checked} sensors checked");
    });
}

/// The tower, the deck casing and the flak as damage zones in all three sets: each class
/// has those its `[SUBMARINEn]` lists (no deck casing on the II and XXI), with the set's
/// `Zones.cfg` hit points (stock 200 each; the packs the tower 330, the casing 195, the
/// flak 160); the VII's and IX's casing lies over the forward deck by its `.zon` box; the
/// items in each are the children of its zone (`Father` 31, 43, 44); the damage page lists
/// them and colours their structure.
#[test]
#[ignore]
fn real_damage_control_outer_zones() {
    use opensh_sim::crew::Compartment;
    use opensh_sim::damage::repair;
    for (label, vfs) in data_sets() {
        let zones = opensh_formats::ini::Ini::parse(
            &vfs.read("data/Zones.cfg").expect("Zones.cfg"),
            opensh_formats::ini::Comments::Inline,
        );
        let father = |zone: u32| -> Option<u32> {
            let name = zones.section("Zones List")?.get(&zone.to_string())?;
            zones
                .section(name.trim())?
                .get_i64("Father")
                .and_then(|f| u32::try_from(f).ok())
        };
        let packs = label != "stock";
        for (class, _) in SETS {
            let (mut state, id) = boat(&vfs, class, 0.0);
            let outer = state.damage.outer_zones(id);
            let casing = !matches!(class, "SSTypeIIA" | "SSTypeIID" | "SSTypeXXI");
            let has: Vec<bool> = outer.iter().map(Option::is_some).collect();
            assert_eq!(has, [true, casing, true], "{label} {class}");
            let hp: Vec<f64> = outer.iter().flatten().map(|z| z.hit_points).collect();
            // The XXI's flak guns are children of `FlakXXI` (200 in every set).
            let flak = if class == "SSTypeXXI" || !packs {
                200.0
            } else {
                160.0
            };
            let want: Vec<f64> = if packs {
                [330.0, 195.0, flak]
            } else {
                [200.0, 200.0, flak]
            }
            .into_iter()
            .zip([true, casing, true])
            .filter(|(_, h)| *h)
            .map(|(v, _)| v)
            .collect();
            assert_eq!(hp, want, "{label} {class}");
            // The casing's box over the forward deck.
            let span = state.damage.outer_spans(id)[1];
            if casing {
                let [lo, hi] = span.expect("casing box");
                assert!(
                    lo > 3.0 && hi < 16.0 && lo < hi,
                    "{label} {class} {lo} {hi}"
                );
            }
            // Every item standing in one of them is a child of its zone in the data.
            for e in state.damage.equipment(id) {
                let Some(k) = opensh_sim::damage::equipment::outer_index(e.location) else {
                    continue;
                };
                let parent = e.zone.and_then(father);
                eprintln!(
                    "{label} {class}: {} at {:?}, zone {:?} father {parent:?}",
                    e.name, e.location, e.zone
                );
                // (Parents that are pressure-hull compartments are data slips: the
                // XXI's second flak slot maps to a fuel-tank zone.)
                let hull_zone = |p: u32| {
                    opensh_sim::damage::BOAT_COMPARTMENTS
                        .iter()
                        .any(|c| u32::from(c.zone) == p)
                };
                if let Some(p) = parent.filter(|&p| !hull_zone(p)) {
                    let zone = outer[k].expect("its zone");
                    assert_eq!(p, u32::from(zone.zone), "{label} {class} {}", e.name);
                }
            }
            // The page shows them and their structure.
            for at in [Compartment::Bridge, Compartment::DeckGun, Compartment::Flak] {
                state.damage.set_location_damage(id, at, 0.5);
            }
            let view = repair::view(&state, id).expect("damage view");
            for (at, present) in [
                (Compartment::Bridge, true),
                (Compartment::DeckGun, casing),
                (Compartment::Flak, true),
            ] {
                let l = view.locations.iter().find(|l| l.location == at);
                assert_eq!(l.is_some(), present, "{label} {class} {at:?}");
                if let Some(l) = l {
                    assert!((l.structure - 0.5).abs() < 1e-9, "{label} {class} {at:?}");
                }
            }
        }
    }
}

/// Each set's `Zones.cfg` reads its padded values as written (the packs pad `Critical=Yes`
/// and `Category=Engines Room` with spaces or tabs before a comment): the keel zone
/// `NKeel` is critical in every set (*data*: stock 0.05, OAE and GWX 0.02; the packs' with a
/// `Crash Depth` of 18 m), and every engine room is found by its trimmed category (stock 15
/// zones, the packs 16).
#[test]
#[ignore]
fn real_damage_control_padded_zone_flags_read_as_written() {
    use opensh_sim::damage::flotation::FloatTable;
    for (label, vfs) in data_sets() {
        let t = FloatTable::load(&vfs);
        let keel = t
            .zones
            .values()
            .find(|z| z.name.eq_ignore_ascii_case("NKeel"))
            .unwrap_or_else(|| panic!("{label}: no NKeel"));
        let want = if label == "stock" { 0.05 } else { 0.02 };
        assert!(
            (keel.critical_chance - want).abs() < 1e-9,
            "{label}: NKeel {keel:?}"
        );
        if label != "stock" {
            assert_eq!(keel.crash_depth, 18.0, "{label}: NKeel {keel:?}");
        }
        let engines = t
            .zones
            .values()
            .filter(|z| z.category == "Engines Room")
            .count();
        let least = if label == "stock" { 15 } else { 16 };
        eprintln!("{label}: NKeel {keel:?}; {engines} engine rooms");
        assert!(engines >= least, "{label}: {engines} engine rooms");
    }
}
