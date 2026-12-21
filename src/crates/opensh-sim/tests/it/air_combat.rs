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

/// Before the war everybody is neutral: a neutral bomber passes the boat by until she has
/// hit a neutral ship, then attacks her.
#[test]
fn a_neutral_bomber_attacks_only_a_boat_that_hit_a_neutral() {
    let mut w = World::new(3);
    let boat = w.boat(DVec3::ZERO);
    w.state.units[boat.index()].side = Side::Neutral;
    let far = Body {
        position: DVec3::new(0.0, 0.0, 9000.0),
        ..Body::default()
    };
    let ship = w.add(ship_class(), UnitKind::Ship, Side::Neutral, false, far);
    let plane = w.plane(
        304,
        200.0,
        Side::Neutral,
        DVec3::new(0.0, 300.0, -4000.0),
        180.0,
    );
    w.state.air.set_stores(plane, vec![bomb(); 4]);
    let target = |w: &World| w.state.air.view(plane).and_then(|v| v.target);
    w.run_until(60.0, |_| false);
    assert_eq!(target(&w), None, "at peace");
    w.state.bodies[plane.index()].position = DVec3::new(0.0, 300.0, -4000.0);
    w.state.bodies[plane.index()].heading = 180f64.to_radians();
    w.events.push(SimEvent {
        tick: w.state.tick,
        kind: SimEventKind::ShellHit {
            shooter: boat,
            mount: 0,
            target: ship,
            position: far.position,
        },
    });
    let attacked = w.run_until(120.0, |w| target(w) == Some(boat));
    assert!(attacked.is_some(), "the boat is the neutrals' enemy now");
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
        // Unarmed until it holds both: the larger ship shows sooner, and the choice ranks
        // only the targets held.
        w.state.air.set_stores(plane, Vec::new());
        let held = |w: &World, t: UnitId| {
            w.state.air.radar_holds(plane, t) || w.state.sensors.holds(plane, t)
        };
        let both = w.run_until(300.0, |w| held(w, ship) && held(w, boat));
        assert!(both.is_some(), "type {unit_type} holds both");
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
fn an_escorts_contact_brings_an_armed_aircraft_within_20_km() {
    // A contact spreads over the side one unit a detection round; an armed aircraft on
    // patrol that takes it attacks the boat though its own eyes never saw her.
    let run = |with_escort: bool| {
        let mut w = World::new(6);
        let boat = w.boat(DVec3::ZERO);
        let e = with_escort.then(|| escort(&mut w, DVec3::new(0.0, 0.0, -2000.0)));
        // 17 km beyond the escort, flying away, no radar.
        let plane = w.plane(
            304,
            190.0,
            Side::Allies,
            DVec3::new(0.0, 300.0, -19_000.0),
            0.0,
        );
        w.state.air.set_radar(plane, None);
        w.state
            .air
            .set_stores(plane, vec![StoreParams::stock_air_depth_charge(); 4]);
        w.run_until(120.0, |w| {
            w.state
                .air
                .view(plane)
                .is_some_and(|v| v.mode == AirMode::Attack)
        });
        if let Some(e) = e {
            assert!(
                w.state
                    .asw
                    .escort(e)
                    .is_some_and(|v| v.mode != EscortMode::Patrol),
                "the escort found the boat"
            );
        }
        // An attacking aircraft counts as busy with contacts; one on patrol does not.
        assert_eq!(
            asw::busy_with_contacts(&w.state, plane),
            w.state.air.attacking(plane)
        );
        w.state
            .air
            .view(plane)
            .map(|v| (v.mode, v.target == Some(boat), w.state.air.attacking(plane)))
    };
    assert_eq!(run(true), Some((AirMode::Attack, true, true)));
    assert_eq!(run(false), Some((AirMode::Patrol, false, false)));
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

/// GWX's aerial torpedo store as the air library makes it from its record (`AirTorpedo`:
/// `MinEF` 100, `MaxEF` 200, `AP` 15, radii 0.5 and 20): a bomb-type store
/// (`documentation/simulation/aircraft.md`); `loadout` may name a homing one.
fn air_torpedo(loadout: &str) -> StoreParams {
    let damage = opensh_sim::guns::AmmoDamage {
        min_effect: 100.0,
        max_effect: 200.0,
        penetration: 15.0,
        min_radius: 0.5,
        max_radius: 20.0,
    };
    let mut lib = opensh_sim::air::AirLibrary::default();
    lib.torpedoes.insert(
        "airtorpedo".into(),
        opensh_sim::air::AirTorpedo {
            damage,
            homing: false,
            range: 4000.0,
        },
    );
    lib.torpedo_store("AirTorpedo", loadout)
}

/// A stopped ship heading north at the origin and a torpedo bomber 6 km east of her at
/// 300 m, heading west, with one aerial torpedo; its `min_height` 50 m, so its floor is
/// the attack's 50 m.
fn torpedo_run(seed: u64) -> (World, UnitId, UnitId) {
    let mut w = World::new(seed);
    let ship = w.add(
        ship_class(),
        UnitKind::Ship,
        Side::Axis,
        false,
        Body::default(),
    );
    let mut class = plane_class(303, 200.0);
    if let ClassParams::Aircraft(p) = &mut class.params {
        p.min_height = 50.0;
    }
    let plane = w.add(
        class,
        UnitKind::Aircraft,
        Side::Allies,
        false,
        Body {
            position: DVec3::new(6000.0, 300.0, 0.0),
            heading: 270f64.to_radians(),
            speed: 60.0,
            ..Body::default()
        },
    );
    w.state.air.set_stores(plane, vec![air_torpedo("")]);
    (w, ship, plane)
}

/// An aerial torpedo is let go and falls as a bomb
/// (the release drops only bomb-type stores, a dropped torpedo does
/// not run): in the bomb window, from the dive, the aircraft above its floor's pull-up.
#[test]
fn an_aerial_torpedo_is_released_and_falls_as_a_bomb() {
    let runs = 6;
    let mut hits = 0;
    for seed in 0..runs {
        let (mut w, ship, plane) = torpedo_run(seed);
        let mut lowest = f64::MAX;
        for _ in 0..(400 * 20) {
            w.step(&[]);
            lowest = lowest.min(w.state.bodies[plane.index()].position.y);
            if w.count(|k| matches!(k, SimEventKind::StoreReleased { .. })) > 0 {
                break;
            }
        }
        assert!(
            w.count(|k| matches!(k, SimEventKind::StoreReleased { .. })) > 0,
            "seed {seed}: the torpedo is let go"
        );
        // The floor of 50 m acts on the aircraft: it pulls up when two seconds ahead at its
        // sink rate would take it below 1.1 x the floor.
        assert!(
            lowest >= 45.0,
            "seed {seed}: near the floor, at {lowest:.0} m"
        );
        w.run_until(60.0, |_| false);
        assert!(w.state.air.torpedo_runs().is_empty(), "seed {seed}: no run");
        assert_eq!(
            w.count(|k| matches!(k, SimEventKind::AirTorpedoDropped { .. })),
            0
        );
        let hit =
            w.count(|k| matches!(k, SimEventKind::StoreHit { target, .. } if *target == ship));
        // Where it came down: on her, or in the water as a charge.
        let landed = w.events.iter().find_map(|e| match e.kind {
            SimEventKind::StoreHit { position, .. }
            | SimEventKind::DepthChargeLaunched { position, .. } => Some(position),
            _ => None,
        });
        let off = landed.map_or(f64::NAN, |p| p.x.hypot(p.z));
        eprintln!(
            "seed {seed}: lowest {lowest:.0} m, came down {off:.0} m from her, struck her: {}",
            hit > 0
        );
        // Within a green crew's window (410 m), as a bomb.
        assert!(off <= 410.0, "seed {seed}: {off:.0} m off");
        hits += hit;
        if hit > 0 {
            assert!(
                w.count(|k| matches!(k, SimEventKind::Damaged { unit, .. } if *unit == ship)) > 0,
                "seed {seed}: the hit damages her"
            );
        }
    }
    eprintln!("{hits} hits in {runs} runs");
}

#[test]
fn an_aerial_torpedo_is_deterministic_and_saved_falling() {
    let events = |seed| {
        let (mut w, ..) = torpedo_run(seed);
        w.run_until(300.0, |_| false);
        format!("{:?}", w.events)
    };
    assert_eq!(events(4), events(4));
    // Saved with the store falling, restored into the same scenario: the same from there.
    let (mut a, ..) = torpedo_run(2);
    a.run_until(400.0, |w| {
        w.count(|k| matches!(k, SimEventKind::StoreReleased { .. })) > 0
    })
    .expect("the store is let go");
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

/// A homing name (GWX's `FIDO` loadout) changes nothing: the store is a contact bomb with
/// the torpedo's own record, usable against ships (A?, as read).
#[test]
fn a_homing_named_aerial_torpedo_is_a_bomb_too() {
    let s = air_torpedo("FIDO");
    assert!(s.contact_fuse && s.torpedo.is_none());
    assert_eq!(s.damage.map(|d| d.max_effect), Some(200.0));
    assert_eq!(s.charge.damage.min_effect, 100.0);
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
    w.state.air.set_stores(plane, vec![s]);
    w.run_until(300.0, |_| false);
    assert_eq!(
        w.count(|k| matches!(k, SimEventKind::StoreReleased { .. })),
        1
    );
    assert_eq!(
        w.count(|k| matches!(k, SimEventKind::HomingTorpedoDropped { .. })),
        0
    );
}
