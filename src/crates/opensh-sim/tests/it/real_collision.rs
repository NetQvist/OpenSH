//! Real-data tests of collisions between hulls (`collision`, `documentation/simulation/
//! collisions.md`): the `.zon` boxes as hulls in every set, a ram at the boat's bow against
//! one at her stern, a glancing blow against a beam-on one, a dived boat struck by a keel,
//! the save round trip and determinism. Ignored by default; roots from `OPENSH_DATA`,
//! `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX`. Run from `src/` with
//! `cargo test -p opensh-sim --release --test it real_collision -- --ignored --nocapture`.

use std::f64::consts::{FRAC_PI_2, PI};

use glam::DVec3;
use opensh_save::SaveDoc;
use opensh_sim::collision::hull::{self, HullShape};
use opensh_sim::damage::equipment::host_index;
use opensh_sim::damage::keel;
use opensh_sim::data::UnitCatalog;
use opensh_sim::physics::KNOT;
use opensh_sim::save::{self, RestoreData};
use opensh_sim::state::ClassParams;
use opensh_sim::{
    Body, Command, Order, Side, SimEvent, SimEventKind, SimState, UnitId, UnitKind, step,
};
use opensh_testkit::data_sets;
use opensh_vfs::Vfs;

/// The boat, the rammer and the deep-draught merchant of every set.
const BOAT: &str = "SSTypeVIIC";
const ESCORT: &str = "DDFletcher";
const MERCHANT: &str = "KLS";

/// Every ship and submarine class: how many take their hull from the data's boxes, and the
/// boxes' span against the cfg length.
#[test]
#[ignore]
fn real_collision_hull_boxes() {
    for (label, vfs) in data_sets() {
        let catalog = UnitCatalog::build(&vfs);
        let (mut classes, mut with_zon, mut hulls, mut boxes) = (0, 0, 0, 0);
        let mut spans = Vec::new();
        for e in catalog.entries() {
            if !matches!(e.kind, UnitKind::Ship | UnitKind::Submarine) {
                continue;
            }
            let Ok(class) = catalog.load(&vfs, &e.class_name) else {
                continue;
            };
            let p = match &class.params {
                ClassParams::Ship(p) => p,
                ClassParams::Submarine(s) => &s.ship,
                _ => continue,
            };
            classes += 1;
            let stem = class.model.trim_end_matches(".dat");
            if vfs.read(&format!("{stem}.zon")).is_ok()
                && !opensh_sim::fire::data::placed_boxes(&vfs, &class.model).is_empty()
            {
                with_zon += 1;
            }
            let h = p.hull;
            if let Some(shape) = HullShape::load(&vfs, &class.model, h.length, h.beam, h.draught) {
                hulls += 1;
                boxes += shape.boxes.len();
                spans.push((shape.hi.z - shape.lo.z) / h.length);
            }
        }
        spans.sort_by(f64::total_cmp);
        let median = spans.get(spans.len() / 2).copied().unwrap_or(0.0);
        println!(
            "{label}: {classes} ship and boat classes, {with_zon} with .zon boxes, {hulls} hulls \
             from the boxes ({boxes} boxes), span / cfg length median {median:.2} \
             ({:.2}..{:.2})",
            spans.first().unwrap_or(&0.0),
            spans.last().unwrap_or(&0.0)
        );
        assert!(
            hulls * 10 >= with_zon * 9,
            "{label}: few hulls from the boxes"
        );
        assert!((0.85..=1.05).contains(&median), "{label}: span {median}");
        // The boat's hull carries her compartments' zones (bow and stern torpedo rooms).
        let class = catalog.load(&vfs, BOAT).expect("boat class");
        let ClassParams::Submarine(s) = &class.params else {
            panic!("{label}: {BOAT} is not a boat");
        };
        let h = s.ship.hull;
        let shape =
            HullShape::load(&vfs, &class.model, h.length, h.beam, h.draught).expect("boat hull");
        let zones: Vec<u32> = shape.boxes.iter().filter_map(|b| b.zone).collect();
        assert!(
            zones.contains(&36) && zones.contains(&37),
            "{label}: {zones:?}"
        );
    }
}

struct World {
    state: SimState,
    events: Vec<SimEvent>,
    boat: UnitId,
    other: UnitId,
}

impl World {
    fn run(&mut self, seconds: f64) {
        for _ in 0..(seconds * 20.0) as usize {
            step(&mut self.state, &[], &mut self.events);
        }
    }

    fn collisions(&self) -> Vec<f64> {
        self.events
            .iter()
            .filter_map(|e| match e.kind {
                SimEventKind::Collision { speed, .. } => Some(speed),
                _ => None,
            })
            .collect()
    }

    /// The boat's compartments with damage of their own or to an item they host (stern
    /// first), then the tower, casing and flak with damage of their own.
    fn damaged(&self) -> Vec<usize> {
        let d = &self.state.damage;
        let mut out: Vec<usize> = d
            .compartment_views(self.boat)
            .iter()
            .enumerate()
            .filter(|(_, c)| c.damage > 0.0)
            .map(|(k, _)| k)
            .collect();
        for e in d.equipment(self.boat) {
            if d.equipment_health(self.boat, e.slot) < 1.0
                && let Some(c) = host_index(e.location)
                && !out.contains(&c)
            {
                out.push(c);
            }
        }
        // The tower, the deck casing and the flak by their location index (8, 9, 10).
        for at in [
            opensh_sim::crew::Compartment::Bridge,
            opensh_sim::crew::Compartment::DeckGun,
            opensh_sim::crew::Compartment::Flak,
        ] {
            if d.location_damage(self.boat, at) > 0.0
                && let Some(k) = opensh_sim::damage::equipment::location_index(at)
            {
                out.push(k);
            }
        }
        out.sort_unstable();
        out
    }

    fn items_damaged(&self) -> usize {
        self.events
            .iter()
            .filter(|e| {
                matches!(e.kind, SimEventKind::EquipmentDamaged { unit, .. } if unit == self.boat)
            })
            .count()
    }
}

/// The data's boat stopped at `depth` (reference depth, m) heading east at the origin, and
/// `other` (a class of the set) at `at` heading `heading` at `kt`, holding course and speed.
fn world(vfs: &Vfs, other: &str, depth: f64, at: DVec3, heading: f64, kt: f64) -> World {
    let (mut w, orders) = unstepped(vfs, other, depth, at, heading, kt);
    step(&mut w.state, &orders, &mut w.events);
    w
}

/// [`world`] before its first step, with the orders for it.
fn unstepped(
    vfs: &Vfs,
    other: &str,
    depth: f64,
    at: DVec3,
    heading: f64,
    kt: f64,
) -> (World, Vec<Order>) {
    let catalog = UnitCatalog::build(vfs);
    let mut state = SimState::new(5);
    let bc = state.add_class(catalog.load(vfs, BOAT).expect("boat"));
    let oc = state.add_class(catalog.load(vfs, other).expect("other class"));
    let boat = state.spawn(
        "boat",
        UnitKind::Submarine,
        Side::Axis,
        bc,
        false,
        Body {
            position: DVec3::new(0.0, -depth, 0.0),
            heading: FRAC_PI_2,
            ..Body::default()
        },
    );
    let other = state.spawn(
        "other",
        UnitKind::Ship,
        // The boat's own side: an enemy escort now turns on her the moment it sees her
        // (no reaction delay) and would not hold the course the test sets.
        Side::Axis,
        oc,
        false,
        Body {
            position: at,
            heading,
            speed: kt * KNOT,
            ..Body::default()
        },
    );
    opensh_sim::damage::load_equipment(vfs, &mut state, boat).expect("boat equipment");
    keel::equip(vfs, &mut state);
    opensh_sim::fire::equip(vfs, &mut state);
    hull::equip(vfs, &mut state);
    let mut orders = vec![
        Order {
            unit: other,
            command: Command::Speed(kt * KNOT),
        },
        Order {
            unit: other,
            command: Command::Course(heading),
        },
        Order {
            unit: boat,
            command: Command::Speed(0.0),
        },
    ];
    if depth > 0.0 {
        // The depth order is the keel's.
        let ClassParams::Submarine(p) = &state.class_of(boat).params else {
            unreachable!()
        };
        orders.push(Order {
            unit: boat,
            command: Command::Depth(depth + p.depths.surface),
        });
    }
    let w = World {
        state,
        events: Vec::new(),
        boat,
        other,
    };
    (w, orders)
}

/// The escort rams the surfaced boat beam-on at 10 kt, from the north, `along` metres
/// forward of her midships (she heads east: forward is +x).
fn ram_at(vfs: &Vfs, along: f64) -> World {
    let mut w = world(vfs, ESCORT, 0.0, DVec3::new(along, 0.0, -120.0), PI, 10.0);
    w.run(40.0);
    w
}

#[test]
#[ignore]
fn real_collision_bow_and_stern_rams_strike_different_zones() {
    for (label, vfs) in data_sets() {
        let bow = ram_at(&vfs, 22.0);
        let stern = ram_at(&vfs, -22.0);
        let (b, s) = (bow.damaged(), stern.damaged());
        let n = bow.state.damage.compartment_views(bow.boat).len();
        println!(
            "{label}: ram at the bow: closing {:?} m/s, compartments {b:?}, items {}; at the \
             stern: compartments {s:?}, items {}; integrity {:.3} / {:.3}",
            bow.collisions().first(),
            bow.items_damaged(),
            stern.items_damaged(),
            bow.state.damage.integrity(bow.boat),
            stern.state.damage.integrity(stern.boat),
        );
        assert!(!bow.collisions().is_empty() && !stern.collisions().is_empty());
        assert!(
            !b.is_empty() && !s.is_empty(),
            "{label}: no compartment struck"
        );
        // Stern first: the bow ram lands in the fore half, the stern ram in the aft half.
        assert!(
            b.iter().all(|&c| c >= n / 2),
            "{label}: bow ram struck {b:?}"
        );
        assert!(
            s.iter().all(|&c| c < n / 2),
            "{label}: stern ram struck {s:?}"
        );
    }
}

/// A glancing blow does a fraction of a beam-on one's damage: the blow's damage is the
/// energy both hulls lose in the bounce (twoteam/behaviour_spec_two_team.md 6.18 (A)), so
/// it goes with the closing speed squared. Measured as the boat's integrity lost in the
/// tick of the first contact: what she loses later is flooding through the struck
/// compartments, which runs on with time at each set's own flooding rates (OAE's beam-on
/// boat, with a hull of 2000 hit points, loses about half her structure in the blow and
/// then floods; over a fixed window that hid the blows' ratio).
#[test]
#[ignore]
fn real_collision_glancing_blow_against_beam_on() {
    // Runs until the first contact; the integrity lost in that tick.
    let blow = |mut w: World, seconds: f64| {
        let mut t = 0.0;
        while t < seconds && w.collisions().is_empty() {
            w.run(0.05);
            t += 0.05;
        }
        (w.collisions(), 1.0 - w.state.damage.integrity(w.boat))
    };
    for (label, vfs) in data_sets() {
        // Beam-on: heading south onto the boat's side.
        let beam = world(&vfs, ESCORT, 0.0, DVec3::new(0.0, 0.0, -120.0), PI, 12.0);
        // Glancing: 12° off the boat's course, closing on her side from astern.
        let a = 12.0f64.to_radians();
        let start = DVec3::new(-160.0, 0.0, -160.0 * a.tan() - 8.0);
        let glance = world(&vfs, ESCORT, 0.0, start, FRAC_PI_2 + a, 12.0);
        let ((cb, lb), (cg, lg)) = (blow(beam, 40.0), blow(glance, 60.0));
        println!(
            "{label}: beam-on closing {:?} m/s, the blow took {lb:.3}; glancing closing {:?} \
             m/s, the blow took {lg:.3}",
            cb.first(),
            cg.first(),
        );
        assert!(!cb.is_empty() && !cg.is_empty());
        assert!(
            cg[0] < 0.5 * cb[0],
            "{label}: glancing closing {cg:?} vs {cb:?}"
        );
        assert!(lb > 0.0, "{label}: the beam-on blow did no damage");
        assert!(lg < 0.5 * lb, "{label}: {lg:.3} vs {lb:.3}");
    }
}

#[test]
#[ignore]
fn real_collision_dived_boat_struck_by_a_keel() {
    for (label, vfs) in data_sets() {
        let catalog = UnitCatalog::build(&vfs);
        let class = catalog.load(&vfs, BOAT).expect("boat");
        let ClassParams::Submarine(p) = &class.params else {
            panic!()
        };
        let run = |keel: f64| {
            let mut w = world(
                &vfs,
                MERCHANT,
                keel - p.depths.surface,
                DVec3::new(0.0, 0.0, -150.0),
                PI,
                9.0,
            );
            w.run(60.0);
            w
        };
        let scope = run(p.depths.periscope);
        let deep = run(30.0);
        println!(
            "{label}: merchant over the boat: keel at periscope depth ({:.1} m) {} contacts, \
             compartments {:?}, items {}, integrity {:.3}; keel 30 m {} contacts",
            p.depths.periscope,
            scope.collisions().len(),
            scope.damaged(),
            scope.items_damaged(),
            scope.state.damage.integrity(scope.boat),
            deep.collisions().len(),
        );
        assert!(
            deep.collisions().is_empty(),
            "{label}: a deep boat was struck"
        );
        assert!(
            !scope.collisions().is_empty(),
            "{label}: no contact at periscope depth"
        );
        assert!(scope.state.damage.integrity(scope.boat) < 1.0);
        assert!(!scope.damaged().is_empty() || scope.items_damaged() > 0);
        // The merchant drove her down.
        let depth = scope.state.bodies[scope.boat.index()].depth();
        assert!(
            depth > p.depths.periscope - p.depths.surface,
            "{label}: depth {depth}"
        );
        let _ = scope.other;
    }
}

/// Saved while the hulls touch, restored into the same world rebuilt: equal, and equal
/// again after running on; the same run twice is the same.
#[test]
#[ignore]
fn real_collision_save_round_trip_and_determinism() {
    for (label, vfs) in data_sets() {
        let catalog = UnitCatalog::build(&vfs);
        let mut a = world(&vfs, ESCORT, 0.0, DVec3::new(15.0, 0.0, -120.0), PI, 10.0);
        // Run until the hulls touch.
        for _ in 0..20 * 40 {
            a.run(0.05);
            if a.state.collisions.touching(a.boat, a.other) {
                break;
            }
        }
        assert!(
            a.state.collisions.touching(a.boat, a.other),
            "{label}: no contact"
        );
        let mut doc = SaveDoc::new();
        save::save(&a.state, &mut doc);
        let text = doc.to_text();
        let (mut b, _) = unstepped(&vfs, ESCORT, 0.0, DVec3::new(15.0, 0.0, -120.0), PI, 10.0);
        let data = RestoreData {
            vfs: &vfs,
            catalog: &catalog,
            date: 19410601,
        };
        save::restore(&mut b.state, &SaveDoc::parse(&text).unwrap(), Some(&data))
            .unwrap_or_else(|e| panic!("{label}: {e}"));
        // The run that goes on meets what a load re-makes on purpose (`documentation/saves.md`).
        a.state.apply_load_resets();
        let diff = save::differences(&a.state, &b.state);
        assert!(diff.is_empty(), "{label}: {}", diff.join("\n"));
        a.run(20.0);
        b.run(20.0);
        let diff = save::differences(&a.state, &b.state);
        assert!(
            diff.is_empty(),
            "{label}: after the load {}",
            diff.join("\n")
        );
        // Determinism: the same ram twice.
        let (x, y) = (ram_at(&vfs, 22.0), ram_at(&vfs, 22.0));
        let diff = save::differences(&x.state, &y.state);
        assert!(
            diff.is_empty(),
            "{label}: two runs differ: {}",
            diff.join("\n")
        );
        assert_eq!(format!("{:?}", x.events), format!("{:?}", y.events));
        println!(
            "{label}: save {} bytes, restored equal, runs equal",
            text.len()
        );
    }
}
