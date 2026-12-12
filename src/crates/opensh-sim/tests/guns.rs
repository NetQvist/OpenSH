//! Guns: deck gun against a merchant, rough-sea and submerged limits, ships' guns against
//! a surfaced boat (synthetic scenarios, no data).

use std::sync::Arc;

use glam::DVec3;
use opensh_sim::guns::{self, AmmoKind, FireMode, GunCommand, GunParams, GunStation};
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

/// A small merchant (about 2000 GRT).
fn merchant_class() -> UnitClass {
    UnitClass {
        name: "merchant".into(),
        model: String::new(),
        params: ClassParams::Ship(ShipParams {
            hull: HullDims {
                length: 78.3,
                beam: 10.6,
                draught: 6.8,
            },
            mass: 2.325e6,
            propulsion: Propulsion {
                max_speed: 10.0 * KNOT,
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
    /// A surfaced boat (Axis, the player) at the origin, stopped, and a ship (Allies)
    /// `range` m north heading east at `speed` knots.
    fn new(seed: u64, range: f64, speed: f64, ship: UnitClass) -> Self {
        let mut state = SimState::new(seed);
        let b = state.add_class(boat_class());
        let s = state.add_class(ship);
        let boat = state.spawn(
            "boat",
            UnitKind::Submarine,
            Side::Axis,
            b,
            true,
            Body::default(),
        );
        let ship = state.spawn(
            "ship",
            UnitKind::Ship,
            Side::Allies,
            s,
            false,
            Body {
                position: DVec3::new(0.0, 0.0, -range),
                heading: 90f64.to_radians(),
                speed: speed * KNOT,
                ..Body::default()
            },
        );
        let mut w = World {
            state,
            boat,
            ship,
            events: Vec::new(),
        };
        let orders = [Order {
            unit: ship,
            command: Command::Speed(speed * KNOT),
        }];
        step(&mut w.state, &orders, &mut w.events);
        w
    }

    fn order(&mut self, command: Command) {
        step(
            &mut self.state,
            &[Order {
                unit: self.boat,
                command,
            }],
            &mut self.events,
        );
    }

    fn man_deck_gun(&mut self, target: Option<UnitId>) {
        self.state
            .guns
            .set_mounts(self.boat, vec![Arc::new(GunParams::stand_in_deck_gun())]);
        for command in [
            GunCommand::Man {
                station: GunStation::Deck,
                manned: true,
            },
            GunCommand::Target {
                station: GunStation::Deck,
                target,
            },
            GunCommand::Mode {
                station: GunStation::Deck,
                mode: FireMode::FireAtWill,
            },
        ] {
            self.order(Command::Guns(command));
        }
    }

    fn run_until(&mut self, seconds: f64, f: impl Fn(&World) -> bool) -> Option<f64> {
        let start = self.state.tick.seconds();
        for _ in 0..(seconds * 20.0).round() as u64 {
            step(&mut self.state, &[], &mut self.events);
            if f(self) {
                return Some(self.state.tick.seconds() - start);
            }
        }
        None
    }

    fn count(&self, f: impl Fn(&SimEventKind) -> bool) -> usize {
        self.events.iter().filter(|e| f(&e.kind)).count()
    }
}

#[test]
fn deck_gun_sinks_a_small_merchant() {
    let mut times = Vec::new();
    let mut rounds = Vec::new();
    let mut hits = Vec::new();
    for seed in 0..5 {
        let mut w = World::new(seed, 1500.0, 0.0, merchant_class());
        let ship = w.ship;
        w.man_deck_gun(Some(ship));
        let t = w.run_until(3600.0, |w| !w.state.units[ship.index()].alive);
        let fired = w.count(|k| matches!(k, SimEventKind::GunFired { .. }));
        let hit =
            w.count(|k| matches!(k, SimEventKind::ShellHit { target, .. } if *target == ship));
        let t = t.expect("the merchant sinks within the hour");
        times.push(t);
        rounds.push(fired);
        hits.push(hit);
    }
    eprintln!(
        "deck gun vs ~2000 GRT at 1.5 km: sunk after {times:.0?} s, {rounds:?} rounds, {hits:?} hits"
    );
    for &r in &rounds {
        assert!(r <= 160, "within the ready ammunition: {r}");
    }
}

#[test]
fn player_holds_fire_until_ordered() {
    let mut w = World::new(1, 1500.0, 0.0, merchant_class());
    w.state
        .guns
        .set_mounts(w.boat, vec![Arc::new(GunParams::stand_in_deck_gun())]);
    w.order(Command::Guns(GunCommand::Man {
        station: GunStation::Deck,
        manned: true,
    }));
    w.run_until(60.0, |_| false);
    assert_eq!(w.count(|k| matches!(k, SimEventKind::GunFired { .. })), 0);
    w.order(Command::Guns(GunCommand::Mode {
        station: GunStation::Deck,
        mode: FireMode::FireAtWill,
    }));
    w.run_until(60.0, |_| false);
    assert!(w.count(|k| matches!(k, SimEventKind::GunFired { .. })) > 0);
}

#[test]
fn no_gunnery_in_rough_seas_or_submerged() {
    let mut w = World::new(1, 1500.0, 0.0, merchant_class());
    w.state.sensors.environment.sea_state = 5.0;
    w.man_deck_gun(None);
    w.run_until(60.0, |_| false);
    assert_eq!(w.count(|k| matches!(k, SimEventKind::GunFired { .. })), 0);
    let views = guns::station_views(&w.state, w.boat);
    assert!(!views[0].ready);

    let mut w = World::new(1, 1500.0, 0.0, merchant_class());
    w.man_deck_gun(None);
    w.order(Command::Depth(20.0));
    w.events.clear();
    w.run_until(120.0, |_| false);
    let after_dive = w
        .events
        .iter()
        .filter(|e| matches!(e.kind, SimEventKind::GunFired { .. }))
        .count();
    w.events.clear();
    w.run_until(60.0, |_| false);
    assert_eq!(w.count(|k| matches!(k, SimEventKind::GunFired { .. })), 0);
    eprintln!("rounds while the deck cleared: {after_dive}");
}

#[test]
fn ammunition_choice_and_count() {
    let mut w = World::new(2, 1500.0, 0.0, merchant_class());
    let ship = w.ship;
    w.man_deck_gun(Some(ship));
    w.order(Command::Guns(GunCommand::Ammo {
        station: GunStation::Deck,
        ammo: AmmoKind::ArmourPiercing,
    }));
    w.run_until(60.0, |_| false);
    let views = guns::station_views(&w.state, w.boat);
    let ap = views[0]
        .rounds
        .iter()
        .find(|(k, _)| *k == AmmoKind::ArmourPiercing)
        .map(|(_, n)| *n);
    let fired = w.count(|k| matches!(k, SimEventKind::GunFired { .. })) as u32;
    let full = GunParams::stand_in_deck_gun()
        .ammo
        .iter()
        .find(|a| a.kind == AmmoKind::ArmourPiercing)
        .map(|a| a.amount);
    assert_eq!(ap.map(|n| n + fired), full);
    assert!(views[0].firing);
}

#[test]
fn escort_guns_hit_a_surfaced_boat() {
    let mut hits_total = 0;
    let mut rounds_total = 0;
    for seed in 0..5 {
        let mut w = World::new(seed, 3000.0, 0.0, opensh_sim::asw::stand_in_escort_class());
        let ship = w.ship;
        w.state
            .guns
            .set_mounts(ship, vec![Arc::new(GunParams::stand_in_ship_gun())]);
        let boat = w.boat;
        w.run_until(180.0, |_| false);
        rounds_total +=
            w.count(|k| matches!(k, SimEventKind::GunFired { unit, .. } if *unit == ship));
        hits_total +=
            w.count(|k| matches!(k, SimEventKind::ShellHit { target, .. } if *target == boat));
    }
    eprintln!(
        "escort 4-inch at a stopped surfaced boat, 3 km, 3 min x5: {hits_total} hits of {rounds_total} rounds"
    );
    assert!(rounds_total > 0 && hits_total > 0);
}
