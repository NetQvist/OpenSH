//! A synthetic scenario saved mid-run and restored into a fresh build of it: every table
//! comes back, and both states run on identically.

use glam::DVec3;

use super::*;
use crate::ai::{Route, Waypoint};
use crate::physics::{KNOT, ShipParams};
use crate::{Snapshot, step};

fn ship_class() -> UnitClass {
    let mut ship = ShipParams::default();
    ship.propulsion.max_speed = 12.0 * KNOT;
    UnitClass {
        name: "TestShip".into(),
        model: String::new(),
        params: ClassParams::Ship(ship),
    }
}

/// Two ships on routes (the scenario "file": always built the same way).
fn scenario() -> SimState {
    let mut st = SimState::new(42);
    let class = st.add_class(ship_class());
    for (i, x) in [0.0, 800.0].into_iter().enumerate() {
        let id = st.spawn(
            format!("Ship {i}"),
            UnitKind::Ship,
            Side::Allies,
            class,
            false,
            Body {
                position: DVec3::new(x, 0.0, 0.0),
                ..Body::default()
            },
        );
        let speed = 8.0 * KNOT;
        st.ai.set_route(
            id,
            Route::new(
                vec![
                    Waypoint::new(DVec3::new(x, 0.0, -3000.0), speed),
                    Waypoint::new(DVec3::new(x + 3000.0, 0.0, -3000.0), speed),
                ],
                speed,
            ),
        );
    }
    // Weather changing before and after the save (the weather must not jump on reload).
    let mut weather = crate::weather::DynamicWeather::new(
        Default::default(),
        crate::weather::WeatherRules::patrol(6.0),
    );
    let level = |wind_speed, clouds, precip| crate::mission::Weather {
        wind_speed,
        clouds,
        precip,
        ..Default::default()
    };
    weather.force(Tick(600), level(14.0, 2, 1));
    weather.force(Tick(1800), level(4.0, 1, 0));
    st.weather = Some(weather);
    st
}

fn run(st: &mut SimState, ticks: u64) {
    let mut events = Vec::new();
    for _ in 0..ticks {
        step(st, &[], &mut events);
    }
}

fn save_text(st: &SimState) -> String {
    let mut doc = SaveDoc::new();
    save(st, &mut doc);
    doc.to_text()
}

#[test]
fn restored_state_equals_the_saved_one_and_runs_on_identically() {
    let mut a = scenario();
    run(&mut a, 1200);
    let doc = SaveDoc::parse(&save_text(&a));
    let mut b = scenario();
    restore(&mut b, &doc, None).unwrap();
    let diff = differences(&a, &b);
    assert!(diff.is_empty(), "{diff:#?}");
    run(&mut a, 1200);
    run(&mut b, 1200);
    let (wa, wb) = (a.weather.as_ref().unwrap(), b.weather.as_ref().unwrap());
    assert!(wa.forced().is_empty(), "both changes came");
    assert_eq!(wa, wb, "the weather runs on as saved");
    assert_eq!(
        format!("{:?}", Snapshot::capture(&a)),
        format!("{:?}", Snapshot::capture(&b))
    );
    // The same save again: the text does not depend on the run.
    assert_eq!(save_text(&a), save_text(&b));
}

#[test]
fn a_save_of_another_scenario_is_refused() {
    let mut a = scenario();
    run(&mut a, 20);
    let doc = SaveDoc::parse(&save_text(&a));
    let mut other = SimState::new(42);
    let mut c = ship_class();
    c.name = "OtherShip".into();
    other.add_class(c);
    let e = restore(&mut other, &doc, None).unwrap_err().to_string();
    assert!(e.contains("unit class 0 is `TestShip`"), "{e}");
    let mut seeded = SimState::new(7);
    let e = restore(&mut seeded, &doc, None).unwrap_err().to_string();
    assert!(e.contains("seed 7"), "{e}");
}

#[test]
fn missing_fields_name_section_and_key() {
    let a = scenario();
    let mut doc = SaveDoc::parse(&save_text(&a));
    doc.section_mut(UNITS_SECTION).remove("1.body.position");
    let mut b = scenario();
    let e = restore(&mut b, &doc, None).unwrap_err().to_string();
    assert_eq!(e, "save: missing `1.body.position` in [sim units]");
}

#[test]
fn saving_waits_for_the_opening_and_needs_a_boat() {
    let mut a = scenario();
    assert_eq!(save_block(&a), Some(SaveBlock::Opening));
    run(&mut a, (OPENING_SECONDS as u64 + 1) * 20);
    assert_eq!(save_block(&a), Some(SaveBlock::NoBoat));
}

#[test]
fn a_released_unit_saves_smaller_and_loads_back() {
    let mut a = scenario();
    run(&mut a, 600);
    crate::mission::remove_units(&mut a, &[UnitId(1)]);
    assert!(a.units[1].released);
    run(&mut a, 600);
    let text = save_text(&a);
    let doc = SaveDoc::parse(&text);
    let units = doc.section(UNITS_SECTION).unwrap();
    assert_eq!(units.get("1.released"), Some("1"));
    assert_eq!(
        units.get("0.released"),
        None,
        "only a released unit says so"
    );
    let mut b = scenario();
    restore(&mut b, &doc, None).unwrap();
    assert!(b.units[1].released);
    let diff = differences(&a, &b);
    assert!(diff.is_empty(), "{diff:#?}");
    run(&mut a, 600);
    run(&mut b, 600);
    assert_eq!(save_text(&a), save_text(&b));
}

#[test]
fn an_old_save_with_whole_rows_loads_and_releases_them() {
    // A save from before the release: the removed unit kept every row.
    let mut a = scenario();
    run(&mut a, 600);
    a.units[1].alive = false;
    a.units[1].removed = true;
    let old = save_text(&a);
    assert!(!old.contains("1.released"));
    let mut b = scenario();
    restore(&mut b, &SaveDoc::parse(&old), None).unwrap();
    assert!(b.units[1].released, "no script can bring it back");
    assert!(b.ai.helmsman(UnitId(1)).is_none());
    assert!(b.ai.helmsman(UnitId(0)).is_some());
    a.release_unit(UnitId(1));
    let diff = differences(&a, &b);
    assert!(diff.is_empty(), "{diff:#?}");
}

#[test]
fn a_wreck_released_at_rest_saves_and_loads_back() {
    use crate::event::{SimEvent, SimEventKind};
    let mut a = scenario();
    run(&mut a, 600);
    // A torpedo-sized hit amidships sinks ship 1; her wreck stays in play.
    let position = a.bodies[1].position + DVec3::new(0.0, -4.0, 0.0);
    let mut events = vec![
        SimEvent {
            tick: a.tick,
            kind: SimEventKind::TorpedoHit {
                torpedo: UnitId(1),
                target: UnitId(1),
                position,
            },
        },
        SimEvent {
            tick: a.tick,
            kind: SimEventKind::Explosion {
                position,
                strength: 4000.0,
            },
        },
    ];
    for _ in 0..20 * 1200 {
        step(&mut a, &[], &mut events);
    }
    let u = &a.units[1];
    assert!(
        !u.alive && !u.removed && u.released,
        "released at rest in play"
    );
    let text = save_text(&a);
    let doc = SaveDoc::parse(&text);
    assert_eq!(
        doc.section(UNITS_SECTION).unwrap().get("1.released"),
        Some("1")
    );
    let mut b = scenario();
    restore(&mut b, &doc, None).unwrap();
    assert!(b.units[1].released && !b.units[1].removed);
    let diff = differences(&a, &b);
    assert!(diff.is_empty(), "{diff:#?}");
    run(&mut a, 600);
    run(&mut b, 600);
    assert_eq!(save_text(&a), save_text(&b));
}
