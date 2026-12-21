use super::*;
use opensh_formats::menu::StringTable;

/// A log over a small string table in our own words (ids as the data's); other lines show
/// their bare id.
fn test_log() -> EventLog {
    const TABLE: &[u8] = b"[STRINGS]\n801=near\n802=mid\n803=far\n580=done\n596=seen\n\
        650=tube %d away\n706=running\n1014=full ahead\n1029=at %s m\n1032=scope depth\n\
        1035=dive dive\n2719=goals\n4191=radio\n4215=all done\n4400=rudder %s left\n\
        4420=battery %d%%\n4421=battery flat\n4429=recharged %d%%\n4426=speed %s\n4427=to %s m\n\
        4428=heading %s\n810=ship %s, %s\n";
    EventLog::new(
        Messages::from_table(StringTable::parse(TABLE)),
        ReportRules::default(),
    )
}
use opensh_sim::sensors::ContactView;
use opensh_sim::snapshot::PlayerView;

fn snap(tick: u64, mut p: PlayerView, depth: f64, contacts: Vec<ContactView>) -> Snapshot {
    p.keel_depth = depth;
    let mut units = vec![UnitView {
        id: UnitId(0),
        kind: UnitKind::Submarine,
        side: opensh_sim::Side::Axis,
        name: "boat".into(),
        class: "c".into(),
        model: "".into(),
        position: glam::DVec3::new(0.0, -depth, 0.0),
        heading: 0.0,
        pitch: 0.0,
        roll: 0.0,
        speed: 0.0,
        alive: true,
        integrity: 1.0,
        ..UnitView::default()
    }];
    units.push(UnitView {
        id: UnitId(1),
        kind: UnitKind::Ship,
        side: opensh_sim::Side::Allies,
        name: "ship".into(),
        ..units[0].clone()
    });
    Snapshot {
        index: Default::default(),
        removed_oil: Vec::new(),
        tick: Tick(tick),
        units,
        player: Some(p),
        contacts,
        depth_charges: Vec::new(),
        weather: None,
        hazards: Default::default(),
        land: Vec::new(),
        clock_shift_s: 0,
        sea_scale: Default::default(),
    }
}

fn player(telegraph: EngineOrder, course: Option<f64>, depth: f64) -> PlayerView {
    PlayerView {
        id: UnitId(0),
        telegraph,
        ordered_course: course,
        ordered_depth: depth,
        rudder: 0.0,
        tubes: Vec::new(),
        battery: 1.0,
        ..PlayerView::default()
    }
}

fn event(tick: u64, kind: SimEventKind) -> SimEvent {
    SimEvent {
        tick: Tick(tick),
        kind,
    }
}

fn texts(log: &EventLog, n: usize) -> Vec<&str> {
    log.recent(n).map(|(_, s)| s.as_str()).collect()
}

#[test]
fn mission_events_become_log_lines() {
    use opensh_sim::mission::script::{MissionStatus, ObjectiveStatus};
    let mut log = test_log();
    let s = snap(1, player(EngineOrder::Stop, None, 0.0), 0.0, vec![]);
    let objective = |status, shown| {
        event(
            1,
            SimEventKind::ObjectiveChanged {
                objective: 0,
                name: "Sink the battleship".into(),
                status,
                shown,
            },
        )
    };
    log.extend(
        &[
            event(
                1,
                SimEventKind::MissionMessage {
                    text: "Head home!".into(),
                    critical: false,
                },
            ),
            objective(ObjectiveStatus::Incomplete, true),
            objective(ObjectiveStatus::Complete, false),
            objective(ObjectiveStatus::Complete, true),
            event(
                1,
                SimEventKind::MissionStatusChanged {
                    status: MissionStatus::Accomplished,
                },
            ),
        ],
        Some(&s),
    );
    assert_eq!(
        texts(&log, 10),
        vec![
            "RA: radio",
            "RA: Head home!",
            "goals: Sink the battleship",
            "Sink the battleship - done",
            "all done",
        ]
    );
}

#[test]
fn mod_added_lines_have_their_situations() {
    let mut log = test_log();
    let s = snap(1, player(EngineOrder::Stop, None, 0.0), 0.0, vec![]);
    // A ship's torpedo gives no warning; an aircraft's homing torpedo is "incoming" in
    // the packs, its own line in stock.
    let fired = event(
        1,
        SimEventKind::TorpedoFired {
            shooter: UnitId(1),
            torpedo: UnitId(2),
            tube: 0,
            aimed: None,
        },
    );
    assert!(log.reports_of(&fired, &s).is_empty());
    let dropped = event(
        1,
        SimEventKind::HomingTorpedoDropped {
            aircraft: UnitId(1),
            target: UnitId(0),
        },
    );
    assert_eq!(
        log.reports_of(&dropped, &s),
        vec![Report::HomingTorpedoDropped]
    );
    log.set_rules(ReportRules {
        incoming_torpedo: true,
        ..ReportRules::default()
    });
    assert_eq!(log.reports_of(&dropped, &s), vec![Report::IncomingTorpedo]);
    // Smoke (the packs' rule): the first sighting of a ship in a group is smoke, then
    // not again within the interval; a lone ship, a hazy day, the night and stock: none.
    let seen = |tick: u64| {
        event(
            tick,
            SimEventKind::ContactGained {
                observer: UnitId(0),
                target: UnitId(1),
            },
        )
    };
    let mut far = snap(
        2,
        player(EngineOrder::Stop, None, 0.0),
        0.0,
        vec![ContactView {
            target: UnitId(1),
            bearing: 0.0,
            range: 9_000.0,
        }],
    );
    if let Some(p) = far.player.as_mut() {
        p.surfaced = true;
    }
    far.units[1].position = glam::DVec3::new(0.0, 0.0, -9_000.0);
    far.units[1].category = opensh_sim::state::ShipCategory::Merchant;
    let rules = ReportRules {
        smoke: Some(SmokeRule {
            group: 2,
            interval: 12.0 * 3600.0,
        }),
        ..ReportRules::default()
    };
    let smoke = |log: &mut EventLog, s: &Snapshot, tick: u64| {
        let mut log = log.clone();
        log.extend(&[seen(tick)], Some(s));
        log.take_spoken()
            .iter()
            .filter(|(_, r)| *r == Report::SmokeOnHorizon)
            .count()
    };
    let mut packs = test_log();
    packs.set_rules(rules);
    assert_eq!(smoke(&mut packs, &far, 2), 0, "a lone ship");
    // A group known by radio counts in the plot, whichever ship is new.
    let mut radio = packs.clone();
    radio.set_radio_groups(vec![1]);
    assert_eq!(smoke(&mut radio, &far, 2), 0, "too small a group");
    radio.set_radio_groups(vec![3]);
    assert_eq!(
        smoke(&mut radio, &far, 2),
        1,
        "a group elsewhere in the plot"
    );
    far.units.push(UnitView {
        id: UnitId(5),
        position: glam::DVec3::new(1_000.0, 0.0, -9_000.0),
        ..far.units[1].clone()
    });
    let mut hazy = packs.clone();
    hazy.set_visibility(3_000.0);
    assert_eq!(smoke(&mut hazy, &far, 2), 0);
    assert_eq!(smoke(&mut test_log(), &far, 2), 0, "stock");
    let mut dark = packs.clone();
    dark.set_night(true);
    assert_eq!(smoke(&mut dark, &far, 2), 0, "by day only");
    assert_eq!(smoke(&mut packs, &far, 2), 1);
    packs.extend(&[seen(2)], Some(&far));
    let later = Snapshot {
        tick: Tick(3 * u64::from(TICKS_PER_SECOND) * 3600),
        ..far.clone()
    };
    packs.take_spoken();
    assert_eq!(smoke(&mut packs, &later, 3), 0, "within the interval");
    assert_eq!(rules_rounding().round_range(1_234.0), 1_200);
}

#[test]
fn a_contact_is_reported_once_by_its_first_sense() {
    use opensh_sim::sensors::acoustic::{ContactClass, RangeClass, SoundContactView, SpeedClass};
    let mut log = test_log();
    let mut s = snap(1, player(EngineOrder::Stop, None, 0.0), 0.0, vec![]);
    let heard = SoundContactView {
        target: UnitId(1),
        bearing: 0.0,
        class: ContactClass::Merchant,
        speed: SpeedClass::Slow,
        closing: true,
        aspect: opensh_sim::sensors::acoustic::Aspect::Closing,
        range: RangeClass::Long,
    };
    let sound = |tick: u64| {
        event(
            tick,
            SimEventKind::SoundContact {
                observer: UnitId(0),
                contact: heard,
            },
        )
    };
    let gained = |tick: u64| {
        event(
            tick,
            SimEventKind::ContactGained {
                observer: UnitId(0),
                target: UnitId(1),
            },
        )
    };
    // Heard and seen in the same moment: the lookouts' report only.
    log.observe(&s);
    s.contacts.push(ContactView {
        target: UnitId(1),
        bearing: 0.0,
        range: 2_000.0,
    });
    log.observe(&s);
    log.extend(&[sound(1), gained(1)], Some(&s));
    let spoken = log.take_spoken();
    assert_eq!(spoken.len(), 1, "{spoken:?}");
    assert!(matches!(spoken[0].1, Report::Spotted { .. }));
    // Held: heard again with new words, or seen by another sense, nothing is said.
    log.observe(&s);
    log.extend(&[sound(2)], Some(&s));
    assert!(log.take_spoken().is_empty());
    // Dropped by every sense, then heard: a new contact.
    s.contacts.clear();
    log.observe(&s);
    if let Some(p) = s.player.as_mut() {
        p.sound_contacts.push(heard);
    }
    log.observe(&s);
    log.extend(&[sound(900)], Some(&s));
    assert_eq!(log.take_spoken().len(), 1);
}

fn rules_rounding() -> ReportRules {
    ReportRules {
        range_steps: vec![(1_000.0, 50.0), (2_000.0, 100.0)],
        range_step_beyond: 2_000.0,
        ..ReportRules::default()
    }
}

#[test]
fn keeps_the_newest_lines() {
    let mut log = test_log();
    for i in 0..(CAPACITY + 5) {
        log.push(Tick(i as u64), format!("{i}"));
    }
    assert_eq!(log.len(), CAPACITY);
    assert_eq!(texts(&log, 2), ["67", "68"]);
}

#[test]
fn echoes_orders_and_reports_depth() {
    let mut log = test_log();
    log.observe(&snap(0, player(EngineOrder::Stop, None, 0.0), 0.0, vec![]));
    assert!(log.is_empty());
    let p = player(EngineOrder::Full, Some(90f64.to_radians()), 11.0);
    // The snapshot shows the orders at once: no echo before the crew answers.
    log.observe(&snap(1, p.clone(), 0.0, vec![]));
    assert!(log.is_empty());
    let s = snap(55, p.clone(), 0.0, vec![]);
    let ack = |command| {
        event(
            55,
            SimEventKind::OrderAcknowledged {
                unit: UnitId(0),
                command,
            },
        )
    };
    log.extend(
        &[
            ack(Command::Telegraph(EngineOrder::Full)),
            ack(Command::Course(90f64.to_radians())),
            ack(Command::Depth(11.0)),
        ],
        Some(&s),
    );
    log.observe(&s);
    assert_eq!(
        texts(&log, 9),
        ["CE: full ahead", "CE: heading 090", "CE: scope depth"]
    );
    // Arrived.
    log.observe(&snap(2000, p.clone(), 10.2, vec![]));
    assert_eq!(log.recent(1).next().unwrap().1, "CE: at 10 m");
    log.observe(&snap(2001, p, 10.4, vec![]));
    assert_eq!(log.len(), 4);
    let spoken: Vec<_> = log.take_spoken().into_iter().map(|(_, r)| r).collect();
    assert_eq!(
        spoken,
        [
            Report::Telegraph(EngineOrder::Full),
            Report::NewCourse(90),
            Report::PeriscopeDepth,
            Report::CurrentDepth(10)
        ]
    );
    assert!(log.take_spoken().is_empty());
}

#[test]
fn acknowledged_orders_replace_snapshot_echoes() {
    let mut log = test_log();
    log.observe(&snap(0, player(EngineOrder::Stop, None, 0.0), 0.0, vec![]));
    let mut p = player(EngineOrder::Stop, None, 0.0);
    p.depths = opensh_sim::physics::Depths::default();
    let s = snap(1, p, 0.0, vec![]);
    let ack = |command| {
        event(
            1,
            SimEventKind::OrderAcknowledged {
                unit: UnitId(0),
                command,
            },
        )
    };
    log.extend(
        &[
            ack(Command::Rudder(-15f64.to_radians())),
            ack(Command::Speed(4.0)),
            ack(Command::Depth(30.0)),
            ack(Command::CrashDive),
        ],
        Some(&s),
    );
    assert_eq!(
        texts(&log, 9),
        [
            "CE: rudder 15 left",
            "CE: speed 8",
            "CE: to 30 m",
            "CE: dive dive"
        ]
    );
    // The snapshot shows the new orders now: no second echo.
    let p = player(EngineOrder::Flank, Some(1.0), 120.0);
    log.observe(&snap(2, p, 0.0, vec![]));
    assert_eq!(log.len(), 4);
    assert_eq!(log.take_spoken().len(), 4);
}

#[test]
fn an_ignored_crash_dive_has_no_echo() {
    // Crash depth 80 m: from 30 m the crew echoes the order; from 90 m the boat does not
    // take it and nobody says a word.
    let ack = event(
        1,
        SimEventKind::OrderAcknowledged {
            unit: UnitId(0),
            command: Command::CrashDive,
        },
    );
    for (depth, echoed) in [(30.0, true), (90.0, false)] {
        let mut log = test_log();
        let mut p = player(EngineOrder::Stop, None, depth);
        p.depths = opensh_sim::physics::Depths {
            crash: 80.0,
            ..Default::default()
        };
        log.observe(&snap(0, p.clone(), depth, vec![]));
        log.extend(std::slice::from_ref(&ack), Some(&snap(1, p, depth, vec![])));
        let said = texts(&log, 9);
        assert_eq!(said == ["CE: dive dive"], echoed, "{depth} m: {said:?}");
        assert_eq!(said.is_empty(), !echoed, "{depth} m: {said:?}");
    }
}

#[test]
fn periscope_depth_echo_only_for_the_exact_order() {
    let mut log = test_log();
    let mut p = player(EngineOrder::Stop, None, 0.0);
    p.depths.periscope = 12.0;
    log.observe(&snap(0, p.clone(), 0.0, vec![]));
    let s = snap(1, p, 0.0, vec![]);
    let ack = |command| {
        event(
            1,
            SimEventKind::OrderAcknowledged {
                unit: UnitId(0),
                command,
            },
        )
    };
    // The key orders the data's depth; dial clicks beside it are depths in metres (12.4 m
    // reads as a depth in metres, not the periscope-depth echo).
    log.extend(
        &[
            ack(Command::Depth(12.0)),
            ack(Command::Depth(11.0)),
            ack(Command::Depth(12.4)),
        ],
        Some(&s),
    );
    assert_eq!(
        texts(&log, 9),
        ["CE: scope depth", "CE: to 11 m", "CE: to 12 m"]
    );
}

#[test]
fn sighting_uses_bearing_and_range_class() {
    let mut log = test_log();
    let c = ContactView {
        target: UnitId(1),
        bearing: 5.0f64.to_radians(),
        range: 2500.0,
    };
    let s = snap(0, player(EngineOrder::Stop, None, 0.0), 0.0, vec![c]);
    let gained = |observer, target| event(0, SimEventKind::ContactGained { observer, target });
    log.extend(&[gained(UnitId(0), UnitId(1))], Some(&s));
    assert_eq!(log.recent(1).next().unwrap().1, "WO: ship 005, mid");
    assert_eq!(
        log.take_spoken()[0].1,
        Report::Spotted {
            kind: Sighting::Ship,
            bearing: 5,
            range: opensh_sim::sensors::acoustic::RangeClass::Medium
        }
    );
    // The enemy sees us.
    log.extend(&[gained(UnitId(1), UnitId(0))], Some(&s));
    assert_eq!(log.recent(1).next().unwrap().1, "WE: seen");
}

/// Every bearing the crew reports is off the bow, as the optics and the hydrophone turn.
#[test]
fn contacts_are_reported_off_the_bow() {
    let at = |deg: f64| deg.to_radians();
    let c = ContactView {
        target: UnitId(1),
        bearing: at(100.0),
        range: 2500.0,
    };
    let mut s = snap(0, player(EngineOrder::Stop, None, 0.0), 0.0, vec![c]);
    s.units[0].heading = at(130.0);
    let observer = UnitId(0);
    let mut log = test_log();
    let target = UnitId(1);
    let seen = event(0, SimEventKind::ContactGained { observer, target });
    log.extend(&[seen], Some(&s));
    let heard = opensh_sim::sensors::acoustic::SoundContactView {
        target,
        bearing: at(130.0),
        class: opensh_sim::sensors::acoustic::ContactClass::Merchant,
        speed: opensh_sim::sensors::acoustic::SpeedClass::Slow,
        closing: true,
        aspect: opensh_sim::sensors::acoustic::Aspect::Closing,
        range: opensh_sim::sensors::acoustic::RangeClass::Medium,
    };
    let heard = event(
        1,
        SimEventKind::SoundContact {
            observer,
            contact: heard,
        },
    );
    let mut own = test_log();
    own.extend(&[heard], Some(&s));
    let bearing = |log: &mut EventLog| match log.take_spoken()[0].1 {
        Report::Spotted { bearing, .. } => bearing,
        Report::SoundContact(c) => crate::speech::whole_degrees(c.bearing),
        ref r => panic!("{r:?}"),
    };
    assert_eq!(bearing(&mut log), 330);
    assert_eq!(bearing(&mut own), 0, "dead ahead");
}

#[test]
fn torpedo_fired_then_running_and_battery_steps() {
    let mut log = test_log();
    let s = snap(0, player(EngineOrder::Stop, None, 0.0), 0.0, vec![]);
    let fired = event(
        0,
        SimEventKind::TorpedoFired {
            shooter: UnitId(0),
            torpedo: UnitId(5),
            tube: 1,
            aimed: None,
        },
    );
    log.extend(&[fired], Some(&s));
    assert_eq!(texts(&log, 2), ["WE: tube 2 away", "WE: running"]);
    let mut log = test_log();
    // The first look only starts the log, the second tells where the battery stands.
    for (i, charge) in [0.6, 0.6, 0.5, 0.25, 0.4, 0.1, 0.05, 0.0, 0.5, 0.99]
        .iter()
        .enumerate()
    {
        let mut p = player(EngineOrder::Stop, None, 0.0);
        p.battery = *charge;
        log.observe(&snap(i as u64 * 1000, p, 0.0, vec![]));
    }
    assert_eq!(
        texts(&log, 9),
        [
            "CE: battery 50%",
            "CE: battery 25%",
            "CE: battery 10%",
            "CE: battery flat",
            "CE: recharged 50%",
            "CE: recharged 100%"
        ]
    );
    assert!(
        log.take_spoken().is_empty(),
        "no voice lines for the battery"
    );
}

/// The shown value is the oxygen rounded half to even (`%02.0f`): the first 10-minute
/// step of a dive (20.94 %) still shows 21; normal only at 21 %. The limit (at or below
/// 17.5 %) is not said here: the bottles' opening says it.
#[test]
fn packs_oxygen_reports_each_percent_and_normal() {
    let mut log = test_log();
    let mut said = Vec::new();
    for o in [
        21.0, 20.94, 20.6, 20.5, 19.99, 19.2, 18.0, 17.3, 17.0, 17.0, 16.4, 18.5, 20.9, 21.0, 21.0,
    ] {
        log.observe_oxygen(o, &mut said);
    }
    assert_eq!(
        said,
        vec![
            Report::OxygenPercent(20),
            Report::OxygenPercent(19),
            Report::OxygenPercent(18),
            Report::OxygenPercent(16),
            Report::OxygenNormal,
        ]
    );
}

/// Diving to 60 m the depth is called as the keel passes 10, 20 … m, and at the depth;
/// maintain depth (an order for the depth she is at) is answered with the depth.
#[test]
fn depth_called_every_ten_metres_and_on_maintain_depth() {
    let mut log = test_log();
    let p = |d: f64| player(EngineOrder::Standard, None, d);
    log.observe(&snap(0, p(12.0), 12.0, vec![]));
    log.observe(&snap(1, p(60.0), 12.0, vec![]));
    let mut tick = 2;
    let mut keel = 12.0;
    while keel < 60.0 {
        keel = (keel + 0.9_f64).min(60.0);
        log.observe(&snap(tick, p(60.0), keel, vec![]));
        tick += 1;
    }
    log.observe(&snap(tick, p(60.0), 60.0, vec![]));
    let calls: Vec<_> = log
        .take_spoken()
        .into_iter()
        .filter_map(|(_, r)| match r {
            Report::CurrentDepth(d) => Some(d),
            _ => None,
        })
        .collect();
    // The last call is the arrival, within the depth tolerance of 60 m.
    assert_eq!(calls[..4], [20, 30, 40, 50]);
    assert_eq!(calls.len(), 5);
    assert!((58..=60).contains(&calls[4]), "{calls:?}");
    // Maintain depth pressed at 42 m on the way down to 60 m.
    let mut log = test_log();
    log.observe(&snap(0, p(60.0), 41.6, vec![]));
    log.observe(&snap(1, p(60.0), 42.0, vec![]));
    log.observe(&snap(2, p(42.0), 42.2, vec![]));
    assert_eq!(
        log.take_spoken()
            .into_iter()
            .map(|(_, r)| r)
            .collect::<Vec<_>>(),
        [Report::CurrentDepth(42)]
    );
}

#[test]
fn the_sound_man_pauses_while_the_player_listens() {
    use opensh_sim::sensors::acoustic::{ContactClass, RangeClass, SoundContactView, SpeedClass};
    let s = snap(0, player(EngineOrder::Stop, None, 20.0), 20.0, Vec::new());
    let contact = SimEventKind::SoundContact {
        observer: UnitId(0),
        contact: SoundContactView {
            target: UnitId(1),
            bearing: 0.5,
            class: ContactClass::Warship,
            speed: SpeedClass::Fast,
            closing: true,
            aspect: opensh_sim::sensors::acoustic::Aspect::Closing,
            range: RangeClass::Medium,
        },
    };
    let mut log = test_log();
    log.set_player_listening(true);
    log.extend(&[event(10, contact.clone())], Some(&s));
    assert!(log.is_empty(), "{:?}", texts(&log, 4));
    // The alarms go on.
    log.extend(
        &[event(
            20,
            SimEventKind::Pinged {
                by: UnitId(1),
                target: UnitId(0),
            },
        )],
        Some(&s),
    );
    assert_eq!(log.len(), 1);
    log.set_player_listening(false);
    log.extend(&[event(30, contact)], Some(&s));
    assert_eq!(log.len(), 2);
}

/// A crew of `hurt` wounded men and `well` healthy ones, every other view field empty.
fn crew(well: usize, hurt: usize) -> opensh_sim::crew::CrewView {
    use opensh_sim::crew::{Compartment, CrewMemberView, CrewType, CrewView, Health};
    let man = |health| CrewMemberView {
        name: String::new(),
        crew_type: CrewType::Sailor,
        grade: 0,
        qualifications: Vec::new(),
        morale: 1.0,
        fatigue: 0.0,
        health,
        compartment: Some(Compartment::BowQuarters),
        needs_rest: false,
        file: Default::default(),
    };
    CrewView {
        compartments: Vec::new(),
        members: (0..well)
            .map(|_| man(Health::Healthy))
            .chain((0..hurt).map(|_| man(Health::Wounded)))
            .collect(),
        ashore: 0,
        refusal: None,
        away: Vec::new(),
        labels: Vec::new(),
        voices: [None; 6],
    }
}

#[test]
fn a_new_casualty_calls_the_medic_and_men_down() {
    let mut log = test_log();
    let at = |tick: u64, well: usize, hurt: usize| {
        let mut p = player(EngineOrder::Stop, None, 0.0);
        p.crew = Some(crew(well, hurt));
        snap(tick, p, 0.0, vec![])
    };
    // A mission loaded with a man hurt: nothing said.
    log.observe(&at(0, 4, 1));
    assert!(log.take_spoken().is_empty());
    log.observe(&at(20, 3, 2));
    let spoken: Vec<_> = log.take_spoken().into_iter().map(|(_, r)| r).collect();
    assert_eq!(spoken, [Report::Medic, Report::MenDown]);
    assert_eq!(texts(&log, 2), ["WE: #590", "WE: #591"]);
    // The man dies: no new casualty. Another one within the minute: the same calls wait.
    log.observe(&at(40, 3, 2));
    log.observe(&at(60, 2, 3));
    assert!(log.take_spoken().is_empty());
    // A minute on, the next casualty is called again.
    log.observe(&at(20 * 70, 1, 4));
    assert_eq!(log.take_spoken().len(), 2);
}

#[test]
fn the_overload_warning_follows_the_flank_echo() {
    let mut log = test_log();
    log.observe(&snap(0, player(EngineOrder::Stop, None, 0.0), 0.0, vec![]));
    let s = snap(1, player(EngineOrder::Flank, None, 0.0), 0.0, vec![]);
    let events = [
        event(
            1,
            SimEventKind::OrderAcknowledged {
                unit: UnitId(0),
                command: Command::Telegraph(EngineOrder::Flank),
            },
        ),
        event(1, SimEventKind::DieselOverloadWarning { unit: UnitId(0) }),
        // Another boat's warning is not ours to hear.
        event(1, SimEventKind::DieselOverloadWarning { unit: UnitId(1) }),
    ];
    log.extend(&events, Some(&s));
    let lines = texts(&log, 9);
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(lines[1].starts_with("CE: "), "{lines:?}");
}

/// The packs' deck lines: a transfer that ends with a torpedo brought down is "reloaded";
/// one dropped by a dive (the torpedo still in its container) says nothing.
#[test]
fn a_deck_transfer_dropped_by_a_dive_is_not_reported_reloaded() {
    use opensh_sim::weapons::TransferView;
    const TABLE: &[u8] = b"[STRINGS]\n4819=reloading\n4820=reloaded\n";
    let mut log = EventLog::new(
        Messages::from_table(StringTable::parse(TABLE)),
        ReportRules::default(),
    );
    let order = TransferView {
        stern: true,
        outward: false,
        seconds_left: 100.0,
        total: 300.0,
        place: Some(0),
        type_index: Some(0),
        started: true,
    };
    let frame = |tick, transfer: Option<TransferView>, on_deck: bool| {
        let mut p = player(EngineOrder::Stop, None, 0.0);
        p.stores.aft_external = vec![on_deck.then_some(0)];
        p.stores.transfer = transfer;
        snap(tick, p, 0.0, vec![])
    };
    log.observe(&frame(0, None, true));
    log.observe(&frame(1, Some(order), true));
    log.observe(&frame(2, None, true));
    assert_eq!(texts(&log, 5), ["WO: reloading"]);
    log.observe(&frame(3, Some(order), true));
    log.observe(&frame(4, None, false));
    // (The second start repeats the first line within its repeat time: not said again.)
    assert_eq!(texts(&log, 5), ["WO: reloading", "WO: reloaded"]);
}

/// A log over the packs' lines (our own words, the data's ids).
fn pack_log() -> EventLog {
    const TABLE: &[u8] = b"[STRINGS]\n4814=fog lifts\n4818=fog in\n4826=reload on\n\
        4827=reload held\n4995=torpedo hit us\n4817=limit\n4321=escorts dry\n\
        4822=alarm wait %2.0f min\n";
    EventLog::new(
        Messages::from_table(StringTable::parse(TABLE)),
        ReportRules::default(),
    )
}

/// A log over a set without the packs' lines (stock); missing lines are not shown.
fn stock_log() -> EventLog {
    EventLog::new(
        Messages::from_table(StringTable::parse(b"[STRINGS]\n801=near\n")),
        ReportRules::default(),
    )
}

/// The packs' event lines: the watch's fog warning (4818 / 4814), an aircraft torpedo
/// hitting the boat (4995), the escorts out of charges (the data's id; 0 says nothing) and
/// the bottles opening (the limit line), each once per event, only in a set with the line.
#[test]
fn the_packs_event_lines_come_only_where_the_set_has_them() {
    let s = snap(1, player(EngineOrder::Stop, None, 0.0), 0.0, vec![]);
    let fog = |setting_in| {
        event(
            1,
            SimEventKind::FogWarning {
                unit: UnitId(0),
                setting_in,
            },
        )
    };
    let hit = event(
        1,
        SimEventKind::HomingTorpedoHit {
            target: UnitId(0),
            position: glam::DVec3::ZERO,
        },
    );
    let dry = |message| event(1, SimEventKind::EscortsOutOfCharges { message });
    let bottles = event(1, SimEventKind::BottlesOpened { unit: UnitId(0) });
    let mut log = pack_log();
    log.extend(
        &[fog(true), hit.clone(), dry(4321), dry(0), bottles],
        Some(&s),
    );
    assert_eq!(
        texts(&log, 10),
        [
            "WO: fog in",
            "CE: torpedo hit us",
            "escorts dry",
            "CE: limit"
        ]
    );
    // Another boat's fog warning or bottles are not ours.
    let other = event(
        1,
        SimEventKind::FogWarning {
            unit: UnitId(1),
            setting_in: false,
        },
    );
    assert!(log.reports_of(&other, &s).is_empty());
    assert_eq!(
        log.reports_of(&fog(false), &s),
        vec![Report::Pack(crate::speech::PackLine::Fog {
            setting_in: false
        })]
    );
    // None of them has a voice form (no set ships one).
    assert!(log.take_spoken().is_empty());
    let mut stock = stock_log();
    stock.extend(&[fog(true), fog(false), hit, dry(4321)], Some(&s));
    assert!(stock.is_empty(), "{:?}", texts(&stock, 10));
}

/// The sea holding the tube work (4827) and the work going on again (4826): once per
/// change; the first look says nothing; the hold ending with no work left says nothing;
/// a set without the lines says nothing.
#[test]
fn the_storm_reload_lines_follow_the_hold_once_per_change() {
    use opensh_sim::weapons::TubeWork;
    let frame = |tick, held: bool, working: bool| {
        let mut p = player(EngineOrder::Stop, None, 0.0);
        p.stores.reload_held_by_sea = held;
        p.stores.tube_work = vec![working.then_some(TubeWork {
            type_index: Some(0),
            unloading: false,
            work_left: 60.0,
            work_total: 120.0,
            started: true,
        })];
        snap(tick, p, 0.0, vec![])
    };
    let mut log = pack_log();
    let mut stock = stock_log();
    for (t, held, working) in [
        (0, true, true),
        (1, true, true),
        (300, false, true),
        (301, false, true),
        (600, true, true),
        (900, false, false),
    ] {
        log.observe(&frame(t * u64::from(TICKS_PER_SECOND), held, working));
        stock.observe(&frame(t * u64::from(TICKS_PER_SECOND), held, working));
    }
    assert_eq!(
        texts(&log, 10),
        ["WE: reload on", "WE: reload held"],
        "the first look and a hold ending with nothing to do say nothing"
    );
    assert!(stock.is_empty());
}

/// The alarm line of a crash dive refused for the deck work gives the started minutes plus
/// one: 125 s read 3, 120 s read 3, 59 s read 1; the plain dive's line rounds up.
#[test]
fn the_crash_dive_wait_reads_the_started_minutes_plus_one() {
    use crate::speech::dive_wait_minutes;
    assert_eq!(dive_wait_minutes(125.0, true), 3);
    assert_eq!(dive_wait_minutes(120.0, true), 3);
    assert_eq!(dive_wait_minutes(59.0, true), 1);
    assert_eq!(dive_wait_minutes(120.0, false), 2);
    assert_eq!(dive_wait_minutes(125.0, false), 3);
    let s = snap(1, player(EngineOrder::Stop, None, 0.0), 0.0, vec![]);
    let mut log = pack_log();
    let refused = event(
        1,
        SimEventKind::DiveRefused {
            unit: UnitId(0),
            seconds: 125.0,
            crash: true,
        },
    );
    log.extend(&[refused], Some(&s));
    assert_eq!(texts(&log, 1), ["WO: alarm wait 3 min"]);
}

/// After a substituted report (smoke on the horizon for "Ship spotted", "Incoming torpedo"
/// for the drop's line) the next report is said as itself, voice included: nothing takes
/// its place.
#[test]
fn the_report_after_a_substituted_one_is_said_normally() {
    let mut s = snap(
        2,
        player(EngineOrder::Stop, None, 0.0),
        0.0,
        vec![ContactView {
            target: UnitId(1),
            bearing: 0.0,
            range: 9_000.0,
        }],
    );
    if let Some(p) = s.player.as_mut() {
        p.surfaced = true;
    }
    s.units[1].position = glam::DVec3::new(0.0, 0.0, -9_000.0);
    s.units[1].category = opensh_sim::state::ShipCategory::Merchant;
    let mut log = test_log();
    log.set_rules(ReportRules {
        smoke: Some(SmokeRule {
            group: 1,
            interval: 12.0 * 3600.0,
        }),
        incoming_torpedo: true,
        ..ReportRules::default()
    });
    let seen = event(
        2,
        SimEventKind::ContactGained {
            observer: UnitId(0),
            target: UnitId(1),
        },
    );
    let dropped = event(
        2,
        SimEventKind::HomingTorpedoDropped {
            aircraft: UnitId(1),
            target: UnitId(0),
        },
    );
    let pinged = event(
        2,
        SimEventKind::Pinged {
            by: UnitId(1),
            target: UnitId(0),
        },
    );
    let charges = event(
        2,
        SimEventKind::DepthChargesInWater {
            escort: UnitId(1),
            count: 6,
        },
    );
    log.extend(&[seen, pinged, dropped, charges], Some(&s));
    let spoken: Vec<Report> = log.take_spoken().into_iter().map(|(_, r)| r).collect();
    assert_eq!(
        spoken,
        vec![
            Report::SmokeOnHorizon,
            Report::Pinging,
            Report::IncomingTorpedo,
            Report::DepthCharges,
        ]
    );
    for (r, phrase) in [
        (Report::Pinging, "Enemy_is_pinging_us_sir"),
        (Report::DepthCharges, "Depth_charges_in_the_water_sir"),
    ] {
        assert_eq!(r.utterance().unwrap().first_phrase(), Some(phrase));
    }
}

/// From 1000 m under the keel the navigator says that it is deeper, whatever the depth.
#[test]
fn the_sounder_finds_no_bottom_from_a_thousand_metres() {
    let m = Messages::from_table(StringTable::parse(
        b"[STRINGS]\n4705=%d under her\n4706=over %d\n",
    ));
    let said = |d: u32| Report::DepthUnderKeel(d).text(&m);
    assert!(said(999).ends_with("999 under her"), "{}", said(999));
    assert!(said(1000).ends_with("over 1000"), "{}", said(1000));
    assert!(said(4200).ends_with("over 1000"), "{}", said(4200));
}
