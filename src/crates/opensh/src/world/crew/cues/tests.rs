use super::*;

fn event(kind: SimEventKind) -> SimEvent {
    SimEvent {
        tick: Default::default(),
        kind,
    }
}

#[test]
fn in_port_the_watch_stands_idle() {
    let mut t = CueTracker::new();
    t.set_harbour(Some(Harbour::Neutral));
    assert_eq!(t.state(true, false), BoatState::InHarborNeutral);
    t.set_harbour(Some(Harbour::Base));
    assert_eq!(t.state(true, false), BoatState::InHarbor);
    // An alarm in port still counts.
    t.on_events(
        &[event(SimEventKind::Pinged {
            target: UnitId(0),
            by: UnitId(1),
        })],
        Some((UnitId(0), DVec3::ZERO)),
    );
    assert_eq!(t.state(true, false), BoatState::Prey);
    t.set_harbour(None);
    t.advance(PREY_SECONDS + 1.0);
    assert_eq!(t.state(true, false), BoatState::Stalker);
}

#[test]
fn a_docked_career_port_switches_the_watch_to_its_harbour() {
    use crate::campaign::career::{BoardReader, PatrolBoard};
    let board = std::sync::Arc::new(std::sync::Mutex::new(PatrolBoard::default()));
    let reader = BoardReader::new(board.clone());
    let mut t = CueTracker::new();
    t.set_harbour(Harbour::of_port(reader.docked()));
    assert_eq!(t.state(true, false), BoatState::Stalker);
    board.lock().unwrap().port = Some("Base".into());
    t.set_harbour(Harbour::of_port(reader.docked()));
    assert_eq!(t.state(true, false), BoatState::InHarbor);
    board.lock().unwrap().port_foreign = true;
    t.set_harbour(Harbour::of_port(reader.docked()));
    assert_eq!(t.state(true, false), BoatState::InHarborNeutral);
}

#[test]
fn reaction_clocks_round_trip() {
    let mut t = CueTracker::new();
    t.advance(40.0);
    t.last_alarm = Some(12.0);
    t.last_charge = Some(30.5);
    t.last_shock = Some(31.0);
    t.running.insert(UnitId(7));
    t.running.insert(UnitId(3));
    t.last_jolt = Some(38.0);
    t.watched = Some((UnitId(9), true));
    let saved = opensh_save::to_value(&t);
    let mut back = CueTracker::new();
    opensh_save::load_into(&mut back, &saved).unwrap();
    assert_eq!(back.time, t.time);
    assert_eq!(back.last_alarm, t.last_alarm);
    assert_eq!(back.last_charge, t.last_charge);
    assert_eq!(back.last_damage, None);
    assert_eq!(back.last_shock, t.last_shock);
    assert_eq!(back.running, t.running);
    assert_eq!(back.last_jolt, t.last_jolt);
    assert_eq!(back.watched, t.watched);
    // The crew is still alarmed after the load.
    assert_eq!(back.state(false, false), t.state(false, false));
}

#[test]
fn orders_map_to_graph_names() {
    let o = order_of(&Command::Rudder(35.0));
    assert_eq!(o[0].name, "Set_rudder");
    assert_eq!(o[0].value, Some(-35.0));
    assert_eq!(o[1].name, "Rudder_hard_to_starboard");
    assert_eq!(order_of(&Command::CrashDive)[0].group, "AnyManeuver");
    assert_eq!(
        order_of(&Command::Telegraph(EngineOrder::Stop))[0].name,
        "All_stop"
    );
    assert_eq!(order_of(&Command::Depth(0.0))[0].name, "Surface");
}

#[test]
fn own_torpedoes_cheer_or_disappoint() {
    let me = UnitId(0);
    let fish = UnitId(7);
    let mut t = CueTracker::new();
    let at = Some((me, DVec3::ZERO));
    let fired = |torpedo| {
        event(SimEventKind::TorpedoFired {
            shooter: me,
            torpedo,
            tube: 0,
            aimed: None,
        })
    };
    t.on_events(&[fired(fish)], at);
    assert_eq!(t.outcome, None);
    t.on_events(
        &[event(SimEventKind::TorpedoHit {
            torpedo: fish,
            target: UnitId(3),
            position: DVec3::new(900.0, 0.0, 0.0),
        })],
        at,
    );
    assert_eq!(t.outcome.take(), Some(AttackOutcome::Success));
    // A torpedo of someone else's running out is nothing to us.
    t.on_events(
        &[event(SimEventKind::TorpedoRanOut { torpedo: UnitId(9) })],
        at,
    );
    assert_eq!(t.outcome, None);
    t.on_events(&[fired(UnitId(8))], at);
    t.on_events(
        &[event(SimEventKind::TorpedoRanOut { torpedo: UnitId(8) })],
        at,
    );
    assert_eq!(t.outcome.take(), Some(AttackOutcome::Failed));
}

#[test]
fn moods_average_the_living() {
    use opensh_sim::crew::{
        Compartment, CompartmentView, CrewMemberView, CrewType, CrewView, EfficiencyLevel, Health,
    };
    let man = |fatigue, morale, health| CrewMemberView {
        name: String::new(),
        crew_type: CrewType::Sailor,
        grade: 0,
        qualifications: Vec::new(),
        morale,
        fatigue,
        health,
        compartment: Some(Compartment::CommandRoom),
        needs_rest: false,
        file: Default::default(),
    };
    let crew = CrewView {
        compartments: vec![
            CompartmentView {
                compartment: Compartment::CommandRoom,
                capacity: 6,
                crew: vec![0, 1, 2],
                level: EfficiencyLevel::Normal,
                efficiency: 1.0,
                bar: 0.5,
                fatigue: 0.0,
            },
            CompartmentView {
                compartment: Compartment::RadioRoom,
                capacity: 2,
                crew: vec![],
                level: EfficiencyLevel::None,
                efficiency: 0.0,
                bar: 0.0,
                fatigue: 0.0,
            },
        ],
        members: vec![
            man(0.2, 0.4, Health::Healthy),
            man(0.6, 0.8, Health::Wounded),
            man(1.0, 0.0, Health::Dead),
        ],
        ashore: 0,
        refusal: None,
        away: Vec::new(),
        labels: Vec::new(),
        voices: [None; 6],
    };
    let m = moods(&crew);
    assert_eq!(men(&crew), [(2, 2), (1, 0)]);
    assert_eq!(m.len(), 1);
    assert_eq!(m[0].compartment, 2);
    assert!((m[0].fatigue - 0.4).abs() < 1e-6);
    assert!((m[0].morale - 0.6).abs() < 1e-6);
}

#[test]
fn charges_shake_then_the_state_decays() {
    let me = UnitId(0);
    let mut t = CueTracker::new();
    let at = DVec3::ZERO;
    t.on_events(
        &[event(SimEventKind::DepthChargeDetonated {
            position: DVec3::new(30.0, 0.0, 0.0),
            strength: 1.0,
            range: 20.0,
        })],
        Some((me, at)),
    );
    assert_eq!(t.state(false, false), BoatState::ReadyForShake);
    assert_eq!(t.state(true, false), BoatState::ReadyForShakeSurface);
    let shock = t.shock.expect("shock");
    assert!((shock - 50.0).abs() < 1e-3, "{shock}");
    t.advance(SHAKE_SECONDS + 1.0);
    assert_eq!(t.state(false, false), BoatState::Prey);
    assert_eq!(t.state(true, false), BoatState::Prey);
    t.advance(PREY_SECONDS);
    assert_eq!(t.state(false, false), BoatState::Stalker);
    // A far charge shakes nobody.
    t.on_events(
        &[event(SimEventKind::DepthChargeDetonated {
            position: DVec3::new(500.0, 0.0, 0.0),
            strength: 1.0,
            range: 20.0,
        })],
        Some((me, at)),
    );
    assert_eq!(t.state(false, false), BoatState::Stalker);
}

#[test]
fn collisions_and_hard_groundings_jolt_at_most_once_per_repeat() {
    let at = |s: f64, kind| SimEvent {
        tick: opensh_sim::Tick::from_seconds(s),
        kind,
    };
    let me = Some((UnitId(0), DVec3::ZERO));
    let bump = || SimEventKind::Collision {
        a: UnitId(0),
        b: UnitId(4),
        speed: 2.0,
    };
    let ground = |damaged| SimEventKind::SeabedContact {
        unit: UnitId(0),
        speed: 1.0,
        damaged,
    };
    let mut t = CueTracker::new();
    t.on_events(&[at(10.0, bump()), at(11.0, bump())], me);
    assert!(std::mem::take(&mut t.collision));
    assert_eq!(t.last_jolt, Some(10.0));
    // Within the repeat time nothing new; a soft touch of the floor never jolts.
    t.on_events(&[at(12.0, ground(true)), at(14.0, ground(false))], me);
    assert!(!t.collision);
    // A damaging grounding after it jolts.
    t.on_events(&[at(13.5, ground(true))], me);
    assert!(t.collision);
    assert_eq!(t.last_jolt, Some(13.5));
}

#[test]
fn the_officers_menu_gives_its_orders() {
    let names = |v: Vec<CrewOrder>| v.into_iter().map(|o| (o.name, o.group)).collect::<Vec<_>>();
    assert!(officer_orders(None, None).is_empty());
    assert!(officer_orders(Some(Officer::Sonar), Some(Officer::Sonar)).is_empty());
    assert_eq!(
        names(officer_orders(None, Some(Officer::Sonar))),
        [("Sonar_operator".to_string(), "AnySonar")]
    );
    assert_eq!(
        names(officer_orders(Some(Officer::Sonar), Some(Officer::Watch))),
        [
            ("Sonar_operator_end".to_string(), "AnySonar"),
            ("Watch_officer".to_string(), "AnyWatch")
        ]
    );
    // Through the tracker: one frame's cues carry the change once.
    let mut t = CueTracker::new();
    t.set_officer(Some(Officer::Sonar));
    t.set_officer(Some(Officer::Sonar));
    assert_eq!(t.orders.len(), 1);
    t.set_officer(None);
    assert_eq!(t.orders[1].name, "Sonar_operator_end");
}
