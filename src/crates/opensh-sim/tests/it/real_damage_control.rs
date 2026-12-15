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
