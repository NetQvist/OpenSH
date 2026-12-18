//! Aircraft against ships and aircraft, and with escorts: bombers bomb hostile ships,
//! depth charges are kept for boats, fighters chase hostile aircraft whose gunners fire
//! back, a sighting sends escorts to the boat, a carrier's aircraft searches where its
//! escorts hunt (synthetic scenarios, no data).

use crate::common::boat_class;
use std::sync::Arc;

use glam::DVec3;
use opensh_sim::air::{AirMode, AirRoute, AirWaypoint, AircraftParams, StoreParams};
use opensh_sim::asw::{self, EscortMode};
use opensh_sim::guns::GunParams;
use opensh_sim::physics::{HullDims, KNOT, ShipParams};
use opensh_sim::state::ClassParams;
use opensh_sim::{
    Body, Command, Order, Side, SimEvent, SimEventKind, SimState, UnitClass, UnitId, UnitKind, step,
};

/// An aircraft class of cfg `UnitType` `unit_type` (300 fighter, 301 bomber, 304 patrol)
/// on the stand-in patrol aircraft's numbers, top speed `knots`.
fn plane_class(unit_type: i32, knots: f64) -> UnitClass {
    let stand_in = AircraftParams::stand_in_patrol();
    UnitClass {
        name: format!("plane {unit_type}"),
        model: String::new(),
        params: ClassParams::Aircraft(AircraftParams {
            unit_type,
            max_speed: knots * KNOT,
            cruise_speed: 0.7 * knots * KNOT,
            radius: 1_000_000.0,
            ..stand_in
        }),
    }
}

fn ship_class() -> UnitClass {
    UnitClass {
        name: "freighter".into(),
        model: String::new(),
        params: ClassParams::Ship(ShipParams {
            hull: HullDims {
                length: 130.0,
                beam: 17.0,
                draught: 7.0,
            },
            mass: 8.0e6,
            ..Default::default()
        }),
    }
}

/// A 250 kg bomb: contact-fused, otherwise the stock air depth charge's numbers.
fn bomb() -> StoreParams {
    StoreParams {
        name: "Bomb250Kg".into(),
        contact_fuse: true,
        ..StoreParams::stock_air_depth_charge()
    }
}

struct World {
    state: SimState,
    events: Vec<SimEvent>,
}

impl World {
    fn new(seed: u64) -> Self {
        Self {
            state: SimState::new(seed),
            events: Vec::new(),
        }
    }

    fn add(
        &mut self,
        class: UnitClass,
        kind: UnitKind,
        side: Side,
        player: bool,
        body: Body,
    ) -> UnitId {
        let c = self.state.add_class(class);
        self.state.spawn("unit", kind, side, c, player, body)
    }

    /// An aircraft at `at` (y = height) heading `heading_deg` at 60 m/s.
    fn plane(
        &mut self,
        unit_type: i32,
        knots: f64,
        side: Side,
        at: DVec3,
        heading_deg: f64,
    ) -> UnitId {
        self.add(
            plane_class(unit_type, knots),
            UnitKind::Aircraft,
            side,
            false,
            Body {
                position: at,
                heading: heading_deg.to_radians(),
                speed: 60.0,
                ..Body::default()
            },
        )
    }

    fn step(&mut self, orders: &[Order]) {
        step(&mut self.state, orders, &mut self.events);
    }

    fn run_until(&mut self, seconds: f64, f: impl Fn(&World) -> bool) -> Option<f64> {
        let start = self.state.tick.seconds();
        for _ in 0..(seconds * 20.0).round() as u64 {
            self.step(&[]);
            if f(self) {
                return Some(self.state.tick.seconds() - start);
            }
        }
        None
    }

    fn count(&self, f: impl Fn(&SimEventKind) -> bool) -> usize {
        self.events.iter().filter(|e| f(&e.kind)).count()
    }

    /// A surfaced boat (Axis, the player) at `at` heading east at 5 kn.
    fn boat(&mut self, at: DVec3) -> UnitId {
        let boat = self.add(
            boat_class(),
            UnitKind::Submarine,
            Side::Axis,
            true,
            Body {
                position: at,
                heading: 90f64.to_radians(),
                speed: 5.0 * KNOT,
                ..Body::default()
            },
        );
        self.step(&[Order {
            unit: boat,
            command: Command::Speed(5.0 * KNOT),
        }]);
        boat
    }
}

#[test]
fn a_bomber_bombs_a_hostile_ship() {
    // Each run's stick shares one aiming error across the line (20 m against a 17 m beam):
    // some sticks straddle, some fall beside her, where the bombs burst in the water.
    let mut hits = 0;
    let mut damaged = 0;
    let runs = 8;
    for seed in 0..runs {
        let mut w = World::new(seed);
        let ship = w.add(
            ship_class(),
            UnitKind::Ship,
            Side::Axis,
            false,
            Body::default(),
        );
        let plane = w.plane(
            301,
            240.0,
            Side::Allies,
            DVec3::new(0.0, 300.0, -6000.0),
            180.0,
        );
        w.state.air.set_stores(plane, vec![bomb(); 4]);
        let released = w.run_until(400.0, |w| {
            w.count(
                |k| matches!(k, SimEventKind::StoreReleased { aircraft, .. } if *aircraft == plane),
            ) > 0
        });
        assert!(
            released.is_some(),
            "seed {seed}: the bomber runs in on the ship and releases"
        );
        assert_eq!(w.state.air.view(plane).and_then(|v| v.target), Some(ship));
        w.run_until(60.0, |_| false);
        hits += w.count(|k| matches!(k, SimEventKind::StoreHit { target, .. } if *target == ship));
        damaged += usize::from(
            w.count(|k| matches!(k, SimEventKind::Damaged { unit, .. } if *unit == ship)) > 0,
        );
        // Bombs strike the hull; nothing went into the water as a charge for the ship.
        assert_eq!(
            w.count(|k| matches!(k, SimEventKind::DepthChargeLaunched { .. }))
                + w.count(|k| matches!(k, SimEventKind::StoreHit { .. })),
            w.count(|k| matches!(k, SimEventKind::StoreReleased { .. }))
        );
    }
    eprintln!("{hits} bombs struck the ship in {runs} attacks; damaged in {damaged}");
    assert!(hits > 0, "some bombs strike the ship");
    assert!(damaged > 0, "the ship is damaged");
}

#[test]
fn depth_charges_are_kept_for_boats_not_dropped_on_ships() {
    let mut w = World::new(1);
    let ship = w.add(
        ship_class(),
        UnitKind::Ship,
        Side::Axis,
        false,
        Body::default(),
    );
    let plane = w.plane(
        304,
        190.0,
        Side::Allies,
        DVec3::new(0.0, 300.0, -6000.0),
        180.0,
    );
    w.state
        .air
        .set_stores(plane, vec![StoreParams::stock_air_depth_charge(); 6]);
    w.run_until(400.0, |_| false);
    assert_eq!(
        w.count(|k| matches!(k, SimEventKind::StoreReleased { .. })),
        0
    );
    assert_ne!(w.state.air.view(plane).and_then(|v| v.target), Some(ship));
    assert_eq!(w.state.air.view(plane).map(|v| v.stores), Some(6));
}

#[test]
fn a_bomber_with_both_prefers_the_ship_and_a_patrol_aircraft_the_boat() {
    for (unit_type, wanted_ship) in [(301, true), (304, false)] {
        let mut w = World::new(2);
        let ship = w.add(
            ship_class(),
            UnitKind::Ship,
            Side::Axis,
            false,
            Body {
                position: DVec3::new(-1500.0, 0.0, 0.0),
                ..Body::default()
            },
        );
        let boat = w.boat(DVec3::new(1500.0, 0.0, 0.0));
        let plane = w.plane(
            unit_type,
            200.0,
            Side::Allies,
            DVec3::new(0.0, 300.0, -8000.0),
            180.0,
        );
        w.state.air.set_stores(
            plane,
            vec![bomb(), bomb(), StoreParams::stock_air_depth_charge()],
        );
        let t = w.run_until(300.0, |w| {
            w.state
                .air
                .view(plane)
                .is_some_and(|v| v.mode == AirMode::Attack)
        });
        assert!(t.is_some(), "type {unit_type} attacks");
        let target = w.state.air.view(plane).and_then(|v| v.target);
        assert_eq!(
            target,
            Some(if wanted_ship { ship } else { boat }),
            "type {unit_type}"
        );
    }
}

#[test]
fn a_fighter_chases_a_hostile_bomber_and_its_gunners_fire_back() {
    let mut damaged = 0;
    let mut defended = 0;
    let runs = 4;
    for seed in 0..runs {
        let mut w = World::new(seed);
        // An Allied patrol bomber heading north at 300 m, an Axis fighter 3 km behind it.
        let bomber = w.plane(304, 190.0, Side::Allies, DVec3::new(0.0, 300.0, 0.0), 0.0);
        let fighter = w.plane(300, 330.0, Side::Axis, DVec3::new(0.0, 300.0, 3000.0), 0.0);
        w.state.air.set_stores(bomber, Vec::new());
        w.state.air.set_stores(fighter, Vec::new());
        for id in [bomber, fighter] {
            w.state
                .guns
                .set_mounts(id, vec![Arc::new(GunParams::stand_in_flak())]);
        }
        let t = w.run_until(120.0, |w| {
            w.state.air.view(fighter).and_then(|v| v.target) == Some(bomber)
        });
        assert!(t.is_some(), "seed {seed}: the fighter goes for the bomber");
        w.run_until(240.0, |w| !w.state.units[bomber.index()].alive);
        let fired = w.count(|k| {
            matches!(k, SimEventKind::GunFired { unit, target: Some(t), .. } if *unit == fighter && *t == bomber)
        });
        assert!(fired > 0, "seed {seed}: the fighter fires at the bomber");
        damaged += usize::from(
            w.count(|k| matches!(k, SimEventKind::AircraftDamaged { unit, .. } if *unit == bomber))
                > 0,
        );
        defended += usize::from(
            w.count(|k| {
                matches!(k, SimEventKind::GunFired { unit, target: Some(t), .. } if *unit == bomber && *t == fighter)
            }) > 0,
        );
    }
    eprintln!("bomber hit in {damaged}/{runs}, its gunners fired in {defended}/{runs}");
    assert!(damaged > 0, "the fighter's rounds strike");
    assert!(defended > 0, "the bomber's gunners fire at the fighter");
}

#[test]
fn a_bomber_does_not_chase_aircraft() {
    let mut w = World::new(3);
    let bomber = w.plane(301, 240.0, Side::Allies, DVec3::new(0.0, 300.0, 0.0), 0.0);
    w.plane(304, 190.0, Side::Axis, DVec3::new(0.0, 300.0, -3000.0), 0.0);
    w.state.air.set_stores(bomber, vec![bomb(); 2]);
    w.state
        .guns
        .set_mounts(bomber, vec![Arc::new(GunParams::stand_in_flak())]);
    w.run_until(120.0, |_| false);
    assert_eq!(
        w.state.air.view(bomber).map(|v| v.mode),
        Some(AirMode::Patrol)
    );
}

/// An Allied escort (corvette stand-in) at `at` heading north, stopped.
fn escort(w: &mut World, at: DVec3) -> UnitId {
    w.add(
        asw::stand_in_escort_class(),
        UnitKind::Ship,
        Side::Allies,
        false,
        Body {
            position: at,
            ..Body::default()
        },
    )
}

#[test]
fn an_aircraft_sighting_sends_escorts_to_the_boat() {
    let run = |with_plane: bool| {
        let mut w = World::new(4);
        let boat = w.boat(DVec3::ZERO);
        // Beyond the escort's own sight of a surfaced boat.
        let e = escort(&mut w, DVec3::new(0.0, 0.0, -28_000.0));
        if with_plane {
            let plane = w.plane(
                304,
                190.0,
                Side::Allies,
                DVec3::new(0.0, 300.0, -5000.0),
                180.0,
            );
            // Unarmed: it only reports what it sees.
            w.state.air.set_stores(plane, Vec::new());
        }
        w.run_until(60.0, |w| {
            w.state
                .asw
                .escort(e)
                .is_some_and(|v| v.mode != EscortMode::Patrol)
        });
        let v = w.state.asw.escort(e).expect("escort row");
        let boat_at = w.state.bodies[boat.index()].position;
        (
            v.mode,
            (v.datum - DVec3::new(boat_at.x, 0.0, boat_at.z)).length(),
        )
    };
    let (mode, off) = run(true);
    assert_eq!(
        mode,
        EscortMode::Investigate,
        "the escort runs to the sighting"
    );
    assert!(off < 500.0, "datum {off:.0} m from the boat");
    let (mode, _) = run(false);
    assert_eq!(
        mode,
        EscortMode::Patrol,
        "without the aircraft the escort knows nothing"
    );
}

#[test]
fn a_carriers_aircraft_searches_where_its_escorts_hunt() {
    let run = |with_escort: bool| {
        let mut w = World::new(5);
        let boat = w.boat(DVec3::ZERO);
        let e = with_escort.then(|| escort(&mut w, DVec3::new(0.0, 0.0, -2000.0)));
        if let Some(e) = e {
            // The escort sees the surfaced boat 2 km off and hunts her.
            let t = w.run_until(120.0, |w| {
                w.state
                    .asw
                    .escort(e)
                    .is_some_and(|v| v.mode != EscortMode::Patrol)
            });
            assert!(t.is_some(), "the escort hunts the boat");
        }
        // She dives deep: nothing for an aircraft to see.
        w.step(&[Order {
            unit: boat,
            command: Command::Depth(80.0),
        }]);
        w.run_until(120.0, |_| false);
        let carrier = w.add(
            ship_class(),
            UnitKind::Ship,
            Side::Allies,
            false,
            Body {
                position: DVec3::new(0.0, 0.0, -20_000.0),
                ..Body::default()
            },
        );
        let plane = w.plane(
            303,
            240.0,
            Side::Allies,
            DVec3::new(0.0, 300.0, -20_000.0),
            0.0,
        );
        w.state.air.set_carrier(plane, carrier);
        w.state
            .air
            .set_stores(plane, vec![StoreParams::stock_air_depth_charge(); 4]);
        // Its patrol leads north, away from the boat.
        w.state.air.set_route(
            plane,
            AirRoute {
                waypoints: vec![AirWaypoint {
                    position: DVec3::new(0.0, 300.0, -80_000.0),
                    speed: None,
                    jump: None,
                }],
                remove_at_end: false,
            },
        );
        w.run_until(120.0, |_| false);
        let hunting = e.and_then(|e| w.state.asw.escort(e)).map(|v| v.mode);
        let p = w.state.bodies[plane.index()].position;
        (hunting, DVec3::new(p.x, 0.0, p.z).length())
    };
    let (mode, near) = run(true);
    assert!(
        mode.is_some_and(|m| m != EscortMode::Patrol),
        "the escort still hunts: {mode:?}"
    );
    let (_, far) = run(false);
    eprintln!("aircraft {near:.0} m from the boat with an escort hunting, {far:.0} m without");
    assert!(
        near + 5000.0 < far,
        "it flies to the escort's datum: {near:.0} vs {far:.0}"
    );
}

#[test]
fn deterministic() {
    let run = || {
        let mut w = World::new(9);
        w.add(
            ship_class(),
            UnitKind::Ship,
            Side::Axis,
            false,
            Body::default(),
        );
        let bomber = w.plane(
            301,
            240.0,
            Side::Allies,
            DVec3::new(0.0, 300.0, -6000.0),
            180.0,
        );
        let fighter = w.plane(
            300,
            330.0,
            Side::Axis,
            DVec3::new(0.0, 300.0, -3000.0),
            180.0,
        );
        w.state.air.set_stores(bomber, vec![bomb(); 4]);
        w.state.air.set_stores(fighter, Vec::new());
        for id in [bomber, fighter] {
            w.state
                .guns
                .set_mounts(id, vec![Arc::new(GunParams::stand_in_flak())]);
        }
        w.run_until(300.0, |_| false);
        format!("{:?}", w.events)
    };
    assert_eq!(run(), run());
}

/// An aircraft torpedo: the GWX `AirTorpedo` record's numbers (100–200, AP 15),
/// running `range` m; `homing` an acoustic one.
fn air_torpedo(homing: bool) -> StoreParams {
    let damage = opensh_sim::guns::AmmoDamage {
        min_effect: 100.0,
        max_effect: 200.0,
        penetration: 15.0,
        min_radius: 0.5,
        max_radius: 20.0,
    };
    StoreParams {
        name: "AirTorpedo".into(),
        contact_fuse: false,
        damage: Some(damage),
        torpedo: Some(opensh_sim::air::AirTorpedo {
            damage,
            homing,
            range: 4000.0,
        }),
        ..StoreParams::stock_air_depth_charge()
    }
}

/// A stopped ship heading north at the origin and a torpedo bomber 6 km east of her at
/// 300 m, heading west, with one straight-running torpedo.
fn torpedo_run(seed: u64) -> (World, UnitId, UnitId) {
    let mut w = World::new(seed);
    let ship = w.add(
        ship_class(),
        UnitKind::Ship,
        Side::Axis,
        false,
        Body::default(),
    );
    let plane = w.plane(
        303,
        200.0,
        Side::Allies,
        DVec3::new(6000.0, 300.0, 0.0),
        270.0,
    );
    w.state.air.set_stores(plane, vec![air_torpedo(false)]);
    (w, ship, plane)
}

#[test]
fn a_torpedo_bomber_drops_low_and_its_torpedo_runs_into_the_ship() {
    let runs = 6;
    let mut hits = 0;
    for seed in 0..runs {
        let (mut w, ship, plane) = torpedo_run(seed);
        let mut lowest = f64::MAX;
        let dropped = w.run_until(400.0, |w| {
            w.count(|k| matches!(k, SimEventKind::AirTorpedoDropped { .. })) > 0
        });
        assert!(dropped.is_some(), "seed {seed}: the torpedo is dropped");
        lowest = lowest.min(w.state.bodies[plane.index()].position.y);
        // The torpedo goes as a bomb does (twoteam/behaviour_spec_two_team.md 11.5 (A): no
        // lower drop height, the floor the larger of 50 m and the aircraft's `min_height`;
        // let go only with the ship within the larger of 3 s of flight and 250 m). Dropped
        // over her, it may strike the hull as it falls instead of running.
        assert!(
            lowest >= 49.0,
            "seed {seed}: above the floor, at {lowest:.0} m"
        );
        let gate = (3.0 * w.state.bodies[plane.index()].speed).max(250.0);
        if let Some(run) = w.state.air.torpedo_runs().first().copied() {
            let range = run.position.x.hypot(run.position.z);
            eprintln!("seed {seed}: dropped at {lowest:.0} m, in at {range:.0} m");
            assert!(range <= gate + 50.0, "seed {seed}: in at {range:.0} m");
            assert_eq!(run.target, Some(ship));
        } else {
            eprintln!("seed {seed}: dropped at {lowest:.0} m onto the ship");
        }
        w.run_until(900.0, |w| w.state.air.torpedo_runs().is_empty());
        let hit = w.count(
            |k| matches!(k, SimEventKind::AirTorpedoHit { target, aircraft, .. } if *target == ship && *aircraft == plane),
        ) + w.count(|k| matches!(k, SimEventKind::StoreHit { target, .. } if *target == ship));
        hits += hit;
        if hit > 0 {
            assert!(
                w.count(|k| matches!(k, SimEventKind::Damaged { unit, .. } if *unit == ship)) > 0,
                "seed {seed}: the hit damages her"
            );
        }
        assert!(
            w.state.air.torpedo_runs().is_empty(),
            "seed {seed}: run over"
        );
        // Nothing went into the water as a charge.
        assert_eq!(
            w.count(|k| matches!(k, SimEventKind::DepthChargeLaunched { .. })),
            0
        );
    }
    eprintln!("{hits} torpedo hits in {runs} runs");
    assert!(
        hits >= runs as usize - 1,
        "a stopped ship beam-on is hit: {hits}/{runs}"
    );
}

#[test]
fn an_aircraft_torpedo_is_deterministic_and_saved_in_the_water() {
    let events = |seed| {
        let (mut w, ..) = torpedo_run(seed);
        w.run_until(300.0, |_| false);
        format!("{:?}", w.events)
    };
    assert_eq!(events(4), events(4));
    // Saved with a torpedo running, restored into the same scenario: the same from there.
    let (mut a, ..) = torpedo_run(2);
    a.run_until(400.0, |w| !w.state.air.torpedo_runs().is_empty())
        .expect("a torpedo in the water");
    let mut doc = opensh_save::SaveDoc::new();
    opensh_sim::save::save(&a.state, &mut doc);
    let doc = opensh_save::SaveDoc::parse(&doc.to_text()).unwrap();
    let (mut b, ..) = torpedo_run(2);
    opensh_sim::save::restore(&mut b.state, &doc, None).expect("restores");
    let diff = opensh_sim::save::differences(&a.state, &b.state);
    assert!(diff.is_empty(), "restored: {diff:#?}");
    a.events.clear();
    a.run_until(60.0, |_| false);
    b.run_until(60.0, |_| false);
    assert_eq!(format!("{:?}", a.events), format!("{:?}", b.events));
}

#[test]
fn a_homing_aircraft_torpedo_hunts_a_boat_and_is_kept_from_ships() {
    let mut w = World::new(1);
    let boat = w.boat(DVec3::ZERO);
    let plane = w.plane(
        304,
        190.0,
        Side::Allies,
        DVec3::new(-7000.0, 300.0, 0.0),
        90.0,
    );
    w.state.air.set_stores(plane, vec![air_torpedo(true)]);
    let dropped = w.run_until(400.0, |w| {
        w.count(
            |k| matches!(k, SimEventKind::HomingTorpedoDropped { target, .. } if *target == boat),
        ) > 0
    });
    assert!(
        dropped.is_some(),
        "the homing torpedo is dropped on the boat"
    );
    let hit = w.run_until(600.0, |w| {
        w.count(|k| matches!(k, SimEventKind::HomingTorpedoHit { target, .. } if *target == boat))
            > 0
    });
    assert!(hit.is_some(), "it finds the boat running at 5 kn");
    // Against a ship alone, a homing torpedo stays aboard.
    let mut w = World::new(1);
    w.add(
        ship_class(),
        UnitKind::Ship,
        Side::Axis,
        false,
        Body::default(),
    );
    let plane = w.plane(
        303,
        200.0,
        Side::Allies,
        DVec3::new(6000.0, 300.0, 0.0),
        270.0,
    );
    w.state.air.set_stores(plane, vec![air_torpedo(true)]);
    w.run_until(300.0, |_| false);
    assert_eq!(
        w.count(|k| matches!(k, SimEventKind::StoreReleased { .. })),
        0
    );
    assert_eq!(w.state.air.view(plane).unwrap().stores, 1);
}
