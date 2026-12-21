//! The boat's radar, radar warning receivers and sonar decoys (synthetic scenarios, no
//! data; `documentation/simulation/sensors-radar.md`, "Radar, warning receivers and decoys").

use crate::common::boat_class;
use glam::DVec3;
use opensh_sim::air::RadarSet;
use opensh_sim::asw::{self, AswFit};
use opensh_sim::physics::{HullDims, KNOT, Propulsion, ShipParams};
use opensh_sim::save::round_trip;
use opensh_sim::sensors::acoustic::{AcousticSet, PING_RANGE_ERROR};
use opensh_sim::sensors::decoy::DecoyRefusal;
use opensh_sim::sensors::library::{DecoyType, ElectronicSet};
use opensh_sim::sensors::radar::{RadarCommand, SCOPE_ECHOES};
use opensh_sim::sensors::warning::SignalTrend;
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
            propulsion: Propulsion {
                max_speed: 10.0 * KNOT,
                ..Propulsion::default()
            },
            mast: Some(20.0),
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
    other: UnitId,
    events: Vec<SimEvent>,
}

impl World {
    /// The player's boat at the origin heading north (`depth` m keel… 0 = surfaced) and
    /// one other unit (`escort`: the stand-in escort, else a merchant) at `other`.
    fn new(seed: u64, depth: f64, other: DVec3, escort: bool, side: Side) -> Self {
        let mut state = SimState::new(seed);
        let b = state.add_class(boat_class());
        let o = state.add_class(if escort {
            asw::stand_in_escort_class()
        } else {
            merchant_class()
        });
        let boat = state.spawn(
            "boat",
            UnitKind::Submarine,
            Side::Axis,
            b,
            true,
            Body {
                position: DVec3::new(0.0, -depth, 0.0),
                ..Body::default()
            },
        );
        let other = state.spawn(
            "other",
            UnitKind::Ship,
            side,
            o,
            false,
            Body {
                position: other,
                heading: std::f64::consts::FRAC_PI_2,
                ..Body::default()
            },
        );
        let mut w = World {
            state,
            boat,
            other,
            events: Vec::new(),
        };
        if depth > 0.0 {
            w.order(Command::Depth(depth + 4.8));
        }
        w
    }

    fn order(&mut self, command: Command) {
        let o = [Order {
            unit: self.boat,
            command,
        }];
        step(&mut self.state, &o, &mut self.events);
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
}

fn all_round(name: &str, range: f64) -> ElectronicSet {
    ElectronicSet {
        name: name.into(),
        max_range: range,
        sweep_period: 15.0,
        windows: vec![(0.0, std::f64::consts::TAU)],
        ..ElectronicSet::stock_gema()
    }
}

/// Seconds until the boat's radar holds the merchant at `other`, within `limit` s.
fn radar_sees(set: ElectronicSet, depth: f64, other: DVec3, on: bool, limit: f64) -> Option<f64> {
    let mut w = World::new(1, depth, other, false, Side::Allies);
    w.state.sensors.radar.set_radar(w.boat, Some(set));
    if on {
        w.order(Command::Radar(RadarCommand::Power(true)));
    }
    let (boat, other) = (w.boat, w.other);
    w.run_until(limit, |w| w.state.sensors.radar.holds(boat, other))
}

#[test]
fn radar_sees_within_its_window_range_and_only_when_on_and_surfaced() {
    // The fixed forward array (±20°) sees a merchant 5 km dead ahead, within a few sweeps.
    let t = radar_sees(
        ElectronicSet::stock_gema(),
        0.0,
        at(0.0, 5000.0, 0.0),
        true,
        30.0,
    );
    assert!(t.is_some_and(|t| t <= 15.0), "{t:?}");
    // Not 40° off the bow, nor beyond its range.
    assert!(
        radar_sees(
            ElectronicSet::stock_gema(),
            0.0,
            at(40.0, 5000.0, 0.0),
            true,
            30.0
        )
        .is_none()
    );
    assert!(
        radar_sees(
            ElectronicSet::stock_gema(),
            0.0,
            at(0.0, 8000.0, 0.0),
            true,
            30.0
        )
        .is_none()
    );
    // An all-round set sees it on the beam after at most one turn (and a second for the
    // 5 % miss).
    let t = radar_sees(
        all_round("round", 8000.0),
        0.0,
        at(100.0, 5000.0, 0.0),
        true,
        40.0,
    );
    assert!(t.is_some_and(|t| t <= 31.0), "{t:?}");
    // Off: nothing; submerged: nothing.
    assert!(
        radar_sees(
            all_round("round", 8000.0),
            0.0,
            at(100.0, 5000.0, 0.0),
            false,
            40.0
        )
        .is_none()
    );
    assert!(
        radar_sees(
            all_round("round", 8000.0),
            30.0,
            at(100.0, 5000.0, 0.0),
            true,
            40.0
        )
        .is_none()
    );
}

#[test]
fn radar_reports_the_contact_once_and_the_view_shows_it() {
    let mut w = World::new(1, 0.0, at(0.0, 4000.0, 0.0), false, Side::Allies);
    w.state
        .sensors
        .radar
        .set_radar(w.boat, Some(ElectronicSet::stock_gema()));
    w.order(Command::Radar(RadarCommand::Power(true)));
    let (boat, other) = (w.boat, w.other);
    w.run_until(60.0, |_| false);
    let reports: Vec<_> = w
        .events
        .iter()
        .filter_map(|e| match e.kind {
            SimEventKind::RadarContact { observer, contact } if observer == boat => Some(contact),
            _ => None,
        })
        .collect();
    assert_eq!(reports.len(), 1, "{reports:?}");
    assert_eq!(reports[0].target, other);
    assert!((reports[0].range - 4000.0).abs() < 50.0);
    let view = opensh_sim::sensors::radar::view(&w.state, boat).unwrap();
    assert!(view.on && view.working && view.contacts.len() == 1);
    // Focus: the beam turns the shorter way to the bearing ordered (clamped into the
    // window) at the sweep rate, 40° in the GEMA's 5 s period, and rests there
    // (twoteam/answers_round7_misc_water.md r5misc B 8.6 (A)): never more than the whole
    // window's 5 s away.
    w.order(Command::Radar(RadarCommand::Focus {
        bearing: 90f64.to_radians(),
    }));
    let rests = |w: &World| {
        let v = opensh_sim::sensors::radar::view(&w.state, boat).unwrap();
        (v.beam - 20f64.to_radians()).abs() < 1e-6
    };
    let t = w.run_until(5.1, rests);
    assert!(t.is_some_and(|t| t > 0.5), "{t:?}");
    w.run_until(2.0, |_| false);
    let view = opensh_sim::sensors::radar::view(&w.state, boat).unwrap();
    assert!(
        (view.beam - 20f64.to_radians()).abs() < 1e-6,
        "{}",
        view.beam
    );
}

#[test]
fn the_scope_shows_the_ten_nearest_of_fourteen_held_contacts() {
    // Fourteen merchants round the surfaced boat, 400 m apart from 1.2 km out: the radar holds
    // all of them, the scope shows the ten nearest.
    let mut w = World::new(5, 0.0, at(0.0, 1200.0, 0.0), false, Side::Allies);
    let class = w.state.units[w.other.index()].class;
    let mut ships = vec![w.other];
    for k in 1..14u32 {
        let ship = w.state.spawn(
            "other",
            UnitKind::Ship,
            Side::Allies,
            class,
            false,
            Body {
                position: at(f64::from(k) * 25.0, 1200.0 + 400.0 * f64::from(k), 0.0),
                heading: std::f64::consts::FRAC_PI_2,
                ..Body::default()
            },
        );
        ships.push(ship);
    }
    let boat = w.boat;
    w.state
        .sensors
        .radar
        .set_radar(boat, Some(all_round("round", 9000.0)));
    w.order(Command::Radar(RadarCommand::Power(true)));
    let all_held = |w: &World| ships.iter().all(|&s| w.state.sensors.radar.holds(boat, s));
    assert!(w.run_until(60.0, all_held).is_some());
    let view = opensh_sim::sensors::radar::view(&w.state, boat).unwrap();
    assert_eq!(view.contacts.len(), 14, "the contacts are not limited");
    let shown: Vec<UnitId> = view.scope_echoes().iter().map(|e| e.target).collect();
    assert_eq!(shown.len(), SCOPE_ECHOES);
    assert_eq!(shown, ships[..10]);
}

#[test]
fn the_active_sonar_range_error_stays_within_five_percent_over_fifty_reports() {
    // The boat 20 m down pings the merchant 1 km ahead once a second: every echo's range is
    // within the lasting error band, and the error of the later reports is as large as that of
    // the first ones (it never shrinks toward the exact range).
    let mut w = World::new(9, 20.0, at(0.0, 1000.0, 0.0), false, Side::Allies);
    let (boat, other) = (w.boat, w.other);
    w.state
        .sensors
        .acoustic
        .set_sets(boat, None, Some(AcousticSet::boat_sonar()));
    let mut errors = Vec::new();
    for _ in 0..50 {
        w.events.clear();
        w.order(Command::SonarPing { bearing: 0.0 });
        let truth = (w.state.bodies[other.index()].position
            - w.state.bodies[boat.index()].position)
            .with_y(0.0)
            .length();
        let range = w.events.iter().find_map(|e| match e.kind {
            SimEventKind::SonarEcho { target, range, .. } if target == other => Some(range),
            _ => None,
        });
        errors.push(range.expect("an echo") / truth - 1.0);
        w.run_until(1.0, |_| false);
    }
    assert!(
        errors.iter().all(|e| e.abs() <= PING_RANGE_ERROR + 1e-3),
        "{errors:?}"
    );
    let mean = |e: &[f64]| e.iter().map(|x| x.abs()).sum::<f64>() / e.len() as f64;
    let (early, late) = (mean(&errors[..25]), mean(&errors[25..]));
    // Drawn evenly within ±5 %: about 2.5 % on average, early and late alike.
    assert!(late > 0.6 * early && late > 0.015, "{early} {late}");
    assert!(errors[40..].iter().any(|e| e.abs() > 0.02), "{errors:?}");
}

fn escort_radar(name: &str, min_surface: f64) -> AswFit {
    AswFit {
        hydrophone: None,
        sonar: None,
        launchers: Vec::new(),
        radar: Some(RadarSet {
            name: name.into(),
            max_range: 10_000.0,
            min_surface,
        }),
        eye: Default::default(),
    }
}

/// Whether a surfaced boat's receiver hears an escort's radar at `range` within 60 s.
fn hears(receiver: ElectronicSet, radar: AswFit, range: f64) -> (bool, Vec<SimEvent>) {
    let mut w = World::new(1, 0.0, at(30.0, range, 0.0), true, Side::Allies);
    asw::set_fit(&mut w.state, w.other, radar);
    w.state.sensors.warning.set_receiver(w.boat, Some(receiver));
    let (boat, other) = (w.boat, w.other);
    let heard = w
        .run_until(60.0, |w| w.state.sensors.warning.hears(boat, other))
        .is_some();
    (heard, w.events)
}

#[test]
fn metox_hears_metre_waves_naxos_ten_centimetres() {
    let metox = ElectronicSet::stock_metox();
    let naxos = ElectronicSet {
        name: "FuMB7Naxos".into(),
        max_range: 7500.0,
        ..ElectronicSet::stock_metox()
    };
    // A metric set (MinSurface 1.5) at 3 km: Metox yes, Naxos no.
    assert!(hears(metox.clone(), escort_radar("Type286", 1.5), 3000.0).0);
    assert!(!hears(naxos.clone(), escort_radar("Type286", 1.5), 3000.0).0);
    // A 10 cm set (0.3): Naxos yes, Metox no; beyond Metox's 4 km Naxos still hears.
    assert!(!hears(metox.clone(), escort_radar("Type271", 0.3), 3000.0).0);
    let (heard, events) = hears(naxos.clone(), escort_radar("Type271", 0.3), 6000.0);
    assert!(heard);
    // The report says only that radar is out there.
    let first = events
        .iter()
        .find_map(|e| match e.kind {
            SimEventKind::RadarSignal { signal, .. } => Some(signal),
            _ => None,
        })
        .expect("a report");
    assert_eq!(first.trend, SignalTrend::New);
    assert_eq!(first.signals, 1);
    // 3 cm (0.03): neither.
    assert!(!hears(naxos, escort_radar("ASVMarkVII", 0.03), 3000.0).0);
    // No radar on the escort: nothing.
    assert!(!hears(metox, hydrophone_fit(), 1000.0).0);
}

fn hydrophone_fit() -> AswFit {
    AswFit {
        hydrophone: Some(AcousticSet::ai_hydrophone()),
        sonar: None,
        launchers: Vec::new(),
        radar: None,
        eye: Default::default(),
    }
}

#[test]
fn a_closing_radar_is_reported_growing_stronger() {
    let mut w = World::new(1, 0.0, at(0.0, 7000.0, 0.0), true, Side::Allies);
    asw::set_fit(&mut w.state, w.other, escort_radar("Type271", 0.3));
    let naxos = ElectronicSet {
        name: "FuMB7Naxos".into(),
        max_range: 7500.0,
        ..ElectronicSet::stock_metox()
    };
    w.state.sensors.warning.set_receiver(w.boat, Some(naxos));
    // The escort runs straight at the boat... at 15 kt.
    w.state.bodies[w.other.index()].heading = std::f64::consts::PI;
    let o = [Order {
        unit: w.other,
        command: Command::Speed(15.0 * KNOT),
    }];
    step(&mut w.state, &o, &mut w.events);
    w.run_until(300.0, |_| false);
    let trends: Vec<SignalTrend> = w
        .events
        .iter()
        .filter_map(|e| match e.kind {
            SimEventKind::RadarSignal { signal, .. } => Some(signal.trend),
            _ => None,
        })
        .collect();
    assert_eq!(trends.first(), Some(&SignalTrend::New), "{trends:?}");
    assert!(trends.contains(&SignalTrend::Stronger), "{trends:?}");
}

#[test]
fn the_boats_own_radar_is_heard_by_an_enemy_receiver() {
    // A second (Allied) boat with an all-band receiver hears the player's radar only while
    // it is on.
    let mut state = SimState::new(3);
    let b = state.add_class(boat_class());
    let me = state.spawn(
        "me",
        UnitKind::Submarine,
        Side::Axis,
        b,
        true,
        Body::default(),
    );
    let them = state.spawn(
        "them",
        UnitKind::Submarine,
        Side::Allies,
        b,
        false,
        Body {
            position: at(0.0, 3000.0, 0.0),
            ..Body::default()
        },
    );
    state
        .sensors
        .radar
        .set_radar(me, Some(all_round("round", 8000.0)));
    state.sensors.warning.set_receiver(
        them,
        Some(ElectronicSet {
            name: "AllBands".into(),
            ..ElectronicSet::stock_metox()
        }),
    );
    let mut events = Vec::new();
    for _ in 0..20 * 40 {
        step(&mut state, &[], &mut events);
    }
    assert!(!state.sensors.warning.hears(them, me));
    let on = [Order {
        unit: me,
        command: Command::Radar(RadarCommand::Power(true)),
    }];
    step(&mut state, &on, &mut events);
    for _ in 0..20 * 40 {
        step(&mut state, &[], &mut events);
    }
    assert!(state.sensors.radar.emitting(me));
    assert!(state.sensors.warning.hears(them, me));
}

fn decoy_kind() -> DecoyType {
    DecoyType {
        count: 2,
        ..DecoyType::stock_first()
    }
}

#[test]
fn decoys_launch_submerged_count_down_and_expire() {
    let refused = |w: &World| {
        w.events.iter().rev().find_map(|e| match e.kind {
            SimEventKind::DecoyRefused { reason, .. } => Some(reason),
            _ => None,
        })
    };
    let mut w = World::new(1, 0.0, at(0.0, 5000.0, 0.0), false, Side::Allies);
    w.order(Command::LaunchDecoy);
    assert_eq!(refused(&w), Some(DecoyRefusal::NotFitted));
    w.state
        .sensors
        .decoys
        .set_launcher(w.boat, Some(decoy_kind()));
    w.order(Command::LaunchDecoy);
    assert_eq!(refused(&w), Some(DecoyRefusal::Surfaced));
    let mut w = World::new(1, 30.0, at(0.0, 5000.0, 0.0), false, Side::Allies);
    w.state
        .sensors
        .decoys
        .set_launcher(w.boat, Some(decoy_kind()));
    let boat = w.boat;
    w.order(Command::LaunchDecoy);
    assert_eq!(w.state.sensors.decoys.left(boat), 1);
    assert_eq!(w.state.sensors.decoys.decoys().len(), 1);
    let d = w.state.sensors.decoys.decoys()[0].clone();
    assert!((d.expires.0 - d.launched.0) as f64 / 20.0 == 300.0);
    // At the stern, keeping the boat's depth.
    assert!((d.position.y - w.state.bodies[boat.index()].position.y).abs() < 1.0);
    w.order(Command::LaunchDecoy);
    assert_eq!(refused(&w), Some(DecoyRefusal::Reloading));
    w.run_until(11.0, |_| false);
    w.order(Command::LaunchDecoy);
    assert_eq!(w.state.sensors.decoys.left(boat), 0);
    w.order(Command::LaunchDecoy);
    assert_eq!(refused(&w), Some(DecoyRefusal::NoneLeft));
    w.run_until(301.0, |_| false);
    assert!(w.state.sensors.decoys.decoys().is_empty());
    assert!(
        w.events
            .iter()
            .any(|e| matches!(e.kind, SimEventKind::DecoyExpired { .. }))
    );
}

/// One hunt: an escort pinging a boat 60 m down, 1200 m north; once its sonar holds the
/// boat, the boat launches a decoy and creeps east at 3 kt. Returns (the escort's sonar
/// fix sat on the decoy at some time, the first pattern's centre distance to the decoy and
/// to the boat).
fn hunt(seed: u64) -> (bool, Option<(f64, f64)>) {
    let mut w = World::new(seed, 60.0, at(0.0, 1200.0, 0.0), true, Side::Allies);
    let (boat, escort) = (w.boat, w.other);
    w.state.asw.date = 19430601;
    w.state
        .sensors
        .decoys
        .set_launcher(boat, Some(decoy_kind()));
    // The escort starts pinging at the boat.
    w.state.bodies[escort.index()].position = at(0.0, 1200.0, 0.0);
    w.state.bodies[boat.index()].position = DVec3::new(0.0, -60.0, 0.0);
    w.state.sensors.acoustic.set_sonar_active(escort, true);
    let held = w.run_until(900.0, |w| {
        w.state.sensors.acoustic.sonar_fix(escort, boat).is_some()
    });
    if held.is_none() {
        return (false, None);
    }
    w.order(Command::LaunchDecoy);
    w.order(Command::Course(std::f64::consts::FRAC_PI_2));
    w.order(Command::Speed(3.0 * KNOT));
    let decoy = w.state.sensors.decoys.decoys().first().map(|d| d.position);
    let Some(decoy) = decoy else {
        return (false, None);
    };
    let mut fooled = false;
    let start = w.events.len();
    for _ in 0..20 * 600 {
        step(&mut w.state, &[], &mut w.events);
        if let Some(f) = w.state.sensors.acoustic.sonar_fix(escort, boat)
            && (f.position - decoy).with_y(0.0).length() < 30.0
        {
            fooled = true;
        }
        if w.events[start..]
            .iter()
            .any(|e| matches!(e.kind, SimEventKind::DepthChargeDetonated { .. }))
        {
            // Let the pattern go off.
            for _ in 0..20 * 40 {
                step(&mut w.state, &[], &mut w.events);
            }
            break;
        }
    }
    let boat_at = w.state.bodies[boat.index()].position;
    let blasts: Vec<DVec3> = w.events[start..]
        .iter()
        .filter_map(|e| match e.kind {
            SimEventKind::DepthChargeDetonated { position, .. } => Some(position),
            _ => None,
        })
        .collect();
    if blasts.is_empty() {
        return (fooled, None);
    }
    let centre = blasts.iter().copied().sum::<DVec3>() / blasts.len() as f64;
    (
        fooled,
        Some((
            (centre - decoy).with_y(0.0).length(),
            (centre - boat_at).with_y(0.0).length(),
        )),
    )
}

#[test]
fn a_decoy_fools_an_escort_at_least_sometimes() {
    let runs: Vec<(bool, Option<(f64, f64)>)> = (1..=8).map(hunt).collect();
    for (seed, r) in runs.iter().enumerate() {
        println!(
            "seed {}: fooled {}, pattern (to decoy, to boat) {:?}",
            seed + 1,
            r.0,
            r.1
        );
    }
    let fooled = runs.iter().filter(|r| r.0).count();
    assert!(fooled >= 1, "never fooled");
    assert!(fooled < runs.len(), "always fooled");
}

/// The patrol save keeps the radar (on, mode, sweep, contacts), the receiver's signals
/// and the decoys in the water (`documentation/saves.md`).
#[test]
fn radar_receiver_and_decoys_round_trip_through_the_save() {
    let mut w = World::new(1, 0.0, at(0.0, 4000.0, 0.0), true, Side::Allies);
    let (boat, other) = (w.boat, w.other);
    asw::set_fit(&mut w.state, other, escort_radar("Type286", 1.5));
    w.state
        .sensors
        .radar
        .set_radar(boat, Some(ElectronicSet::stock_gema()));
    w.state
        .sensors
        .warning
        .set_receiver(boat, Some(ElectronicSet::stock_metox()));
    w.state
        .sensors
        .decoys
        .set_launcher(boat, Some(decoy_kind()));
    w.order(Command::Radar(RadarCommand::Power(true)));
    w.run_until(30.0, |_| false);
    assert!(w.state.sensors.radar.holds(boat, other));
    assert!(w.state.sensors.warning.hears(boat, other));
    // A decoy in the water: the boat put 30 m down at once (a decoy needs her submerged).
    w.state.bodies[boat.index()].position.y = -30.0;
    w.order(Command::LaunchDecoy);
    assert_eq!(w.state.sensors.decoys.decoys().len(), 1);
    // A fresh scenario fitted alike, as a restore builds it before loading the tables.
    let mut f = World::new(1, 0.0, at(0.0, 4000.0, 0.0), true, Side::Allies);
    f.state
        .sensors
        .radar
        .set_radar(boat, Some(ElectronicSet::stock_gema()));
    f.state
        .sensors
        .warning
        .set_receiver(boat, Some(ElectronicSet::stock_metox()));
    f.state
        .sensors
        .decoys
        .set_launcher(boat, Some(decoy_kind()));
    let (s, fresh) = (&w.state.sensors, &mut f.state.sensors);
    assert_eq!(round_trip(&s.radar, &mut fresh.radar).unwrap(), None);
    assert_eq!(round_trip(&s.warning, &mut fresh.warning).unwrap(), None);
    assert_eq!(round_trip(&s.decoys, &mut fresh.decoys).unwrap(), None);
    assert!(fresh.radar.holds(boat, other) && fresh.radar.is_on(boat));
    assert_eq!(fresh.decoys.decoys().len(), 1);
}

/// The packs' depths by boat type (II, VII, IX, XXI; the profiles' `[SENSORS]
/// PackTypeDepth`).
const PACK_TYPE_DEPTH: [f64; 4] = [12.0, 13.0, 13.6, 16.0];

/// Puts the boat's keel at `keel` m (the gauge) and orders her radar on; one tick.
fn radar_on_at(w: &mut World, keel: f64) {
    let ClassParams::Submarine(p) = &w.state.class_of(w.boat).params else {
        unreachable!("the boat is a submarine");
    };
    let y = -p.depths.reference_depth(keel);
    w.state.bodies[w.boat.index()].position.y = y;
    w.state.bodies[w.boat.index()].vertical_speed = 0.0;
    w.order(Command::Radar(RadarCommand::Power(true)));
}

#[test]
fn the_packs_switch_the_radar_off_below_the_type_depth() {
    // A Type VII (a boat without a crew counts as one) in a pack: 13 m.
    let mut w = World::new(1, 0.0, at(0.0, 4000.0, 0.0), false, Side::Allies);
    w.state.tuning.pack_type_depth = Some(PACK_TYPE_DEPTH);
    let boat = w.boat;
    w.state
        .sensors
        .radar
        .set_radar(boat, Some(ElectronicSet::stock_gema()));
    radar_on_at(&mut w, 14.0);
    assert!(!w.state.sensors.radar.is_on(boat), "off at 14 m");
    radar_on_at(&mut w, 12.0);
    assert!(
        w.state.sensors.radar.is_on(boat),
        "on again at 12 m when ordered"
    );
    // Stock: no type depths, the order stands at 14 m.
    let mut s = World::new(1, 0.0, at(0.0, 4000.0, 0.0), false, Side::Allies);
    s.state
        .sensors
        .radar
        .set_radar(boat, Some(ElectronicSet::stock_gema()));
    radar_on_at(&mut s, 14.0);
    assert!(s.state.sensors.radar.is_on(boat));
}

/// The radar after its sensor table went through a save and a load with a loaded game's
/// resets, the boat surfaced with the set on (`pack`: the packs' type depths).
fn radar_after_a_load(pack: bool) -> bool {
    let fitted = |w: &mut World| {
        if pack {
            w.state.tuning.pack_type_depth = Some(PACK_TYPE_DEPTH);
        }
        let boat = w.boat;
        w.state
            .sensors
            .radar
            .set_radar(boat, Some(ElectronicSet::stock_gema()));
    };
    let mut w = World::new(1, 0.0, at(0.0, 4000.0, 0.0), false, Side::Allies);
    fitted(&mut w);
    w.order(Command::Radar(RadarCommand::Power(true)));
    w.run_until(1.0, |_| false);
    assert!(w.state.sensors.radar.is_on(w.boat));
    let mut f = World::new(1, 0.0, at(0.0, 4000.0, 0.0), false, Side::Allies);
    fitted(&mut f);
    assert_eq!(
        round_trip(&w.state.sensors, &mut f.state.sensors).unwrap(),
        None
    );
    f.state.apply_load_resets();
    assert!(f.state.sensors.radar.is_on(f.boat), "loaded as saved");
    f.run_until(0.05, |_| false);
    f.state.sensors.radar.is_on(f.boat)
}

#[test]
fn a_load_restores_the_packs_radar_switched_off() {
    let runs = opensh_testkit::par_map(&[true, false], |&pack| radar_after_a_load(pack));
    assert!(!runs[0], "off after the load in a pack");
    assert!(runs[1], "stock keeps it on");
}
