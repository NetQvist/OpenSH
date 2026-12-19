use super::*;
use crate::command::{Command, Order};
use crate::state::{Body, UnitClass};

fn state_with_ship() -> (SimState, UnitId) {
    let mut st = SimState::new(1);
    let class = st.add_class(UnitClass {
        name: "C".into(),
        model: "m".into(),
        params: ClassParams::Ship(Default::default()),
    });
    let id = st.spawn(
        "a",
        UnitKind::Ship,
        Side::Allies,
        class,
        false,
        Body::default(),
    );
    (st, id)
}

fn east_of(id: u32, range_m: f64) -> Position {
    Position {
        from: UnitRef::Id(id),
        bearing_deg: 90.0,
        range_m,
    }
}

#[test]
fn bearings_are_compass_bearings() {
    let (st, _) = state_with_ship();
    let p = locate(&st, &east_of(0, 1000.0)).unwrap();
    assert!((p.x - 1000.0).abs() < 1e-6 && p.z.abs() < 1e-6);
    let north = Position {
        bearing_deg: 0.0,
        ..east_of(0, 500.0)
    };
    let p = locate(&st, &north).unwrap();
    assert!(
        p.x.abs() < 1e-6 && (p.z + 500.0).abs() < 1e-6,
        "north is -z"
    );
    assert!(locate(&st, &east_of(7, 1.0)).is_err());
    assert!(resolve(&st, UnitRef::Player).is_err());
}

#[test]
fn place_moves_and_note_logs() {
    let (mut st, _) = state_with_ship();
    let mut ev = Vec::new();
    let order = WorldOrder::Place {
        unit: UnitRef::Id(0),
        at: east_of(0, 2000.0),
        heading_deg: Some(270.0),
        speed_kn: Some(10.0),
        depth: None,
    };
    apply(&mut st, None, &order, &mut ev).unwrap();
    assert!((st.bodies[0].position.x - 2000.0).abs() < 1e-6);
    assert!((st.bodies[0].heading - 270f64.to_radians()).abs() < 1e-9);
    assert!((st.bodies[0].speed - 10.0 * KNOT).abs() < 1e-9);
    let note = apply(&mut st, None, &WorldOrder::Note("hello".into()), &mut ev).unwrap();
    assert!(note.contains("hello"));
}

#[test]
fn steering_replaces_the_ais_helm_orders_until_released() {
    let (mut st, id) = state_with_ship();
    let mut ev = Vec::new();
    let steer = WorldOrder::Steer {
        unit: UnitRef::Id(0),
        course_deg: 90.0,
        speed_kn: 12.0,
        depth: None,
    };
    apply(&mut st, None, &steer, &mut ev).unwrap();
    let mut orders = vec![
        Order {
            unit: id,
            command: Command::Course(0.0),
        },
        Order {
            unit: id,
            command: Command::Speed(1.0),
        },
    ];
    crate::ai::manual::apply(&mut st, &mut orders);
    assert!(orders.contains(&Order {
        unit: id,
        command: Command::Course(std::f64::consts::FRAC_PI_2)
    }));
    assert!(!orders.contains(&Order {
        unit: id,
        command: Command::Speed(1.0)
    }));
    apply(&mut st, None, &WorldOrder::Release(UnitRef::Id(0)), &mut ev).unwrap();
    let mut orders = vec![Order {
        unit: id,
        command: Command::Speed(1.0),
    }];
    crate::ai::manual::apply(&mut st, &mut orders);
    assert_eq!(orders.len(), 1);
}

#[test]
fn sea_state_maps_to_a_rising_wind() {
    let winds: Vec<f64> = [1.0, 3.0, 5.0].map(wind_for_sea_state).to_vec();
    assert!(winds[0] < winds[1] && winds[1] < winds[2], "{winds:?}");
    assert!(wind_for_sea_state(0.0) < 1.0);
    // The sea the wind raises falls on the state asked for.
    let hs = {
        use opensh_ocean::{DirectionalSpectrum, SeaState};
        DirectionalSpectrum::new(&SeaState::observed(winds[1], glam::DVec2::new(0.0, -1.0)))
            .significant_height()
    };
    let n = crate::sea::douglas_sea_state(hs);
    assert!((n - 3.0).abs() < 0.05, "{n}");
}

#[test]
fn spawn_without_data_is_refused() {
    let (mut st, _) = state_with_ship();
    let spec = SpawnSpec {
        class: "X".into(),
        side: Side::Allies,
        at: east_of(0, 100.0),
        heading_deg: 0.0,
        speed_kn: 0.0,
        depth: None,
        height: None,
        crew: None,
        name: None,
    };
    assert!(apply(&mut st, None, &WorldOrder::Spawn(spec), &mut Vec::new()).is_err());
}
