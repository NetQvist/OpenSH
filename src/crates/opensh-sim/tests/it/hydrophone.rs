//! Hydrophone ranges against the observer's account (2026-12-12; ranks above guesses, below
//! the data and observation): a merchant at 7–9 kn in calm water is heard out to about
//! 8–12 km; a convoy no further than its loudest ship; a destroyer at 17 kn or more at the
//! set's full 20 km, creeping at 5 kn about 3 km; rough seas cut the ranges further; the
//! listener's own speed: no sudden deafness, about a fifth of the reach lost at 8 kn and
//! half at 15 kn. Stock constants (`AcousticConfig::default`), the boat's 20 km set.

use glam::DVec3;
use opensh_sim::physics::{HullDims, ShipParams, SubmarineParams};
use opensh_sim::sensors::SensorEnvironment;
use opensh_sim::sensors::acoustic::{
    AcousticConfig, AcousticSet, hydrophone_range, radiated_noise, warship_quiet,
};
use opensh_sim::state::ClassParams;
use opensh_sim::weapons::KNOT;
use opensh_sim::{Body, Side, SimState, UnitClass, UnitId, UnitKind, step};

/// Range (m) at which the stopped boat's hydrophone hears a surface ship at `knots`, in
/// sea state `sea`, the boat moving at `own` kn.
fn range(knots: f64, warship: bool, sea: f64, own: f64) -> f64 {
    let cfg = AcousticConfig::default();
    let env = SensorEnvironment {
        sea_state: sea,
        ..SensorEnvironment::default()
    };
    let mut noise = radiated_noise(&cfg, knots * KNOT, false, 0.0, false);
    if warship {
        noise *= warship_quiet(&cfg, knots * KNOT);
    }
    hydrophone_range(
        &cfg,
        &env,
        &AcousticSet::boat_hydrophone(),
        own * KNOT,
        noise,
        1.0,
    )
}

#[test]
fn merchant_at_7_to_9_kn_is_heard_8_to_12_km_off() {
    for kn in [7.0, 8.0, 9.0] {
        let r = range(kn, false, 1.0, 0.0);
        eprintln!("merchant {kn} kn: {r:.0} m");
        assert!((8000.0..=12_100.0).contains(&r), "{kn} kn: {r}");
    }
}

#[test]
fn destroyer_fast_at_full_range_creeping_about_3_km() {
    let fast = range(17.0, true, 1.0, 0.0);
    let creeping = range(5.0, true, 1.0, 0.0);
    eprintln!("destroyer 17 kn {fast:.0} m, 5 kn {creeping:.0} m");
    assert!(fast >= 19_500.0, "{fast}");
    assert!((2000.0..=4000.0).contains(&creeping), "{creeping}");
    assert!(range(25.0, true, 1.0, 0.0) >= fast);
}

#[test]
fn rough_seas_cut_the_ranges() {
    let calm = range(8.0, false, 2.0, 0.0);
    assert_eq!(calm, range(8.0, false, 0.0, 0.0));
    let rough = range(8.0, false, 6.0, 0.0);
    let storm = range(8.0, false, 8.0, 0.0);
    eprintln!("merchant 8 kn: calm {calm:.0} m, sea state 6 {rough:.0} m, 8 {storm:.0} m");
    assert!(rough < 0.8 * calm && storm < rough);
}

#[test]
fn own_speed_dulls_the_set_smoothly() {
    let still = range(8.0, false, 1.0, 0.0);
    let at = |kn: f64| range(8.0, false, 1.0, kn) / still;
    eprintln!("own speed: 8 kn {:.2}, 15 kn {:.2}", at(8.0), at(15.0));
    assert!((0.75..=0.85).contains(&at(8.0)), "{}", at(8.0));
    assert!((0.45..=0.55).contains(&at(15.0)), "{}", at(15.0));
    // No sudden deafness: no step of more than 8 % of the reach per knot.
    for kn in 0..25 {
        let (a, b) = (at(kn as f64), at(kn as f64 + 1.0));
        assert!(b <= a && a - b < 0.08, "{kn} kn: {a} -> {b}");
    }
}

/// A convoy is heard no further than its loudest ship: four merchants at 8 kn 14 km off
/// are not heard, one of them brought to 9 km is.
#[test]
fn convoy_heard_no_further_than_its_loudest_ship() {
    let heard = |near: Option<f64>| {
        let mut state = SimState::new(3);
        let sub = state.add_class(UnitClass {
            name: "boat".into(),
            model: String::new(),
            params: ClassParams::Submarine(SubmarineParams::default()),
        });
        let ship = state.add_class(UnitClass {
            name: "merchant".into(),
            model: String::new(),
            params: ClassParams::Ship(ShipParams {
                hull: HullDims {
                    length: 120.0,
                    beam: 16.0,
                    draught: 7.0,
                },
                unit_type: 102,
                ..ShipParams::default()
            }),
        });
        let boat = state.spawn(
            "boat",
            UnitKind::Submarine,
            Side::Axis,
            sub,
            true,
            Body {
                position: DVec3::new(0.0, -20.0, 0.0),
                // Heading east: the ships to the north are abeam, in the set's arc.
                heading: std::f64::consts::FRAC_PI_2,
                ..Body::default()
            },
        );
        let mut ships: Vec<UnitId> = Vec::new();
        for k in 0..4 {
            let r = if k == 0 {
                near.unwrap_or(14_000.0)
            } else {
                14_000.0
            };
            ships.push(state.spawn(
                "merchant",
                UnitKind::Ship,
                Side::Allies,
                ship,
                false,
                Body {
                    position: DVec3::new(-600.0 + 400.0 * k as f64, 0.0, -r),
                    heading: std::f64::consts::FRAC_PI_2,
                    speed: 8.0 * KNOT,
                    ..Body::default()
                },
            ));
        }
        let mut events = Vec::new();
        for _ in 0..180 * 20 {
            for &s in &ships {
                state.bodies[s.index()].speed = 8.0 * KNOT;
            }
            state.bodies[boat.index()].position.y = -20.0;
            state.bodies[boat.index()].speed = 0.0;
            step(&mut state, &[], &mut events);
        }
        ships
            .iter()
            .filter(|&&s| state.sensors.acoustic.hydrophone_fix(boat, s).is_some())
            .count()
    };
    assert_eq!(heard(None), 0, "a convoy of 8 kn merchants 14 km off");
    assert_eq!(heard(Some(9000.0)), 1, "its nearest ship at 9 km");
}
