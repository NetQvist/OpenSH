use glam::DVec3;

use super::*;
use crate::asw;
use crate::command::{Command, Order};
use crate::physics::{HullDims, KNOT, Propulsion, ShipParams, SubmarineParams};
use crate::state::{Body, ClassParams, Side, UnitClass, UnitKind};
use crate::{Snapshot, step};

/// A dived boat (the player) 700 m north of a stopped escort that hears her, running east.
fn hunt() -> (SimState, UnitId, UnitId) {
    let mut st = SimState::new(42);
    let b = st.add_class(UnitClass {
        name: "boat".into(),
        model: String::new(),
        params: ClassParams::Submarine(SubmarineParams {
            ship: ShipParams {
                hull: HullDims {
                    length: 67.1,
                    beam: 6.2,
                    draught: 4.8,
                },
                mass: 761.0e3,
                propulsion: Propulsion {
                    max_speed: 17.0 * KNOT,
                    ..Propulsion::default()
                },
                ..ShipParams::default()
            },
            electric: Propulsion {
                max_speed: 7.6 * KNOT,
                ..Propulsion::default()
            },
            submerged_mass: 865.0e3,
            ..SubmarineParams::default()
        }),
    });
    let e = st.add_class(asw::stand_in_escort_class());
    let boat = st.spawn(
        "boat",
        UnitKind::Submarine,
        Side::Axis,
        b,
        true,
        Body {
            position: DVec3::new(0.0, -60.0, -700.0),
            heading: std::f64::consts::FRAC_PI_2,
            speed: 7.0 * KNOT,
            ..Body::default()
        },
    );
    let escort = st.spawn(
        "escort",
        UnitKind::Ship,
        Side::Allies,
        e,
        false,
        Body::default(),
    );
    st.asw.date = 19420601;
    let orders = [
        Order {
            unit: boat,
            command: Command::Speed(7.0 * KNOT),
        },
        Order {
            unit: boat,
            command: Command::Depth(64.8),
        },
    ];
    step(&mut st, &orders, &mut Vec::new());
    (st, boat, escort)
}

/// The view's escort row against the escort's own state.
fn check_against_state(st: &SimState, view: &DebugView, boat: UnitId, escort: UnitId) {
    let u = view.unit(escort).expect("the escort is in the view");
    let e = st.asw.escort(escort).expect("an escort row");
    let expected = match e.mode {
        EscortMode::Patrol => None,
        EscortMode::Investigate => Some(Activity::Investigating),
        EscortMode::Attack => Some(Activity::Attacking),
        EscortMode::Search => Some(Activity::Searching),
        EscortMode::Sweep => Some(Activity::Sweeping),
    };
    if let Some(a) = expected {
        assert_eq!(u.activity, a);
        assert_eq!(u.target, e.target);
        assert_eq!(u.goal, Some(e.datum));
    }
    assert_eq!(u.attacks, e.attacks);
    assert_eq!(u.weapons.charges, st.asw.ammo(escort));
    assert_eq!(u.weapons.launchers, st.asw.launchers(escort).len());
    assert_eq!(u.damage.integrity, st.damage.integrity(escort));
    assert_eq!(u.alarm, st.asw.alarmed(escort));
    assert_eq!(u.kind, AiKind::of(st, escort));
    // What it holds of the boat is what the sensors hold.
    assert_eq!(u.player_senses.visual, st.sensors.holds(escort, boat));
    assert_eq!(
        u.player_senses.hydrophone,
        st.sensors.acoustic.hydrophone_fix(escort, boat).is_some()
    );
    assert_eq!(
        u.player_senses.sonar,
        st.sensors.acoustic.sonar_fix(escort, boat).is_some()
    );
    assert_eq!(
        u.player == Some(Detection::Tracking),
        u.player_senses.held()
    );
    assert_eq!(u.detect_in, st.sensors.time_to_detect(escort, boat));
    // The player's boat is detected (the game's surrender rule) exactly when a hostile
    // tracks it or hunts it.
    let hunted = view.units.iter().any(|v| {
        v.player == Some(Detection::Tracking)
            || (v.player == Some(Detection::Aware)
                && st
                    .asw
                    .escort(v.id)
                    .is_some_and(|e| e.target == Some(boat) && e.mode != EscortMode::Patrol))
    });
    assert_eq!(crate::attention::player_detected(st), hunted);
    // The player's own row.
    let p = view.unit(boat).unwrap();
    assert_eq!(p.activity, Activity::Player);
    assert_eq!(p.player, None);
}

#[test]
fn the_view_reads_the_states_the_simulation_holds() {
    let (mut st, boat, escort) = hunt();
    let mut events = Vec::new();
    let mut hunted = false;
    for k in 0..(1200 * 20) {
        step(&mut st, &[], &mut events);
        // The escort may sink her within the 20 minutes (it does at about 746 s); a lost
        // boat's row is no longer the player's.
        if !st.units[boat.index()].alive {
            break;
        }
        if k % 200 == 0 {
            let view = DebugView::capture(&st);
            assert_eq!(view.tick, st.tick);
            assert_eq!(view.player, Some(boat));
            check_against_state(&st, &view, boat, escort);
            hunted |= view
                .unit(escort)
                .is_some_and(|u| u.activity == Activity::Attacking && u.target == Some(boat));
        }
    }
    assert!(hunted, "the escort attacked the boat within 20 minutes");
}

#[test]
fn capturing_the_view_changes_nothing() {
    // 600 s with the view taken every tick against 600 s without: the same run.
    let run = |capture: bool| {
        let (mut st, _, _) = hunt();
        let mut events = Vec::new();
        for _ in 0..(600 * 20) {
            step(&mut st, &[], &mut events);
            if capture {
                let _ = DebugView::capture(&st);
            }
        }
        (Snapshot::capture(&st), events, DebugView::capture(&st))
    };
    let (a, b) = (run(false), run(true));
    assert_eq!(a.0, b.0);
    assert_eq!(a.1, b.1);
    assert_eq!(a.2, b.2);
}

#[test]
fn senses_and_labels() {
    let s = Senses {
        visual: true,
        sonar: true,
        ..Senses::default()
    };
    assert_eq!(s.label(), "vis+sonar");
    let lost = Senses {
        last_known: Some(DVec3::ZERO),
        ..Senses::default()
    };
    assert!(!lost.held());
    assert_eq!(lost.label(), "last known");
    assert_eq!(Senses::default().label(), "-");
    assert!(Detection::Tracking > Detection::Aware);
}
