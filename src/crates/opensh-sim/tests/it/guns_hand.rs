//! The player's hand on a gun (`GunCommand::Lay` / `Fire`): the test plays the player at
//! the deck gun and the flak, laying and firing; the crew stands aside for that mount; the
//! mount trains at its speed within its limits; no crew, no fire (synthetic, no data).

use crate::common::boat_class;
use std::sync::Arc;

use glam::DVec3;
use opensh_sim::air::AircraftParams;
use opensh_sim::guns::{self, FireMode, GunCommand, GunLay, GunParams, GunStation};
use opensh_sim::physics::{HullDims, KNOT, ShipParams};
use opensh_sim::state::ClassParams;
use opensh_sim::{
    Body, Command, Order, Side, SimEvent, SimEventKind, SimState, UnitClass, UnitId, UnitKind, step,
};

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
            unit_type: 102,
            ..ShipParams::default()
        }),
    }
}

struct World {
    state: SimState,
    boat: UnitId,
    events: Vec<SimEvent>,
}

impl World {
    /// A surfaced boat (Axis, the player) at the origin heading north, stopped, with the
    /// stand-in deck gun and flak gun.
    fn new(seed: u64) -> Self {
        let mut state = SimState::new(seed);
        let b = state.add_class(boat_class());
        let boat = state.spawn(
            "boat",
            UnitKind::Submarine,
            Side::Axis,
            b,
            true,
            Body::default(),
        );
        state.guns.set_mounts(
            boat,
            vec![
                Arc::new(GunParams::stand_in_deck_gun()),
                Arc::new(GunParams::stand_in_flak()),
            ],
        );
        let mut w = World {
            state,
            boat,
            events: Vec::new(),
        };
        w.step(&[]);
        w
    }

    fn spawn(&mut self, class: UnitClass, kind: UnitKind, body: Body) -> UnitId {
        let c = self.state.add_class(class);
        self.state.spawn("unit", kind, Side::Allies, c, false, body)
    }

    fn step(&mut self, commands: &[GunCommand]) {
        let orders: Vec<Order> = commands
            .iter()
            .map(|&c| Order {
                unit: self.boat,
                command: Command::Guns(c),
            })
            .collect();
        step(&mut self.state, &orders, &mut self.events);
    }

    fn man(&mut self, station: GunStation) {
        self.step(&[GunCommand::Man {
            station,
            manned: true,
        }]);
    }

    fn lay(&mut self, station: GunStation, bearing_deg: f64, elevation: f64) {
        self.step(&[GunCommand::Lay {
            station,
            lay: Some(GunLay {
                mount: 0,
                bearing: bearing_deg.to_radians(),
                elevation,
            }),
        }]);
    }

    /// Runs `seconds`, pulling the trigger every `every` seconds (none: 0).
    fn run(&mut self, seconds: f64, station: GunStation, every: f64) {
        let pull = (every * 20.0).round() as u64;
        for k in 0..(seconds * 20.0).round() as u64 {
            if pull > 0 && k % pull == 0 {
                self.step(&[GunCommand::Fire { station }]);
            } else {
                self.step(&[]);
            }
        }
    }

    fn fired(&self) -> usize {
        let boat = self.boat;
        self.events
            .iter()
            .filter(|e| matches!(e.kind, SimEventKind::GunFired { unit, .. } if unit == boat))
            .count()
    }

    fn hits(&self, target: UnitId) -> usize {
        self.events
            .iter()
            .filter(|e| matches!(e.kind, SimEventKind::ShellHit { target: t, .. } if t == target))
            .count()
    }

    fn pose(&self, station: GunStation) -> guns::MountPose {
        guns::station_views(&self.state, self.boat)
            .into_iter()
            .find(|v| v.station == station)
            .expect("station")
            .mounts[0]
    }
}

/// The deck gun's elevation for `range` m (its range table).
fn elevation_for(range: f64) -> f64 {
    GunParams::stand_in_deck_gun()
        .table
        .at(range)
        .expect("in range")
        .elevation
}

#[test]
fn the_player_lays_and_fires_the_deck_gun_at_a_ship() {
    let mut w = World::new(1);
    let ship = w.spawn(
        merchant_class(),
        UnitKind::Ship,
        Body {
            position: DVec3::new(0.0, 0.0, -1500.0),
            heading: 90f64.to_radians(),
            ..Body::default()
        },
    );
    w.man(GunStation::Deck);
    w.lay(GunStation::Deck, 0.0, elevation_for(1500.0));
    // A pull every 5 s for a minute: one round each (the gun's 4 s round time).
    w.run(60.0, GunStation::Deck, 5.0);
    let (fired, hits) = (w.fired(), w.hits(ship));
    eprintln!("laid on the ship at 1.5 km: {fired} rounds, {hits} hits");
    assert_eq!(fired, 12, "one round a pull");
    // Four hits set off her machinery spaces' fuel (twoteam/behaviour_spec_two_team.md 6.8)
    // and she founders within half a minute: judge the rounds fired before she went (a
    // shell takes about 2 s to arrive).
    let lost = w
        .events
        .iter()
        .find_map(|e| {
            matches!(e.kind, SimEventKind::Sunk { unit } if unit == ship).then(|| e.tick.seconds())
        })
        .unwrap_or(f64::MAX);
    let early = w
        .events
        .iter()
        .filter(|e| {
            matches!(e.kind, SimEventKind::GunFired { unit, .. } if unit == w.boat)
                && e.tick.seconds() <= lost - 3.0
        })
        .count();
    assert!(
        hits >= early.saturating_sub(1) && hits >= 4,
        "laid on her, most rounds strike: {hits} of {early}"
    );
    // Rounds are used from the magazine.
    let left: u32 = guns::station_views(&w.state, w.boat)[0]
        .rounds
        .iter()
        .map(|r| r.1)
        .sum();
    assert_eq!(left, 160 - 12);
}

#[test]
fn laid_off_the_ship_or_short_the_rounds_miss() {
    for (bearing, range) in [(20.0, 1500.0), (0.0, 900.0), (0.0, 2500.0)] {
        let mut w = World::new(2);
        let ship = w.spawn(
            merchant_class(),
            UnitKind::Ship,
            Body {
                position: DVec3::new(0.0, 0.0, -1500.0),
                heading: 90f64.to_radians(),
                ..Body::default()
            },
        );
        w.man(GunStation::Deck);
        w.lay(GunStation::Deck, bearing, elevation_for(range));
        // Trained first: a round fired on the way round goes where the gun points then.
        w.run(5.0, GunStation::Deck, 0.0);
        w.run(40.0, GunStation::Deck, 5.0);
        assert!(w.fired() > 0);
        assert_eq!(w.hits(ship), 0, "laid {bearing}° at {range} m");
    }
}

#[test]
fn the_mount_trains_at_its_speed_within_its_limits() {
    let mut w = World::new(3);
    w.man(GunStation::Deck);
    // 90° to starboard at the stand-in's 10°/s; 60° up against its 30° limit.
    w.lay(GunStation::Deck, 90.0, 60f64.to_radians());
    w.run(4.5, GunStation::Deck, 0.0);
    let p = w.pose(GunStation::Deck);
    assert!(p.hand);
    assert!(
        (p.train.to_degrees() - 45.0).abs() < 1.0,
        "{}",
        p.train.to_degrees()
    );
    w.run(10.0, GunStation::Deck, 0.0);
    let p = w.pose(GunStation::Deck);
    assert!((p.train.to_degrees() - 90.0).abs() < 0.01);
    assert!(
        (p.elevation.to_degrees() - 30.0).abs() < 0.01,
        "held at the limit"
    );
    assert_eq!(p.limits, (-10.0, 30.0));
}

#[test]
fn a_limited_arc_is_never_crossed_through_its_dead_zone() {
    // An arc from 30° to 330° (a gun that cannot fire over the bow).
    let arc = (30.0, 330.0);
    let step = 1f64.to_radians();
    // From 40° to 320°: the long way round, aft, not over the bow.
    let mut t = 40f64.to_radians();
    for _ in 0..400 {
        t = guns::train_towards(arc, t, 320f64.to_radians(), step);
        let d = t.to_degrees();
        assert!((30.0 - 1e-6..=330.0 + 1e-6).contains(&d), "{d}");
    }
    assert!((t.to_degrees() - 320.0).abs() < 1e-6);
    // Dead ahead is held at the nearer limit.
    let t = (0..100).fold(90f64.to_radians(), |t, _| {
        guns::train_towards(arc, t, 10f64.to_radians(), step)
    });
    assert!((t.to_degrees() - 30.0).abs() < 1e-6);
}

#[test]
fn without_a_crew_the_player_cannot_fire() {
    let mut w = World::new(4);
    w.lay(GunStation::Deck, 0.0, 0.02);
    w.run(20.0, GunStation::Deck, 1.0);
    assert_eq!(w.fired(), 0);
}

#[test]
fn the_crew_stands_aside_while_the_player_lays_the_gun() {
    let mut w = World::new(5);
    let ship = w.spawn(
        merchant_class(),
        UnitKind::Ship,
        Body {
            position: DVec3::new(0.0, 0.0, -1500.0),
            heading: 90f64.to_radians(),
            ..Body::default()
        },
    );
    w.man(GunStation::Deck);
    w.step(&[
        GunCommand::Target {
            station: GunStation::Deck,
            target: Some(ship),
        },
        GunCommand::Mode {
            station: GunStation::Deck,
            mode: FireMode::FireAtWill,
        },
    ]);
    w.lay(GunStation::Deck, 180.0, 0.0);
    w.run(60.0, GunStation::Deck, 0.0);
    assert_eq!(w.fired(), 0, "the player holds the gun and does not fire");
    // Given back, the crew lays on the ordered target and fires.
    w.step(&[GunCommand::Lay {
        station: GunStation::Deck,
        lay: None,
    }]);
    w.run(60.0, GunStation::Deck, 0.0);
    assert!(w.fired() > 0);
    assert!(!w.pose(GunStation::Deck).hand);
}

#[test]
fn the_player_brings_down_an_aircraft_with_the_flak() {
    let mut damaged = 0;
    let runs = 4;
    for seed in 0..runs {
        let mut w = World::new(10 + seed);
        let plane = w.spawn(
            UnitClass {
                name: "plane".into(),
                model: String::new(),
                params: ClassParams::Aircraft(AircraftParams::stand_in_patrol()),
            },
            UnitKind::Aircraft,
            // Crossing from west to east 800 m north at 150 m.
            Body {
                position: DVec3::new(-1500.0, 150.0, -800.0),
                heading: 90f64.to_radians(),
                speed: 60.0,
                ..Body::default()
            },
        );
        w.state.air.set_stores(plane, Vec::new());
        w.man(GunStation::Flak);
        let gun = GunParams::stand_in_flak();
        // The player leads the aircraft: aims where it will be after the round's flight.
        for k in 0..(40.0 * 20.0) as u64 {
            let b = w.state.bodies[plane.index()];
            let v = b.forward() * b.speed + DVec3::Y * b.vertical_speed;
            let origin = DVec3::Y * guns::MUZZLE_HEIGHT;
            let mut aim = b.position;
            for _ in 0..3 {
                aim = b.position + v * gun.table.time_to((aim - origin).length());
            }
            let d = aim - origin;
            let t = gun.table.time_to(d.length());
            // Up by the round's drop over its flight.
            let up = 0.5 * 9.81 * t * t;
            let horiz = (d.x * d.x + d.z * d.z).sqrt();
            let bearing = d.x.atan2(-d.z);
            let elevation = (d.y + up).atan2(horiz);
            let lay = GunCommand::Lay {
                station: GunStation::Flak,
                lay: Some(GunLay {
                    mount: 0,
                    bearing,
                    elevation,
                }),
            };
            if k % 4 == 0 {
                w.step(&[
                    lay,
                    GunCommand::Fire {
                        station: GunStation::Flak,
                    },
                ]);
            } else {
                w.step(&[lay]);
            }
            if !w.state.units[plane.index()].alive {
                break;
            }
        }
        assert!(w.fired() > 20, "seed {seed}: the flak fires its clips");
        damaged += usize::from(w.events.iter().any(
            |e| matches!(e.kind, SimEventKind::AircraftDamaged { unit, .. } if unit == plane),
        ));
    }
    eprintln!("aircraft hit in {damaged}/{runs} passes");
    assert!(damaged > 0, "led well, the rounds strike");
}

#[test]
fn deterministic() {
    let run = || {
        let mut w = World::new(6);
        w.spawn(
            merchant_class(),
            UnitKind::Ship,
            Body {
                position: DVec3::new(300.0, 0.0, -1500.0),
                heading: 90f64.to_radians(),
                speed: 5.0 * KNOT,
                ..Body::default()
            },
        );
        w.man(GunStation::Deck);
        w.lay(GunStation::Deck, 10.0, elevation_for(1500.0));
        w.run(60.0, GunStation::Deck, 2.0);
        format!("{:?}", w.events)
    };
    assert_eq!(run(), run());
}
