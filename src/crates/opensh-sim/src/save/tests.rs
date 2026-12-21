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
    scenario_of(ship_class())
}

/// [`scenario`] with the ships of `ship` (the same scenario on other data).
fn scenario_of(ship: UnitClass) -> SimState {
    let mut st = SimState::new(42);
    let class = st.add_class(ship);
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
        crate::weather::WeatherRules::patrol(),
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
    let doc = SaveDoc::parse(&save_text(&a)).unwrap();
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
    let doc = SaveDoc::parse(&save_text(&a)).unwrap();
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
    let mut doc = SaveDoc::parse(&save_text(&a)).unwrap();
    let units = doc.get_mut("sim").unwrap()["units"].as_array_mut().unwrap();
    assert!(units[1].as_object_mut().unwrap().remove("body").is_some());
    let mut b = scenario();
    let e = restore(&mut b, &doc, None).unwrap_err().to_string();
    assert!(e.contains("units[1]") && e.contains("body"), "{e}");
}

/// The released flag of a saved unit.
fn released(doc: &SaveDoc, unit: usize) -> &Value {
    &doc.get("sim").unwrap()["units"][unit]["released"]
}

#[test]
fn a_released_unit_saves_smaller_and_loads_back() {
    let mut a = scenario();
    run(&mut a, 600);
    crate::mission::remove_units(&mut a, &[UnitId(1)]);
    assert!(a.units[1].released);
    run(&mut a, 600);
    let text = save_text(&a);
    let doc = SaveDoc::parse(&text).unwrap();
    assert_eq!(released(&doc, 1), &Value::Bool(true));
    assert_eq!(released(&doc, 0), &Value::Bool(false));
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
    assert_eq!(
        released(&SaveDoc::parse(&old).unwrap(), 1),
        &Value::Bool(false)
    );
    let mut b = scenario();
    restore(&mut b, &SaveDoc::parse(&old).unwrap(), None).unwrap();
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
    let doc = SaveDoc::parse(&text).unwrap();
    assert_eq!(released(&doc, 1), &Value::Bool(true));
    let mut b = scenario();
    restore(&mut b, &doc, None).unwrap();
    assert!(b.units[1].released && !b.units[1].removed);
    let diff = differences(&a, &b);
    assert!(diff.is_empty(), "{diff:#?}");
    run(&mut a, 600);
    run(&mut b, 600);
    assert_eq!(save_text(&a), save_text(&b));
}

#[test]
fn fidelity_and_tunables_save_and_a_save_without_them_loads_the_defaults() {
    use crate::fidelity::{EscortDoctrine, Fidelity, Profile, Switch};
    use crate::tunables::{Tunable, Tunables};
    let mut a = scenario();
    let mut fidelity = Fidelity::new(Profile::OpenShPlus);
    fidelity.escorts = EscortDoctrine::Hard;
    fidelity.set(Switch::AirCosts, false);
    a.set_fidelity(fidelity.clone());
    let mut tuned = Tunables::default();
    tuned.set(Tunable::CorridorMargin, 75.0).unwrap();
    a.set_tunables(tuned.clone());
    run(&mut a, 200);
    let doc = SaveDoc::parse(&save_text(&a)).unwrap();
    // The scenario made again starts with other settings: the save's come back.
    let mut b = scenario();
    let mut other = Fidelity::default();
    other.set(Switch::ChargeDeafening, true);
    b.set_fidelity(other);
    restore(&mut b, &doc, None).unwrap();
    assert_eq!((&b.fidelity, &b.tunables), (&fidelity, &tuned));
    let diff = differences(&a, &b);
    assert!(diff.is_empty(), "{diff:#?}");
    // An untuned run writes no `tunables` member; a save without either member loads as
    // Faithful with no overrides.
    let plain = SaveDoc::parse(&save_text(&scenario())).unwrap();
    assert!(plain.get("sim").unwrap().get("tunables").is_none());
    let mut old = doc.clone();
    let sim = old.get_mut("sim").unwrap().as_object_mut().unwrap();
    assert!(sim.remove("fidelity").is_some() && sim.remove("tunables").is_some());
    let mut c = scenario();
    c.set_fidelity(fidelity);
    c.set_tunables(tuned);
    restore(&mut c, &old, None).unwrap();
    assert_eq!(c.fidelity, Fidelity::default());
    assert!(c.tunables.is_empty());
}

/// The two ships and a submarine (not the player's) on the surface, her bow raised so her
/// fore rooms stand above the sea and the others below it.
fn boat_scenario() -> SimState {
    let mut st = scenario();
    let class = st.add_class(UnitClass {
        name: "TestBoat".into(),
        model: String::new(),
        params: ClassParams::Submarine(crate::physics::SubmarineParams::default()),
    });
    st.spawn(
        "Boat",
        UnitKind::Submarine,
        Side::Axis,
        class,
        false,
        Body {
            position: DVec3::new(-800.0, 0.0, 0.0),
            pitch: 0.3,
            ..Body::default()
        },
    );
    st
}

/// Which boat rooms stand above the sea (`damage::Row::dry`) comes back from a save: the
/// hits and repairs of the first tick after a load read it before the flooding step.
#[test]
fn a_boat_keeps_which_rooms_stand_above_the_sea() {
    let mut a = boat_scenario();
    run(&mut a, 1);
    let rows = format!("{:?}", a.damage);
    // Her row marks her fore rooms dry: the field the save must keep is not empty.
    let marks_dry = rows.split("dry: [").skip(1).any(|s| {
        s.split(']')
            .next()
            .is_some_and(|list| list.contains("true"))
    });
    assert!(marks_dry, "{rows}");
    run(&mut a, 600);
    let doc = SaveDoc::parse(&save_text(&a)).unwrap();
    let mut b = boat_scenario();
    restore(&mut b, &doc, None).unwrap();
    // The run that goes on meets what a load re-makes on purpose (the boat's sonar beam and
    // crush-depth spread, `SimState::apply_load_resets`).
    a.apply_load_resets();
    let diff = differences(&a, &b);
    assert!(diff.is_empty(), "{diff:#?}");
    run(&mut a, 600);
    run(&mut b, 600);
    assert_eq!(save_text(&a), save_text(&b));
}

/// The saved list of `unit`'s damage row member `key` (`sim.damage.rows[unit].<key>`).
fn damage_list<'a>(doc: &'a mut SaveDoc, unit: usize, key: &str) -> &'a mut Vec<Value> {
    doc.get_mut("sim").unwrap()["damage"]["rows"][unit][key]
        .as_array_mut()
        .unwrap()
}

/// A save whose boat has one compartment fewer than the rebuilt scenario (made with other
/// data under the same names) is refused before any table loads, naming the unit, the list,
/// the member and both lengths.
#[test]
fn a_unit_with_one_compartment_fewer_than_the_data_is_refused_by_name() {
    let mut a = boat_scenario();
    run(&mut a, 200);
    let mut doc = SaveDoc::parse(&save_text(&a)).unwrap();
    let n = damage_list(&mut doc, 2, "flooded").len();
    assert!(n > 1, "the boat has compartments");
    for key in [
        "flooded",
        "inflow",
        "capacity",
        "leak",
        "breach",
        "hole",
        "destroyed",
    ] {
        damage_list(&mut doc, 2, key).pop();
    }
    let mut b = boat_scenario();
    let sim = doc.get("sim").unwrap().clone();
    let lists = unit_list_mismatches(&b, &sim);
    assert_eq!(
        lists,
        vec![ListMismatch {
            unit: 2,
            name: "Boat".into(),
            what: "compartments",
            field: "sim.damage.rows[2].flooded".into(),
            saved: n - 1,
            data: n,
        }],
        "one report per unit and kind of list"
    );
    let e = restore(&mut b, &doc, None).unwrap_err().to_string();
    assert_eq!(
        e,
        format!(
            "cannot restore the save: the units' lists do not fit the data: unit 2 `Boat`: {} \
             compartments in the save, {n} in the data (`sim.damage.rows[2].flooded`)",
            n - 1
        )
    );
    // The unedited save of the same run loads.
    let mut c = boat_scenario();
    restore(&mut c, &SaveDoc::parse(&save_text(&a)).unwrap(), None).unwrap();
}

/// A ship class changed under the same name (another hull length, so another number of
/// compartments and bulkheads) is refused too; a released unit's freed lists are not
/// compared.
#[test]
fn a_ship_class_changed_under_its_name_is_refused_and_released_units_are_left_out() {
    let mut a = scenario();
    run(&mut a, 200);
    let doc = SaveDoc::parse(&save_text(&a)).unwrap();
    let longer = || {
        let mut class = ship_class();
        if let ClassParams::Ship(p) = &mut class.params {
            p.hull.length *= 3.0;
        }
        scenario_of(class)
    };
    let b = longer();
    let lists = unit_list_mismatches(&b, doc.get("sim").unwrap());
    let units: Vec<usize> = lists.iter().map(|m| m.unit).collect();
    assert!(units.contains(&0) && units.contains(&1), "{lists:#?}");
    assert!(
        lists
            .iter()
            .any(|m| m.what == "compartments" && m.field == "sim.damage.rows[0].flooded"),
        "{lists:#?}"
    );
    // Ship 1 removed for good before the save: only ship 0 is reported.
    let mut r = scenario();
    run(&mut r, 200);
    crate::mission::remove_units(&mut r, &[UnitId(1)]);
    run(&mut r, 20);
    let released = SaveDoc::parse(&save_text(&r)).unwrap();
    let lists = unit_list_mismatches(&longer(), released.get("sim").unwrap());
    assert!(
        !lists.is_empty() && lists.iter().all(|m| m.unit == 0),
        "{lists:#?}"
    );
}

#[test]
fn a_long_report_lists_the_first_mismatches_and_counts_the_rest() {
    let one = |unit| ListMismatch {
        unit,
        name: format!("Ship {unit}"),
        what: "burn zones",
        field: format!("sim.fire.rows[{unit}].damage"),
        saved: 3,
        data: 4,
    };
    let lists: Vec<ListMismatch> = (0..LIST_REPORT_MAX + 2).map(one).collect();
    let text = list_report(&lists);
    assert!(text.starts_with("the units' lists do not fit the data: unit 0 `Ship 0`: 3 burn zones in the save, 4 in the data (`sim.fire.rows[0].damage`); "), "{text}");
    assert!(text.ends_with("; and 2 more"), "{text}");
    assert_eq!(text.matches("burn zones").count(), LIST_REPORT_MAX);
}
