use super::*;

#[test]
fn parses_periscope_orders() {
    let s = parse("periscope; periscope up; periscope down obs; periscope stop").unwrap();
    assert_eq!(s[3].action, Action::PeriscopeStop(Scope::Attack));
    assert_eq!(s[0].action, Action::PeriscopeDepth);
    assert_eq!(
        s[1].action,
        Action::Periscope {
            scope: Scope::Attack,
            step: 1.0
        }
    );
    assert_eq!(
        s[2].action,
        Action::Periscope {
            scope: Scope::Observation,
            step: -1.0
        }
    );
    assert!(parse("periscope sideways").is_err());
    assert!(parse("periscope up mast").is_err());
}

#[test]
fn parses_torpedo_orders() {
    use opensh_sim::weapons::{Store, StorePlace, WeaponsCommand};
    let s = parse("torpedo auto off; t=5:torpedo move fore:5 tube:0").unwrap();
    assert_eq!(
        s[0].action,
        Action::Weapons(WeaponsCommand::AutoLoading(false))
    );
    assert_eq!(
        s[1].action,
        Action::Weapons(WeaponsCommand::Move {
            from: StorePlace::new(Store::ForeReserve, 5),
            to: StorePlace::new(Store::Tube, 0),
        })
    );
    assert!(parse("torpedo move fore:1").is_err());
    assert!(parse("torpedo move hold:1 tube:0").is_err());
    assert!(parse("torpedo auto maybe").is_err());
}

#[test]
fn parses_attack_orders() {
    let s = parse("tdc lock; tdc aob 60p; tdc speed 8; tdc salvo 0,1; tdc stadimeter 0.5").unwrap();
    assert_eq!(s[0].action, Action::Attack(AttackAction::Lock));
    let Action::Attack(AttackAction::SetAob(a)) = s[1].action.player().unwrap() else {
        panic!("aob");
    };
    assert!((a + 60f64.to_radians()).abs() < 1e-12);
    let Action::Attack(AttackAction::SetSpeed(v)) = s[2].action.player().unwrap() else {
        panic!("speed");
    };
    assert!((v * MS_TO_KNOTS - 8.0).abs() < 1e-9);
    assert_eq!(s[3].action, Action::Attack(AttackAction::SalvoTubes(0b11)));
    assert!(matches!(
        s[4].action.player().unwrap(),
        Action::Attack(AttackAction::Stadimeter(Some(_)))
    ));
    let s = parse("tdc open; tdc close; tdc weapons; tdc card 2").unwrap();
    let orders: Vec<_> = s.iter().map(|e| e.action.player().unwrap()).collect();
    assert_eq!(
        orders,
        [
            AttackAction::TubeDoor(true),
            AttackAction::TubeDoor(false),
            AttackAction::WeaponsScreen(Some(true)),
            AttackAction::TorpedoCard(Some(2)),
        ]
        .map(Action::Attack)
    );
    for bad in [
        "tdc",
        "tdc card",
        "tdc warp",
        "tdc aob x",
        "tdc salvo 0,99",
        "tdc lock now",
    ] {
        assert!(parse(bad).is_err(), "{bad}");
    }
}

#[test]
fn parses_fitting_orders() {
    use opensh_sim::fittings::Fitting;
    let s = parse("fitting aerial up; t=4:fitting crew down").unwrap();
    assert_eq!(s[0].action, Action::Fitting(Fitting::Aerial, true));
    assert_eq!(s[1].action, Action::Fitting(Fitting::CrewOnDeck, false));
    assert!(parse("fitting mast up").is_err() && parse("fitting flag").is_err());
}

#[test]
fn parses_sensor_and_crew_orders() {
    let s = parse("silent; silent off; ping; crew man bow-torpedo; crew rest diesel").unwrap();
    assert_eq!(s[0].action, Action::SilentRunning(None));
    assert_eq!(s[1].action, Action::SilentRunning(Some(false)));
    assert_eq!(s[2].action, Action::SonarPing);
    assert_eq!(
        s[3].action,
        Action::Crew(CrewCommand::Man(Compartment::BowTorpedo))
    );
    assert_eq!(
        s[4].action,
        Action::Crew(CrewCommand::ToQuarters(Compartment::DieselEngines))
    );
    let s = parse("snorkel; snorkel up; snorkel down").unwrap();
    assert_eq!(s[0].action, Action::Snorkel(None));
    assert_eq!(s[1].action, Action::Snorkel(Some(true)));
    assert_eq!(s[2].action, Action::Snorkel(Some(false)));
    for bad in [
        "snorkel sideways",
        "silent maybe",
        "crew man",
        "crew man galley",
        "crew dance bridge",
    ] {
        assert!(parse(bad).is_err(), "{bad}");
    }
}

#[test]
fn parses_and_sorts() {
    let s = parse("t=5:fire 1 bearing=45 depth=4; t=0:telegraph full;\ncourse 90").unwrap();
    assert_eq!(s.len(), 3);
    assert_eq!(s[0].at, Tick(0));
    assert_eq!(s[0].action, Action::Telegraph(EngineOrder::Full));
    assert_eq!(s[1].action, Action::Course(90.0));
    assert_eq!(s[2].at, Tick(100));
    assert_eq!(
        s[2].action,
        Action::Fire(FireSpec {
            tube: Some(1),
            bearing_deg: Some(45.0),
            depth: Some(4.0),
            speed: None
        })
    );
}

#[test]
fn rejects_bad_entries() {
    for bad in [
        "t=x:surface",
        "t=-1:surface",
        "t=1 surface",
        "dive now",
        "course",
        "course abc",
        "telegraph warp",
        "fire 0 range=3",
        "surface now",
    ] {
        assert!(parse(bad).is_err(), "{bad}");
    }
    assert!(parse(" ; ").unwrap().is_empty());
}

fn world(text: &str) -> WorldOrder {
    match parse(text).unwrap().remove(0).action {
        ScriptAction::World(w) => w,
        other => panic!("not a world order: {other:?}"),
    }
}

#[test]
fn parses_spawn_and_place() {
    use opensh_sim::scenario_ops::{Position, SpawnSpec, UnitRef};
    let WorldOrder::Spawn(s) = world(
        "t=40:spawn DDTribal side=allies at=player:90/2000 heading=270 speed=15 crew=2 name=Hunter",
    ) else {
        panic!("spawn");
    };
    assert_eq!(
        s,
        SpawnSpec {
            class: "DDTribal".into(),
            side: Side::Allies,
            at: Position {
                from: UnitRef::Player,
                bearing_deg: 90.0,
                range_m: 2000.0
            },
            heading_deg: 270.0,
            speed_kn: 15.0,
            depth: None,
            height: None,
            crew: Some(2),
            name: Some("Hunter".into()),
        }
    );
    assert_eq!(
        parse("t=40:spawn X side=axis at=3").unwrap().remove(0).at,
        Tick::from_seconds(40.0)
    );
    assert_eq!(
        world("place 7 at=3:45.5/100 depth=30"),
        WorldOrder::Place {
            unit: UnitRef::Id(7),
            at: Position {
                from: UnitRef::Id(3),
                bearing_deg: 45.5,
                range_m: 100.0
            },
            heading_deg: None,
            speed_kn: None,
            depth: Some(30.0),
        }
    );
    assert!(parse("spawn X at=player:0/1").is_err(), "side missing");
    assert!(
        parse("spawn X side=axis at=player:0").is_err(),
        "range missing"
    );
    assert!(parse("spawn X side=axis at=player:0/-5").is_err());
    assert!(parse("spawn X side=pirates at=player:0/5").is_err());
    assert!(parse("spawn X side=axis at=player:0/5 colour=red").is_err());
    assert!(parse("place at=player:0/5").is_err());
}

#[test]
fn parses_the_other_world_orders() {
    assert_eq!(
        world("order 4 course=90 speed=12 depth=40"),
        WorldOrder::Steer {
            unit: UnitRef::Id(4),
            course_deg: 90.0,
            speed_kn: 12.0,
            depth: Some(40.0)
        }
    );
    assert_eq!(
        world("order 4 release"),
        WorldOrder::Release(UnitRef::Id(4))
    );
    assert!(parse("order 4 course=90").is_err());
    assert_eq!(
        world("damage 2 0.5"),
        WorldOrder::Damage(UnitRef::Id(2), 0.5)
    );
    assert!(parse("damage 2 1.5").is_err());
    assert_eq!(world("sink 2"), WorldOrder::Sink(UnitRef::Id(2)));
    assert_eq!(world("remove player"), WorldOrder::Remove(UnitRef::Player));
    let WorldOrder::Alarm(None, at) = world("alarm all at=player") else {
        panic!("alarm");
    };
    assert_eq!((at.range_m, at.from), (0.0, UnitRef::Player));
    assert!(matches!(
        world("alarm 5 at=player:10/20"),
        WorldOrder::Alarm(Some(UnitRef::Id(5)), _)
    ));
    assert_eq!(world("weather wind=12"), WorldOrder::Wind(12.0, None));
    assert_eq!(
        world("weather wind=3 heading=90"),
        WorldOrder::Wind(3.0, Some(90.0))
    );
    assert_eq!(world("weather release"), WorldOrder::WeatherRelease);
    assert_eq!(world("sea state=4"), WorldOrder::SeaState(4.0));
    assert!(parse("sea state=12").is_err());
    assert_eq!(
        world("note the escort arrives"),
        WorldOrder::Note("the escort arrives".into())
    );
    assert!(parse("note").is_err());
}

#[test]
fn parses_fire_at() {
    let ScriptAction::Aim(a) = parse("fire 2 at=11 depth=4").unwrap().remove(0).action else {
        panic!("aim");
    };
    assert_eq!(
        a,
        AimedFire {
            tube: Some(2),
            target: UnitRef::Id(11),
            depth: Some(4.0),
            speed: None
        }
    );
    assert!(parse("fire at=11 bearing=30").is_err());
    // Without `at=` it is the player's fire order as before.
    assert!(matches!(
        parse("fire 0 bearing=45").unwrap()[0].action,
        ScriptAction::Player(Action::Fire(_))
    ));
}

#[test]
fn intercept_meets_a_crossing_target() {
    use glam::DVec3;
    // A target 3000 m east crossing north (−z) at 6 m/s, torpedo 18 m/s.
    let rel = DVec3::new(3000.0, 0.0, 0.0);
    let vel = DVec3::new(0.0, 0.0, -6.0);
    let (bearing, t) = intercept(rel, vel, 18.0).unwrap();
    let run = DVec3::new(bearing.sin(), 0.0, -bearing.cos()) * 18.0 * t;
    let meet = rel + vel * t;
    assert!((run - meet).length() < 1e-6, "{run} vs {meet}");
    // Ahead of the target: east of north, so the bearing is between 0 and 90.
    assert!(bearing > 0.0 && bearing < std::f64::consts::FRAC_PI_2);
    // A stationary target is the direct bearing.
    let (b, t) = intercept(DVec3::new(0.0, 0.0, -900.0), DVec3::ZERO, 15.0).unwrap();
    assert!(b.abs() < 1e-9 && (t - 60.0).abs() < 1e-9);
    // A target that outruns the torpedo cannot be caught from astern.
    assert!(
        intercept(
            DVec3::new(0.0, 0.0, -100.0),
            DVec3::new(0.0, 0.0, -20.0),
            10.0
        )
        .is_none()
    );
}

fn expect(text: &str) -> Check {
    match parse(text).unwrap().remove(0).action {
        ScriptAction::Expect(c) => c,
        other => panic!("not a check: {other:?}"),
    }
}

#[test]
fn parses_every_condition_form() {
    use crate::script::check::{PlayerNum, Sensor, UnitNum, UnitText};
    let id = |n| UnitRef::Id(n);
    assert_eq!(expect("expect unit 3 alive").cond, Cond::Alive(id(3)));
    assert_eq!(
        expect("t=5:expect unit player sunk").cond,
        Cond::Sunk(UnitRef::Player)
    );
    assert_eq!(
        expect("expect unit 3 integrity < 0.5").cond,
        Cond::Num(id(3), UnitNum::Integrity, Op::Lt, 0.5)
    );
    assert_eq!(
        expect("expect unit 3 depth>=80").cond,
        Cond::Num(id(3), UnitNum::Depth, Op::Ge, 80.0)
    );
    assert_eq!(
        expect("expect unit 3 range-to=1 <= 5000").cond,
        Cond::Num(id(3), UnitNum::RangeTo(id(1)), Op::Le, 5000.0)
    );
    assert_eq!(
        expect("expect unit 3 speed != 0").cond,
        Cond::Num(id(3), UnitNum::Speed, Op::Ne, 0.0)
    );
    assert_eq!(
        expect("expect unit 3 mode = Attack|Search").cond,
        Cond::Text(
            id(3),
            UnitText::Mode,
            true,
            vec!["attack".into(), "search".into()]
        )
    );
    assert_eq!(
        expect("expect unit 3 sonar = true").cond,
        Cond::Text(id(3), UnitText::Sonar, true, vec!["on".into()])
    );
    assert_eq!(
        expect("expect unit 3 target != none").cond,
        Cond::Text(id(3), UnitText::Target, false, vec!["none".into()])
    );
    assert_eq!(
        expect("expect unit 3 label~hunting boat").cond,
        Cond::Label(id(3), "hunting boat".into())
    );
    assert_eq!(
        expect("expect player oxygen < 90").cond,
        Cond::Player(PlayerNum::Oxygen, Op::Lt, 90.0)
    );
    assert_eq!(
        expect("expect contact 1 held-by 3").cond,
        Cond::Held(id(1), id(3), None)
    );
    assert_eq!(
        expect("expect contact player held-by 3 sonar").cond,
        Cond::Held(UnitRef::Player, id(3), Some(Sensor::Sonar))
    );
    assert_eq!(
        expect("expect event ~TorpedoHit").cond,
        Cond::Event("TorpedoHit".into())
    );
    assert_eq!(
        expect("expect gun 4 fired >= 2").cond,
        Cond::GunFired(id(4), Op::Ge, 2.0)
    );
    assert_eq!(
        expect("expect torpedoes running = 0").cond,
        Cond::Torpedoes(Op::Eq, 0.0)
    );
}

#[test]
fn parses_windows() {
    let c = expect("t=10:expect player depth > 5");
    assert_eq!(
        (c.when, c.from, c.to),
        (When::At, Tick::from_seconds(10.0), Tick::from_seconds(10.0))
    );
    let c = expect("t=10..20:expect player depth > 5");
    assert_eq!((c.when, c.to), (When::Always, Tick::from_seconds(20.0)));
    let c = expect("t=10..20:expect eventually player depth > 5");
    assert_eq!(c.when, When::Eventually);
    assert_eq!(c.label(), "t=10..20 eventually player depth > 5");
}

#[test]
fn rejects_bad_checks() {
    for bad in [
        "expect",
        "expect unit alive",
        "expect unit 3 bogus > 1",
        "expect unit 3 mode < Attack",
        "expect unit 3 depth > deep",
        "expect player nothing = 1",
        "expect eventually unit 3 alive",
        "t=20..10:expect unit 3 alive",
        "t=1..2:telegraph full",
        "expect contact 1 held-by",
        "expect event TorpedoHit",
        "expect gun 1 shots > 1",
        "expect torpedoes flying = 1",
        "expect nonsense",
    ] {
        assert!(parse(bad).is_err(), "`{bad}` should not parse");
    }
}

#[test]
fn a_check_is_given_to_no_unit() {
    let s = parse("t=0:telegraph full; t=1:expect unit player alive").unwrap();
    assert!(s[0].action.player().is_some());
    assert!(s[1].action.player().is_none());
    assert!(Checker::from_script(&s).is_some());
    assert!(Checker::from_script(&s[..1]).is_none());
}
