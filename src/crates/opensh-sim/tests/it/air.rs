//! Aircraft: patrol, detection of a surfaced boat, attack runs with depth charges, flak,
//! fuel and return (synthetic scenarios, no data).

use crate::common::boat_class;
use std::sync::Arc;

use glam::DVec3;
use opensh_sim::air::{AirMode, AirRoute, AirWaypoint, AircraftParams};
use opensh_sim::guns::{FireMode, GunCommand, GunParams, GunStation};
use opensh_sim::physics::KNOT;
use opensh_sim::state::ClassParams;
use opensh_sim::{
    Body, Command, Order, Side, SimEvent, SimEventKind, SimState, UnitClass, UnitId, UnitKind, step,
};

fn plane_class(radius: f64) -> UnitClass {
    UnitClass {
        name: "plane".into(),
        model: String::new(),
        params: ClassParams::Aircraft(AircraftParams {
            radius,
            ..AircraftParams::stand_in_patrol()
        }),
    }
}

struct World {
    state: SimState,
    boat: UnitId,
    plane: UnitId,
    events: Vec<SimEvent>,
}

impl World {
    /// A surfaced boat (Axis, the player) at the origin heading east at 10 kn and a patrol
    /// aircraft (Allies) `range` m north at `height` heading south.
    fn new(seed: u64, range: f64, height: f64, radius: f64) -> Self {
        let mut state = SimState::new(seed);
        let b = state.add_class(boat_class());
        let p = state.add_class(plane_class(radius));
        let boat = state.spawn(
            "boat",
            UnitKind::Submarine,
            Side::Axis,
            b,
            true,
            Body {
                heading: 90f64.to_radians(),
                speed: 10.0 * KNOT,
                ..Body::default()
            },
        );
        let plane = state.spawn(
            "plane",
            UnitKind::Aircraft,
            Side::Allies,
            p,
            false,
            Body {
                position: DVec3::new(0.0, height, -range),
                heading: std::f64::consts::PI,
                speed: 60.0,
                ..Body::default()
            },
        );
        let mut w = World {
            state,
            boat,
            plane,
            events: Vec::new(),
        };
        w.order(Command::Speed(10.0 * KNOT));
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

    fn give_flak(&mut self) {
        self.state
            .guns
            .set_mounts(self.boat, vec![Arc::new(GunParams::stand_in_flak())]);
        for command in [
            GunCommand::Man {
                station: GunStation::Flak,
                manned: true,
            },
            GunCommand::Mode {
                station: GunStation::Flak,
                mode: FireMode::FireAtWill,
            },
        ] {
            self.order(Command::Guns(command));
        }
    }
}

#[test]
fn patrol_aircraft_attacks_a_surfaced_boat_with_depth_charges() {
    let mut w = World::new(7, 7000.0, 300.0, 1_000_000.0);
    let plane = w.plane;
    let t_attack = w.run_until(300.0, |w| {
        w.count(
            |k| matches!(k, SimEventKind::AircraftAttacking { aircraft, .. } if *aircraft == plane),
        ) > 0
    });
    let t_attack = t_attack.expect("the aircraft sees the boat and attacks");
    let t_drop = w
        .run_until(300.0, |w| {
            w.count(|k| matches!(k, SimEventKind::StoreReleased { .. })) > 0
        })
        .expect("releases a stick");
    let boat = w.boat;
    w.run_until(60.0, |_| false);
    let released = w.count(|k| matches!(k, SimEventKind::StoreReleased { .. }));
    let launched = w.count(|k| matches!(k, SimEventKind::DepthChargeLaunched { .. }));
    let detonated = w.count(|k| matches!(k, SimEventKind::DepthChargeDetonated { .. }));
    let damaged = w.count(|k| matches!(k, SimEventKind::Damaged { unit, .. } if *unit == boat));
    eprintln!(
        "attack after {t_attack:.0} s, first release {t_drop:.0} s later; {released} released, \
         {launched} in the water, {detonated} detonated, {damaged} damage events, boat \
         integrity {:.2}",
        w.state.damage.integrity(boat)
    );
    // A level bomber drops its whole load (6 stores) in one pass.
    assert!((2..=6).contains(&released), "{released}");
    assert_eq!(launched, released);
    assert_eq!(detonated, released);
}

#[test]
fn a_boat_crossing_at_speed_gets_her_stores_within_three_passes() {
    // The boat runs east at 17 kn across the aircraft's southward approach: the aircraft
    // sees its drop would go wide, pushes over early enough to come down low near the drop
    // point and lets go on its third pass at the latest (it took six when it pushed over at
    // half the reach).
    let mut w = World::new(7, 7000.0, 300.0, 1_000_000.0);
    w.order(Command::Speed(17.0 * KNOT));
    let plane = w.plane;
    let mut runs = 0;
    let mut last = None;
    let mut released_on = None;
    for _ in 0..(600 * 20) {
        step(&mut w.state, &[], &mut w.events);
        let phase = w.state.air.view(plane).map(|v| v.phase);
        if phase != last && phase == Some(opensh_sim::air::AttackPhase::Run) {
            runs += 1;
        }
        last = phase;
        if w.count(|k| matches!(k, SimEventKind::StoreReleased { .. })) > 0 {
            released_on = Some(runs);
            break;
        }
    }
    eprintln!("first release on pass {released_on:?}");
    assert!(
        released_on.is_some_and(|n| (1..=3).contains(&n)),
        "{released_on:?}"
    );
}

#[test]
fn deep_boat_is_not_attacked() {
    // Deep before the aircraft could see her: nothing to find, nothing dropped.
    let mut w = World::new(7, 7000.0, 300.0, 1_000_000.0);
    w.state.bodies[w.boat.index()].position.y = -80.0;
    w.order(Command::Depth(80.0));
    w.run_until(420.0, |_| false);
    assert_eq!(
        w.count(|k| matches!(k, SimEventKind::AircraftAttacking { .. })),
        0
    );
    assert_eq!(
        w.count(|k| matches!(k, SimEventKind::StoreReleased { .. })),
        0
    );
}

#[test]
fn a_crash_dive_does_not_shake_off_an_attacking_aircraft() {
    // The aircraft keeps its target the data's `Lost contact time` after the last sighting
    // and makes its passes over the dead-reckoned datum, the boat dived or not.
    let mut w = World::new(7, 7000.0, 300.0, 1_000_000.0);
    let plane = w.plane;
    w.run_until(300.0, |w| {
        w.count(
            |k| matches!(k, SimEventKind::AircraftAttacking { aircraft, .. } if *aircraft == plane),
        ) > 0
    })
    .expect("the aircraft sees the boat and attacks");
    // She is at once deep, far below anything the aircraft can see.
    let boat = w.boat;
    w.state.bodies[boat.index()].position.y = -60.0;
    w.order(Command::Depth(60.0));
    let t = w.run_until(600.0, |w| {
        w.count(|k| matches!(k, SimEventKind::StoreReleased { .. })) > 0
    });
    let deep = w.state.bodies[boat.index()].depth();
    eprintln!("first release {t:?} s after the dive order, boat at {deep:.0} m");
    assert!(t.is_some(), "stores go down on the datum");
    assert!(deep > 20.0, "released on the dived boat: {deep:.0} m");
}

#[test]
fn flak_damages_or_downs_an_attacking_aircraft() {
    let mut downed = 0;
    let mut damaged = 0;
    let runs = 10;
    for seed in 0..runs {
        let mut w = World::new(seed, 6000.0, 300.0, 1_000_000.0);
        w.give_flak();
        let plane = w.plane;
        w.run_until(400.0, |w| !w.state.units[plane.index()].alive);
        let fired = w.count(|k| matches!(k, SimEventKind::GunFired { .. }));
        assert!(fired > 0, "flak fires");
        damaged += usize::from(
            w.count(|k| matches!(k, SimEventKind::AircraftDamaged { unit, .. } if *unit == plane))
                > 0,
        );
        downed += usize::from(
            w.count(
                |k| matches!(k, SimEventKind::AircraftDestroyed { unit, .. } if *unit == plane),
            ) > 0,
        );
    }
    eprintln!("flak: {damaged}/{runs} aircraft hit, {downed}/{runs} shot down");
    assert!(damaged > 0);
}

/// An aircraft looks with the visual record its own `.sns` links, as ships do: with a 16 km
/// record it can see a boat 8.5 km off, beyond the shared `AI_Visual` set's 8 km, which holds
/// only for one without a record of its own. Its reach (the map's circle, and what keeps the
/// pair in play) goes with it.
#[test]
fn an_aircraft_sees_with_its_own_visual_record() {
    use opensh_sim::asw::AswFit;
    use opensh_sim::asw::data::{AiEye, EyeFit};
    let look = |eye: EyeFit| {
        let mut w = World::new(4, 8500.0, 500.0, 400_000.0);
        w.state.sensors.visual.ai_range = 8000.0;
        w.state.sensors.visual.aircraft_range = 8000.0;
        let fit = AswFit {
            eye,
            ..AswFit::default()
        };
        opensh_sim::asw::set_fit(&mut w.state, w.plane, fit);
        // The pair held 8.5 km apart for a few rounds (the first may be a slow one, 13 s).
        for _ in 0..400 {
            w.state.bodies[w.plane.index()].position = DVec3::new(0.0, 500.0, -8500.0);
            w.state.bodies[w.boat.index()].position = DVec3::ZERO;
            step(&mut w.state, &[], &mut w.events);
        }
        (
            opensh_sim::sensors::sensor_ranges(&w.state, w.plane).visual,
            w.state.sensors.time_to_detect(w.plane, w.boat),
        )
    };
    let (reach, time) = look(EyeFit::Own(AiEye {
        band: (0.0, 16_000.0),
        ..AiEye::default_eyes()
    }));
    assert_eq!(reach, 16_000.0);
    assert!(time.is_some(), "the boat is within its own record");
    assert_eq!(look(EyeFit::Config), (8000.0, None));
}

#[test]
fn aircraft_returns_and_lands_when_fuel_runs_low() {
    // 60 km radius of action: little time on patrol, then home.
    let mut w = World::new(3, 50_000.0, 300.0, 60_000.0);
    w.state.air.set_route(
        w.plane,
        AirRoute {
            waypoints: vec![AirWaypoint {
                position: DVec3::new(30_000.0, 300.0, -50_000.0),
                speed: None,
                jump: None,
            }],
            remove_at_end: false,
        },
    );
    w.state
        .air
        .set_base(w.plane, DVec3::new(0.0, 0.0, -80_000.0));
    let plane = w.plane;
    let t = w.run_until(3600.0, |w| {
        w.count(|k| matches!(k, SimEventKind::AircraftLanded { unit, .. } if *unit == plane)) > 0
    });
    assert!(t.is_some(), "lands");
    assert_eq!(
        w.state.air.view(plane).map(|v| v.mode),
        Some(AirMode::Landed)
    );
    assert!(w.state.units[plane.index()].removed);
}

#[test]
fn a_carriers_aircraft_follows_her_and_lands_on_her() {
    let mut w = World::new(3, 50_000.0, 300.0, 60_000.0);
    let class = w.state.add_class(UnitClass {
        name: "carrier".into(),
        model: String::new(),
        params: ClassParams::Ship(opensh_sim::physics::ShipParams {
            hull: opensh_sim::physics::HullDims {
                length: 150.0,
                beam: 21.0,
                draught: 7.0,
            },
            mass: 10.0e6,
            ..Default::default()
        }),
    });
    let carrier = w.state.spawn(
        "carrier",
        UnitKind::Ship,
        Side::Allies,
        class,
        false,
        Body {
            position: DVec3::new(0.0, 0.0, -80_000.0),
            ..Body::default()
        },
    );
    w.state.air.set_carrier(w.plane, carrier);
    assert_eq!(w.state.air.carrier(w.plane), Some(carrier));
    w.state.air.set_route(
        w.plane,
        AirRoute {
            waypoints: vec![AirWaypoint {
                position: DVec3::new(30_000.0, 300.0, -50_000.0),
                speed: None,
                jump: None,
            }],
            remove_at_end: false,
        },
    );
    // She steams on: 20 km west of where the aircraft left her.
    let _ = w.run_until(60.0, |_| false);
    w.state.bodies[carrier.index()].position = DVec3::new(-20_000.0, 0.0, -80_000.0);
    let plane = w.plane;
    let t = w.run_until(3600.0, |w| {
        w.count(|k| matches!(k, SimEventKind::AircraftLanded { unit, ditched: false } if *unit == plane)) > 0
    });
    assert!(t.is_some(), "lands on the carrier");
    let at = w.state.bodies[plane.index()].position;
    let d = DVec3::new(at.x + 20_000.0, 0.0, at.z + 80_000.0).length();
    assert!(
        d <= opensh_sim::air::LANDING_RADIUS + 100.0,
        "{d} m from her"
    );
}

#[test]
fn a_crash_dive_with_gun_crews_on_deck_starts_at_once() {
    // Nothing holds the dive for the deck (the observer, 2026-12-14): the crew answers in
    // the tick of the key and the vents open after the answer's delay, as without guns.
    let mut w = World::new(5, 60_000.0, 300.0, 1_000_000.0);
    w.give_flak();
    let first = w.events.len();
    let ordered = w.state.tick;
    w.order(Command::CrashDive);
    let boat = w.boat;
    let answers = |w: &World| -> Vec<opensh_sim::Tick> {
        w.events[first..]
            .iter()
            .filter(|e| {
                matches!(e.kind, SimEventKind::OrderAcknowledged { unit, command: Command::CrashDive } if unit == boat)
            })
            .map(|e| e.tick)
            .collect()
    };
    assert_eq!(answers(&w), [ordered]);
    let t = w.run_until(10.0, |w| w.state.physics.crash_diving(w.boat));
    assert!(
        t.is_some_and(|t| t <= opensh_sim::physics::orders::ACK_CRASH + 0.1),
        "the vents open with the answer's delay: {t:?}"
    );
    w.run_until(60.0, |_| false);
    assert!(w.state.bodies[boat.index()].depth() > 5.0);
    assert_eq!(answers(&w), [ordered], "answered once");
}

#[test]
fn deterministic() {
    let run = || {
        let mut w = World::new(11, 6000.0, 300.0, 1_000_000.0);
        w.give_flak();
        w.run_until(200.0, |_| false);
        w.events
    };
    assert_eq!(run(), run());
}
