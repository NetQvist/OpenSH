//! Unit–unit collisions (`collision`): head-on, glancing, a deep boat under a keel, a boat
//! at periscope depth hit by a deep-draught ship, damage growing with the closing speed.

use std::f64::consts::{FRAC_PI_2, PI};

use glam::DVec3;
use opensh_sim::physics::{Depths, HullDims, KNOT, Propulsion, ShipParams, SubmarineParams};
use opensh_sim::state::ClassParams;
use opensh_sim::{
    Body, Command, Order, Side, SimEvent, SimEventKind, SimState, UnitClass, UnitId, UnitKind, step,
};

const HP: f64 = 745.7;

fn cargo() -> ShipParams {
    ShipParams {
        unit_type: 102,
        hull: HullDims {
            length: 140.0,
            beam: 19.0,
            draught: 8.5,
        },
        mass: 14_225.0e3,
        propulsion: Propulsion {
            max_speed: 16.5 * KNOT,
            power: 10_000.0 * HP,
            rpm: 100.0,
        },
        ..ShipParams::default()
    }
}

fn boat() -> SubmarineParams {
    SubmarineParams {
        ship: ShipParams {
            hull: HullDims {
                length: 67.4,
                beam: 6.2,
                draught: 4.8,
            },
            mass: 769.0e3,
            propulsion: Propulsion {
                max_speed: 17.0 * KNOT,
                power: 3200.0 * HP,
                rpm: 480.0,
            },
            ..ShipParams::default()
        },
        electric: Propulsion {
            max_speed: 7.6 * KNOT,
            power: 750.0 * HP,
            rpm: 290.0,
        },
        submerged_mass: 873.0e3,
        depths: Depths {
            surface: 5.8,
            keel: 5.8,
            periscope: 12.0,
            snorkel: 10.0,
            crash: 70.0,
            max: 220.0,
            torpedo_launch: 20.0,
        },
        ..SubmarineParams::default()
    }
}

struct World {
    state: SimState,
    events: Vec<SimEvent>,
}

impl World {
    fn new() -> Self {
        Self {
            state: SimState::new(3),
            events: Vec::new(),
        }
    }

    fn add(&mut self, params: ClassParams, kind: UnitKind, body: Body) -> UnitId {
        let class = self.state.add_class(UnitClass {
            name: format!("c{}", self.state.classes.len()),
            model: String::new(),
            params,
        });
        let side = if kind == UnitKind::Submarine {
            Side::Axis
        } else {
            Side::Allies
        };
        let id = self.state.spawn("u", kind, side, class, false, body);
        let b = self.state.bodies[id.index()];
        // Hold course, speed and depth.
        let mut orders = vec![
            Order {
                unit: id,
                command: Command::Speed(b.speed),
            },
            Order {
                unit: id,
                command: Command::Course(b.heading),
            },
        ];
        if kind == UnitKind::Submarine {
            orders.push(Order {
                unit: id,
                command: Command::Depth(b.depth() + 5.8),
            });
        }
        step(&mut self.state, &orders, &mut self.events);
        id
    }

    fn run(&mut self, seconds: f64) {
        for _ in 0..(seconds * 20.0) as usize {
            step(&mut self.state, &[], &mut self.events);
        }
    }

    fn collisions(&self) -> Vec<(UnitId, UnitId, f64)> {
        self.events
            .iter()
            .filter_map(|e| match e.kind {
                SimEventKind::Collision { a, b, speed } => Some((a, b, speed)),
                _ => None,
            })
            .collect()
    }

    fn integrity(&self, id: UnitId) -> f64 {
        self.state.damage.integrity(id)
    }
}

fn body(x: f64, z: f64, heading: f64, speed: f64, depth: f64) -> Body {
    Body {
        position: DVec3::new(x, -depth, z),
        heading,
        speed,
        ..Body::default()
    }
}

/// A cargo ship rams a surfaced boat beam-on at `kt`; returns the boat's integrity lost and
/// the closing speed of the first contact.
fn ram(kt: f64) -> (f64, f64, World, UnitId, UnitId) {
    ram_with(kt, 1.0)
}

/// [`ram`] with the data set's collision factor on the boat's hull damage.
fn ram_with(kt: f64, factor: f64) -> (f64, f64, World, UnitId, UnitId) {
    let mut w = World::new();
    w.state.tuning.boat_collision_factor = factor;
    let sub = w.add(
        ClassParams::Submarine(boat()),
        UnitKind::Submarine,
        body(0.0, 0.0, FRAC_PI_2, 0.0, 0.0),
    );
    // North of the boat heading south (heading π), bow 30 m off its side.
    let ship = w.add(
        ClassParams::Ship(cargo()),
        UnitKind::Ship,
        body(0.0, -(70.0 + 3.1 + 30.0), PI, kt * KNOT, 0.0),
    );
    let before = w.integrity(sub);
    w.run(60.0);
    let first = w.collisions().first().map_or(0.0, |c| c.2);
    (before - w.integrity(sub), first, w, sub, ship)
}

#[test]
fn ramming_a_surfaced_boat_damages_it_and_scales_with_speed() {
    let (slow, v_slow, ..) = ram(4.0);
    let (fast, v_fast, w, sub, ship) = ram(12.0);
    println!(
        "cargo ship rams a surfaced boat beam-on: 4 kt closing {v_slow:.2} m/s, integrity \
         lost {slow:.3}; 12 kt closing {v_fast:.2} m/s, lost {fast:.3}; ship lost {:.3}; \
         boat alive {}",
        1.0 - w.integrity(ship),
        w.state.units[sub.index()].alive
    );
    assert!(v_slow > 1.5 && v_fast > 5.0);
    assert!(fast > slow && slow > 0.0);
    // The heavy ship barely notices.
    assert!(1.0 - w.integrity(ship) < fast);
}

#[test]
fn head_on_ships_stop_each_other() {
    let mut w = World::new();
    let a = w.add(
        ClassParams::Ship(cargo()),
        UnitKind::Ship,
        body(0.0, 0.0, 0.0, 8.0 * KNOT, 0.0),
    );
    let b = w.add(
        ClassParams::Ship(cargo()),
        UnitKind::Ship,
        body(0.0, -200.0, PI, 8.0 * KNOT, 0.0),
    );
    w.run(30.0);
    let c = w.collisions();
    assert!(!c.is_empty());
    let (pa, pb) = (
        w.state.bodies[a.index()].position,
        w.state.bodies[b.index()].position,
    );
    println!(
        "head-on at 8 + 8 kt: closing {:.2} m/s, speeds after {:.2} / {:.2} m/s, gap {:.1} m, \
         integrity {:.3} / {:.3}",
        c[0].2,
        w.state.bodies[a.index()].speed,
        w.state.bodies[b.index()].speed,
        (pa - pb).length(),
        w.integrity(a),
        w.integrity(b)
    );
    assert!((c[0].2 - 16.0 * KNOT).abs() < 1.0);
    // Never pass through each other.
    assert!(pa.z > pb.z);
    // Crumpled bows, both still afloat.
    assert!(w.integrity(a) < 1.0 && w.integrity(b) < 1.0);
    assert!(w.state.units[a.index()].alive && w.state.units[b.index()].alive);
}

#[test]
fn glancing_blow_is_light() {
    // Parallel courses, the faster ship drifting in: small closing speed, little damage.
    let mut w = World::new();
    let a = w.add(
        ClassParams::Ship(cargo()),
        UnitKind::Ship,
        body(0.0, 0.0, 0.0, 8.0 * KNOT, 0.0),
    );
    let b = w.add(
        ClassParams::Ship(cargo()),
        UnitKind::Ship,
        body(19.5, 20.0, std::f64::consts::TAU - 0.03, 8.5 * KNOT, 0.0),
    );
    w.run(30.0);
    let c = w.collisions();
    println!(
        "glancing: {} contacts, first closing {:.2} m/s, integrity {:.4} / {:.4}",
        c.len(),
        c.first().map_or(0.0, |c| c.2),
        w.integrity(a),
        w.integrity(b)
    );
    assert!(!c.is_empty() && c[0].2 < 1.0);
    assert!(w.integrity(a) > 0.95 && w.integrity(b) > 0.95);
}

#[test]
fn a_deep_boat_passes_under_a_keel_and_a_shallow_one_is_hit() {
    let pass = |keel: f64| {
        let mut w = World::new();
        let sub = w.add(
            ClassParams::Submarine(boat()),
            UnitKind::Submarine,
            body(0.0, 0.0, FRAC_PI_2, 0.0, keel - 5.8),
        );
        w.add(
            ClassParams::Ship(cargo()),
            UnitKind::Ship,
            body(0.0, -150.0, PI, 10.0 * KNOT, 0.0),
        );
        w.run(60.0);
        (w.collisions().len(), w.integrity(sub))
    };
    let (deep, deep_integrity) = pass(30.0);
    let (scope, scope_integrity) = pass(12.0);
    println!(
        "ship over a boat: keel 30 m {deep} contacts ({deep_integrity:.3}), periscope depth \
         {scope} contacts ({scope_integrity:.3})"
    );
    assert_eq!(deep, 0);
    assert!(scope > 0 && scope_integrity < 1.0);
}

/// The packs' the patch settings file (data) multiplies a boat's collision damage from a ship (OAE 16,
/// GWX 8; stock 1): the same ram costs the boat more, the ship the same.
#[test]
fn the_collision_factor_scales_the_boats_damage_only() {
    let (stock, _, ws, _, ship_s) = ram_with(2.0, 1.0);
    let (packs, _, wp, _, ship_p) = ram_with(2.0, 8.0);
    println!("2 kt ram: boat loses {stock:.3} at factor 1, {packs:.3} at factor 8");
    assert!(stock > 0.0 && packs > 4.0 * stock, "{stock} {packs}");
    assert!((ws.integrity(ship_s) - wp.integrity(ship_p)).abs() < 1e-9);
}
