//! Hydrophone, sonar, escort attack runs, depth charges and boat damage (synthetic
//! scenarios, no data).

use glam::DVec3;
use opensh_sim::asw::{self, AswFit, DepthChargeParams, EscortMode};
use opensh_sim::damage::BoatSystem;
use opensh_sim::physics::{HullDims, KNOT, Propulsion, ShipParams, SubmarineParams};
use opensh_sim::sensors::acoustic::{AcousticSet, ContactClass, RangeClass, SpeedClass};
use opensh_sim::state::ClassParams;
use opensh_sim::{
    Body, Command, EngineOrder, Order, Side, SimEvent, SimEventKind, SimState, Snapshot, UnitClass,
    UnitId, UnitKind, step,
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

fn at(bearing_deg: f64, range: f64, depth: f64) -> DVec3 {
    let b = bearing_deg.to_radians();
    DVec3::new(b.sin() * range, -depth, -b.cos() * range)
}

struct World {
    state: SimState,
    boat: UnitId,
    escort: UnitId,
    events: Vec<SimEvent>,
}

impl World {
    /// A boat (Axis, the player) at `boat` metres (y = −depth) with heading and speed,
    /// and an escort (corvette stand-in) at the origin heading north at `escort_speed`.
    fn new(
        boat: DVec3,
        boat_heading: f64,
        boat_speed: f64,
        escort_speed: f64,
        escort_side: Side,
    ) -> Self {
        let mut state = SimState::new(42);
        let b = state.add_class(boat_class());
        let e = state.add_class(asw::stand_in_escort_class());
        let boat_id = state.spawn(
            "boat",
            UnitKind::Submarine,
            Side::Axis,
            b,
            true,
            Body {
                position: boat,
                heading: boat_heading.to_radians(),
                speed: boat_speed,
                ..Body::default()
            },
        );
        let escort = state.spawn(
            "escort",
            UnitKind::Ship,
            escort_side,
            e,
            false,
            Body {
                speed: escort_speed,
                ..Body::default()
            },
        );
        let mut w = World {
            state,
            boat: boat_id,
            escort,
            events: Vec::new(),
        };
        let orders = [
            Order {
                unit: boat_id,
                command: Command::Speed(boat_speed),
            },
            Order {
                unit: boat_id,
                command: Command::Depth(boat.y.abs() + 4.8),
            },
            Order {
                unit: escort,
                command: Command::Speed(escort_speed),
            },
        ];
        step(&mut w.state, &orders, &mut w.events);
        w
    }

    fn run(&mut self, seconds: f64) {
        for _ in 0..(seconds * 20.0).round() as u64 {
            step(&mut self.state, &[], &mut self.events);
        }
    }

    /// Runs until `f` is true or `seconds` pass; returns the time taken.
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
}

fn hydrophone_only() -> AswFit {
    AswFit {
        hydrophone: Some(AcousticSet::ai_hydrophone()),
        sonar: None,
        launchers: Vec::new(),
        ..AswFit::default()
    }
}

/// Whether a stopped escort's generic hydrophone hears a boat at 60 m running beam on at
/// `knots` from `range` metres within 90 s.
fn heard(knots: f64, range: f64, silent: bool) -> bool {
    let mut w = World::new(at(0.0, range, 60.0), 90.0, knots * KNOT, 0.0, Side::Allies);
    asw::set_fit(&mut w.state, w.escort, hydrophone_only());
    if silent {
        step(
            &mut w.state,
            &[Order {
                unit: w.boat,
                command: Command::SilentRunning(true),
            }],
            &mut w.events,
        );
    }
    let (escort, boat) = (w.escort, w.boat);
    w.run_until(90.0, |w| w.state.sensors.acoustic.hears(escort, boat))
        .is_some()
}

#[test]
fn hydrophone_range_grows_with_boat_speed() {
    // Expected effective ranges (stock values, sea state 2): 2 kt ≈ 550 m, 7 kt ≈ 1940 m,
    // 2 kt rigged for silent running ≈ 280 m.
    assert!(heard(2.0, 400.0, false));
    assert!(!heard(2.0, 900.0, false));
    assert!(heard(7.0, 1500.0, false));
    assert!(!heard(7.0, 2500.0, false));
    assert!(!heard(2.0, 400.0, true));
    assert!(heard(2.0, 200.0, true));
}

#[test]
fn surfaced_boat_is_not_heard_by_ai_hydrophone() {
    // The AI sets only hear targets whose keel is 10 m or more below the sea.
    let mut w = World::new(at(0.0, 300.0, 0.0), 90.0, 7.0 * KNOT, 0.0, Side::Allies);
    asw::set_fit(&mut w.state, w.escort, hydrophone_only());
    w.run(60.0);
    assert!(!w.state.sensors.acoustic.hears(w.escort, w.boat));
}

/// Time for a stopped, neutral escort's pinging generic sonar to gain the boat at 60 m,
/// stopped broadside on at `range` metres ahead.
fn sonar_time(range: f64) -> Option<f64> {
    let mut w = World::new(at(0.0, range, 60.0), 90.0, 0.0, 0.0, Side::Neutral);
    asw::set_fit(
        &mut w.state,
        w.escort,
        AswFit {
            hydrophone: None,
            sonar: Some(AcousticSet::ai_sonar()),
            launchers: Vec::new(),
            ..AswFit::default()
        },
    );
    w.state.sensors.acoustic.set_sonar_active(w.escort, true);
    let (escort, boat) = (w.escort, w.boat);
    w.run_until(400.0, |w| {
        w.state.sensors.acoustic.sonar_fix(escort, boat).is_some()
    })
}

#[test]
fn sonar_ranges_and_close_range_blind_spot() {
    // 1000 m: t = 20 s × (1 + 1000 / (0.03 × 4000)) ≈ 187 s.
    let t = sonar_time(1000.0).expect("gained at 1000 m");
    assert!((150.0..230.0).contains(&t), "{t}");
    // Under the beam: 56 m below at 200 m is 15.6° down, the beam reaches 10°.
    assert!(sonar_time(200.0).is_none());
    // Out of range.
    assert!(sonar_time(4500.0).is_none());
}

#[test]
fn escort_attack_run_drops_a_pattern_over_the_boat() {
    // The boat creeps east at 5 kt, 60 m deep, 1000 m north of a stopped escort that can
    // hear it (≈ 1380 m).
    let mut w = World::new(at(0.0, 1000.0, 60.0), 90.0, 5.0 * KNOT, 0.0, Side::Allies);
    let escort = w.escort;
    // 1942 doctrine: 10-charge patterns.
    w.state.asw.date = 19420601;
    let ammo = w.state.asw.ammo(escort);
    assert_eq!(ammo, 160);
    let t = w.run_until(1800.0, |w| {
        w.events
            .iter()
            .any(|e| matches!(e.kind, SimEventKind::DepthChargeDetonated { .. }))
    });
    let t = t.expect("a pattern exploded within 30 min");
    let boat_then = w.state.bodies[w.boat.index()].position;
    let view = w.state.asw.escort(escort).unwrap();
    assert_eq!(view.mode, EscortMode::Attack);
    assert!(view.attacks >= 1);
    assert!(w
        .events
        .iter()
        .any(|e| matches!(e.kind, SimEventKind::DepthChargesInWater { escort: e2, count } if e2 == escort && count >= 8)));
    // Let the whole pattern go off and compare its centre with the boat.
    w.run(40.0);
    let boat = boat_then;
    let blasts: Vec<DVec3> = w
        .events
        .iter()
        .filter_map(|e| match e.kind {
            SimEventKind::DepthChargeDetonated { position, .. } => Some(position),
            _ => None,
        })
        .collect();
    let centre = blasts.iter().copied().sum::<DVec3>() / blasts.len() as f64;
    let miss = (centre - boat).with_y(0.0).length();
    eprintln!(
        "first charge after {t:.0} s; {} charges, pattern centre {miss:.0} m from the boat",
        blasts.len()
    );
    assert!(blasts.len() >= 8, "{}", blasts.len());
    assert!(miss < 150.0, "pattern centre {miss:.0} m off");
    assert_eq!(w.state.asw.ammo(escort) as usize, 160 - blasts.len());
    // The boat heard about it.
    assert!(
        w.events
            .iter()
            .any(|e| matches!(e.kind, SimEventKind::Pinged { target, .. } if target == w.boat))
    );
}

/// Integrity of a boat at `depth` m after one charge (precision 0) set to explode at
/// `charge_depth` m, `offset` m to the side.
fn after_one_charge(depth: f64, offset: f64, charge_depth: f64) -> (f64, Vec<SimEvent>) {
    let mut w = World::new(at(0.0, 0.0, depth), 0.0, 0.0, 0.0, Side::Neutral);
    w.state.bodies[w.escort.index()].position = DVec3::new(-3000.0, 0.0, 0.0);
    let params = DepthChargeParams {
        depth_precision: 0.0,
        ..DepthChargeParams::default()
    };
    let boat = w.state.bodies[w.boat.index()].position;
    let mut events = Vec::new();
    asw::launch(
        &mut w.state,
        w.escort,
        boat + DVec3::new(offset, 0.0, 0.0),
        charge_depth,
        &params,
        0,
        &mut events,
    );
    w.events.clear();
    w.run(charge_depth / params.fall_speed + 1.0);
    (w.state.damage.integrity(w.boat), w.events)
}

#[test]
fn damage_falls_off_with_distance_and_grows_with_depth() {
    // Keel about 64.8 m; the hull box reaches 4.8 m below the reference point.
    let hull_depth = 62.0;
    let near = after_one_charge(60.0, 8.0, hull_depth).0;
    let mid = after_one_charge(60.0, 15.0, hull_depth).0;
    let far = after_one_charge(60.0, 30.0, hull_depth).0;
    let out = after_one_charge(60.0, 45.0, hull_depth).0;
    eprintln!("integrity after one charge at 8/15/30/45 m: {near:.3} {mid:.3} {far:.3} {out:.3}");
    assert!(near < mid && mid < far && far <= out);
    assert_eq!(out, 1.0, "beyond the 40 m explosion range nothing happens");
    // The same miss distance hurts more deeper down.
    let shallow = after_one_charge(30.0, 10.0, 32.0).0;
    let deep = after_one_charge(200.0, 10.0, 202.0).0;
    assert!(deep < shallow, "{deep} vs {shallow}");
    // A charge set too shallow (25 m above the boat) does far less.
    let above = after_one_charge(60.0, 0.0, hull_depth - 25.0).0;
    let level = after_one_charge(60.0, 10.0, hull_depth).0;
    assert!(above > level, "{above} vs {level}");
}

#[test]
fn close_charge_damages_systems_and_opens_leaks() {
    let (integrity, events) = after_one_charge(60.0, 10.0, 62.0);
    assert!(integrity < 1.0);
    assert!(
        events
            .iter()
            .any(|e| matches!(e.kind, SimEventKind::Leak { .. }))
    );
    assert!(
        events
            .iter()
            .any(|e| matches!(e.kind, SimEventKind::SystemDamaged { .. }))
    );
    assert!(
        events
            .iter()
            .any(|e| matches!(e.kind, SimEventKind::Damaged { .. }))
    );
}

#[test]
fn charge_at_the_hull_destroys_a_compartment_and_sinks_the_boat() {
    let mut w = World::new(at(0.0, 0.0, 60.0), 0.0, 0.0, 0.0, Side::Neutral);
    w.state.bodies[w.escort.index()].position = DVec3::new(-3000.0, 0.0, 0.0);
    let params = DepthChargeParams {
        depth_precision: 0.0,
        ..DepthChargeParams::default()
    };
    let boat = w.state.bodies[w.boat.index()].position;
    let mut ev = Vec::new();
    asw::launch(
        &mut w.state,
        w.escort,
        boat + DVec3::new(4.0, 0.0, 0.0),
        62.0,
        &params,
        0,
        &mut ev,
    );
    w.events.clear();
    let boat_id = w.boat;
    let t = w.run_until(600.0, |w| !w.state.units[boat_id.index()].alive);
    assert!(
        w.events
            .iter()
            .any(|e| matches!(e.kind, SimEventKind::CompartmentDestroyed { .. }))
    );
    let t = t.expect("lost");
    eprintln!("charge at 4 m: boat lost after {t:.0} s");
    assert!(t < 200.0);
}

#[test]
fn leaks_are_pumped_and_stopped() {
    // A charge at 20 m opens a small leak; the boat survives and the water goes down.
    let mut w = World::new(at(0.0, 0.0, 60.0), 0.0, 0.0, 0.0, Side::Neutral);
    w.state.bodies[w.escort.index()].position = DVec3::new(-3000.0, 0.0, 0.0);
    let params = DepthChargeParams {
        depth_precision: 0.0,
        ..DepthChargeParams::default()
    };
    let boat = w.state.bodies[w.boat.index()].position;
    let mut ev = Vec::new();
    asw::launch(
        &mut w.state,
        w.escort,
        boat + DVec3::new(20.0, 0.0, 0.0),
        62.0,
        &params,
        0,
        &mut ev,
    );
    w.run(60.0);
    let early = w.state.damage.flooding(w.boat);
    assert!(early > 0.0);
    w.run(3600.0);
    assert!(w.state.units[w.boat.index()].alive);
    let late = w.state.damage.flooding(w.boat);
    eprintln!("flooding 1 min after a 20 m miss: {early:.4}, after 1 h: {late:.4}");
    assert!(late < early);
}

#[test]
fn below_crush_depth_the_hull_fails() {
    let mut w = World::new(at(0.0, 0.0, 60.0), 0.0, 0.0, 0.0, Side::Neutral);
    w.state.bodies[w.escort.index()].position = DVec3::new(-3000.0, 0.0, 0.0);
    // Push the boat 20 m below its 300 m crush depth (physics would not take it there).
    w.state.bodies[w.boat.index()].position.y = -320.0;
    let crush = w.state.damage.crush_depth(w.boat).unwrap();
    assert_eq!(crush, 300.0);
    let boat_id = w.boat;
    w.state.bodies[boat_id.index()].position.y = -320.0;
    for _ in 0..20 * 30 {
        w.state.bodies[boat_id.index()].position.y = -320.0;
        step(&mut w.state, &[], &mut w.events);
    }
    assert!(
        w.events
            .iter()
            .any(|e| matches!(e.kind, SimEventKind::CrushDepth { .. }))
    );
    assert!(w.state.damage.integrity(boat_id) < 0.95);
}

#[test]
fn silent_running_slows_and_quiets_the_boat() {
    let mut w = World::new(at(0.0, 3000.0, 60.0), 90.0, 0.0, 0.0, Side::Neutral);
    step(
        &mut w.state,
        &[Order {
            unit: w.boat,
            command: Command::Telegraph(EngineOrder::Standard),
        }],
        &mut w.events,
    );
    w.run(120.0);
    let loud = Snapshot::capture(&w.state).player.unwrap();
    step(
        &mut w.state,
        &[Order {
            unit: w.boat,
            command: Command::SilentRunning(true),
        }],
        &mut w.events,
    );
    w.run(120.0);
    let quiet = Snapshot::capture(&w.state).player.unwrap();
    assert!(quiet.silent_running && !loud.silent_running);
    assert_eq!(quiet.telegraph, EngineOrder::Slow);
    assert!(
        quiet.noise < 0.6 * loud.noise,
        "{} vs {}",
        quiet.noise,
        loud.noise
    );
}

#[test]
fn player_hydrophone_reports_a_merchant() {
    let mut state = SimState::new(1);
    let b = state.add_class(boat_class());
    let m = state.add_class(merchant_class());
    let boat = state.spawn(
        "boat",
        UnitKind::Submarine,
        Side::Axis,
        b,
        true,
        Body {
            position: DVec3::new(0.0, -30.0, 0.0),
            ..Body::default()
        },
    );
    // Merchant 2500 m east (abeam), steaming south at 6 kt.
    let merchant = state.spawn(
        "merchant",
        UnitKind::Ship,
        Side::Allies,
        m,
        false,
        Body {
            position: DVec3::new(2500.0, 0.0, 0.0),
            heading: std::f64::consts::PI,
            speed: 6.0 * KNOT,
            ..Body::default()
        },
    );
    let mut events = Vec::new();
    let hold = [Order {
        unit: merchant,
        command: Command::Speed(6.0 * KNOT),
    }];
    step(&mut state, &hold, &mut events);
    for _ in 0..20 * 120 {
        step(&mut state, &[], &mut events);
    }
    let report = events
        .iter()
        .find_map(|e| match e.kind {
            SimEventKind::SoundContact { observer, contact } if observer == boat => Some(contact),
            _ => None,
        })
        .expect("sound contact reported");
    assert_eq!(report.target, merchant);
    assert_eq!(report.class, ContactClass::Merchant);
    assert_eq!(report.speed, SpeedClass::Slow);
    assert_eq!(report.range, RangeClass::Medium);
    assert!(!report.closing);
    assert!((report.bearing.to_degrees() - 90.0).abs() < 5.0);
    let view = Snapshot::capture(&state).player.unwrap();
    assert_eq!(view.sound_contacts.len(), 1);
    assert_eq!(view.systems.len(), 12);
    assert_eq!(view.compartments.len(), 8);
    assert_eq!(
        state.damage.system_health(boat, BoatSystem::Hydrophone),
        1.0
    );
}

fn attack_run(seed: u64) -> (Snapshot, Vec<SimEvent>) {
    let mut w = World::new(at(0.0, 1000.0, 60.0), 90.0, 5.0 * KNOT, 0.0, Side::Allies);
    w.state.seed = seed;
    w.run(900.0);
    (Snapshot::capture(&w.state), w.events)
}

#[test]
fn attack_runs_are_deterministic() {
    let a = attack_run(9);
    let b = attack_run(9);
    assert_eq!(a.0, b.0);
    assert_eq!(a.1, b.1);
}

/// An escort that sights a surfaced boat close by rams it (`notes/manual/enemy-threats.md`).
#[test]
fn escort_rams_a_surfaced_boat_in_sight() {
    // Surfaced, stopped, 2 km north of a stopped escort.
    let mut w = World::new(at(0.0, 2000.0, 0.0), 90.0, 0.0, 0.0, Side::Allies);
    let (boat, escort) = (w.boat, w.escort);
    let t = w.run_until(600.0, |w| {
        w.events.iter().any(|e| {
            matches!(e.kind, SimEventKind::Collision { a, b, .. }
                if (a, b) == (boat, escort) || (a, b) == (escort, boat))
        })
    });
    let t = t.expect("the escort rammed within 10 min");
    let speed = w
        .events
        .iter()
        .find_map(|e| match e.kind {
            SimEventKind::Collision { speed, .. } => Some(speed),
            _ => None,
        })
        .unwrap();
    eprintln!(
        "escort rams a surfaced boat 2 km off after {t:.0} s at {:.1} kt closing; boat \
         integrity {:.2}, escort {:.2}",
        speed / KNOT,
        w.state.damage.integrity(boat),
        w.state.damage.integrity(escort)
    );
    assert!(speed > 5.0 * KNOT);
    assert!(w.state.damage.integrity(boat) < w.state.damage.integrity(escort));
}

#[test]
fn pumps_are_heard_and_silent_running_stops_them() {
    // After a near miss the pumps run (the damage water goes down) and the boat is louder;
    // rigged for silent running they stop and the water stays.
    let flood = |silent: bool| {
        let mut w = World::new(at(0.0, 0.0, 60.0), 0.0, 0.0, 0.0, Side::Neutral);
        w.state.bodies[w.escort.index()].position = DVec3::new(-3000.0, 0.0, 0.0);
        let boat = w.state.bodies[w.boat.index()].position;
        let params = DepthChargeParams {
            depth_precision: 0.0,
            ..DepthChargeParams::default()
        };
        let mut ev = Vec::new();
        asw::launch(
            &mut w.state,
            w.escort,
            boat + DVec3::new(20.0, 0.0, 0.0),
            62.0,
            &params,
            0,
            &mut ev,
        );
        w.run(30.0);
        if silent {
            step(
                &mut w.state,
                &[Order {
                    unit: w.boat,
                    command: Command::SilentRunning(true),
                }],
                &mut w.events,
            );
        }
        let quiet = opensh_sim::sensors::acoustic::radiated_noise(
            &w.state.sensors.acoustic.config,
            w.state.bodies[w.boat.index()].speed,
            true,
            65.0,
            silent,
        );
        w.run(60.0);
        let early = w.state.damage.flooding(w.boat);
        let pumping = w.state.physics.pumping(w.boat) || w.state.damage.pumping(w.boat);
        let noise = opensh_sim::sensors::acoustic::unit_noise(&w.state, w.boat, 65.0);
        let mut peak: f64 = 0.0;
        for _ in 0..600 {
            w.run(1.0);
            peak = peak.max(w.state.damage.flooding(w.boat));
        }
        assert!(w.state.units[w.boat.index()].alive);
        (
            peak.max(early),
            w.state.damage.flooding(w.boat),
            pumping,
            noise,
            quiet,
        )
    };
    let (early, late, pumping, noise, quiet) = flood(false);
    eprintln!("pumping: flooding {early:.4} -> {late:.4}, noise {noise:.3} vs {quiet:.3}");
    assert!(pumping && noise > quiet + 0.05, "{noise} {quiet}");
    assert!(late < early);
    let (early, late, pumping, noise, quiet) = flood(true);
    eprintln!("silent: flooding {early:.4} -> {late:.4}, noise {noise:.3} vs {quiet:.3}");
    assert!(!pumping && noise <= quiet + 1e-9);
    // The water rises while quiet until the boat sinks 20 m past the ordered depth; then
    // the crew pumps anyway and she survives.
    assert!(early > 0.02 && late < early, "{early} {late}");
}
