use super::*;
use opensh_sim::crew::CrewView;
use opensh_sim::guns::FireMode;

fn crew(away: &[Post]) -> Option<CrewView> {
    Some(CrewView {
        compartments: Vec::new(),
        members: Vec::new(),
        ashore: 0,
        refusal: None,
        away: away.to_vec(),
        labels: Vec::new(),
        voices: [None; 6],
    })
}

fn boat(p: &PlayerView) -> Boat<'_> {
    Boat {
        player: p,
        guns: &[],
    }
}

fn gun(station: GunStation, rounds: u32) -> StationView {
    StationView {
        station,
        guns: vec!["gun".into()],
        manned: true,
        ready: true,
        mode: FireMode::Hold,
        target: None,
        ammo: None,
        range: None,
        engage: None,
        aim: Default::default(),
        air: Default::default(),
        rounds: vec![(opensh_sim::guns::AmmoKind::HighExplosive, rounds)],
        firing: false,
        clip: 1,
        loaded: 1.0,
        mounts: Vec::new(),
    }
}

/// The line of a post's refusal.
fn line(r: Option<Refusal>) -> Option<u32> {
    r.map(|r| match r {
        Refusal::Crew(CrewRefusal::PostEmpty(p)) => opensh_gamesound::messages::post_refusal(p),
        other => panic!("not a post's refusal: {other:?}"),
    })
}

#[test]
fn each_empty_post_refuses_with_its_own_line() {
    let all = [
        (Officer::ChiefEngineer, "Leave decoys", 4970),
        (Officer::ChiefEngineer, "CE Periscope depth", 4970),
        (Officer::ChiefEngineer, "Rudder left", 4970),
        (Officer::ChiefEngineer, "CE maintain depth", 4970),
        (Officer::ChiefEngineer, "Heading to view", 4970),
        (Officer::Navigator, "Depth under keel", 4971),
        (Officer::Weapons, "WP Identify target", 4972),
        (Officer::Radio, "Play", 4973),
        (Officer::Sonar, "Normal sweep", 4974),
        (Officer::Watch, "WA Nearest visual contact", 4975),
    ];
    for (o, order, id) in all {
        let p = PlayerView {
            crew: crew(&[post(o)]),
            ..PlayerView::default()
        };
        assert_eq!(line(refusal(o, order, boat(&p))), Some(id), "{order}");
        // Another officer's empty post does not matter.
        let other = PlayerView {
            crew: crew(&[Post::ALL.into_iter().find(|q| *q != post(o)).unwrap()]),
            ..PlayerView::default()
        };
        assert_eq!(refusal(o, order, boat(&other)), None, "{order}");
    }
}

#[test]
fn only_the_captains_own_orders_need_nobody() {
    let p = PlayerView {
        crew: crew(&Post::ALL),
        ..PlayerView::default()
    };
    for (o, order) in [
        (Officer::Navigator, "Plot course"),
        (Officer::Weapons, "WP Solution on map"),
        (Officer::ChiefEngineer, "CE Captains bed view"),
        (Officer::Weapons, ">Page torpedo"),
    ] {
        assert_eq!(refusal(o, order, boat(&p)), None, "{order}");
    }
}

#[test]
fn the_radio_works_down_to_periscope_or_snorkel_depth() {
    let mut p = PlayerView::default();
    p.depths.periscope = 12.0;
    p.depths.snorkel = 10.0;
    let send = |p: &PlayerView| refusal(Officer::Radio, "&Send patrol report", boat(p));
    assert_eq!(send(&p), None, "surfaced");
    p.surfaced = false;
    p.keel_depth = 12.5;
    assert_eq!(send(&p), None, "periscope depth");
    p.keel_depth = 20.0;
    assert_eq!(send(&p), Some(Refusal::Line(REPORT_FAILED)));
    // The gramophone does not need the aerial.
    assert_eq!(refusal(Officer::Radio, "Play", boat(&p)), None);
}

#[test]
fn missing_equipment_is_refused_with_its_line() {
    let p = PlayerView::default();
    let crew_line = |o, order| refusal(o, order, boat(&p));
    assert_eq!(
        crew_line(Officer::Sonar, "Precise range to contact"),
        Some(Refusal::Crew(CrewRefusal::SonarOff))
    );
    for order in [
        "&Man the deck gun",
        "DGuns Fire at will",
        "&DGuns Medium range",
    ] {
        assert_eq!(
            crew_line(Officer::Watch, order),
            Some(Refusal::Crew(CrewRefusal::NoDeckGun)),
            "{order}"
        );
    }
    for order in [
        "&Man the flak guns",
        "AAGuns Hold fire",
        "AAGuns Aim fighters",
    ] {
        assert_eq!(
            crew_line(Officer::Watch, order),
            Some(Refusal::Crew(CrewRefusal::NoFlakGun)),
            "{order}"
        );
    }
    // An order to both guns goes to the one fitted.
    let deck = [gun(GunStation::Deck, 10)];
    let fitted = Boat {
        player: &p,
        guns: &deck,
    };
    assert_eq!(refusal(Officer::Watch, "Hold fire", fitted), None);
    assert_eq!(
        refusal(Officer::Watch, "AAGuns Fire at will", fitted),
        Some(Refusal::Crew(CrewRefusal::NoFlakGun))
    );
}

#[test]
fn a_radar_order_without_a_radar_does_nothing_silently() {
    let p = PlayerView::default();
    for order in ["&One sweep", "&Continuous sweep", "&Turn off"] {
        assert_eq!(
            refusal(Officer::Radio, order, boat(&p)),
            Some(Refusal::Silent),
            "{order}"
        );
    }
    // His post empty: his line first.
    let away = PlayerView {
        crew: crew(&[Post::Radio]),
        ..PlayerView::default()
    };
    assert_eq!(
        line(refusal(Officer::Radio, "&One sweep", boat(&away))),
        Some(4973)
    );
}

#[test]
fn deck_work_needs_the_boat_surfaced_and_rounds() {
    let p = PlayerView {
        surfaced: false,
        ..PlayerView::default()
    };
    let deck = [gun(GunStation::Deck, 0)];
    let b = Boat {
        player: &p,
        guns: &deck,
    };
    assert_eq!(
        refusal(Officer::Watch, "&Man the deck gun", b),
        Some(Refusal::Crew(CrewRefusal::Submerged))
    );
    let up = PlayerView::default();
    let b = Boat {
        player: &up,
        guns: &deck,
    };
    assert_eq!(
        refusal(Officer::Watch, "DGuns Fire at will", b),
        Some(Refusal::Line(NO_AMMUNITION))
    );
}
