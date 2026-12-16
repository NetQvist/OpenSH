use super::*;
use opensh_sim::physics::ShipParams;
use opensh_sim::seabed::SeabedSource;
use opensh_sim::state::ClassParams;
use opensh_sim::{Body, Command, Order, UnitClass, step as sim_step};
use std::sync::Arc;

/// Land east of `x = coast`, deep water west of it.
#[derive(Debug)]
struct Coast(f64);

impl SeabedSource for Coast {
    fn depth_at(&self, x: f64, _z: f64) -> Option<f64> {
        Some(if x >= self.0 { -10.0 } else { 100.0 })
    }
}

fn limits() -> CompressionLimits {
    CompressionLimits {
        land_proximity: 4,
        hunter_state: 32,
        enemy_detected: 8,
        air_enemy_detected: 1,
        critical_damage: 1,
        crew_efficiency: 1,
        ..CompressionLimits::default()
    }
}

fn boat_at(x: f64, coast: Option<f64>) -> SimState {
    let mut state = SimState::new(5);
    let class = state.add_class(UnitClass {
        name: "Boat".into(),
        model: "boat.dat".into(),
        params: ClassParams::Ship(ShipParams::default()),
    });
    let mut body = Body::default();
    body.position.x = x;
    state.spawn("boat", UnitKind::Ship, Side::Axis, class, true, body);
    if let Some(c) = coast {
        state.set_seabed(Some(Arc::new(Coast(c))));
    }
    state
}

#[test]
fn land_distance_finds_the_nearest_ring() {
    assert_eq!(land_distance(&boat_at(0.0, Some(1500.0))), Some(LAND_RANGE));
    assert_eq!(land_distance(&boat_at(0.0, Some(800.0))), Some(1000.0));
    assert_eq!(land_distance(&boat_at(0.0, Some(0.0))), Some(0.0));
    assert_eq!(land_distance(&boat_at(0.0, Some(5000.0))), None);
    assert_eq!(land_distance(&boat_at(0.0, None)), None);
}

#[test]
fn land_holds_the_ceiling_until_it_clears() {
    let l = limits();
    let mut w = CompressionWatch::default();
    w.land(None);
    assert_eq!(w.ceiling(&l), None, "open sea");
    w.land(Some(LAND_CLEAR_RANGE));
    assert_eq!(w.ceiling(&l), None, "beyond the range: not yet");
    w.land(Some(1000.0));
    assert_eq!(w.ceiling(&l), Some(4), "inside: held");
    w.land(Some(2500.0));
    assert_eq!(w.ceiling(&l), Some(4), "between the ranges: still held");
    w.land(None);
    assert_eq!(w.ceiling(&l), None, "cleared: released");
}

#[test]
fn starting_in_port_is_held_at_once() {
    let l = limits();
    let mut w = CompressionWatch::default();
    let state = boat_at(0.0, Some(0.0));
    assert_eq!(w.check(&state, &l), Some(4), "the first check holds");
    w.reset();
    assert_eq!(w.ceiling(&l), None, "a load forgets");
    assert_eq!(w.check(&state, &l), Some(4), "and holds again");
}

#[test]
fn being_hunted_holds_until_a_quiet_spell() {
    let l = limits();
    let mut w = CompressionWatch::default();
    let t = |s: u64| Tick(s * u64::from(TICKS_PER_SECOND));
    w.hunted(t(0), false);
    assert_eq!(w.ceiling(&l), None);
    w.hunted(t(10), true);
    assert_eq!(w.ceiling(&l), Some(32), "hunted: held");
    w.hunted(t(20), false);
    assert_eq!(w.ceiling(&l), Some(32), "lost briefly: still held");
    w.hunted(t(10 + 121), false);
    assert_eq!(w.ceiling(&l), None, "quiet for long enough: released");
}

#[test]
fn contacts_hold_while_held_and_the_minimum_lifts_them() {
    let mut l = limits();
    let mut w = CompressionWatch::default();
    w.contacts(true, false);
    assert_eq!(w.ceiling(&l), Some(8), "a ship contact");
    w.contacts(true, true);
    assert_eq!(w.ceiling(&l), Some(1), "an aircraft: real time");
    w.contacts(false, false);
    assert_eq!(w.ceiling(&l), None, "lost: released");
    l.minimum = Some(128);
    l.minimum_on = true;
    w.contacts(true, true);
    assert_eq!(w.ceiling(&l), Some(128), "the minimum lifts the contacts");
    w.land(Some(0.0));
    assert_eq!(w.ceiling(&l), Some(4), "not the other situations");
}

#[test]
fn the_lowest_ceiling_holds() {
    let l = limits();
    let mut w = CompressionWatch::default();
    w.land(Some(0.0));
    w.hunted(Tick(0), true);
    assert_eq!(w.ceiling(&l), Some(4));
    w.set_damage_and_crew(true, false);
    assert_eq!(w.ceiling(&l), Some(1));
    w.set_damage_and_crew(false, true);
    assert_eq!(w.ceiling(&l), Some(1));
    w.set_damage_and_crew(false, false);
    w.land(None);
    assert_eq!(w.ceiling(&l), Some(32));
}

#[test]
fn the_check_reads_the_state_on_its_interval() {
    let l = limits();
    let mut state = boat_at(0.0, Some(3500.0));
    let mut w = CompressionWatch::default();
    assert_eq!(w.check(&state, &l), None, "clear");
    // Land moves in (a new floor), the next land check is 10 s later.
    state.set_seabed(Some(Arc::new(Coast(1500.0))));
    let mut events = Vec::new();
    let mut held = None;
    for _ in 0..LAND_CHECK_SECONDS * u64::from(TICKS_PER_SECOND) {
        sim_step(&mut state, &[], &mut events);
        held = w.check(&state, &l);
    }
    assert_eq!(held, Some(4));
}

#[test]
fn a_fresh_boat_is_neither_damaged_nor_worn_out() {
    let state = boat_at(0.0, None);
    assert!(!critical_damage(&state));
    assert!(!crew_exhausted(&state));
    assert_eq!(player_contacts(&state), (false, false));
}

#[test]
fn the_watch_does_not_change_the_run() {
    let l = limits();
    let run = |watch: bool| {
        let mut state = boat_at(0.0, Some(1200.0));
        let boat = state.player().unwrap();
        let mut w = CompressionWatch::default();
        let mut events = Vec::new();
        let orders = [Order {
            unit: boat,
            command: Command::Speed(5.0),
        }];
        for i in 0..2000 {
            let o: &[Order] = if i == 0 { &orders } else { &[] };
            sim_step(&mut state, o, &mut events);
            if watch {
                w.check(&state, &l);
            }
        }
        (state.bodies[boat.index()], events.len())
    };
    let (a, b) = (run(false), run(true));
    assert_eq!(format!("{a:?}"), format!("{b:?}"));
}
