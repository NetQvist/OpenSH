use super::*;
use opensh_sim::physics::ShipParams;
use opensh_sim::seabed::SeabedSource;
use opensh_sim::state::ClassParams;
use opensh_sim::{Body, Command, Order, Side, UnitClass, UnitKind, step as sim_step};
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
fn the_hunted_state_holds_the_data_pray_state() {
    // A data set's own `PrayState` (not the default 8) is the ceiling.
    let l = CompressionLimits {
        pray_state: 6,
        ..limits()
    };
    let mut w = CompressionWatch::default();
    w.player_hunted(true);
    assert_eq!(w.ceiling(&l), Some(6), "hunted: capped at PrayState");
    w.player_hunted(false);
    assert_eq!(w.ceiling(&l), None, "no hold time");
    // The enemy holding the boat keeps its own `HunterState` ceiling.
    w.hunted(true);
    assert_eq!(w.ceiling(&l), Some(32));
    w.player_hunted(true);
    assert_eq!(w.ceiling(&l), Some(6), "the lower one holds");
}

#[test]
fn a_damaged_dived_boat_with_a_hostile_near_is_capped_at_pray_state() {
    let l = CompressionLimits {
        pray_state: 6,
        ..limits()
    };
    let mut state = SimState::new(5);
    let boat = state.add_class(UnitClass {
        name: "Boat".into(),
        model: "boat.dat".into(),
        params: ClassParams::Submarine(opensh_sim::physics::SubmarineParams::default()),
    });
    let ship = state.add_class(UnitClass {
        name: "Ship".into(),
        model: "ship.dat".into(),
        params: ClassParams::Ship(ShipParams::default()),
    });
    let mut dived = Body::default();
    dived.position.y = -20.0;
    let player = state.spawn("boat", UnitKind::Submarine, Side::Axis, boat, true, dived);
    let mut far = Body::default();
    far.position.x = 4000.0;
    state.spawn("merchant", UnitKind::Ship, Side::Allies, ship, false, far);
    let mut w = CompressionWatch::default();
    assert_eq!(w.check(&state, &l), None, "unknown and no damage");
    assert!(state.damage.script_damage(player, 0.1));
    w.reset();
    assert_eq!(w.check(&state, &l), Some(6), "damaged, a hostile at 4 km");
}

#[test]
fn contacts_hold_nothing_they_cut_once() {
    let mut l = limits();
    let mut w = CompressionWatch::default();
    assert_eq!(
        w.ceiling(&l),
        None,
        "a new contact is an event, not a ceiling"
    );
    l.minimum = Some(128);
    l.minimum_on = true;
    assert_eq!(w.ceiling(&l), None, "the minimum has nothing to lift");
    w.land(true);
    assert_eq!(w.ceiling(&l), Some(4), "the other situations still hold");
}

#[test]
fn the_transit_levels_are_free_only_while_nothing_calls_for_attention() {
    let on = CompressionLimits {
        transit: true,
        ..limits()
    };
    let mut w = CompressionWatch::default();
    assert_eq!(w.transit_ceiling(&on), None, "open sea, no contact");
    assert_eq!(w.held(&on), None);
    // Without the switch the data's maximum holds whatever the situation.
    assert_eq!(w.transit_ceiling(&limits()), Some(1024));
    assert_eq!(w.held(&limits()), Some(1024));
    // A contact held: the data's maximum, the data's levels stay free.
    w.contact(true);
    assert_eq!(w.transit_ceiling(&on), Some(1024));
    assert_eq!(w.ceiling(&on), None, "a contact holds no data level");
    assert_eq!(w.held(&on), Some(1024));
    w.contact(false);
    // Every situation holds its own level, the transit levels with it.
    w.land(true);
    assert_eq!(w.transit_ceiling(&on), Some(1024));
    assert_eq!(w.held(&on), Some(4), "land ahead: LandProximity");
    w.land(false);
    w.hunted(true);
    assert_eq!(w.held(&on), Some(32), "detected: HunterState");
    w.hunted(false);
    w.player_hunted(true);
    assert_eq!(w.held(&on), Some(on.pray_state), "hunted: PrayState");
    w.player_hunted(false);
    w.set_damage_and_crew(true, false);
    assert_eq!(w.held(&on), Some(1), "damage going on: CriticalDamage");
    w.set_damage_and_crew(false, false);
    assert_eq!(w.held(&on), None, "nothing holds once it all ends");
}

#[test]
fn a_lone_boat_holds_no_contact() {
    assert!(!contact_held(&boat_at(0.0, None)));
    assert!(!contact_held(&SimState::new(1)), "no boat");
    let on = CompressionLimits {
        transit: true,
        ..limits()
    };
    let mut w = CompressionWatch::default();
    assert_eq!(w.check(&boat_at(0.0, None), &on), None);
    assert_eq!(w.held(&on), None);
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
