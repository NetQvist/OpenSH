//! Detail levels (`detail`): who is in play (reach, hysteresis, engagement), ships out of
//! play running kinematically, a convoy far away running as a group and coming back to
//! full detail on its stations, against the same scenario with full detail forced on;
//! save round trips at every level and determinism. Synthetic classes, no data.

use std::collections::BTreeMap;

use crate::common::boat_class;
use glam::DVec3;
use opensh_save::SaveDoc;
use opensh_sim::ai::{Route, Waypoint};
use opensh_sim::asw::{self, AswFit};
use opensh_sim::convoy::{self, ConvoyId};
use opensh_sim::detail::Detail;
use opensh_sim::physics::{HullDims, KNOT, Propulsion, ShipParams};
use opensh_sim::sensors::acoustic::AcousticSet;
use opensh_sim::state::ClassParams;
use opensh_sim::{
    Body, Side, SimEvent, SimEventKind, SimState, UnitClass, UnitId, UnitKind, save, step,
};

const HP: f64 = 745.7;

fn cargo() -> UnitClass {
    UnitClass {
        name: "cargo".into(),
        model: String::new(),
        params: ClassParams::Ship(ShipParams {
            unit_type: 102,
            hull: HullDims {
                length: 130.0,
                beam: 17.0,
                draught: 8.0,
            },
            mass: 12_000.0e3,
            contact: true,
            propulsion: Propulsion {
                max_speed: 14.0 * KNOT,
                power: 3000.0 * HP,
                rpm: 90.0,
            },
            ..ShipParams::default()
        }),
    }
}

/// The scenario: the player's boat stopped on the surface at the origin; a convoy of
/// 3 × 3 merchants and four escorts (hydrophone and sonar) `north` metres north, 8 km to
/// the east, steaming south at 12 kn (it zig-zags) past the boat; a lone merchant
/// 42 km north-west on a route east then south (a turn out of play); a lone merchant 20 km north-east, stopped.
pub(crate) struct World {
    pub(crate) state: SimState,
    convoy: ConvoyId,
    members: Vec<UnitId>,
    lone: UnitId,
    near: UnitId,
    events: Vec<SimEvent>,
}

fn world(seed: u64, north: f64, force_full: bool) -> World {
    world_sized(seed, north, force_full, (3, 3, 4))
}

/// [`world`] with a convoy of `cols × rows` merchants and `escorts` escorts.
pub(crate) fn world_sized(
    seed: u64,
    north: f64,
    force_full: bool,
    (cols, rows, escorts): (usize, usize, usize),
) -> World {
    let mut state = SimState::new(seed);
    let boat = state.add_class(boat_class());
    let m = state.add_class(cargo());
    let e = state.add_class(asw::stand_in_escort_class());
    state.spawn(
        "boat",
        UnitKind::Submarine,
        Side::Axis,
        boat,
        true,
        Body::default(),
    );
    state.physics.set_crew_orders(false);
    let speed = 12.0 * KNOT;
    let south = std::f64::consts::PI;
    let centre = DVec3::new(8000.0, 0.0, -north);
    // Stations: east = −x for a convoy heading south; ahead = +z.
    let mut stations = Vec::new();
    let (hw, hl) = (
        (cols - 1) as f64 * 450.0 + 2500.0,
        (rows - 1) as f64 * 225.0 + 2500.0,
    );
    for r in 0..rows {
        for c in 0..cols {
            let x = (c as f64 - (cols - 1) as f64 / 2.0) * 900.0;
            let y = ((rows - 1) as f64 / 2.0 - r as f64) * 450.0;
            stations.push((m, centre + DVec3::new(x, 0.0, y)));
        }
    }
    for k in 0..escorts {
        let a = std::f64::consts::TAU * k as f64 / escorts as f64;
        stations.push((e, centre + DVec3::new(hw * a.sin(), 0.0, hl * a.cos())));
    }
    let merchants = cols * rows;
    let mut ids = Vec::new();
    for (class, p) in stations {
        ids.push(state.spawn(
            "ship",
            UnitKind::Ship,
            Side::Allies,
            class,
            false,
            Body {
                position: p,
                heading: south,
                speed,
                ..Body::default()
            },
        ));
    }
    for &id in &ids[merchants..] {
        asw::set_fit(
            &mut state,
            id,
            AswFit {
                hydrophone: Some(AcousticSet::ai_hydrophone()),
                sonar: Some(AcousticSet::ai_sonar()),
                launchers: Vec::new(),
                radar: None,
                eye: Default::default(),
            },
        );
    }
    let leader = ids[merchants / 2];
    let lp = state.bodies[leader.index()].position;
    let route = Route::new(
        vec![
            Waypoint::new(lp + DVec3::new(0.0, 0.0, north + 40_000.0), speed),
            Waypoint::new(lp + DVec3::new(-40_000.0, 0.0, north + 40_000.0), speed),
        ],
        speed,
    );
    for &id in &ids {
        state.ai.set_route(id, route.clone());
    }
    state.asw.date = 19_420_601;
    let cid = convoy::form(&mut state, &ids, leader, 19_420_601).expect("formed");
    let lone_at = DVec3::new(-30_000.0, 0.0, -30_000.0);
    let lone = state.spawn(
        "lone",
        UnitKind::Ship,
        Side::Allies,
        m,
        false,
        Body {
            position: lone_at,
            heading: std::f64::consts::FRAC_PI_2,
            speed: 10.0 * KNOT,
            ..Body::default()
        },
    );
    state.ai.set_route(
        lone,
        Route::new(
            vec![
                Waypoint::new(DVec3::new(-15_000.0, 0.0, -30_000.0), 10.0 * KNOT),
                Waypoint::new(DVec3::new(-15_000.0, 0.0, 30_000.0), 10.0 * KNOT),
            ],
            10.0 * KNOT,
        ),
    );
    let near = state.spawn(
        "near",
        UnitKind::Ship,
        Side::Allies,
        m,
        false,
        Body {
            position: DVec3::new(14_000.0, 0.0, -14_000.0),
            ..Body::default()
        },
    );
    state.detail.set_force_full(force_full);
    World {
        state,
        convoy: cid,
        members: ids,
        lone,
        near,
        events: Vec::new(),
    }
}

impl World {
    pub(crate) fn tick(&mut self) {
        step(&mut self.state, &[], &mut self.events);
    }

    fn run(&mut self, ticks: u64) {
        for _ in 0..ticks {
            self.tick();
        }
    }

    fn at(&self, id: UnitId) -> DVec3 {
        self.state.bodies[id.index()].position
    }

    fn level(&self, id: UnitId) -> Detail {
        self.state.detail.level(id)
    }
}

fn flat(d: DVec3) -> f64 {
    d.x.hypot(d.z)
}

fn save_text(st: &SimState) -> String {
    let mut doc = SaveDoc::new();
    save::save(st, &mut doc);
    doc.to_text()
}

/// Saves `w`, restores the save into the same scenario rebuilt, checks the two are equal,
/// runs both on for `ticks` and checks again (state and save text).
fn round_trip(w: &mut World, seed: u64, north: f64, ticks: u64) {
    let doc = SaveDoc::parse(&save_text(&w.state)).unwrap();
    let mut b = world(seed, north, false);
    save::restore(&mut b.state, &doc, None).expect("restores");
    // The run that goes on meets what a load re-makes on purpose (`documentation/saves.md`,
    // "Re-made at load"): the sweeping beams and the boat's crush-depth spread.
    w.state.apply_load_resets();
    let diff = save::differences(&w.state, &b.state);
    assert!(diff.is_empty(), "restored: {diff:#?}");
    w.run(ticks);
    b.run(ticks);
    let diff = save::differences(&w.state, &b.state);
    assert!(diff.is_empty(), "after {ticks} ticks: {diff:#?}");
    assert_eq!(save_text(&w.state), save_text(&b.state));
}

#[test]
fn ships_out_of_reach_run_kinematic_and_near_ones_full() {
    let mut w = world(3, 60_000.0, false);
    w.run(40);
    assert_eq!(w.level(w.near), Detail::Full, "20 km off by day: in sight");
    assert_eq!(w.level(w.lone), Detail::Kinematic);
    for &m in &w.members {
        assert_eq!(w.level(m), Detail::Group, "the convoy runs as a group");
    }
    assert!(w.state.detail.grouped(w.convoy));
    // Without a player nothing is out of play.
    let player = w.state.player().unwrap();
    w.state.units[player.index()].player = false;
    w.run(1);
    let (_, kinematic, group) = opensh_sim::detail::DetailState::counts(&w.state);
    assert_eq!((kinematic, group), (0, 0));
}

/// A lone ship far off with no helmsman: `turning` rad/s at first, then `rudder` ordered.
fn far_turn(turning: f64, rudder: Option<f64>) -> (f64, f64, Option<f64>) {
    let mut state = SimState::new(1);
    let boat = state.add_class(boat_class());
    let m = state.add_class(cargo());
    state.spawn(
        "boat",
        UnitKind::Submarine,
        Side::Axis,
        boat,
        true,
        Body::default(),
    );
    let body = Body {
        position: DVec3::new(0.0, 0.0, -80_000.0),
        speed: 5.0,
        turn_rate: turning,
        ..Body::default()
    };
    let ship = state.spawn("ship", UnitKind::Ship, Side::Allies, m, false, body);
    let mut events = Vec::new();
    let mut orders = vec![opensh_sim::Order {
        unit: ship,
        command: opensh_sim::Command::Speed(5.0),
    }];
    if let Some(r) = rudder {
        orders.push(opensh_sim::Order {
            unit: ship,
            command: opensh_sim::Command::Rudder(r),
        });
    }
    step(&mut state, &orders, &mut events);
    for _ in 0..1200 {
        step(&mut state, &[], &mut events);
    }
    assert_eq!(state.detail.level(ship), Detail::Kinematic);
    let b = state.bodies[ship.index()];
    (
        b.turn_rate,
        b.heading,
        rudder.map(|_| state.physics.helm(ship).rudder),
    )
}

/// The cargo ship at flank, `north` metres north of the stopped boat, hard over for ten
/// minutes after her way has settled: (her detail level, her speed in kn).
fn circling(north: f64) -> (Detail, f64) {
    let mut state = SimState::new(1);
    let boat = state.add_class(boat_class());
    let m = state.add_class(cargo());
    state.spawn(
        "boat",
        UnitKind::Submarine,
        Side::Axis,
        boat,
        true,
        Body::default(),
    );
    let body = Body {
        position: DVec3::new(0.0, 0.0, -north),
        speed: 14.0 * KNOT,
        ..Body::default()
    };
    let ship = state.spawn("ship", UnitKind::Ship, Side::Allies, m, false, body);
    let mut events = Vec::new();
    let order = |command| opensh_sim::Order {
        unit: ship,
        command,
    };
    step(
        &mut state,
        &[
            order(opensh_sim::Command::Telegraph(
                opensh_sim::command::EngineOrder::Flank,
            )),
            order(opensh_sim::Command::Rudder(
                opensh_sim::physics::handling::SHIP_MAX_RUDDER,
            )),
        ],
        &mut events,
    );
    for _ in 0..12_000 {
        step(&mut state, &[], &mut events);
    }
    (
        state.detail.level(ship),
        state.bodies[ship.index()].speed / KNOT,
    )
}

/// A ship out of play loses way in a turn as one in play does (her own steering forces'
/// steady turn), so a far turn does not keep her full speed.
#[test]
fn a_far_ship_loses_way_in_a_turn_as_one_in_play() {
    let (near_level, near) = circling(1500.0);
    let (far_level, far) = circling(80_000.0);
    assert_eq!(near_level, Detail::Full);
    assert_eq!(far_level, Detail::Kinematic);
    eprintln!("hard over at flank: in play {near:.2} kn, out of play {far:.2} kn");
    assert!(near < 13.0, "{near}");
    assert!((far - near).abs() < 0.1 * near, "{far} {near}");
}

#[test]
fn a_far_ship_without_a_course_goes_straight_or_holds_her_rudder() {
    // No order: the turn she had does not go on for ever.
    let (rate, _, _) = far_turn(0.05, None);
    assert_eq!(rate, 0.0);
    // A rudder order: a steady turn, the rudder kept for full detail.
    let (rate, _, rudder) = far_turn(0.0, Some(0.2));
    assert!(rate > 0.0, "{rate}");
    assert!((rudder.unwrap() - 0.2).abs() < 1e-9, "{rudder:?}");
}

#[test]
fn in_and_out_of_play_with_hysteresis() {
    let mut w = world(3, 60_000.0, false);
    w.state.detail.config.hold = 0.0;
    let id = w.lone;
    let place = |w: &mut World, d: f64| {
        let b = &mut w.state.bodies[id.index()];
        b.position = DVec3::new(-d, 0.0, 0.0);
        b.speed = 0.0;
        w.state.ai.clear(id);
    };
    place(&mut w, 80_000.0);
    w.run(20);
    assert_eq!(w.level(id), Detail::Kinematic);
    // Closing in 250 m a check: in play at some distance ...
    let mut d = 80_000.0;
    while w.level(id) == Detail::Kinematic {
        d -= 250.0;
        assert!(d > 0.0, "never came into play");
        place(&mut w, d);
        w.run(20);
    }
    let d_in = d;
    // ... and out again only well beyond it.
    while w.level(id) == Detail::Full {
        d += 250.0;
        assert!(d < 80_000.0, "never left play");
        place(&mut w, d);
        w.run(20);
    }
    let d_out = d;
    println!("lone ship comes into play at {d_in} m, leaves at {d_out} m");
    let cfg = w.state.detail.config;
    let band = cfg.leave_margin - cfg.enter_margin;
    assert!(
        d_out - d_in >= band - 500.0,
        "in at {d_in} m, out at {d_out} m: band {band} m"
    );
    // The hold time: out of reach, yet in play for `hold` after the last reason.
    w.state.detail.config.hold = 60.0;
    place(&mut w, d_in - 1000.0);
    w.run(20);
    assert_eq!(w.level(id), Detail::Full);
    place(&mut w, 80_000.0);
    w.run(20 * 50);
    assert_eq!(w.level(id), Detail::Full, "held");
    w.run(20 * 15);
    assert_eq!(w.level(id), Detail::Kinematic, "released after the hold");
}

/// A ship of the player's own side stopped 2 km off is in play (in sight) but does not
/// watch: no hostile within reach of it. A hostile ship brought within reach makes it watch
/// from the next check; the player's boat watches throughout.
#[test]
fn an_own_ship_watches_only_with_a_hostile_within_reach() {
    let mut w = world(3, 60_000.0, false);
    w.state.detail.config.hold = 0.0;
    let class = w.state.add_class(cargo());
    let mate = w.state.spawn(
        "mate",
        UnitKind::Ship,
        Side::Axis,
        class,
        false,
        Body {
            position: DVec3::new(0.0, 0.0, 2000.0),
            ..Body::default()
        },
    );
    let near = w.near;
    w.state.bodies[near.index()].position = DVec3::new(0.0, 0.0, 120_000.0);
    let player = w.state.player().unwrap();
    w.run(41);
    assert_eq!(w.level(mate), Detail::Full, "in sight");
    assert!(!w.state.detail.observes(mate), "no hostile within reach");
    assert!(w.state.detail.observes(player));
    w.state.bodies[near.index()].position = DVec3::new(3000.0, 0.0, 2000.0);
    w.run(21);
    assert!(w.state.detail.observes(mate), "a hostile 3 km off");
}

/// A neutral ship near the boat does not watch while she is at peace with the neutrals; once
/// she has hit one of them it watches and holds her in sight.
#[test]
fn a_neutral_watches_the_boat_that_hit_a_neutral() {
    let mut w = world(3, 60_000.0, false);
    w.state.detail.config.hold = 0.0;
    let near = w.near;
    w.state.units[near.index()].side = Side::Neutral;
    w.state.bodies[near.index()].position = DVec3::new(0.0, 0.0, 1000.0);
    let player = w.state.player().unwrap();
    w.run(20 * 60);
    assert_eq!(w.level(near), Detail::Full, "in sight");
    assert!(!w.state.detail.observes(near), "at peace");
    assert!(!w.state.sensors.holds(near, player));
    let mut events = vec![SimEvent {
        tick: w.state.tick,
        kind: SimEventKind::ShellHit {
            shooter: player,
            mount: 0,
            target: near,
            position: DVec3::ZERO,
        },
    }];
    let mut held = false;
    for _ in 0..20 * 60 {
        step(&mut w.state, &[], &mut events);
        held |= w.state.sensors.holds(near, player);
    }
    assert!(w.state.detail.observes(near), "her enemy now");
    assert!(held, "it sees her");
}

#[test]
fn engagement_keeps_a_ship_in_play() {
    let mut w = world(3, 60_000.0, false);
    w.run(20);
    assert_eq!(w.level(w.lone), Detail::Kinematic);
    let tick = w.state.tick;
    w.state.ai.alert(w.lone, tick);
    w.run(20);
    assert_eq!(w.level(w.lone), Detail::Full, "alerted");
    // A convoy member alerted brings the whole group back.
    let m = w.members[0];
    let tick = w.state.tick;
    w.state.ai.alert(m, tick);
    w.run(20);
    assert!(!w.state.detail.grouped(w.convoy));
    for &u in &w.members {
        assert_eq!(w.level(u), Detail::Full, "the formation comes back whole");
    }
}

/// The player's first contact with each unit (tick).
fn first_contacts(w: &World, player: UnitId) -> BTreeMap<u32, u64> {
    let mut out = BTreeMap::new();
    for e in &w.events {
        if let SimEventKind::ContactGained { observer, target } = e.kind
            && observer == player
        {
            out.entry(target.0).or_insert(e.tick.0);
        }
    }
    out
}

#[test]
#[ignore = "slow: three simulated hours of two convoys"]
fn stress_detail_far_convoy_runs_as_a_group_and_matches_full_detail_in_sight() {
    let north = 52_000.0;
    let mut full = world(5, north, true);
    let mut lod = world(5, north, false);
    let player = lod.state.player().unwrap();
    let mut was_grouped = false;
    // The escorts' first contact with the boat (by eye or ear), per run.
    let mut on_boat: [BTreeMap<u32, u64>; 2] = [BTreeMap::new(), BTreeMap::new()];
    let mut back = None;
    let mut lone_back = None;
    for t in 0..20 * 3 * 3600 {
        full.tick();
        lod.tick();
        if t % 20 == 0 {
            for (k, w) in [&full, &lod].into_iter().enumerate() {
                for &e in &w.members[9..] {
                    let s = &w.state.sensors;
                    if s.holds(e, player) || s.acoustic.hears(e, player) {
                        on_boat[k].entry(e.0).or_insert(t);
                    }
                }
            }
        }
        let grouped = lod.state.detail.grouped(lod.convoy);
        was_grouped |= grouped;
        if was_grouped && !grouped && back.is_none() {
            back = Some(t);
        }
        if lone_back.is_none() && t > 40 && lod.level(lod.lone) == Detail::Full {
            lone_back = Some(t);
            let e = flat(lod.at(lod.lone) - full.at(full.lone));
            println!(
                "lone ship in play after {:.0} s: {e:.0} m from full detail",
                t as f64 / 20.0
            );
            // Out of play the ship steps once a second with a simple turn (`physics::
            // kinematic`): where it goes holds to about 1 % of the way.
            assert!(e < 500.0, "lone ship {e:.0} m off");
        }
        if back.is_some_and(|b| t == b) {
            let (vf, vl) = (
                full.state.convoy.view(full.convoy).unwrap(),
                lod.state.convoy.view(lod.convoy).unwrap(),
            );
            let guide = flat(vf.position - vl.position);
            let (mut merchants, mut escorts) = (0.0f64, 0.0f64);
            for (k, &u) in lod.members.iter().enumerate() {
                let e = flat(lod.at(u) - full.at(u));
                if k < 9 {
                    merchants = merchants.max(e);
                } else {
                    escorts = escorts.max(e);
                }
            }
            let range = flat(vl.position);
            println!(
                "convoy in play after {:.0} s at {:.1} km: guide {guide:.0} m, merchants {merchants:.0} m, escorts {escorts:.0} m from full detail; speed {:.2} / {:.2} m/s",
                t as f64 / 20.0,
                range / 1000.0,
                vf.speed,
                vl.speed
            );
            assert!(range > 25_000.0, "in play before it could be seen");
            assert!(guide < 100.0, "guide {guide:.0} m off");
            assert!(merchants < 200.0, "merchants {merchants:.0} m off");
            assert!(escorts < 300.0, "escorts {escorts:.0} m off");
            // Restored without overlaps.
            for (i, &a) in lod.members.iter().enumerate() {
                for &b in &lod.members[i + 1..] {
                    assert!(
                        flat(lod.at(a) - lod.at(b)) > 400.0,
                        "{a:?} and {b:?} overlap"
                    );
                }
            }
        }
        if back.is_some_and(|b| t >= b + 20 * 4500) && lone_back.is_some() {
            break;
        }
    }
    assert!(was_grouped, "the convoy ran as a group");
    assert!(back.is_some(), "the convoy came into play");
    assert!(lone_back.is_some(), "the lone ship came into play");
    let collisions = |w: &World| {
        w.events
            .iter()
            .filter_map(|e| match e.kind {
                SimEventKind::Collision { a, b, .. } => Some((e.tick.0 / 20, a.0, b.0)),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    println!(
        "collisions full {:?} lod {:?}",
        collisions(&full),
        collisions(&lod)
    );
    // Every tick the hulls close again lands a blow of its own, so a grinding contact counts its
    // blows by the hulls' fine motion: compare the contacts (a pair's blows less than 5 s apart).
    let contacts = |k: Vec<(u64, u32, u32)>| {
        let mut out: Vec<(u64, u32, u32)> = Vec::new();
        let mut last: BTreeMap<(u32, u32), u64> = BTreeMap::new();
        for (t, a, b) in k {
            if last.insert((a, b), t).is_none_or(|was| t > was + 5) {
                out.push((t, a, b));
            }
        }
        out
    };
    let (kf, kl) = (contacts(collisions(&full)), contacts(collisions(&lod)));
    println!("contacts full {kf:?} lod {kl:?}");
    assert_eq!(kf.len(), kl.len(), "the same collisions");
    for (f, l) in kf.iter().zip(&kl) {
        assert_eq!((f.1, f.2), (l.1, l.2), "the same hulls collide");
        assert!(
            f.0.abs_diff(l.0) <= 10,
            "collisions {f:?} and {l:?} more than 10 s apart"
        );
    }
    // None among the formation handed back.
    assert!(kl.iter().all(|c| c.1 == player.0 || c.2 == player.0));
    // The player sees the same ships at nearly the same times.
    let (cf, cl) = (first_contacts(&full, player), first_contacts(&lod, player));
    assert_eq!(
        cf.keys().collect::<Vec<_>>(),
        cl.keys().collect::<Vec<_>>(),
        "the same contacts"
    );
    let worst = cf
        .iter()
        .map(|(k, &t)| t.abs_diff(cl[k]) as f64 / 20.0)
        .fold(0.0, f64::max);
    println!(
        "contacts: {} ships, first sightings at most {worst:.1} s apart",
        cf.len()
    );
    // Within the time the far ships' simpler steps put them off their full-detail place
    // (the lone ship's few hundred metres at its speed).
    assert!(worst <= 45.0, "first sightings {worst:.1} s apart");
    // The escorts find the boat alike, and attack alike.
    assert_eq!(
        on_boat[0].keys().collect::<Vec<_>>(),
        on_boat[1].keys().collect::<Vec<_>>()
    );
    let late = on_boat[0]
        .iter()
        .map(|(k, &t)| t.abs_diff(on_boat[1][k]) as f64 / 20.0)
        .fold(0.0, f64::max);
    let charges = |w: &World| {
        w.events
            .iter()
            .filter(|e| matches!(e.kind, SimEventKind::DepthChargesInWater { .. }))
            .count()
    };
    println!(
        "escorts on the boat: {} of 4, at most {late:.1} s apart; patterns {} / {}",
        on_boat[0].len(),
        charges(&full),
        charges(&lod)
    );
    assert!(late <= 10.0, "escorts' contacts {late:.1} s apart");
    assert_eq!(charges(&full), charges(&lod));
}

#[test]
#[ignore = "slow: runs a convoy into play, then twice again"]
fn stress_detail_save_round_trips_at_every_level_and_runs_deterministically() {
    let north = 52_000.0;
    let mut w = world(9, north, false);
    w.run(20 * 30);
    assert!(w.state.detail.grouped(w.convoy));
    assert_eq!(w.level(w.lone), Detail::Kinematic);
    round_trip(&mut w, 9, north, 20 * 45);
    // Into play: the same again at full detail.
    while w.state.detail.grouped(w.convoy) {
        w.run(20 * 60);
        assert!(w.state.tick.0 < 20 * 3 * 3600, "never came into play");
    }
    round_trip(&mut w, 9, north, 20 * 45);
    // Two runs from the start are the same to the bit.
    let mut a = world(9, north, false);
    let mut b = world(9, north, false);
    a.run(20 * 120);
    b.run(20 * 120);
    assert_eq!(save_text(&a.state), save_text(&b.state));
}
