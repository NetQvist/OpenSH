//! Attention events (time-compression slow-down) and the player view, on synthetic
//! scenarios (no original data).

use glam::DVec3;
use opensh_sim::attention::{self, AttentionReason};
use opensh_sim::physics::{Endurance, HullDims, KNOT, NAUTICAL_MILE, ShipParams, SubmarineParams};
use opensh_sim::state::ClassParams;
use opensh_sim::weapons::{Guidance, SubmarineFit, TorpedoParams};
use opensh_sim::{
    Body, Command, Order, Side, SimEvent, SimEventKind, SimState, Snapshot, UnitClass, UnitId,
    UnitKind, step,
};

fn torpedo_class() -> UnitClass {
    UnitClass {
        name: "G7a_TI".into(),
        model: "torpedo.dat".into(),
        params: ClassParams::Torpedo(TorpedoParams {
            speeds: vec![(30.0 * KNOT, 12_500.0), (40.0 * KNOT, 7500.0)],
            type_index: 0,
            guidance: Guidance::Straight,
            ..TorpedoParams::default()
        }),
    }
}

fn fit() -> SubmarineFit {
    SubmarineFit {
        unit: "boat".into(),
        class_name: "TestBoat".into(),
        fore_tubes: 4,
        aft_tubes: 1,
        kinds: vec![torpedo_class()],
        tubes: vec![Some(0); 5],
        fore_reserve: vec![0; 6],
        aft_reserve: vec![0],
        fore_external: vec![],
        aft_external: vec![],
        fore_reload_seconds: 600.0,
        aft_reload_seconds: 600.0,
        transfer_seconds: 396.0,
        eject_seconds: opensh_sim::weapons::EJECT_SECONDS,
        salvos: Vec::new(),
        slots: Default::default(),
    }
}

struct World {
    state: SimState,
    boat: UnitId,
    boat_class: opensh_sim::ClassId,
}

/// The player's boat (default submarine parameters = stock Type VIIC depths) at the origin.
fn world() -> World {
    let mut state = SimState::new(3);
    let mut sub = SubmarineParams::default();
    sub.ship.hull = HullDims {
        length: 67.0,
        beam: 6.0,
        draught: 4.8,
    };
    sub.ship.propulsion.max_speed = 17.0 * KNOT;
    sub.electric.max_speed = 7.6 * KNOT;
    sub.submerged_mass = 1.14 * sub.ship.mass;
    // A VIIC's submerged draught: without one the hull's full height stands in and the
    // reserve's band reaches the tower top, so a surfacing boat rides low far longer
    // (twoteam/diving_spec_two_team.md 1.5, 4.1 (A)).
    sub.submerged_draught = 6.4;
    // The planes push at their model nodes' places (none: at the centre of gravity, no
    // moment; twoteam/answers_round6_hull.md): the stock VIIC's.
    sub.plane_places = [Some([24.5, -2.52]), Some([-28.9, -2.23])];
    sub.range_submerged = Endurance {
        range: 80.0 * NAUTICAL_MILE,
        speed: 4.0 * KNOT,
    };
    let boat_class = state.add_class(UnitClass {
        name: "TestBoat".into(),
        model: "boat.dat".into(),
        params: ClassParams::Submarine(sub),
    });
    state.weapons.register_fit("TestBoat", fit());
    let boat = state.spawn(
        "boat",
        UnitKind::Submarine,
        Side::Axis,
        boat_class,
        true,
        Body::default(),
    );
    World {
        state,
        boat,
        boat_class,
    }
}

fn add_ship(w: &mut World, side: Side, position: DVec3) -> UnitId {
    let class = w.state.add_class(UnitClass {
        name: "Ship".into(),
        model: "ship.dat".into(),
        params: ClassParams::Ship(ShipParams {
            hull: HullDims {
                length: 120.0,
                beam: 16.0,
                draught: 7.0,
            },
            ..ShipParams::default()
        }),
    });
    w.state.spawn(
        "ship",
        UnitKind::Ship,
        side,
        class,
        false,
        Body {
            position,
            heading: std::f64::consts::FRAC_PI_2,
            ..Body::default()
        },
    )
}

fn run(state: &mut SimState, first: &[Order], seconds: f64) -> Vec<SimEvent> {
    let mut events = Vec::new();
    step(state, first, &mut events);
    for _ in 1..(seconds * 20.0) as u64 {
        step(state, &[], &mut events);
    }
    events
}

fn reasons(events: &[SimEvent]) -> Vec<(AttentionReason, u32)> {
    events
        .iter()
        .filter_map(|e| match e.kind {
            SimEventKind::Attention {
                reason,
                max_compression,
                ..
            } => Some((reason, max_compression)),
            _ => None,
        })
        .collect()
}

fn order(unit: UnitId, command: Command) -> Order {
    Order { unit, command }
}

#[test]
fn any_new_contact_slows_to_8_whatever_its_side() {
    let mut w = world();
    let enemy = add_ship(&mut w, Side::Allies, DVec3::new(0.0, 0.0, -4000.0));
    let friend = add_ship(&mut w, Side::Axis, DVec3::new(0.0, 0.0, 4000.0));
    let events = run(&mut w.state, &[], 60.0);
    let gained = events
        .iter()
        .filter(|e| matches!(e.kind, SimEventKind::ContactGained { observer, .. } if observer == w.boat))
        .count();
    assert_eq!(gained, 2, "both ships seen");
    let r = reasons(&events);
    assert_eq!(r.len(), 2, "a cut for each, the friendly one too");
    assert!(r.contains(&(AttentionReason::EnemyContact { target: enemy }, 8)));
    assert!(r.contains(&(AttentionReason::EnemyContact { target: friend }, 8)));
    assert_eq!(attention::limit(&events), Some(8));
    assert_eq!(attention::limit(&[]), None);
}

#[test]
fn own_torpedo_hit_slows_to_real_time() {
    let mut w = world();
    let ship = add_ship(&mut w, Side::Allies, DVec3::new(0.0, 0.0, -1000.0));
    let fire = order(
        w.boat,
        Command::Fire {
            tube: 0,
            course: 0.0,
            depth: 4.0,
            speed_setting: 1,
        },
    );
    let events = run(&mut w.state, &[fire], 90.0);
    let r = reasons(&events);
    assert!(
        r.iter().any(|(reason, max)| *max == 1
            && matches!(reason, AttentionReason::TorpedoImpact { target, detonated: true, .. } if *target == ship)),
        "{r:?}"
    );
    assert!(r.iter().any(|(reason, _)| matches!(reason, AttentionReason::Explosion { distance } if (*distance - 990.0).abs() < 20.0)));
    // Firing our own torpedo is no alarm.
    assert!(
        !r.iter()
            .any(|(reason, _)| matches!(reason, AttentionReason::TorpedoLaunched { .. }))
    );
    assert_eq!(attention::limit(&events), Some(1));
}

#[test]
fn enemy_torpedo_launch_nearby_slows_to_real_time() {
    for (distance, expected) in [(3000.0, true), (8000.0, false)] {
        let mut w = world();
        let class = w.boat_class;
        let enemy = w.state.spawn(
            "enemy boat",
            UnitKind::Submarine,
            Side::Allies,
            class,
            false,
            Body {
                position: DVec3::new(distance, 0.0, 0.0),
                ..Body::default()
            },
        );
        // Its tube open: the shot leaves at once.
        w.state.weapons.open_doors_at_once(enemy);
        let fire = order(
            enemy,
            Command::Fire {
                tube: 0,
                course: std::f64::consts::PI,
                depth: 4.0,
                speed_setting: 0,
            },
        );
        let mut events = Vec::new();
        step(&mut w.state, &[fire], &mut events);
        let launched = reasons(&events).into_iter().any(|(r, max)| {
            max == 1
                && matches!(r, AttentionReason::TorpedoLaunched { shooter, .. } if shooter == enemy)
        });
        assert_eq!(launched, expected, "at {distance} m");
    }
}

#[test]
fn reaching_an_ordered_depth_is_reported_once() {
    let mut w = world();
    let boat = w.boat;
    let events = run(
        &mut w.state,
        &[
            order(boat, Command::Telegraph(opensh_sim::EngineOrder::Standard)),
            order(boat, Command::Depth(30.0)),
        ],
        300.0,
    );
    assert_eq!(
        reasons(&events),
        vec![(AttentionReason::DepthReached { depth: 30.0 }, 8)]
    );
    // Ordering the depth the boat is at reports nothing.
    let events = run(&mut w.state, &[order(boat, Command::Depth(30.0))], 30.0);
    assert!(reasons(&events).is_empty());
    // Surfacing is reported as depth 0.
    let events = run(&mut w.state, &[order(boat, Command::Depth(0.0))], 300.0);
    assert_eq!(
        reasons(&events),
        vec![(AttentionReason::DepthReached { depth: 0.0 }, 8)]
    );
}

#[test]
fn ai_boats_raise_no_attention() {
    let mut w = world();
    let class = w.boat_class;
    let ai = w.state.spawn(
        "other boat",
        UnitKind::Submarine,
        Side::Axis,
        class,
        false,
        Body {
            position: DVec3::new(0.0, 0.0, 50_000.0),
            ..Body::default()
        },
    );
    let events = run(&mut w.state, &[order(ai, Command::Depth(30.0))], 300.0);
    assert!(reasons(&events).is_empty());
}

#[test]
fn player_view_carries_class_figures() {
    let mut w = world();
    let boat = w.boat;
    run(
        &mut w.state,
        &[
            order(boat, Command::Depth(40.0)),
            order(boat, Command::Speed(5.0 * KNOT)),
        ],
        400.0,
    );
    let snap = Snapshot::capture(&w.state);
    let p = snap.player.expect("player");
    let body = w.state.bodies[boat.index()];
    assert!((p.keel_depth - p.depths.keel_depth(body.depth())).abs() < 1e-12);
    assert!((p.keel_depth - 40.0).abs() < 0.5, "{}", p.keel_depth);
    assert!(!p.surfaced);
    assert_eq!(p.depths, SubmarineParams::default().depths);
    assert_eq!(p.max_speed_surfaced, 17.0 * KNOT);
    assert_eq!(p.max_speed_submerged, 7.6 * KNOT);
    assert_eq!(p.ordered_speed, Some(5.0 * KNOT));
    assert!(p.battery < 1.0 && p.battery > 0.9, "{}", p.battery);
    assert!(!p.crash_diving);
    assert_eq!(p.telegraph, opensh_sim::EngineOrder::OneThird);
}

#[test]
fn mission_messages_and_status_changes_slow_down() {
    use opensh_sim::mission::script::MissionStatus;
    let w = world();
    let tick = w.state.tick;
    let ev = |kind| SimEvent { tick, kind };
    let mut events = vec![
        ev(SimEventKind::MissionMessage {
            text: "Head home".into(),
            critical: false,
        }),
        ev(SimEventKind::MissionMessage {
            text: "Now".into(),
            critical: true,
        }),
        ev(SimEventKind::MissionStatusChanged {
            status: MissionStatus::Accomplished,
        }),
        // The boat's loss is the sinking's attention, not the status's.
        ev(SimEventKind::MissionStatusChanged {
            status: MissionStatus::BoatLost,
        }),
    ];
    attention::update(&w.state, 0, &mut events);
    assert_eq!(
        reasons(&events),
        vec![
            // Every mission message drops to 1x (twoteam/behaviour_spec_two_team.md 1.6 (A)).
            (AttentionReason::MissionMessage { critical: false }, 1),
            (AttentionReason::MissionMessage { critical: true }, 1),
            (
                AttentionReason::MissionStatus {
                    status: MissionStatus::Accomplished
                },
                8
            ),
        ]
    );
    assert_eq!(attention::limit(&events), Some(1));
}

/// The packs' fog rule on `w`: type depths (the VII's 13 m), the cut x16 following the
/// watch's fog warning.
fn pack_fog(w: &mut World) {
    w.state.tuning.pack_type_depth = Some([12.0, 13.0, 13.6, 16.0]);
    w.state.tuning.attention.fog_change = Some(16);
    w.state.tuning.attention.fog_change_near_surface = true;
}

/// The fog warnings and attention caps a weather level change `from` → `to` raises with the
/// boat's keel at `keel` m.
fn fog_at(
    w: &mut World,
    keel: f64,
    from: i64,
    to: i64,
) -> (Vec<bool>, Vec<(AttentionReason, u32)>) {
    let ClassParams::Submarine(p) = &w.state.class_of(w.boat).params else {
        unreachable!("the boat is a submarine");
    };
    w.state.bodies[w.boat.index()].position.y = -p.depths.reference_depth(keel);
    let mut events = vec![SimEvent {
        tick: w.state.tick,
        kind: SimEventKind::WeatherLevelChanged { from, to },
    }];
    attention::update(&w.state, 0, &mut events);
    let warnings = events
        .iter()
        .filter_map(|e| match e.kind {
            SimEventKind::FogWarning { unit, setting_in } if unit == w.boat => Some(setting_in),
            _ => None,
        })
        .collect();
    (warnings, reasons(&events))
}

#[test]
fn the_fog_warning_only_for_the_heaviest_fog_and_near_the_surface() {
    let mut w = world();
    pack_fog(&mut w);
    let cut = |fog| vec![(AttentionReason::FogChanged { fog }, 16)];
    // Into and out of level 3 at 14 m (a VII's 13 m + 2 m is 15 m).
    assert_eq!(fog_at(&mut w, 14.0, 2, 3), (vec![true], cut(true)));
    assert_eq!(fog_at(&mut w, 14.0, 3, 1), (vec![false], cut(false)));
    // Not at 15 m or deeper, not between the lighter levels.
    assert_eq!(fog_at(&mut w, 15.0, 2, 3), (vec![], vec![]));
    assert_eq!(fog_at(&mut w, 16.0, 3, 0), (vec![], vec![]));
    assert_eq!(fog_at(&mut w, 5.0, 0, 2), (vec![], vec![]));
    assert_eq!(fog_at(&mut w, 5.0, 3, 3), (vec![], vec![]));
    // A plain fog change raises nothing under the gate.
    let mut events = vec![SimEvent {
        tick: w.state.tick,
        kind: SimEventKind::FogChanged { fog: true },
    }];
    attention::update(&w.state, 0, &mut events);
    assert!(reasons(&events).is_empty());
    // Stock: no type depths, no warning and no cut.
    let mut s = world();
    assert_eq!(fog_at(&mut s, 5.0, 2, 3), (vec![], vec![]));
}

#[test]
fn a_forced_change_into_the_heaviest_fog_warns_the_surfaced_boat() {
    use opensh_sim::mission::Weather as Levels;
    use opensh_sim::weather::{DynamicWeather, WeatherRules};
    let levels = |fog| Levels {
        fog,
        clouds: 2,
        precip: 0,
        wind_heading_deg: 90.0,
        wind_speed: 3.0,
    };
    let mut w = world();
    pack_fog(&mut w);
    let mut weather = DynamicWeather::new(levels(1), WeatherRules::default());
    weather.force(opensh_sim::Tick(20), levels(3));
    weather.force(opensh_sim::Tick(40), levels(2));
    w.state.set_weather(Some(weather));
    let events = run(&mut w.state, &[], 3.0);
    let warnings: Vec<bool> = events
        .iter()
        .filter_map(|e| match e.kind {
            SimEventKind::FogWarning { setting_in, .. } => Some(setting_in),
            _ => None,
        })
        .collect();
    assert_eq!(warnings, vec![true, false]);
    assert_eq!(
        reasons(&events)
            .into_iter()
            .filter(|(r, _)| matches!(r, AttentionReason::FogChanged { .. }))
            .count(),
        2
    );
}
