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
fn land_is_looked_for_ahead_on_the_course() {
    // Land from x = 1500; the boat at the origin.
    let mut east = boat_at(0.0, Some(1500.0));
    assert!(!land_ahead(&east), "stopped: only 200 m ahead");
    let boat = east.player().unwrap();
    east.bodies[boat.index()].heading = std::f64::consts::FRAC_PI_2;
    east.bodies[boat.index()].speed = 7.0;
    assert!(land_ahead(&east), "200 m + 200 s x 7 m/s reaches the coast");
    east.bodies[boat.index()].speed = 4.0;
    assert!(!land_ahead(&east), "1000 m ahead: not yet");
    east.bodies[boat.index()].speed = 7.0;
    east.bodies[boat.index()].heading = 3.0 * std::f64::consts::FRAC_PI_2;
    assert!(!land_ahead(&east), "turned away: clear at once");
    assert!(!land_ahead(&boat_at(0.0, None)), "no floor known");
}

#[test]
fn land_holds_only_while_it_is_ahead() {
    let l = limits();
    let mut w = CompressionWatch::default();
    w.land(false);
    assert_eq!(w.ceiling(&l), None, "open sea");
    w.land(true);
    assert_eq!(w.ceiling(&l), Some(4), "land ahead: held");
    w.land(false);
    assert_eq!(w.ceiling(&l), None, "turned away: released at once");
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
fn being_hunted_holds_without_a_hold_time() {
    let l = limits();
    let mut w = CompressionWatch::default();
    w.hunted(true);
    assert_eq!(w.ceiling(&l), Some(32), "hunted: held");
    w.hunted(false);
    assert_eq!(w.ceiling(&l), None, "no hold time");
    w.prayed(true);
    assert_eq!(
        w.ceiling(&l),
        Some(l.pray_state),
        "hunted by an escort or depth-charged"
    );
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
    w.land(true);
    assert_eq!(w.ceiling(&l), Some(4), "not the other situations");
}

#[test]
fn the_lowest_ceiling_holds() {
    let l = limits();
    let mut w = CompressionWatch::default();
    w.land(true);
    w.hunted(true);
    assert_eq!(w.ceiling(&l), Some(4));
    w.set_damage_and_crew(true, false);
    assert_eq!(w.ceiling(&l), Some(1));
    w.set_damage_and_crew(false, true);
    assert_eq!(w.ceiling(&l), Some(1));
    w.set_damage_and_crew(false, false);
    w.land(false);
    assert_eq!(w.ceiling(&l), Some(32));
}

#[test]
fn the_check_reads_the_state_on_its_interval() {
    let l = limits();
    let mut state = boat_at(0.0, Some(3500.0));
    let boat = state.player().unwrap();
    state.bodies[boat.index()].heading = std::f64::consts::FRAC_PI_2;
    let mut w = CompressionWatch::default();
    assert_eq!(w.check(&state, &l), None, "clear");
    // Land moves in (a new floor), the next land check is 1 s later.
    state.set_seabed(Some(Arc::new(Coast(150.0))));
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
