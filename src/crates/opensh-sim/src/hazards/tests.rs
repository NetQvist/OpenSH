//! Synthetic scenarios: a boat into a minefield, a boat into a net (and over it on the
//! surface), a sinking that puts out lifeboats; the save round trip.

use std::f64::consts::FRAC_PI_2;

use glam::DVec3;

use super::*;
use crate::command::{Command, Order};
use crate::physics::{Depths, HullDims, KNOT, Propulsion, ShipParams, SubmarineParams};
use crate::state::{Body, UnitClass};

const HP: f64 = 745.7;

fn boat() -> SubmarineParams {
    SubmarineParams {
        ship: ShipParams {
            hull: HullDims {
                length: 67.4,
                beam: 6.2,
                draught: 4.8,
            },
            mass: 769.0e3,
            propulsion: Propulsion {
                max_speed: 17.0 * KNOT,
                power: 3200.0 * HP,
                rpm: 480.0,
            },
            ..ShipParams::default()
        },
        electric: Propulsion {
            max_speed: 7.6 * KNOT,
            power: 750.0 * HP,
            rpm: 290.0,
        },
        submerged_mass: 873.0e3,
        depths: Depths {
            surface: 5.8,
            keel: 5.8,
            periscope: 12.0,
            snorkel: 10.0,
            crash: 70.0,
            max: 220.0,
            torpedo_launch: 20.0,
        },
        ..SubmarineParams::default()
    }
}

fn cargo() -> ShipParams {
    ShipParams {
        unit_type: 102,
        hull: HullDims {
            length: 120.0,
            beam: 17.0,
            draught: 8.0,
        },
        mass: 10_000.0e3,
        propulsion: Propulsion {
            max_speed: 12.0 * KNOT,
            power: 4000.0 * HP,
            rpm: 100.0,
        },
        ..ShipParams::default()
    }
}

struct World {
    state: SimState,
    events: Vec<SimEvent>,
}

impl World {
    fn new() -> Self {
        Self {
            state: SimState::new(5),
            events: Vec::new(),
        }
    }

    /// A boat heading east at `speed` m/s with its reference point `depth` deep,
    /// holding course, speed and depth.
    fn boat(&mut self, x: f64, speed: f64, depth: f64) -> UnitId {
        let class = self.state.add_class(UnitClass {
            name: "boat".into(),
            model: String::new(),
            params: ClassParams::Submarine(boat()),
        });
        let body = Body {
            position: DVec3::new(x, -depth, 0.0),
            heading: FRAC_PI_2,
            speed,
            ..Body::default()
        };
        let id = self
            .state
            .spawn("boat", UnitKind::Submarine, Side::Axis, class, true, body);
        let orders = [
            Order {
                unit: id,
                command: Command::Speed(speed),
            },
            Order {
                unit: id,
                command: Command::Course(FRAC_PI_2),
            },
            Order {
                unit: id,
                command: Command::Depth(depth + 5.8),
            },
        ];
        crate::step(&mut self.state, &orders, &mut self.events);
        id
    }

    fn run(&mut self, seconds: f64) {
        for _ in 0..(seconds * 20.0) as usize {
            crate::step(&mut self.state, &[], &mut self.events);
        }
    }

    fn count(&self, f: impl Fn(&SimEventKind) -> bool) -> usize {
        self.events.iter().filter(|e| f(&e.kind)).count()
    }
}

/// A dense field's `Density` (mines per km²): 0.8 mines a 20 m square.
const DENSE: f64 = 2000.0;

/// A one-point minefield round `(x, 0)`: `half` metres across, mines at `depth`.
fn minefield(x: f64, half: f64, density: f64, depth: f64, owner: FieldOwner) -> Field {
    Field {
        name: "test field".into(),
        kind: FieldKind::Mines,
        owner,
        points: vec![FieldPoint {
            position: DVec3::new(x, 0.0, 0.0),
            half_width: half,
        }],
        density,
        depth_top: depth,
        depth_bottom: depth,
        height: 0.0,
        ..Field::default()
    }
}

/// A net across the boat's path at `x`, north to south, hanging from `height`.
fn net(x: f64, height: f64) -> Field {
    Field {
        name: "test net".into(),
        kind: FieldKind::Net,
        owner: FieldOwner::Allies,
        points: vec![
            FieldPoint {
                position: DVec3::new(x, 0.0, -500.0),
                half_width: 0.0,
            },
            FieldPoint {
                position: DVec3::new(x, 0.0, 500.0),
                half_width: 0.0,
            },
        ],
        height,
        ..Field::default()
    }
}

#[test]
fn a_boat_into_a_dense_minefield_sets_off_mines_and_is_damaged() {
    let mut w = World::new();
    let id = w.boat(0.0, 3.0, 20.0);
    // 400 m of dense mines at the boat's depth across its path.
    w.state
        .hazards
        .add_field(minefield(300.0, 200.0, DENSE, 20.0, FieldOwner::Allies));
    w.run(200.0);
    let blasts = w.count(|k| matches!(k, SimEventKind::MineDetonated { unit, .. } if *unit == id));
    assert!(blasts >= 1, "no mine set off");
    assert_eq!(w.state.hazards.detonations(), blasts);
    assert!(
        w.state.damage.integrity(id) < 0.9,
        "{}",
        w.state.damage.integrity(id)
    );
    // Every mine set off came with an explosion at the same point.
    let explosions = w.count(|k| matches!(k, SimEventKind::Explosion { .. }));
    assert!(explosions >= blasts);
}

#[test]
fn a_boat_coming_into_play_inside_a_field_passes_it_until_clear() {
    let mut w = World::new();
    let id = w.boat(250.0, 3.0, 20.0);
    // 400 m of dense mines round the boat: she came into play there (out of play no field is
    // looked at).
    w.state
        .hazards
        .add_field(minefield(300.0, 200.0, DENSE, 20.0, FieldOwner::Allies));
    super::enter_play(&mut w.state, id);
    assert_eq!(w.state.hazards.passing, vec![id.0]);
    w.run(200.0);
    let blasts = |w: &World| {
        w.count(|k| matches!(k, SimEventKind::MineDetonated { unit, .. } if *unit == id))
    };
    assert_eq!(blasts(&w), 0, "she passes the field she came into play in");
    assert!(
        w.state.hazards.passing.is_empty(),
        "clear of it: passing ends"
    );
    // Turned back into it: its mines are live for her again.
    w.state.bodies[id.index()].position.x = -100.0;
    w.run(200.0);
    assert!(blasts(&w) >= 1, "no mine set off once clear");
}

#[test]
fn out_of_depth_mines_do_nothing_and_own_side_mines_hurt() {
    // Only the dates matter, not the side (twoteam/behaviour_spec_two_team.md 11.2 (A)).
    let mut own = World::new();
    own.boat(0.0, 3.0, 20.0);
    own.state
        .hazards
        .add_field(minefield(300.0, 200.0, DENSE, 20.0, FieldOwner::Axis));
    own.run(200.0);
    assert!(own.state.hazards.detonations() >= 1, "own side's mines");
    let mut w = World::new();
    let id = w.boat(0.0, 3.0, 20.0);
    w.state
        .hazards
        .add_field(minefield(300.0, 200.0, DENSE, 60.0, FieldOwner::Allies));
    w.run(200.0);
    assert_eq!(w.state.hazards.detonations(), 0, "mines at 60 m");
    assert_eq!(w.state.damage.integrity(id), 1.0);
}

#[test]
fn a_blast_sets_off_the_mines_near_it_and_shoves_ships() {
    // twoteam/behaviour_spec_two_team.md 11.2 (A): charges, torpedoes and shells trigger mines too.
    let mut w = World::new();
    // A stopped boat far from the field, so no hull touches a mine.
    let id = w.boat(-2000.0, 0.0, 20.0);
    w.state
        .hazards
        .add_field(minefield(300.0, 200.0, DENSE, 20.0, FieldOwner::Allies));
    w.state.hazards.refresh_cache();
    let mut mines = Vec::new();
    mines_near_for_test(&w.state, &mut mines);
    let at = mines[0].position;
    let before = w.state.bodies[id.index()].position;
    let mut events = vec![SimEvent {
        tick: w.state.tick,
        kind: SimEventKind::Explosion {
            position: at,
            strength: 100.0,
        },
    }];
    blast_triggers(&mut w.state, 0, &mut events);
    assert!(w.state.hazards.detonations() >= 1);
    assert!(
        events
            .iter()
            .any(|e| matches!(e.kind, SimEventKind::MineDetonated { .. }))
    );
    assert_eq!(
        w.state.bodies[id.index()].position,
        before,
        "out of reach: no shove"
    );
    // A ship inside the blast's outer radius is shoved away from the next mine to go off.
    let class = w.state.add_class(UnitClass {
        name: "cargo".into(),
        model: String::new(),
        params: ClassParams::Ship(cargo()),
    });
    let next = mines_after(&w.state)[0].position;
    let ship = w.state.spawn(
        "cargo",
        UnitKind::Ship,
        Side::Allies,
        class,
        false,
        Body {
            position: DVec3::new(next.x - 10.0, 0.0, next.z),
            ..Body::default()
        },
    );
    let x0 = w.state.bodies[ship.index()].position.x;
    let mut again = vec![SimEvent {
        tick: w.state.tick,
        kind: SimEventKind::ShellHit {
            shooter: id,
            mount: 0,
            target: id,
            position: next,
        },
    }];
    blast_triggers(&mut w.state, 0, &mut again);
    assert!(w.state.bodies[ship.index()].position.x < x0, "shoved away");
}

/// The mines of field 0 that have not gone off.
fn mines_after(state: &SimState) -> Vec<Mine> {
    let mut buf = Vec::new();
    let mut out = Vec::new();
    field_mines_near(
        state,
        0,
        (DVec2::new(300.0, 0.0), 300.0),
        &mut buf,
        &mut out,
    );
    out.into_iter().map(|(_, m)| m).collect()
}

fn mines_near_for_test(state: &SimState, out: &mut Vec<Mine>) {
    out.extend(mines_after(state));
}

#[test]
fn a_submerged_boat_is_stopped_by_a_net_and_a_surfaced_one_passes_over() {
    let mut w = World::new();
    let id = w.boat(0.0, 3.5, 20.0);
    w.state.hazards.add_field(net(100.0, -3.0));
    // At the net after about 20 s; held there (a boat stopped long enough sinks out of
    // it if it cannot hold its depth without way).
    w.run(45.0);
    let contacts: Vec<f64> = w
        .events
        .iter()
        .filter_map(|e| match e.kind {
            SimEventKind::NetContact { unit, speed, .. } if unit == id => Some(speed),
            _ => None,
        })
        .collect();
    assert_eq!(contacts.len(), 1, "one contact while held");
    assert!(contacts[0] > 1.0);
    let b = w.state.bodies[id.index()];
    // Held with its bow at the net, still pressing on.
    assert!(
        b.position.x < 100.0 - 30.0,
        "{} depth {} integrity {}",
        b.position.x,
        b.depth(),
        w.state.damage.integrity(id)
    );
    assert!(b.position.x > 100.0 - 40.0, "{}", b.position.x);
    assert!(w.state.hazards.in_net(id));
    assert!(w.state.damage.integrity(id) < 1.0);

    let mut s = World::new();
    let id = s.boat(0.0, 3.5, 0.0);
    s.state.hazards.add_field(net(100.0, -3.0));
    s.run(120.0);
    assert!(s.state.bodies[id.index()].position.x > 140.0);
    assert_eq!(s.count(|k| matches!(k, SimEventKind::NetContact { .. })), 0);
}

#[test]
fn a_boat_under_a_net_hanging_in_shallow_water_is_not_caught() {
    let mut w = World::new();
    // The net hangs about 37 m from 3 m: a boat at 60 m passes under it.
    let id = w.boat(0.0, 3.5, 60.0);
    w.state.hazards.add_field(net(100.0, -3.0));
    w.run(120.0);
    assert!(w.state.bodies[id.index()].position.x > 200.0);
}

/// A ship model with lifeboats in [`with_lifeboats`].
const CARGO_MODEL: &str = "data/Sea/Cargo/Cargo.dat";

/// The packs' lifeboat data: a ship of [`CARGO_MODEL`] launches 4 boats; the rafts drift
/// 325 and 540 m in 2 h.
fn with_lifeboats(w: &mut World) {
    let c = &mut w.state.hazards.config;
    c.survivors = true;
    c.lifeboats = vec![(CARGO_MODEL.to_ascii_lowercase(), 4)];
    c.raft_drift = [
        super::data::RaftDrift {
            distance: 325.0,
            time: 7200.0,
        },
        super::data::RaftDrift {
            distance: 540.0,
            time: 7200.0,
        },
        super::data::RaftDrift {
            distance: 325.0,
            time: 7200.0,
        },
    ];
}

#[test]
fn a_ship_without_lifeboats_puts_out_nobody() {
    let mut w = World::new();
    with_lifeboats(&mut w);
    let class = w.state.add_class(UnitClass {
        name: "other".into(),
        model: "data/Sea/Other/Other.dat".into(),
        params: ClassParams::Ship(cargo()),
    });
    let ship = w.state.spawn(
        "other",
        UnitKind::Ship,
        Side::Allies,
        class,
        false,
        Body::default(),
    );
    w.state.units[ship.index()].alive = false;
    w.run(1.0);
    // The men in the water come with the debris (the game's): none from the simulation.
    assert!(w.state.hazards.survivors().is_empty());
    assert_eq!(
        w.count(|k| matches!(k, SimEventKind::SurvivorsLaunched { lifeboats: 0, .. })),
        1
    );
}

#[test]
fn a_sinking_ship_puts_out_lifeboats_that_drift_and_go() {
    let mut w = World::new();
    with_lifeboats(&mut w);
    let class = w.state.add_class(UnitClass {
        name: "cargo".into(),
        model: CARGO_MODEL.into(),
        params: ClassParams::Ship(cargo()),
    });
    let ship = w.state.spawn(
        "cargo",
        UnitKind::Ship,
        Side::Allies,
        class,
        false,
        Body::default(),
    );
    w.run(1.0);
    assert!(w.state.hazards.survivors().is_empty());
    w.state.units[ship.index()].alive = false;
    w.run(1.0);
    let launched: Vec<u32> = w
        .events
        .iter()
        .filter_map(|e| match e.kind {
            SimEventKind::SurvivorsLaunched { lifeboats, .. } => Some(lifeboats),
            _ => None,
        })
        .collect();
    assert_eq!(launched, vec![4]);
    let s = w.state.hazards.survivors();
    assert_eq!(s.len(), 4);
    assert!(s.iter().all(|s| s.kind == SurvivorKind::Lifeboat));
    let start: Vec<DVec3> = s.iter().map(|s| s.position).collect();
    for p in &start {
        // Beside the 17 m wide hull.
        assert!(p.x.abs() >= 8.5 + 4.9, "{p}");
    }
    w.run(300.0);
    for (s, p0) in w.state.hazards.survivors().iter().zip(&start) {
        // Boats at their raft's speed (325 or 540 m in 2 h: 13.5 or 22.5 m in 5 min).
        let d = s.position.distance(*p0);
        match s.kind {
            SurvivorKind::Lifeboat => assert!((13.0..23.0).contains(&d), "{d}"),
            SurvivorKind::Swimmer => assert!(d < 1e-9, "{d}"),
        }
    }
    // Once only.
    w.run(10.0);
    assert_eq!(
        w.count(|k| matches!(k, SimEventKind::SurvivorsLaunched { .. })),
        1
    );
    w.run(7200.0);
    assert!(w.state.hazards.survivors().is_empty());
    assert_eq!(HazardView::capture(&w.state).survivors.len(), 0);
}

#[test]
fn without_lifeboat_models_nobody_is_put_out() {
    let mut w = World::new();
    let class = w.state.add_class(UnitClass {
        name: "cargo".into(),
        model: String::new(),
        params: ClassParams::Ship(cargo()),
    });
    let ship = w.state.spawn(
        "cargo",
        UnitKind::Ship,
        Side::Allies,
        class,
        false,
        Body::default(),
    );
    w.state.units[ship.index()].alive = false;
    w.run(1.0);
    assert!(w.state.hazards.survivors().is_empty());
}

#[test]
fn the_view_lists_mines_and_net_panels_near_the_boat() {
    let mut w = World::new();
    w.boat(0.0, 0.0, 20.0);
    w.state.hazards.add_field(minefield(
        150.0,
        200.0,
        DENSE / 4.0,
        25.0,
        FieldOwner::Allies,
    ));
    w.state.hazards.add_field(net(500.0, -4.0));
    let v = HazardView::capture(&w.state);
    assert!(!v.mines.is_empty());
    assert!(v.mines.iter().all(|m| (m.position.y + 25.0).abs() < 1e-9));
    // 1 km of net in 87.4 m panels, hung from 4 m, heading south.
    assert_eq!(v.nets.len(), 12);
    assert!(v.nets.iter().all(|n| n.position.y == -4.0));
    assert!((v.nets[0].heading - std::f64::consts::PI).abs() < 1e-9);
}

#[test]
fn the_hazards_come_back_from_a_save() {
    let mut w = World::new();
    w.state.hazards.config.survivors = true;
    w.boat(0.0, 3.0, 20.0);
    w.state
        .hazards
        .add_field(minefield(300.0, 200.0, DENSE, 20.0, FieldOwner::Allies));
    w.state.hazards.add_field(net(900.0, -3.0));
    let class = w.state.add_class(UnitClass {
        name: "cargo".into(),
        model: String::new(),
        params: ClassParams::Ship(cargo()),
    });
    let ship = w.state.spawn(
        "cargo",
        UnitKind::Ship,
        Side::Allies,
        class,
        false,
        Body::default(),
    );
    w.state.units[ship.index()].alive = false;
    w.run(200.0);
    assert!(w.state.hazards.detonations() > 0);
    // The sizes are the rebuild's (not saved).
    let mut fresh = HazardState {
        config: w.state.hazards.config.clone(),
        ..HazardState::default()
    };
    let diff = crate::save::round_trip(&w.state.hazards, &mut fresh).unwrap();
    assert_eq!(diff, None);
}

#[test]
fn ships_set_off_hostile_mines_inside_the_fields_window() {
    let mut w = World::new();
    let class = w.state.add_class(UnitClass {
        name: "cargo".into(),
        model: String::new(),
        params: ClassParams::Ship(cargo()),
    });
    let body = Body {
        position: DVec3::new(300.0, 0.0, 0.0),
        heading: FRAC_PI_2,
        ..Body::default()
    };
    let ship = w
        .state
        .spawn("cargo", UnitKind::Ship, Side::Allies, class, false, body);
    // Mines at 6 m under an 8 m keel: a field laid at 60 s does not act before it is laid.
    let mut laid = minefield(300.0, 200.0, DENSE, 6.0, FieldOwner::Axis);
    laid.from = Some(60.0);
    w.state.hazards.add_field(laid);
    update(&mut w.state, &mut w.events);
    assert_eq!(w.state.hazards.detonations(), 0);
    w.state.tick = crate::time::Tick::from_seconds(61.0);
    update(&mut w.state, &mut w.events);
    assert!(
        w.count(|k| matches!(k, SimEventKind::MineDetonated { unit, .. } if *unit == ship)) >= 1
    );
    assert!(w.state.hazards.blasts().iter().all(|b| b.position.x > 0.0));
}

/// A sunk cargo ship of [`CARGO_MODEL`] at the origin (heading north) that has put out its
/// 4 lifeboats.
fn sunk_cargo(w: &mut World) -> UnitId {
    with_lifeboats(w);
    let class = w.state.add_class(UnitClass {
        name: "cargo".into(),
        model: CARGO_MODEL.into(),
        params: ClassParams::Ship(cargo()),
    });
    let ship = w.state.spawn(
        "cargo",
        UnitKind::Ship,
        Side::Allies,
        class,
        false,
        Body::default(),
    );
    w.state.units[ship.index()].alive = false;
    w.run(1.0);
    assert_eq!(w.state.hazards.survivors().len(), 4);
    ship
}

/// A stopped cargo ship of `side` at `(x, 0)`, heading north.
fn stopped_ship(w: &mut World, side: Side, x: f64) -> UnitId {
    let class = w.state.add_class(UnitClass {
        name: "rescuer".into(),
        model: "data/Sea/Rescuer/Rescuer.dat".into(),
        params: ClassParams::Ship(cargo()),
    });
    let body = Body {
        position: DVec3::new(x, 0.0, 0.0),
        ..Body::default()
    };
    w.state
        .spawn("rescuer", UnitKind::Ship, side, class, false, body)
}

#[test]
fn a_slow_ship_of_the_sunk_ships_side_takes_its_lifeboats_aboard() {
    let mut w = World::new();
    let ship = sunk_cargo(&mut w);
    // The boats lie 13.5-28.5 m off either side; a stopped Allied ship 30 m to starboard
    // (its side 21.5 m out) reaches the two on that side, an Axis ship to port none.
    let friend = stopped_ship(&mut w, Side::Allies, 30.0);
    stopped_ship(&mut w, Side::Axis, -30.0);
    w.run(2.0);
    let rescued: Vec<(UnitId, UnitId, u32)> = w
        .events
        .iter()
        .filter_map(|e| match e.kind {
            SimEventKind::SurvivorsRescued {
                rescuer,
                ship,
                lifeboats,
                ..
            } => Some((rescuer, ship, lifeboats)),
            _ => None,
        })
        .collect();
    assert_eq!(rescued, vec![(friend, ship, 2)]);
    let left = w.state.hazards.survivors();
    assert_eq!(left.len(), 2);
    assert!(left.iter().all(|s| s.position.x < 0.0), "{left:?}");
    assert_eq!(HazardView::capture(&w.state).survivors.len(), 2);
}

#[test]
fn each_sunk_ships_lifeboats_are_counted_and_the_count_is_saved() {
    let mut w = World::new();
    let ship = sunk_cargo(&mut w);
    let tally = |w: &World| w.state.hazards.tally_of(ship).unwrap();
    assert_eq!((tally(&w).launched, tally(&w).adrift()), (4, 4));
    stopped_ship(&mut w, Side::Allies, 30.0);
    w.run(2.0);
    let t = tally(&w);
    assert_eq!((t.launched, t.rescued, t.gone, t.adrift()), (4, 2, 0, 2));
    // The count comes back from a save.
    let mut fresh = HazardState {
        config: w.state.hazards.config.clone(),
        ..HazardState::default()
    };
    assert_eq!(
        crate::save::round_trip(&w.state.hazards, &mut fresh).unwrap(),
        None
    );
    // The other two drift out of their 2 h.
    w.run(7300.0);
    let t = tally(&w);
    assert_eq!((t.rescued, t.gone, t.adrift()), (2, 2, 0));
    assert_eq!(w.state.hazards.survivor_tally().len(), 1);
}

#[test]
fn lifeboats_drift_to_leeward() {
    let mut w = World::new();
    sunk_cargo(&mut w);
    w.state.sea = crate::sea::Sea::new(
        opensh_ocean::SeaState::wind(10.0, glam::DVec2::X),
        1,
        crate::sea::WaveConfig::default(),
    );
    let start: Vec<(DVec3, DVec3)> = w
        .state
        .hazards
        .survivors()
        .iter()
        .map(|s| (s.position, s.push))
        .collect();
    w.run(100.0);
    for (s, (p0, push)) in w.state.hazards.survivors().iter().zip(&start) {
        // 3 % of 10 m/s for 100 s: 30 m east on top of the raft's own drift.
        let set = s.position - *p0 - *push * 100.0;
        assert!((set.x - 30.0).abs() < 0.5 && set.z.abs() < 0.5, "{set}");
    }
}

#[test]
fn the_fields_near_each_hull_are_those_a_test_of_every_field_finds() {
    // Boats at several depths and courses among minefields of both sides and nets; the
    // broad phase against every hull with every field, tick by tick.
    let world = |brute: bool| {
        let mut w = World::new();
        w.state.set_brute_force_pairs(brute);
        for k in 0..24 {
            let id = w.boat(
                f64::from(k) * 140.0 - 400.0,
                3.0,
                [20.0, 0.0, 35.0][k as usize % 3],
            );
            let b = &mut w.state.bodies[id.index()];
            b.position.z = f64::from(k % 5) * 90.0 - 180.0;
        }
        for k in 0..40 {
            let x = f64::from(k) * 110.0;
            let owner = [FieldOwner::Allies, FieldOwner::Axis][k as usize % 2];
            let mut field = if k % 4 == 3 {
                net(x, -3.0)
            } else {
                minefield(x, 150.0, DENSE, [20.0, 35.0][k as usize % 2], owner)
            };
            for p in &mut field.points {
                p.position.z += f64::from(k % 3) * 60.0 - 60.0;
            }
            w.state.hazards.add_field(field);
        }
        w.run(120.0);
        w
    };
    let (broad, brute) = (world(false), world(true));
    assert!(broad.count(|k| matches!(k, SimEventKind::MineDetonated { .. })) > 0);
    assert!(broad.count(|k| matches!(k, SimEventKind::NetContact { .. })) > 0);
    assert_eq!(format!("{:?}", broad.events), format!("{:?}", brute.events));
    assert_eq!(broad.state.bodies, brute.state.bodies);
}

// Explosive objects.

/// The record's particle effects in the tests: in the air, in the water.
const AIR_FX: u64 = 11;
const WATER_FX: u64 = 22;

/// An explosive object `key` at `position` with a body `radius` across and the stock mine's
/// record (effect 200-320, radii 2 / 40 m).
fn explosive(key: u64, position: DVec3, radius: f64) -> Explosive {
    Explosive {
        key,
        name: format!("explosive {key}"),
        position,
        radius,
        record: ExplosiveRecord {
            damage: STOCK_MINE_DAMAGE,
            explosion_effect: Some(AIR_FX),
            water_effect: Some(WATER_FX),
        },
    }
}

/// An event of this tick.
fn now(w: &World, kind: SimEventKind) -> SimEvent {
    SimEvent {
        tick: w.state.tick,
        kind,
    }
}

/// The blasts' pass and the damage of this tick over `events`.
fn blast_and_damage(w: &mut World, events: &mut Vec<SimEvent>) {
    blast_triggers(&mut w.state, 0, events);
    crate::damage::update(&mut w.state, events);
}

fn explosions(events: &[SimEvent]) -> Vec<DVec3> {
    events
        .iter()
        .filter_map(|e| match e.kind {
            SimEventKind::Explosion { position, .. } => Some(position),
            _ => None,
        })
        .collect()
}

/// Two stopped boats at 20 m heading east and an explosive object between them: 10 m ahead
/// of the first boat's bow, the second boat's stern `MaxRadius` + 1 m beyond it.
fn two_boats_and_an_explosive(w: &mut World) -> (UnitId, UnitId, DVec3) {
    let near = w.boat(0.0, 0.0, 20.0);
    let half = w.state.damage.hull(near).unwrap().length / 2.0;
    let at = DVec3::new(half + 10.0, -20.0, 0.0);
    let far = w.boat(at.x + STOCK_MINE_DAMAGE.max_radius + 1.0 + half, 0.0, 20.0);
    assert!(w.state.hazards.add_explosive(explosive(7, at, 2.0)));
    (near, far, at)
}

#[test]
fn one_shell_on_an_explosive_gives_one_blast_damage_in_its_radius_and_the_object_gone() {
    let mut w = World::new();
    let (near, far, at) = two_boats_and_an_explosive(&mut w);
    let mut events = vec![now(
        &w,
        SimEventKind::ShellBurst {
            position: at + DVec3::X,
            air: false,
        },
    )];
    blast_and_damage(&mut w, &mut events);
    assert_eq!(explosions(&events), vec![at], "one blast at the object");
    let h = &w.state.hazards;
    assert!(h.explosives().is_empty(), "gone from the scene");
    assert_eq!(h.explosives_gone(), &[7]);
    assert_eq!(h.blasts().len(), 1);
    let blast = h.explosive_blasts()[0];
    assert!((200.0..=320.0).contains(&blast.effect), "{}", blast.effect);
    assert!(blast.in_water);
    assert_eq!(
        blast.visual,
        Some(WATER_FX),
        "under water: the water effect"
    );
    let shown: Vec<_> = events
        .iter()
        .filter_map(|e| match e.kind {
            SimEventKind::ExplosiveDetonated {
                key,
                position,
                in_water,
                effect,
            } => Some((key, position, in_water, effect)),
            _ => None,
        })
        .collect();
    assert_eq!(
        shown,
        vec![(7, at, true, Some(WATER_FX))],
        "one effect for the presentation"
    );
    assert!(w.state.damage.integrity(near) < 1.0, "10 m off: damaged");
    assert_eq!(
        w.state.damage.integrity(far),
        1.0,
        "MaxRadius + 1 m off: untouched"
    );
    // The same shell again: nothing stands there to go off.
    let integrity = w.state.damage.integrity(near);
    let mut again = vec![now(
        &w,
        SimEventKind::ShellBurst {
            position: at,
            air: false,
        },
    )];
    blast_and_damage(&mut w, &mut again);
    assert!(explosions(&again).is_empty());
    assert!(w.state.hazards.explosive_blasts().is_empty());
    assert_eq!(
        w.state.damage.integrity(near),
        integrity,
        "no second damage"
    );
    // The same scenario again draws the same blast.
    let mut twin = World::new();
    let (_, _, at2) = two_boats_and_an_explosive(&mut twin);
    let mut events2 = vec![now(
        &twin,
        SimEventKind::ShellBurst {
            position: at2 + DVec3::X,
            air: false,
        },
    )];
    blast_and_damage(&mut twin, &mut events2);
    assert_eq!(twin.state.hazards.explosive_blasts()[0], blast);
}

#[test]
fn of_two_explosives_side_by_side_the_one_struck_goes_off_and_the_other_stays() {
    let mut w = World::new();
    w.boat(-2000.0, 0.0, 20.0);
    let a = DVec3::new(0.0, 5.0, 0.0);
    // The second's body (4 m) holds the first's centre, where its blast goes off.
    let b = a + DVec3::X * 3.0;
    assert!(w.state.hazards.add_explosive(explosive(1, a, 2.0)));
    assert!(w.state.hazards.add_explosive(explosive(2, b, 4.0)));
    let mut events = vec![now(
        &w,
        SimEventKind::ShellBurst {
            position: a - DVec3::X * 1.5,
            air: true,
        },
    )];
    blast_triggers(&mut w.state, 0, &mut events);
    assert_eq!(explosions(&events), vec![a]);
    let h = &w.state.hazards;
    assert_eq!(h.explosives().len(), 1);
    assert_eq!(h.explosives()[0].key, 2, "the second stays");
    assert_eq!(
        h.explosive_blasts()[0].visual,
        Some(AIR_FX),
        "above the sea: the explosion effect"
    );
    // The next tick, and later ones, leave it standing too.
    w.run(2.0);
    assert_eq!(w.state.hazards.explosives().len(), 1);
    // Nor does a mine's blast set it off.
    let mut mine = vec![
        now(
            &w,
            SimEventKind::MineDetonated {
                unit: UnitId(0),
                position: b,
            },
        ),
        now(
            &w,
            SimEventKind::Explosion {
                position: b,
                strength: 100.0,
            },
        ),
    ];
    blast_triggers(&mut w.state, 0, &mut mine);
    assert_eq!(w.state.hazards.explosives().len(), 1);
}

#[test]
fn a_depth_charge_strikes_within_its_range_and_a_cargo_blast_strikes_nothing() {
    let mut w = World::new();
    w.boat(-2000.0, 0.0, 20.0);
    let a = DVec3::new(0.0, -10.0, 0.0);
    let b = DVec3::new(500.0, -10.0, 0.0);
    assert!(w.state.hazards.add_explosive(explosive(1, a, 2.0)));
    assert!(w.state.hazards.add_explosive(explosive(2, b, 2.0)));
    // A ship's cargo going off on the second object's centre is another explosive's blast.
    let mut events = vec![
        now(
            &w,
            SimEventKind::CargoExploded {
                unit: UnitId(0),
                position: b,
                strength: 100.0,
            },
        ),
        now(
            &w,
            SimEventKind::Explosion {
                position: b,
                strength: 100.0,
            },
        ),
        // A depth charge 10 m off the first's body, with a 12 m range.
        now(
            &w,
            SimEventKind::DepthChargeDetonated {
                position: a + DVec3::X * 12.0,
                strength: 100.0,
                range: 12.0,
            },
        ),
    ];
    blast_triggers(&mut w.state, 0, &mut events);
    assert_eq!(w.state.hazards.explosives_gone(), &[1]);
    assert_eq!(w.state.hazards.explosives()[0].key, 2);
    // Past its range: nothing.
    let mut far = vec![now(
        &w,
        SimEventKind::DepthChargeDetonated {
            position: b + DVec3::X * 15.0,
            strength: 100.0,
            range: 12.0,
        },
    )];
    blast_triggers(&mut w.state, 0, &mut far);
    assert_eq!(w.state.hazards.explosives().len(), 1);
}

#[test]
fn a_hull_touching_an_explosive_sets_it_off() {
    let mut w = World::new();
    let id = w.boat(0.0, 0.0, 20.0);
    let half = w.state.damage.hull(id).unwrap().length / 2.0;
    // 1 m past the bow with a 2 m body: touching.
    assert!(
        w.state
            .hazards
            .add_explosive(explosive(3, DVec3::new(half + 1.0, -20.0, 0.0), 2.0))
    );
    // 10 m past the stern: not touching.
    assert!(
        w.state
            .hazards
            .add_explosive(explosive(4, DVec3::new(-half - 10.0, -20.0, 0.0), 2.0))
    );
    w.run(0.1);
    assert_eq!(w.state.hazards.explosives_gone(), &[3]);
    assert_eq!(w.state.hazards.explosives().len(), 1);
    assert!(w.state.damage.integrity(id) < 1.0);
}

#[test]
fn a_detonated_explosive_stays_gone_after_a_load_and_old_saves_keep_every_object() {
    let mut w = World::new();
    let (_, _, at) = two_boats_and_an_explosive(&mut w);
    let other = explosive(9, at + DVec3::new(0.0, 0.0, 500.0), 2.0);
    assert!(w.state.hazards.add_explosive(other.clone()));
    let mut events = vec![now(
        &w,
        SimEventKind::ShellBurst {
            position: at,
            air: false,
        },
    )];
    blast_triggers(&mut w.state, 0, &mut events);
    assert_eq!(w.state.hazards.explosives().len(), 1);
    // The rebuild places both again; the load takes the one gone out.
    let rebuild = || {
        let mut fresh = HazardState {
            config: w.state.hazards.config.clone(),
            ..HazardState::default()
        };
        assert!(fresh.add_explosive(explosive(7, at, 2.0)));
        assert!(fresh.add_explosive(other.clone()));
        fresh
    };
    let mut fresh = rebuild();
    // This tick's blasts are not saved.
    w.state.hazards.blasts.clear();
    w.state.hazards.explosive_blasts.clear();
    let diff = crate::save::round_trip(&w.state.hazards, &mut fresh).unwrap();
    assert_eq!(diff, None);
    assert_eq!(fresh.explosives().len(), 1);
    assert_eq!(fresh.explosives()[0].key, 9);
    assert!(
        !fresh.add_explosive(explosive(7, at, 2.0)),
        "placed again later: stays gone"
    );
    // A save from before the explosive objects: every object stands.
    let mut old = rebuild();
    let empty = opensh_save::parse_value("{}").unwrap();
    opensh_save::load_into(&mut old, &empty).unwrap();
    assert_eq!(old.explosives().len(), 2);
    assert!(old.explosives_gone().is_empty());
}
