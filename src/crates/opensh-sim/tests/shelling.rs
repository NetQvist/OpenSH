//! An armed merchant and a surfaced boat (synthetic, no data): the merchant that sees the
//! surfaced boat runs and shells it (an unarmed one runs only when attacked); ten minutes of it at 900 m leave
//! the boat afloat with items damaged and no compartment destroyed (fitted to the
//! observation by an agent playing the original stock game, 2026-12-12).

use std::sync::Arc;

use glam::DVec3;
use opensh_sim::guns::{FireMode, GunCommand, GunParams, GunStation};
use opensh_sim::physics::{HullDims, KNOT, Propulsion, ShipParams, SubmarineParams};
use opensh_sim::state::ClassParams;
use opensh_sim::{
    Body, Command, Order, Side, SimEvent, SimEventKind, SimState, UnitClass, UnitId, UnitKind, step,
};

fn boat_class() -> UnitClass {
    UnitClass {
        name: "boat".into(),
        model: String::new(),
        params: ClassParams::Submarine(SubmarineParams {
            ship: ShipParams {
                hull: HullDims {
                    length: 67.1,
                    beam: 6.2,
                    draught: 4.8,
                },
                mass: 761.0e3,
                propulsion: Propulsion {
                    max_speed: 17.0 * KNOT,
                    ..Propulsion::default()
                },
                ..ShipParams::default()
            },
            electric: Propulsion {
                max_speed: 7.6 * KNOT,
                ..Propulsion::default()
            },
            submerged_mass: 865.0e3,
            ..SubmarineParams::default()
        }),
    }
}

/// A C2-sized cargo ship.
fn merchant_class() -> UnitClass {
    UnitClass {
        name: "merchant".into(),
        model: String::new(),
        params: ClassParams::Ship(ShipParams {
            hull: HullDims {
                length: 140.5,
                beam: 19.5,
                draught: 7.8,
            },
            mass: 14.2e6,
            propulsion: Propulsion {
                max_speed: 15.5 * KNOT,
                ..Propulsion::default()
            },
            unit_type: 102,
            ..ShipParams::default()
        }),
    }
}

struct World {
    state: SimState,
    boat: UnitId,
    ship: UnitId,
    events: Vec<SimEvent>,
}

impl World {
    /// The boat (player, Axis) stopped and surfaced at the origin heading north; the
    /// merchant (Allies) stopped broadside 900 m ahead with a stand-in 4-inch gun, on a
    /// helmsman's (empty) route.
    fn new(seed: u64) -> Self {
        let mut state = SimState::new(seed);
        let b = state.add_class(boat_class());
        let m = state.add_class(merchant_class());
        let boat = state.spawn(
            "boat",
            UnitKind::Submarine,
            Side::Axis,
            b,
            true,
            Body::default(),
        );
        let ship = state.spawn(
            "merchant",
            UnitKind::Ship,
            Side::Allies,
            m,
            false,
            Body {
                position: DVec3::new(0.0, 0.0, -900.0),
                heading: 90f64.to_radians(),
                ..Body::default()
            },
        );
        state
            .ai
            .set_route(ship, opensh_sim::ai::Route::new(Vec::new(), 0.0));
        state
            .guns
            .set_mounts(ship, vec![Arc::new(GunParams::stand_in_ship_gun())]);
        World {
            state,
            boat,
            ship,
            events: Vec::new(),
        }
    }

    fn run(&mut self, seconds: f64, orders: &[Order]) {
        step(&mut self.state, orders, &mut self.events);
        for _ in 1..(seconds * 20.0).round() as u64 {
            step(&mut self.state, &[], &mut self.events);
        }
    }

    fn count(&self, f: impl Fn(&SimEventKind) -> bool) -> usize {
        self.events.iter().filter(|e| f(&e.kind)).count()
    }

    /// The boat's deck gun on the merchant (rounds fired at it alert it).
    fn open_fire(&mut self) -> Vec<Order> {
        self.state
            .guns
            .set_mounts(self.boat, vec![Arc::new(GunParams::stand_in_deck_gun())]);
        [
            GunCommand::Man {
                station: GunStation::Deck,
                manned: true,
            },
            GunCommand::Target {
                station: GunStation::Deck,
                target: Some(self.ship),
            },
            GunCommand::Mode {
                station: GunStation::Deck,
                mode: FireMode::FireAtWill,
            },
        ]
        .into_iter()
        .map(|c| Order {
            unit: self.boat,
            command: Command::Guns(c),
        })
        .collect()
    }
}

/// An unarmed merchant that sees the boat is not alerted; rounds fired at it alert it.
#[test]
fn unarmed_merchant_runs_only_when_attacked() {
    let mut w = World::new(3);
    let ship = w.ship;
    w.state.guns.set_mounts(ship, Vec::new());
    w.run(120.0, &[]);
    // Not alerted (it may still try to ram the boat close abeam, `ram`).
    assert!(!w.state.ai.alerted(ship), "not alerted on sight");
    let orders = w.open_fire();
    w.run(60.0, &orders);
    assert!(w.state.ai.alerted(ship), "rounds fired at it alert it");
}

/// An armed merchant that sees the surfaced boat within its guns' reach is alerted
/// without being attacked: it gets under way and opens fire (observed by an agent playing
/// the original stock game, 2026-12-12: "Enemy ship engaging us" at the mission start,
/// before any shot, fire within seconds); it does not ram.
#[test]
fn armed_merchant_engages_a_surfaced_boat_on_sight() {
    let mut w = World::new(3);
    let ship = w.ship;
    w.run(60.0, &[]);
    assert!(w.state.ai.alerted(ship), "alerted on sight");
    assert!(
        w.count(|k| matches!(k, SimEventKind::GunFired { unit, .. } if *unit == ship)) > 0,
        "it opens fire"
    );
    let speed = w.state.bodies[ship.index()].speed / KNOT;
    assert!(speed > 1.0, "it gets under way: {speed:.1} kn");
    assert!(
        w.state.ram.target(ship).is_none(),
        "an armed merchant does not ram"
    );
}

/// A submerged boat does not alarm an armed merchant.
#[test]
fn armed_merchant_ignores_a_submerged_boat() {
    let mut w = World::new(3);
    let (boat, ship) = (w.boat, w.ship);
    w.state.bodies[boat.index()].position.y = -20.0;
    w.run(
        5.0,
        &[Order {
            unit: boat,
            command: Command::Depth(20.0),
        }],
    );
    w.run(60.0, &[]);
    assert!(!w.state.ai.alerted(ship));
}

/// Ten minutes surfaced and stopped 900 m from an alerted armed merchant (default, veteran
/// crew): the boat is hit and damaged and is not lost within six minutes; losing it after
/// 6–9 minutes on some runs feels right (the owner, 2026-12-13, `notes/observed/combat/flak.md`);
/// a boat still afloat is level, no compartment destroyed.
#[test]
fn ten_minutes_of_shelling_at_900_m_are_survivable() {
    let mut damaged = 0;
    let mut hits = 0;
    for seed in 0..4 {
        let mut w = World::new(seed);
        let (boat, ship) = (w.boat, w.ship);
        let now = w.state.tick;
        w.state.ai.alert(ship, now);
        w.run(360.0, &[]);
        assert!(
            w.state.units[boat.index()].alive,
            "seed {seed}: afloat at six minutes"
        );
        w.run(240.0, &[]);
        let h = w.count(|k| matches!(k, SimEventKind::ShellHit { target, .. } if *target == boat));
        let d =
            w.count(|k| matches!(k, SimEventKind::EquipmentDamaged { unit, .. } if *unit == boat));
        let destroyed = w.count(
            |k| matches!(k, SimEventKind::CompartmentDestroyed { unit, .. } if *unit == boat),
        );
        eprintln!(
            "seed {seed}: {} rounds, {h} hits, {d} item reports, integrity {:.2}, flooding {:.2}",
            w.count(|k| matches!(k, SimEventKind::GunFired { unit, .. } if *unit == ship)),
            w.state.damage.integrity(boat),
            w.state.damage.flooding(boat)
        );
        if w.state.units[boat.index()].alive {
            assert_eq!(destroyed, 0, "seed {seed}: no compartment destroyed");
            assert!(w.state.damage.flooding(boat) < 0.2, "seed {seed}: level");
        }
        hits += h;
        damaged += d;
    }
    assert!(hits > 0 && damaged > 0, "the boat is hit and items damaged");
}
