//! Hydrophone, sonar, escort attack runs, depth charges and boat damage (synthetic
//! scenarios, no data).

use glam::DVec3;

use crate::common::boat_class;
use opensh_sim::asw::{self, AswFit, DepthChargeParams, EscortMode};
use opensh_sim::damage::BoatSystem;
use opensh_sim::fidelity::EscortDoctrine;
use opensh_sim::physics::{HullDims, KNOT, Propulsion, ShipParams, SubmarineParams};
use opensh_sim::sensors::acoustic::{AcousticSet, ContactClass, RangeClass, SpeedClass};
use opensh_sim::state::ClassParams;
use opensh_sim::{
    Body, Command, EngineOrder, Order, Side, SimEvent, SimEventKind, SimState, Snapshot, UnitClass,
    UnitId, UnitKind, step,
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
        // A neutral escort has no hostile to watch for (`detail`, watching): full detail
        // forced keeps its sensors working, measured as a hostile's.
        state.detail.set_force_full(escort_side == Side::Neutral);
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

    /// Sets how the escorts hunt (the fidelity setting's escort doctrine; Faithful without).
    fn escorts(mut self, doctrine: EscortDoctrine) -> Self {
        self.state.fidelity.escorts = doctrine;
        self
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
    // The enemy's rule (twoteam/ai_escorts_spec_two_team.md 2.3-2.5, 2.10 (A)): the cube-law
    // noise against the sensitivity (stock 0.03), the boat's noise from the same
    // sensitivity (`acoustic::boat_noise`), in sea state 2 (a sea figure of 0.1 m, the
    // hydrophone keeping 0.96 of its strength). Within 90 s: 2 kt to about 500 m, 5 kt to
    // about 1900 m, 7 kt to about 3100 m, 9 kt to about 3500 m; rigged for silent running
    // (put to slow) not heard even at 200 m.
    assert!(heard(2.0, 300.0, false));
    assert!(!heard(2.0, 900.0, false));
    assert!(heard(5.0, 1500.0, false));
    assert!(!heard(5.0, 2500.0, false));
    assert!(heard(7.0, 2600.0, false));
    assert!(heard(9.0, 3200.0, false));
    assert!(!heard(7.0, 200.0, true));
}

#[test]
fn surfaced_boat_is_not_heard_by_ai_hydrophone() {
    // The AI sets hear only a target with some part of its body inside their height band,
    // −300 to −10 m in stock (2.2 (A)): a surfaced boat's keel is a few metres down.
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
    // The enemy's rule (twoteam/ai_escorts_spec_two_team.md 2.3-2.5 (A), stock `Detection
    // time` 20 s), the echo area the hull's width across × its height inside the band
    // (2.2 (A)): 500 m and 1000 m about 30 s, 2000 m 48 s, 3000 m 250 s (before the band's
    // area, 2026-12-18: 500 m about 30 s, 1000 m about 48 s, 2000 m 160 s, 3000 m 306 s).
    let t = sonar_time(1000.0).expect("gained at 1000 m");
    assert!((20.0..90.0).contains(&t), "{t}");
    // Under the beam: 56 m below at 200 m is 15.6° down, the beam reaches 10°.
    assert!(sonar_time(200.0).is_none());
    // Out of range.
    assert!(sonar_time(4500.0).is_none());
}

#[test]
fn escort_attack_run_drops_a_pattern_over_the_boat() {
    // Hard escorts. The boat runs east at 7 kt, 60 m deep, 800 m north of a stopped escort
    // that can hear it (to about 3 km, `hydrophone_range_grows_with_boat_speed`).
    let mut w = World::new(at(0.0, 800.0, 60.0), 90.0, 7.0 * KNOT, 0.0, Side::Allies)
        .escorts(EscortDoctrine::Hard);
    let escort = w.escort;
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
    // Her depth as the charges were set (a hit boat may sink afterwards).
    let real = w.state.bodies[w.boat.index()].depth();
    let view = w.state.asw.escort(escort).unwrap();
    assert_eq!(view.mode, EscortMode::Attack);
    assert!(view.attacks >= 1);
    assert!(w
        .events
        .iter()
        .any(|e| matches!(e.kind, SimEventKind::DepthChargesInWater { escort: e2, count } if e2 == escort && count >= 5)));
    // Let the whole run go off and compare its centre with the boat.
    w.run(60.0);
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
    // The racks lay a stick centred on the aim and the K-guns throw as it comes abeam, each
    // charge set to the boat's real depth ± 25 m kept within 0–100 m, plus the charge's own
    // precision (5 m) (twoteam/ai_escorts_spec_two_team.md 4.6 (A)).
    let depths: Vec<f64> = w
        .events
        .iter()
        .filter_map(|e| match e.kind {
            SimEventKind::DepthChargeLaunched { depth, .. } => Some(depth),
            _ => None,
        })
        .collect();
    eprintln!("boat at {real:.1} m, depth settings {depths:.0?}");
    assert!(
        depths.iter().all(|d| (d - real).abs() <= 31.0
            && (asw::escort::DEPTH_SETTING.0 - 5.0..=asw::escort::DEPTH_SETTING.1 + 5.0)
                .contains(d)),
        "{depths:?}"
    );
    assert!(blasts.len() >= 5, "{}", blasts.len());
    assert!(miss < 150.0, "pattern centre {miss:.0} m off");
    // Every charge launched is gone from the racks, whether or not it has gone off yet.
    assert_eq!(w.state.asw.ammo(escort) as usize, 160 - depths.len());
    // The boat heard about it.
    assert!(
        w.events
            .iter()
            .any(|e| matches!(e.kind, SimEventKind::Pinged { target, .. } if target == w.boat))
    );
}

/// The faithful doctrine (the default): the escort that hears the boat attacks her
/// remembered contact, each rack and K-gun on its own random clock over the boat, every
/// charge set to the boat's depth ± 25 m within the year's limit; she is never hurt by her
/// own charges.
#[test]
fn a_faithful_escort_attacks_the_remembered_contact_on_random_clocks() {
    let mut w = World::new(at(0.0, 800.0, 60.0), 90.0, 7.0 * KNOT, 0.0, Side::Allies);
    let escort = w.escort;
    w.state.asw.date = 19420601;
    assert_eq!(w.state.fidelity.escorts, EscortDoctrine::Faithful);
    let launched = |w: &World| {
        w.events
            .iter()
            .any(|e| matches!(e.kind, SimEventKind::DepthChargeLaunched { .. }))
    };
    let t = w.run_until(1800.0, launched);
    let t = t.expect("charges launched within 30 min");
    let real = w.state.bodies[w.boat.index()].depth();
    // She keeps attacking while the boat lives: with fixes every second or so until the
    // drop, the first pattern can sink her (the boat as loud as her data makes her), and a
    // hunt whose target is lost ends (back on patrol).
    for _ in 0..60 {
        w.run(1.0);
        if w.state.units[w.boat.index()].alive {
            assert_eq!(w.state.asw.escort(escort).unwrap().mode, EscortMode::Attack);
        }
    }
    let view = w.state.asw.escort(escort).unwrap();
    if !w.state.units[w.boat.index()].alive {
        assert_eq!(view.mode, EscortMode::Patrol);
    }
    assert!(view.attacks >= 1 && !view.committed && !view.listener);
    let depths: Vec<f64> = w
        .events
        .iter()
        .filter_map(|e| match e.kind {
            SimEventKind::DepthChargeLaunched { depth, .. } => Some(depth),
            _ => None,
        })
        .collect();
    eprintln!("first charge after {t:.0} s; boat at {real:.1} m, settings {depths:.0?}");
    assert!(
        depths.iter().all(|d| (d - real).abs() <= 31.0
            && (asw::escort::DEPTH_SETTING.0 - 5.0..=asw::escort::DEPTH_SETTING.1 + 5.0)
                .contains(d)),
        "{depths:?}"
    );
    assert_eq!(w.state.damage.integrity(escort), 1.0);
}

/// Two escorts hunt one boat shallow (where the charges' settings reach farthest up), a
/// stopped merchant of their side lying on her track where the attack comes: under either
/// doctrine no ship of the side is hurt by the escorts' charges (*ours*: the AI never hurts
/// its own side). The escort not leading keeps outside the leader's pattern, and no charge
/// goes in the water while a ship of her side could be within its reach.
#[test]
fn no_escort_is_hurt_by_friendly_charges() {
    // The merchant this far east of the boat's start (the boat runs east at 4 kt: about
    // where she is when the first pattern falls).
    const MERCHANT_AHEAD: f64 = 400.0;
    for doctrine in [EscortDoctrine::Faithful, EscortDoctrine::Hard] {
        for depth in [15.0, 30.0] {
            let mut w = World::new(at(0.0, 800.0, depth), 90.0, 4.0 * KNOT, 0.0, Side::Allies)
                .escorts(doctrine);
            w.state.asw.date = 19420601;
            let e = w.state.add_class(asw::stand_in_escort_class());
            let second = w.state.spawn(
                "escort 2",
                UnitKind::Ship,
                Side::Allies,
                e,
                false,
                Body {
                    position: DVec3::new(300.0, 0.0, 0.0),
                    ..Body::default()
                },
            );
            let m = w.state.add_class(merchant_class());
            let merchant = w.state.spawn(
                "merchant",
                UnitKind::Ship,
                Side::Allies,
                m,
                false,
                Body {
                    position: at(0.0, 800.0, 0.0) + DVec3::new(MERCHANT_AHEAD, 0.0, 0.0),
                    heading: std::f64::consts::FRAC_PI_2,
                    ..Body::default()
                },
            );
            w.run(1200.0);
            let launched = |by: UnitId| {
                w.events
                    .iter()
                    .filter(|ev| {
                        matches!(ev.kind, SimEventKind::DepthChargeLaunched { escort, .. } if escort == by)
                    })
                    .count()
            };
            let (first, other) = (launched(w.escort), launched(second));
            eprintln!(
                "{doctrine:?}, boat at {depth} m: charges {first} + {other}, boat alive {}",
                w.state.units[w.boat.index()].alive
            );
            assert!(first + other > 0, "{doctrine:?} {depth}: no charge dropped");
            // A pass's alarm comes only with a charge in the water (one kept aboard,
            // `strike_clear`, raises none).
            for ev in &w.events {
                if let SimEventKind::DepthChargesInWater { escort, .. } = ev.kind {
                    assert!(
                        w.events.iter().any(|l| l.tick == ev.tick
                            && matches!(l.kind, SimEventKind::DepthChargeLaunched { escort: e, .. } if e == escort)),
                        "{doctrine:?}, boat at {depth} m: an alarm with no charge"
                    );
                }
            }
            for id in [w.escort, second, merchant] {
                assert_eq!(
                    w.state.damage.integrity(id),
                    1.0,
                    "{doctrine:?}, boat at {depth} m: ship {id:?} hurt"
                );
            }
        }
    }
}

#[test]
fn a_torpedo_hit_spreads_to_the_escorts_one_round_at_a_time() {
    // twoteam/behaviour_spec_two_team.md 2.3 (A), twoteam/ai_escorts_spec_two_team.md 6.1,
    // 2.11 (A): the fix lies 1.5–2.5 km from the victim, escorts go there (not to the
    // wreck). A merchant sailing alone has no escort to send; the contact spreads, each
    // holder passing it to one unit a detection round (about a second), the first suitable
    // in unit order: the first escort after one round, the second after two.
    let mut w = World::new(at(180.0, 15_000.0, 80.0), 0.0, 0.0, 0.0, Side::Allies);
    w.state.detail.set_force_full(true);
    let m = w.state.add_class(merchant_class());
    let e = w.state.add_class(asw::stand_in_escort_class());
    let spawn = |w: &mut World, name: &str, class, position| {
        w.state.spawn(
            name,
            UnitKind::Ship,
            Side::Allies,
            class,
            false,
            Body {
                position,
                ..Body::default()
            },
        )
    };
    let victim = spawn(&mut w, "victim", m, at(90.0, 400.0, 0.0));
    let second = spawn(&mut w, "escort 2", e, at(0.0, 2000.0, 0.0));
    w.events.push(SimEvent {
        tick: w.state.tick,
        kind: SimEventKind::TorpedoHit {
            torpedo: w.boat,
            target: victim,
            position: at(90.0, 400.0, 3.0),
        },
    });
    let mut events = std::mem::take(&mut w.events);
    asw::update(&mut w.state, &mut events);
    w.events = events;
    assert!(!w.state.asw.alarmed(w.escort) && !w.state.asw.alarmed(second));
    let first = w.escort;
    let hunting = |w: &World, u| w.state.asw.escort(u).unwrap().mode != EscortMode::Patrol;
    let t1 = w
        .run_until(60.0, |w| hunting(w, first))
        .expect("the first escort hears of it");
    let t2 = t1
        + w.run_until(60.0, |w| hunting(w, second))
            .expect("the second escort hears of it");
    eprintln!("first escort after {t1:.2} s, second after {t2:.2} s");
    // Each unit looks in its own rounds 0.7-1.3 s apart, their phases apart (2.1 (A)): the
    // first escort hears within a round of the hit, the second later, within a round of a
    // holder's next round (was: 1 s and 2 s, the rounds in step).
    assert!(t1 > 0.0 && t1 <= 1.3, "{t1:.2} s");
    assert!(t2 > t1 && t2 <= t1 + 1.3, "{t2:.2} s");
    let wreck = w.state.bodies[victim.index()].position;
    let a = w.state.asw.escort(first).unwrap();
    let b = w.state.asw.escort(second).unwrap();
    let off = (a.datum - wreck).with_y(0.0).length();
    eprintln!("datum {off:.0} m from the victim");
    assert!((1490.0..=2510.0).contains(&off), "{off:.0} m");
    assert!((a.datum - b.datum).length() < 1e-6, "one fix for both");
}

/// Integrity of a boat at `depth` m after one charge (precision 0) set to explode at
/// `charge_depth` m, `offset` m to the side.
fn after_one_charge(depth: f64, offset: f64, charge_depth: f64) -> (f64, Vec<SimEvent>) {
    let mut w = World::new(at(0.0, 0.0, depth), 0.0, 0.0, 0.0, Side::Neutral);
    hull_of(&mut w, STOCK_HULL);
    w.state.bodies[w.escort.index()].position = DVec3::new(-3000.0, 0.0, 0.0);
    // The stock charge with its mean effect (200) every time, so only the distance and
    // depth differ between runs.
    let params = DepthChargeParams {
        depth_precision: 0.0,
        damage: opensh_sim::guns::AmmoDamage {
            min_effect: 200.0,
            max_effect: 200.0,
            ..asw::STOCK_DEPTH_CHARGE_DAMAGE
        },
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
fn a_charge_goes_off_at_its_set_depth_after_sinking_there() {
    // No boat near (it is 3 km off): the charge sinks undisturbed at the data's 3 m/s.
    let params = DepthChargeParams {
        depth_precision: 0.0,
        ..DepthChargeParams::default()
    };
    for setting in [10.0, 25.0, 50.0, 100.0, 150.0] {
        let mut w = World::new(at(0.0, 3000.0, 60.0), 0.0, 0.0, 0.0, Side::Neutral);
        let mut events = Vec::new();
        let start = w.state.tick.seconds();
        asw::launch(
            &mut w.state,
            w.escort,
            DVec3::new(0.0, 0.0, 0.0),
            setting,
            &params,
            0,
            &mut events,
        );
        w.events.clear();
        let t = w
            .run_until(setting / params.fall_speed + 5.0, |w| {
                w.events
                    .iter()
                    .any(|e| matches!(e.kind, SimEventKind::DepthChargeDetonated { .. }))
            })
            .expect("it went off");
        let position = w
            .events
            .iter()
            .find_map(|e| match e.kind {
                SimEventKind::DepthChargeDetonated { position, .. } => Some(position),
                _ => None,
            })
            .unwrap();
        assert_eq!(
            -position.y, setting,
            "detonation depth at setting {setting}"
        );
        let dt = 1.0 / 20.0;
        let sink = setting / params.fall_speed;
        assert!(
            (t - sink).abs() <= dt + 1e-9,
            "{setting} m: went off after {t} s, sinking takes {sink} s (from {start})"
        );
    }
}

/// Integrity, the strongest jolt and the largest roll of a boat at 60 m after one charge
/// of `params` (precision 0) at its keel depth, `offset` m to the side.
/// The stock VIIC's hull record (*data*: `ArmorLevel` 25, `Hit_Points` 250; the packs' 10
/// and 500), whose armour is the bar a charge's blow must reach
/// (twoteam/diving_spec_two_team.md 8.2 (A)).
const STOCK_HULL: (f64, f64) = (25.0, 250.0);
const PACK_HULL: (f64, f64) = (10.0, 500.0);

fn hull_of(w: &mut World, (level, hit_points): (f64, f64)) {
    let armour = opensh_sim::damage::equipment::HullArmour {
        level,
        factor: 4.0,
        hit_points,
    };
    w.state.damage.set_hull_armour(w.boat, armour);
}

fn jolted(params: &DepthChargeParams, offset: f64) -> (f64, f64, f64) {
    jolted_with(params, offset, STOCK_HULL)
}

fn jolted_with(params: &DepthChargeParams, offset: f64, hull: (f64, f64)) -> (f64, f64, f64) {
    let mut w = World::new(at(0.0, 0.0, 60.0), 0.0, 0.0, 0.0, Side::Neutral);
    hull_of(&mut w, hull);
    w.state.bodies[w.escort.index()].position = DVec3::new(-3000.0, 0.0, 0.0);
    let boat = w.state.bodies[w.boat.index()].position;
    let mut ev = Vec::new();
    asw::launch(
        &mut w.state,
        w.escort,
        boat + DVec3::new(offset, 0.0, 0.0),
        62.0,
        params,
        0,
        &mut ev,
    );
    let (mut jolt, mut roll) = (0.0_f64, 0.0_f64);
    for _ in 0..(30.0 * 20.0) as u32 {
        w.run(0.05);
        jolt = jolt.max(w.state.asw.jolt(w.boat, w.state.tick));
        roll = roll.max(w.state.bodies[w.boat.index()].roll.abs());
    }
    (w.state.damage.integrity(w.boat), jolt, roll)
}

/// The impulse only jolts the boat (the observer, 2026-12-12): half the impulse, the same
/// damage and half the lurch; past the damage edge (a stock charge's blow falls under the
/// stock hull's armour bar by about 8–10 m from the hull) the blast still shakes her but
/// does no damage.
#[test]
fn the_impulse_only_jolts() {
    let stock = DepthChargeParams {
        depth_precision: 0.0,
        ..DepthChargeParams::default()
    };
    let soft = DepthChargeParams {
        impulse: 500.0,
        ..stock.clone()
    };
    let (hard_hull, hard_jolt, hard_roll) = jolted(&stock, 10.0);
    let (soft_hull, soft_jolt, soft_roll) = jolted(&soft, 10.0);
    eprintln!(
        "7 m from the hull: impulse 1000 integrity {hard_hull:.3} jolt {hard_jolt:.2} roll \
         {:.1}°; impulse 500 integrity {soft_hull:.3} jolt {soft_jolt:.2} roll {:.1}°",
        hard_roll.to_degrees(),
        soft_roll.to_degrees()
    );
    assert!(hard_hull < 1.0 && (hard_hull - soft_hull).abs() < 1e-9);
    assert!(
        (soft_jolt / hard_jolt - 0.5).abs() < 0.01,
        "{soft_jolt} {hard_jolt}"
    );
    assert!(hard_roll > soft_roll && soft_roll > 0.0);
    let (far_hull, far_jolt, far_roll) = jolted(&stock, 18.0);
    eprintln!(
        "15 m from the hull: integrity {far_hull:.3}, jolt {far_jolt:.2}, roll {:.1}°",
        far_roll.to_degrees()
    );
    assert_eq!(far_hull, 1.0);
    assert!(far_jolt > 0.1 && far_roll > 0.0);
}

/// A charge's damage comes from its own record: a wider full-effect radius (the OAE
/// charges, `MinRadius` 6–8 m, `MaxRadius` 40–50 m) reaches further, with about the same
/// effect as stock (each against its own set's hull: stock armour 25, the packs' 10).
#[test]
fn the_damage_record_sets_the_reach() {
    let stock = DepthChargeParams {
        depth_precision: 0.0,
        ..DepthChargeParams::default()
    };
    let wide = DepthChargeParams {
        impulse: 500.0,
        damage: opensh_sim::guns::AmmoDamage {
            min_effect: 85.0,
            max_effect: 260.0,
            penetration: 0.0,
            min_radius: 7.0,
            max_radius: 45.0,
        },
        ..stock.clone()
    };
    // 12.1 m from the hull: the stock blow under the stock hull's bar, the wide record's
    // over the packs' hull's.
    let (stock_hull, ..) = jolted(&stock, 15.2);
    let (wide_hull, ..) = jolted_with(&wide, 15.2, PACK_HULL);
    eprintln!("12 m from the hull: stock {stock_hull:.3}, wide record {wide_hull:.3}");
    assert_eq!(stock_hull, 1.0);
    assert!(wide_hull < 1.0);
}

#[test]
fn damage_falls_off_with_distance_the_same_at_any_depth() {
    // Keel about 64.8 m; the hull box reaches 4.8 m below the reference point and 3.1 m to
    // the side, so an offset of x m is x − 3.1 m from the hull.
    let hull_depth = 62.0;
    let near = after_one_charge(60.0, 7.0, hull_depth).0;
    let mid = after_one_charge(60.0, 9.0, hull_depth).0;
    let far = after_one_charge(60.0, 10.5, hull_depth).0;
    let out = after_one_charge(60.0, 16.0, hull_depth).0;
    eprintln!("integrity after one charge at 7/9/10.5/16 m: {near:.3} {mid:.3} {far:.3} {out:.3}");
    assert!(near < mid && mid < far && far < 1.0);
    // The observer, 2026-12-12: beyond about 11 m from the hull nothing, however loud: the
    // blow falls under the hull's armour bar (twoteam/diving_spec_two_team.md 8.2 (A)).
    assert_eq!(out, 1.0);
    // Only the distance matters, not the depth (the observer, 2026-12-12).
    let shallow = after_one_charge(30.0, 10.0, 32.0).0;
    // 150 m: below the pumps' 180 m limit (twoteam/behaviour_spec_two_team.md 6.16 (A)) a
    // boat at 200 m sinks about 30 m while the charge falls and is out of its reach.
    let deep = after_one_charge(150.0, 10.0, 152.0).0;
    assert!((deep - shallow).abs() < 0.015, "{deep} vs {shallow}");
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
fn two_charges_at_the_hull_sink_the_boat() {
    let mut w = World::new(at(0.0, 0.0, 60.0), 0.0, 0.0, 0.0, Side::Neutral);
    w.state.bodies[w.escort.index()].position = DVec3::new(-3000.0, 0.0, 0.0);
    let params = DepthChargeParams {
        depth_precision: 0.0,
        ..DepthChargeParams::default()
    };
    let boat = w.state.bodies[w.boat.index()].position;
    let mut ev = Vec::new();
    // One charge within 4–5 m takes most of the hull; two lose the boat (the observer,
    // 2026-12-12). Under the zones' flooding rule (the observer, 2026-12-13) the holed
    // compartments flood and the boat goes down before any one is wrecked outright, so the
    // loss is read from the `Sunk` event.
    for side in [4.0, -4.0] {
        asw::launch(
            &mut w.state,
            w.escort,
            boat + DVec3::new(side, 0.0, 0.0),
            62.0,
            &params,
            0,
            &mut ev,
        );
    }
    w.events.clear();
    let boat_id = w.boat;
    let t = w.run_until(600.0, |w| !w.state.units[boat_id.index()].alive);
    assert!(
        w.events
            .iter()
            .any(|e| matches!(e.kind, SimEventKind::Sunk { unit } if unit == boat_id))
    );
    let t = t.expect("lost");
    eprintln!("two charges at 1 m: boat lost after {t:.0} s");
    assert!(t < 200.0);
}

#[test]
fn leaks_are_pumped_and_stopped() {
    // A charge about 8 m from the hull holes the nearest compartment just past its
    // `Critic Flotation` (the observer, 2026-12-13): a small inflow the crew closes and the pumps
    // clear; the boat, left at its depth, survives and the water goes down. (Closer, the hole
    // is big enough that a boat holding its depth without orders goes down.)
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
        boat + DVec3::new(10.9, 0.0, 0.0),
        62.0,
        &params,
        0,
        &mut ev,
    );
    // The room's men clear the water while the hole still leaks (twoteam/
    // damage_control_spec_two_team.md 5.5): the level shows as a peak, not at the minute.
    let mut early: f64 = 0.0;
    for _ in 0..60 {
        w.run(1.0);
        early = early.max(w.state.damage.flooding(w.boat));
    }
    assert!(early > 0.0);
    w.run(3600.0);
    assert!(w.state.units[w.boat.index()].alive);
    let late = w.state.damage.flooding(w.boat);
    eprintln!("flooding 1 min after an 8 m miss: {early:.4}, after 1 h: {late:.4}");
    assert!(late < early);
}

/// An escort at attack speed (the stand-in corvette: 0.8 × 16 kt) lays a pattern at the
/// shallowest depth the attack can set (10 m less the charge's ± 5 m: 5 m): racks off the
/// stern every 3 s, throwers abeam. Her own charges go off behind and beside her, past the
/// stock record's damage edge (11 m), and leave her untouched; a merchant stopped on her
/// abeam close to the starboard thrower's charge is hit.
#[test]
fn an_escort_is_not_hurt_by_her_own_pattern_at_attack_speed() {
    let speed = 0.8 * 16.0 * KNOT;
    let mut w = World::new(at(0.0, 3000.0, 60.0), 0.0, 0.0, speed, Side::Allies);
    let escort = w.escort;
    let m = w.state.add_class(merchant_class());
    let merchant = w.state.spawn(
        "merchant",
        UnitKind::Ship,
        Side::Allies,
        m,
        false,
        Body {
            position: DVec3::new(88.0, 0.0, -100.0),
            ..Body::default()
        },
    );
    let params = DepthChargeParams {
        depth_precision: 0.0,
        ..DepthChargeParams::default()
    };
    let (length, _) = w.state.class_of(escort).length_beam();
    // Her hull's `ArmorLevel` 15 (stock escorts, *data*) × 4: the bar a charge must clear
    // (twoteam/behaviour_spec_two_team.md 6.5 (A), round 7, "Depth charges on ships").
    w.state.damage.set_ship_armour(
        escort,
        15.0,
        opensh_sim::damage::equipment::Penetration::default(),
    );
    let mut ev = Vec::new();
    for k in 0..10u64 {
        let body = w.state.bodies[escort.index()];
        let stern = body.position - body.forward() * (length / 2.0);
        asw::launch(&mut w.state, escort, stern, 20.0, &params, k, &mut ev);
        if k == 5 {
            let right = DVec3::new(body.heading.cos(), 0.0, body.heading.sin());
            for side in [-1.0, 1.0] {
                let p = body.position + right * side * 75.0;
                asw::launch(&mut w.state, escort, p, 20.0, &params, 100 + k, &mut ev);
            }
        }
        w.run(3.0);
    }
    w.run(10.0);
    let blasts = w
        .events
        .iter()
        .filter(|e| matches!(e.kind, SimEventKind::DepthChargeDetonated { .. }))
        .count();
    assert_eq!(blasts, 12);
    assert_eq!(w.state.damage.integrity(escort), 1.0);
    assert!(w.state.damage.integrity(merchant) < 1.0);
    assert!(
        !w.events
            .iter()
            .any(|e| matches!(e.kind, SimEventKind::Damaged { unit, .. } if unit == escort))
    );
}

#[test]
fn below_crush_depth_the_hull_fails() {
    let mut w = World::new(at(0.0, 0.0, 60.0), 0.0, 0.0, 0.0, Side::Neutral);
    w.state.bodies[w.escort.index()].position = DVec3::new(-3000.0, 0.0, 0.0);
    // Push the boat 20 m below its 300 m crush depth (the stand-in class's `MaxDepth`, no
    // `.zon`; physics would not take it there).
    w.state.bodies[w.boat.index()].position.y = -320.0;
    let crush = w.state.damage.crush_depth(w.boat).unwrap();
    assert!((crush - 300.0).abs() < 1e-9, "{crush}");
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

/// No ramming run (twoteam/ai_escorts_spec_two_team.md 4.5, 7.5 (A)): an escort that sights
/// a surfaced boat comes on through its lead point at full speed and drops no charges on a
/// boat in sight shallower than about 7 m.
#[test]
fn an_escort_makes_no_ramming_run_and_spares_a_surfaced_boat_its_charges() {
    // Surfaced, stopped, 2 km north of a stopped escort.
    let mut w = World::new(at(0.0, 2000.0, 0.0), 90.0, 0.0, 0.0, Side::Allies);
    let (boat, escort) = (w.boat, w.escort);
    let mut closest = f64::INFINITY;
    let mut attacked = false;
    for _ in 0..600 * 20 {
        step(&mut w.state, &[], &mut w.events);
        attacked |= w.state.asw.escort(escort).unwrap().mode == EscortMode::Attack;
        let d = (w.state.bodies[escort.index()].position - w.state.bodies[boat.index()].position)
            .with_y(0.0)
            .length();
        closest = closest.min(d);
    }
    eprintln!("closest approach {closest:.0} m");
    assert!(attacked, "the escort attacked");
    assert!(closest < 300.0, "it came over the boat: {closest:.0} m");
    assert!(
        !w.events
            .iter()
            .any(|e| matches!(e.kind, SimEventKind::DepthChargeLaunched { .. })),
        "no charges on a boat in sight on the surface"
    );
}

#[test]
fn silent_running_stops_the_trim_pumps_and_the_constant_noise() {
    const LEAK: f64 = 0.02;
    // With the extra `crew_trim_compensation`: after a near miss the crew's trim pumps run;
    // rigged for silent running they stop and the water stays, and the boat loses the
    // constant term of her noise (the pumps themselves add nothing to it).
    let flood = |silent: bool| {
        let mut w = World::new(at(0.0, 0.0, 60.0), 0.0, 0.0, 0.0, Side::Neutral);
        let mut trim = opensh_sim::fidelity::Fidelity::default();
        trim.set(opensh_sim::fidelity::Switch::CrewTrimCompensation, true);
        w.state.set_fidelity(trim);
        w.state.bodies[w.escort.index()].position = DVec3::new(-3000.0, 0.0, 0.0);
        // A leak such as a near miss leaves (since 2026-12-13 a charge's hole follows the
        // zones' flooding rule, `damage`; this test is about the pumps).
        w.state.damage.add_leak(w.boat, 4, LEAK);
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
        // Quiet, with the leak open and no depth kept, the boat sinks deeper and the leak
        // grows: she may be lost within the ten minutes (the crew is not mending it).
        assert!(silent || w.state.units[w.boat.index()].alive);
        (
            peak.max(early),
            w.state.damage.flooding(w.boat),
            pumping,
            noise,
            quiet,
        )
    };
    // The enemy hears the cube-law noise of twoteam/ai_escorts_spec_two_team.md 2.10 (A): a
    // stopped boat's constant term, `BOAT_NOISE_CONSTANT_FACTOR` × the hydrophone's
    // `Sensitivity` (stock 0.039), unless she runs silent (the relative-noise model, `quiet`,
    // is printed only).
    let (early, late, pumping, noise, quiet) = flood(false);
    eprintln!("pumping: flooding {early:.4} -> {late:.4}, noise {noise:.3} (old model {quiet:.3})");
    let loud = noise;
    assert!(pumping && loud > 0.01, "{noise}");
    // The pumps move ballast and trim water, not flood water: the room's men clear it
    // (5.5), so it only goes down.
    assert!(late <= early + 1e-9, "{early} {late}");
    let (early, late, pumping, noise, quiet) = flood(true);
    eprintln!("silent: flooding {early:.4} -> {late:.4}, noise {noise:.3} (old model {quiet:.3})");
    assert!(!pumping && noise < loud, "{noise} {loud}");
    // The water rises while quiet (the crew is not clearing it either).
    assert!(early > 0.015, "{early} {late}");
}

// The observer's rule of thumb for escorts after an attack (the observer, 2026-12-12, from
// play): a stock destroyer with your datum usually hunts 10–30 min, then gives up and
// rejoins (elite crews in the big mods for hours); active sonar reliably holds the boat
// inside about 1500–2000 m; at periscope depth the boat is exposed to lookouts and noisier
// when moving fast; going deep to 100 m does not make it invisible in stock, slow and
// silent does far more than depth alone.

/// Seconds from the moment a hunted boat vanishes (it is moved far off, deep and silent)
/// until the escort gives up, for a lost-contact time (min), a doctrine date and a crew
/// rating.
fn hunt_after_loss(lost_contact_min: f64, date: u32, rating: i64) -> Option<f64> {
    // A surfaced boat 2.5 km off by day: the escort sights it and hunts.
    let mut w = World::new(at(30.0, 2500.0, 0.0), 90.0, 0.0, 0.0, Side::Allies);
    w.state.asw.config.lost_contact_time = lost_contact_min * 60.0;
    w.state.asw.date = date;
    asw::set_crew_rating(&mut w.state, w.escort, rating);
    let escort = w.escort;
    let hunting = |w: &World| {
        w.state
            .asw
            .escort(escort)
            .is_some_and(|v| v.mode != EscortMode::Patrol)
    };
    w.run_until(300.0, hunting).expect("the escort hunts");
    // It dives and slips away: deep, stopped and silent where it was, then far off once
    // the lookouts have lost it (moved while still in sight, the lookouts would follow it
    // there and the escort would run 60 km to the datum).
    let boat = w.boat;
    let there = w.state.bodies[boat.index()].position;
    w.state.bodies[boat.index()].position = DVec3::new(there.x, -150.0, there.z);
    w.state.bodies[boat.index()].speed = 0.0;
    step(
        &mut w.state,
        &[
            Order {
                unit: boat,
                command: Command::Depth(155.0),
            },
            Order {
                unit: boat,
                command: Command::SilentRunning(true),
            },
            Order {
                unit: boat,
                command: Command::Speed(0.0),
            },
        ],
        &mut w.events,
    );
    let from = w.events.len();
    let start = w.state.tick.seconds();
    w.run(10.0);
    w.state.bodies[boat.index()].position = DVec3::new(0.0, -150.0, 60_000.0);
    for _ in 0..20 * 4 * 3600 {
        step(&mut w.state, &[], &mut w.events);
        if w.events[from..]
            .iter()
            .any(|e| matches!(e.kind, SimEventKind::EscortGaveUp { escort: e } if e == escort))
        {
            return Some(w.state.tick.seconds() - start);
        }
    }
    None
}

#[test]
fn escorts_give_up_a_lost_hunt_by_data_date_and_crew() {
    // twoteam/ai_escorts_spec_two_team.md 3.8, 2.9 (A): the attack on a boat that slips
    // away lasts until the contact goes the data's lost-contact time without a detection
    // (stock 15 min, the packs 30), in every year and for every crew (no persistence by
    // skill). Five independent hunts, one per thread: the three stock dates, then a poor
    // crew in stock and an elite crew with the packs' 30 min.
    let hunts = opensh_testkit::par_map(
        &[
            (15.0, 19400601, 3),
            (15.0, 19410601, 3),
            (15.0, 19430901, 3),
            (15.0, 19410601, 0),
            (30.0, 19430901, 4),
        ],
        |&(minutes, date, rating)| hunt_after_loss(minutes, date, rating),
    );
    let mut stock = Vec::new();
    for (date, hunt) in [19400601, 19410601, 19430901].into_iter().zip(&hunts) {
        let t = hunt.expect("stock escort gives up") / 60.0;
        println!("stock, veteran, {date}: gives up {t:.1} min after losing the boat");
        assert!((14.0..=16.5).contains(&t), "{date}: {t:.1} min");
        stock.push(t);
    }
    // Crew skill changes nothing; the packs' 30 min doubles it.
    let poor = hunts[3].expect("poor gives up") / 60.0;
    let elite = hunts[4].expect("elite gives up") / 60.0;
    println!("stock poor 1941: {poor:.1} min; pack elite 1943: {elite:.1} min");
    assert!(
        (poor - stock[1]).abs() < 0.5,
        "{poor:.1} against {:.1}",
        stock[1]
    );
    assert!((29.0..=31.5).contains(&elite), "{elite:.1} min");
}

/// A pinging escort gains a boat 80 m deep at 1500 m and keeps finding it while the boat
/// opens to 2000 m. The enemy's sonar slips (twoteam/ai_escorts_spec_two_team.md 2.6 (A):
/// each round a held contact falls back with the chance round ÷ `Lose time`) and keeps a
/// contact only 3 s after its last echo (2.8 (A)), so it holds the boat in spells and
/// regains her, not without a break (the observed "reliably holds inside 1500–2000 m"
/// stays in the notes; the specification is used).
#[test]
fn active_sonar_holds_the_boat_inside_two_kilometres() {
    // The boat lies broadside 1500 m north, 80 m deep, then runs east at 3 kt (opening to
    // 2000 m); the neutral escort (it does not hunt) pings, stopped.
    let mut w = World::new(at(0.0, 1500.0, 80.0), 90.0, 0.0, 0.0, Side::Neutral);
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
    let gained = w
        .run_until(600.0, |w| {
            w.state.sensors.acoustic.sonar_fix(escort, boat).is_some()
        })
        .expect("gained at 1500 m");
    step(
        &mut w.state,
        &[Order {
            unit: boat,
            command: Command::Speed(3.0 * KNOT),
        }],
        &mut w.events,
    );
    let mut held_to: f64 = 0.0;
    let (mut held, mut ticks, mut regained) = (0u32, 0u32, 0u32);
    let mut was = true;
    for _ in 0..20 * 1200 {
        step(&mut w.state, &[], &mut w.events);
        let d = w.state.bodies[boat.index()].position;
        let r = d.x.hypot(d.z);
        if r > 2000.0 {
            break;
        }
        let now = w.state.sensors.acoustic.sonar_fix(escort, boat).is_some();
        ticks += 1;
        if now {
            held += 1;
            held_to = held_to.max(r);
            if !was {
                regained += 1;
            }
        }
        was = now;
    }
    let share = f64::from(held) / f64::from(ticks.max(1));
    println!(
        "sonar: gained at 1500 m after {gained:.0} s; held {:.0} % of the run to 2000 m, \
         regained {regained} times, last held at {held_to:.0} m",
        share * 100.0
    );
    assert!(gained <= 300.0, "{gained}");
    assert!(held_to >= 1800.0, "{held_to}");
    assert!(share >= 0.2, "{share:.2}");
}

/// At periscope depth a raised scope gets the boat seen by an escort's lookouts (who then
/// hunt it); the same boat 100 m down is not seen. Moving fast at periscope depth the
/// screw cavitates: louder than at the same speed deep.
#[test]
fn periscope_depth_exposes_the_boat_and_fast_is_loud() {
    let depths = SubmarineParams::default().depths;
    let sighted = |deep: bool| {
        let depth = if deep {
            100.0
        } else {
            depths.reference_depth(depths.periscope)
        };
        let mut w = World::new(at(30.0, 1200.0, depth), 90.0, 5.0 * KNOT, 0.0, Side::Allies);
        let (boat, escort) = (w.boat, w.escort);
        step(
            &mut w.state,
            &[Order {
                unit: boat,
                command: Command::Periscope {
                    scope: opensh_sim::sensors::periscope::Scope::Attack,
                    extension: 1.0,
                },
            }],
            &mut w.events,
        );
        w.run_until(180.0, |w| {
            w.state.sensors.holds(escort, boat)
                && w.state
                    .asw
                    .escort(escort)
                    .is_some_and(|v| v.mode != EscortMode::Patrol)
        })
    };
    let near = sighted(false);
    let deep = sighted(true);
    println!(
        "raised scope at 1200 m, 5 kt: sighted and hunted after {near:?} s; 100 m down: {deep:?}"
    );
    assert!(near.is_some());
    assert!(deep.is_none());
    // Noise at 7 kt: periscope depth (keel 12 m) cavitates, 100 m down does not.
    let cfg = opensh_sim::sensors::acoustic::AcousticConfig::default();
    let noise = |keel: f64| {
        opensh_sim::sensors::acoustic::radiated_noise(&cfg, 7.0 * KNOT, true, keel, false)
    };
    println!(
        "noise at 7 kt: {:.3} at periscope depth, {:.3} at 100 m",
        noise(depths.periscope),
        noise(100.0)
    );
    assert!(noise(depths.periscope) >= 1.9 * noise(100.0));
}

/// Going deep alone does not hide the boat: at 100 m and 5 kt the hydrophone hears it as
/// fast as at 20 m, and the sonar gains it at 1500 m; slow and silent cuts the rate far
/// more (the enemy's rule, twoteam/ai_escorts_spec_two_team.md 2.3–2.5 (A); a calm sea
/// 300 m off).
#[test]
fn depth_alone_does_not_hide_the_boat_slow_and_silent_does() {
    use opensh_sim::sensors::acoustic::{
        AcousticConfig, Heard, Rule, acoustic_rate, radiated_noise,
    };
    let cfg = AcousticConfig::default();
    let set = AcousticSet::ai_hydrophone();
    let range = |knots: f64, keel: f64, silent: bool| {
        let noise = radiated_noise(&cfg, knots * KNOT, true, keel, silent);
        let heard = Heard {
            distance: 300.0,
            noise,
            area: 0.0,
            own_speed: 0.0,
            health: 1.0,
            ..Heard::default()
        };
        acoustic_rate(&cfg.hydrophone, &set, Rule::Ai, &heard)
    };
    let (shallow, deep, quiet) = (
        range(5.0, 20.0, false),
        range(5.0, 100.0, false),
        range(2.0, 20.0, true),
    );
    println!(
        "hydrophone rate at 300 m: 5 kt at 20 m {shallow:.4}/s, at 100 m {deep:.4}/s; 2 kt silent {quiet:.4}/s"
    );
    assert!(deep > 0.0);
    assert!(deep >= 0.9 * shallow);
    assert!(quiet < 0.5 * deep);
    // A pinging escort still gains a stopped boat 100 m down at 1500 m.
    let mut w = World::new(at(0.0, 1500.0, 100.0), 90.0, 0.0, 0.0, Side::Neutral);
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
    let t = w.run_until(600.0, |w| {
        w.state.sensors.acoustic.sonar_fix(escort, boat).is_some()
    });
    println!("sonar on a boat 100 m down at 1500 m: gained after {t:?} s");
    assert!(t.is_some());
}

/// A contact the hydrophone holds only for a moment (the boat heard as she slips past) is
/// attacked at once, and the attack keeps the remembered contact at its last datum until it
/// is forgotten (twoteam/ai_escorts_spec_two_team.md 3.8, 2.9 (A)): it used to be forgotten
/// the moment it faded.
#[test]
fn a_brief_hydrophone_contact_is_investigated() {
    let mut w = World::new(at(0.0, 1200.0, 60.0), 90.0, 7.0 * KNOT, 0.0, Side::Allies);
    let (escort, boat) = (w.escort, w.boat);
    w.run_until(90.0, |w| w.state.sensors.acoustic.hears(escort, boat))
        .expect("heard");
    // Gone at once: far away and stopped.
    w.state.bodies[boat.index()].position = at(180.0, 30_000.0, 60.0);
    w.state.bodies[boat.index()].speed = 0.0;
    let mode = |w: &World| w.state.asw.escort(escort).map(|v| v.mode);
    // Any sensor's contact brings an attack at once (twoteam/ai_escorts_spec_two_team.md
    // 1.2, 3.4 (A): no reaction delay) ...
    w.run_until(2.0, |w| mode(w) == Some(asw::EscortMode::Attack))
        .expect("attacks the contact");
    // ... and the attack goes on at the remembered datum (no search plan of its own).
    w.run(300.0);
    assert_eq!(mode(&w), Some(asw::EscortMode::Attack));
    let datum = w.state.asw.escort(escort).unwrap().datum;
    println!("still attacking after 300 s, datum {datum:?}");
    assert!(
        datum.z < 0.0,
        "the datum is where the boat was heard (north)"
    );
}

/// The listening speed follows the data's own-speed terms: stock 5.1 kn at the default
/// reach (the hydrophone limits it), the sonar's limit when the hydrophone ignores speed.
#[test]
fn listening_speed_follows_the_sensor_speed_terms() {
    let kn = 1852.0 / 3600.0;
    let mut cfg = opensh_sim::sensors::acoustic::AcousticConfig::default();
    let reach = opensh_sim::asw::AswConfig::default().listening_reach;
    let v = opensh_sim::asw::listening_speed(&cfg, reach);
    assert!((v / kn - 5.13).abs() < 0.05, "stock {:.2} kn", v / kn);
    cfg.hydrophone.family_speed = 0.0;
    let v = opensh_sim::asw::listening_speed(&cfg, reach);
    assert!(
        (v / kn - 20.0 * 0.1f64.powf(0.25)).abs() < 0.05,
        "sonar {:.2} kn",
        v / kn
    );
}
