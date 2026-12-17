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
    let Action::Attack(AttackAction::SetAob(a)) = s[1].action else {
        panic!("aob");
    };
    assert!((a + 60f64.to_radians()).abs() < 1e-12);
    let Action::Attack(AttackAction::SetSpeed(v)) = s[2].action else {
        panic!("speed");
    };
    assert!((v * MS_TO_KNOTS - 8.0).abs() < 1e-9);
    assert_eq!(s[3].action, Action::Attack(AttackAction::SalvoTubes(0b11)));
    assert!(matches!(
        s[4].action,
        Action::Attack(AttackAction::Stadimeter(Some(_)))
    ));
    let s = parse("tdc open; tdc close; tdc weapons; tdc card 2").unwrap();
    let orders: Vec<_> = s.iter().map(|e| e.action).collect();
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
    for bad in [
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
