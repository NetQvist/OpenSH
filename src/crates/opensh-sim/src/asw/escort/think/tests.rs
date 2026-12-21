//! A damaged escort leaves her hunt: a deck-gun round that wrecks her engine room ends her
//! pursuit at once and slows her.

use std::sync::Arc;

use super::*;
use crate::damage::flotation::{FloatBox, FloatPlan, FloatTable, Reach};
use crate::guns::data::AmmoDamage;
use crate::physics::params::HullRecord;
use crate::physics::{HullDims, Propulsion, ShipParams, SubmarineParams};
use crate::state::{Body, ClassParams, Side, UnitClass};

/// A destroyer's zones: a main zone fore and aft under the sea, two engine rooms amidships
/// (above the sea, so a wrecked one lets no water in), two screws and a rudder.
const CFG: &str = "[Zones List]\r\n0=Main\r\n1=NEEngineRoom\r\n2=Propellers\r\n3=Rudders\r\n\r\n\
    [Main]\r\nFlotability=40\r\nFloodingTime=600\r\nCritic Flotation=0.3\r\nHitPoints=100\r\n\r\n\
    [NEEngineRoom]\r\nFlotability=10\r\nFloodingTime=300\r\nCritic Flotation=0.3\r\nHitPoints=50\r\n\r\n\
    [Propellers]\r\nHitPoints=20\r\n\r\n\
    [Rudders]\r\nHitPoints=10\r\n";

/// Model space of [`plan`]: the forward engine room's centre.
pub(in crate::asw::escort) const FORE_ENGINES: DVec3 = DVec3::new(0.0, 1.5, -6.0);

/// Her plan (model space, −z forward).
fn plan() -> FloatPlan {
    let t = FloatTable::parse(CFG.as_bytes());
    let b = |zone, centre: DVec3, half: [f64; 3], afloat| FloatBox {
        zone,
        centre,
        half: DVec3::from(half),
        armour: None,
        afloat,
    };
    FloatPlan {
        boxes: vec![
            b(0, DVec3::new(0.0, -1.0, -30.0), [4.5, 2.0, 15.0], true),
            b(0, DVec3::new(0.0, -1.0, 30.0), [4.5, 2.0, 15.0], true),
            b(1, FORE_ENGINES, [4.5, 1.0, 5.0], true),
            b(1, DVec3::new(0.0, 1.5, 6.0), [4.5, 1.0, 5.0], true),
            b(2, DVec3::new(-1.5, -2.5, 44.0), [1.0, 1.0, 2.0], false),
            b(2, DVec3::new(1.5, -2.5, 44.0), [1.0, 1.0, 2.0], false),
            b(3, DVec3::new(0.0, -1.5, 47.0), [0.3, 1.5, 1.0], false),
        ],
        zones: t.zones,
        hull_points: 300.0,
        reach: Reach::default(),
        penetration: t.penetration,
        seam: None,
    }
}

/// Spawns a destroyer (98 m, 1 500 t, 40 000 hp for 36 kt, two screws, a K-gun) at `at`
/// heading north at 15 m/s, with [`plan`]'s zones.
pub(in crate::asw::escort) fn destroyer(state: &mut SimState, at: DVec3) -> UnitId {
    let class = state.add_class(UnitClass {
        name: "destroyer".into(),
        model: String::new(),
        params: ClassParams::Ship(ShipParams {
            hull: HullDims {
                length: 98.0,
                beam: 9.8,
                draught: 3.2,
            },
            mass: 1.5e6,
            propulsion: Propulsion {
                max_speed: 36.0 * KNOT,
                power: 40_000.0 * 745.7,
                rpm: 350.0,
            },
            unit_type: 4,
            propellers: Some(2),
            hull_record: Some(HullRecord {
                hit_points: 300.0,
                ..HullRecord::DEFAULT
            }),
            ..ShipParams::default()
        }),
    });
    let body = Body {
        position: at,
        speed: 15.0,
        ..Body::default()
    };
    let id = state.spawn("dd", UnitKind::Ship, Side::Allies, class, false, body);
    let plan = plan();
    state.damage.fit_flotation(id, Some(&plan));
    state.damage.keel.set_plan(id, Some(Arc::new(plan)));
    state.asw.rows[id.index()]
        .launchers
        .push(Launcher::stock_thrower());
    id
}

/// A boat 2 km ahead of the origin at periscope depth.
fn boat(state: &mut SimState) -> UnitId {
    let class = state.add_class(UnitClass {
        name: "boat".into(),
        model: String::new(),
        params: ClassParams::Submarine(SubmarineParams::default()),
    });
    let body = Body {
        position: DVec3::new(0.0, -12.0, -2000.0),
        ..Body::default()
    };
    state.spawn("boat", UnitKind::Submarine, Side::Axis, class, false, body)
}

/// A deck-gun round (an 88 mm high-explosive's 60 effect units, no reach of its own) bursting
/// in model-space `at` of `unit`.
pub(in crate::asw::escort) fn deck_gun_hit(
    state: &mut SimState,
    unit: UnitId,
    at: DVec3,
    events: &mut Vec<SimEvent>,
) {
    let record = AmmoDamage {
        min_effect: 60.0,
        max_effect: 60.0,
        penetration: 40.0,
        min_radius: 0.0,
        max_radius: 0.0,
    };
    let position = crate::fire::world_position(&state.bodies[unit.index()], at);
    let charge = state.damage.scale.charge(60.0);
    crate::damage::shell_hit_record(state, unit, position, charge, &record, events);
}

/// Runs the simulation for `seconds`.
fn run(state: &mut SimState, seconds: f64, events: &mut Vec<SimEvent>) {
    for _ in 0..(seconds / DT).round() as usize {
        crate::step(state, &[], events);
    }
}

#[test]
fn wrecking_a_destroyers_engine_room_by_a_deck_gun_hit_stops_her_pursuit() {
    let mut state = SimState::new(11);
    let dd = destroyer(&mut state, DVec3::ZERO);
    let boat = boat(&mut state);
    let tick = state.tick;
    let row = &mut state.asw.rows[dd.index()];
    row.force_hunt(boat, DVec3::new(0.0, 0.0, -2000.0));
    row.fix_at = Some(tick);
    row.plan_since = tick;
    let mut events = Vec::new();
    run(&mut state, 2.0, &mut events);
    let hunting = |s: &SimState| {
        s.asw
            .escort(dd)
            .is_some_and(|v| v.mode != EscortMode::Patrol)
    };
    assert!(hunting(&state), "she pursues the boat");
    assert!(!state.damage.ship_damaged(dd));
    assert_eq!(state.damage.speed_factor(dd), 1.0);

    let from = events.len();
    deck_gun_hit(&mut state, dd, FORE_ENGINES, &mut events);
    run(&mut state, 1.0, &mut events);
    // The forward engine room is wrecked: her first screw stands, no water came in.
    let m = state.damage.ship_machinery(dd);
    assert_eq!(m.screws[0].engine, 1.0, "{m:?}");
    assert_eq!(m.screws[1].engine, 0.0);
    assert_eq!(state.damage.flooding(dd), 0.0);
    assert!(state.damage.ship_damaged(dd));
    // She gave up the hunt at once, cleanly: no partner, no run, no alarm waiting.
    assert!(!hunting(&state), "her pursuit ends");
    assert!(
        events[from..]
            .iter()
            .any(|e| matches!(e.kind, SimEventKind::EscortGaveUp { escort } if escort == dd))
    );
    let row = &state.asw.rows[dd.index()];
    assert!(row.partner.is_none() && row.run.is_none() && row.queued_alarm.is_none());
    // One screw of two turning: the revolutions of half the power.
    let share = state.damage.speed_factor(dd);
    assert!((share - 0.5f64.cbrt()).abs() < 1e-9, "{share}");

    // Damaged, she takes no hunt again: an alarm is dropped, no plan finds her free.
    state.asw.rows[dd.index()].alarm = Some(DVec3::new(0.0, 0.0, -2000.0));
    run(&mut state, 1.0, &mut events);
    assert!(!hunting(&state));
    assert!(free_of(&state, Group::Alone(dd)).is_empty());

    // The after engine room wrecked too: she loses all way.
    deck_gun_hit(&mut state, dd, DVec3::new(0.0, 1.5, 6.0), &mut events);
    run(&mut state, 1.0, &mut events);
    assert_eq!(state.damage.speed_factor(dd), 0.0);
    let v0 = state.bodies[dd.index()].speed;
    run(&mut state, 60.0, &mut events);
    let v1 = state.bodies[dd.index()].speed;
    assert!(v1 < 0.5 * v0, "she slows: {v0:.2} -> {v1:.2} m/s");
}

#[test]
fn a_wrecked_rudder_or_propeller_also_ends_the_hunt() {
    for at in [DVec3::new(0.0, -1.5, 47.0), DVec3::new(1.5, -2.5, 44.0)] {
        let mut state = SimState::new(12);
        let dd = destroyer(&mut state, DVec3::ZERO);
        let boat = boat(&mut state);
        let tick = state.tick;
        let row = &mut state.asw.rows[dd.index()];
        row.force_hunt(boat, DVec3::new(0.0, 0.0, -2000.0));
        row.fix_at = Some(tick);
        // Her parts' boxes take only a blast: wreck them by hand.
        let k = state
            .damage
            .keel
            .plan(dd)
            .unwrap()
            .boxes
            .iter()
            .position(|b| b.centre == at)
            .unwrap();
        state.damage.flotation_zones_mut(dd)[k].wreck = 0.4;
        let mut events = Vec::new();
        run(&mut state, 0.5, &mut events);
        assert!(state.damage.ship_damaged(dd));
        assert_eq!(state.damage.flooding(dd), 0.0);
        assert_eq!(
            state.asw.escort(dd).map(|v| v.mode),
            Some(EscortMode::Patrol),
            "{at}"
        );
        // Her engines are whole: her speed share is.
        assert_eq!(state.damage.speed_factor(dd), 1.0);
    }
}
