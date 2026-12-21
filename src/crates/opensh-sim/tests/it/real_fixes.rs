//! Real-data group `real_fixes`: one regression test per player-visible combat and crew
//! fault OpenSH must never have (`documentation/game/fixes.md`, the rows naming these
//! tests). Every test runs the built-in slice (or its escort version) of each configured
//! set: the gun crews firing at will spare friendly and neutral units and are offered a
//! surfaced enemy boat; the aft torpedo room's men and the damage-control team take their
//! rooms' hits; medal hit points hold through a long run; the wounded go to the bunks while
//! fatigue is held; a sinking ship's screws stop and the hydrophone loses her; lock and
//! engage on a lapsed contact do nothing. `#[ignore]`; roots from `OPENSH_DATA`,
//! `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX` (each set skipped if unset). Run from `src/` with
//! `cargo test -p opensh-sim --profile realtest --test it -- --ignored real_fixes --nocapture`.

use std::sync::atomic::{AtomicBool, Ordering};

use glam::DVec3;
use opensh_sim::command::{Command, EngineOrder, Order};
use opensh_sim::crew::{Compartment, CrewCommand, Health};
use opensh_sim::data::UnitCatalog;
use opensh_sim::guns::{FireMode, GunCommand, GunRole, GunStation};
use opensh_sim::mission::{SLICE_DATE, SLICE_MERCHANT_CLASS, SLICE_PLAYER_CLASS};
use opensh_sim::scenario_ops::{self, Data, Position, SpawnSpec, UnitRef, WorldOrder};
use opensh_sim::sensors::periscope::Scope;
use opensh_sim::{Side, SimEvent, SimEventKind, SimState, TdcCommand, UnitId, UnitKind, step};
use opensh_testkit::par_sets;
use opensh_vfs::Vfs;

const TPS: u64 = opensh_sim::TICKS_PER_SECOND as u64;

/// The slice of `vfs` (seed `seed`) with every unit but the player's boat moved 90 km away.
fn lone_slice(vfs: &Vfs, seed: u64) -> (SimState, UnitId) {
    let mut state = opensh_sim::mission::slice_scenario(vfs, seed)
        .expect("slice scenario")
        .state;
    let boat = state.player().expect("the player's boat");
    for id in state.ids().filter(|&id| id != boat).collect::<Vec<_>>() {
        state.bodies[id.index()].position = DVec3::new(0.0, 0.0, 90_000.0);
    }
    (state, boat)
}

/// Spawns a complete unit of `class` (as the mission loader makes it) at `bearing` (deg)
/// and `range` (m) from the player's boat; its id.
#[allow(clippy::too_many_arguments)]
fn spawn(
    state: &mut SimState,
    vfs: &Vfs,
    catalog: &UnitCatalog,
    class: &str,
    side: Side,
    bearing: f64,
    range: f64,
    height: Option<f64>,
) -> UnitId {
    let order = WorldOrder::Spawn(SpawnSpec {
        class: class.to_string(),
        side,
        at: Position {
            from: UnitRef::Player,
            bearing_deg: bearing,
            range_m: range,
        },
        heading_deg: 0.0,
        speed_kn: 0.0,
        depth: None,
        height,
        crew: None,
        name: None,
    });
    let data = Data {
        vfs,
        catalog,
        date: SLICE_DATE,
    };
    scenario_ops::apply(state, Some(data), &order, &mut Vec::new())
        .unwrap_or_else(|e| panic!("spawn {class}: {e}"));
    UnitId(state.units.len() as u32 - 1)
}

/// The orders of a gun station manned and firing at will.
fn fire_at_will(boat: UnitId, station: GunStation) -> [Order; 2] {
    [
        GunCommand::Man {
            station,
            manned: true,
        },
        GunCommand::Mode {
            station,
            mode: FireMode::FireAtWill,
        },
    ]
    .map(|g| Order {
        unit: boat,
        command: Command::Guns(g),
    })
}

/// An aircraft class of the set that carries no anti-submarine stores (any aircraft if
/// none), so it never attacks.
fn quiet_aircraft(vfs: &Vfs, catalog: &UnitCatalog) -> Option<String> {
    use opensh_sim::state::ClassParams;
    let mut any = None;
    for e in catalog
        .entries()
        .iter()
        .filter(|e| e.kind == UnitKind::Aircraft)
    {
        let Ok(class) = catalog.load(vfs, &e.class_name) else {
            continue;
        };
        let ClassParams::Aircraft(p) = &class.params else {
            continue;
        };
        if p.asw_loadout().is_none() {
            return Some(e.class_name.clone());
        }
        any.get_or_insert_with(|| e.class_name.clone());
    }
    any
}

/// The deck gun and the flak, firing at will, never fire on (nor lay on) a friendly or a
/// neutral ship or aircraft; the deck gun does fire on the hostile ship placed with them.
#[test]
#[ignore]
fn real_fixes_gun_crews_firing_at_will_spare_friendly_and_neutral_units() {
    par_sets(|set, vfs| {
        let catalog = UnitCatalog::build(vfs);
        let (mut state, boat) = lone_slice(vfs, 2);
        let friend = spawn(
            &mut state,
            vfs,
            &catalog,
            SLICE_MERCHANT_CLASS,
            Side::Axis,
            60.0,
            1500.0,
            None,
        );
        let neutral = spawn(
            &mut state,
            vfs,
            &catalog,
            SLICE_MERCHANT_CLASS,
            Side::Neutral,
            150.0,
            1500.0,
            None,
        );
        let enemy = spawn(
            &mut state,
            vfs,
            &catalog,
            SLICE_MERCHANT_CLASS,
            Side::Allies,
            270.0,
            1500.0,
            None,
        );
        let mut spared = vec![friend, neutral];
        if let Some(plane) = quiet_aircraft(vfs, &catalog) {
            for (side, bearing) in [(Side::Axis, 20.0), (Side::Neutral, 200.0)] {
                spared.push(spawn(
                    &mut state,
                    vfs,
                    &catalog,
                    &plane,
                    side,
                    bearing,
                    1200.0,
                    Some(300.0),
                ));
            }
        }
        let has_flak = state
            .guns
            .mounts(boat)
            .iter()
            .any(|m| m.gun.role == GunRole::AntiAircraft);
        let mut orders: Vec<Order> = fire_at_will(boat, GunStation::Deck).to_vec();
        if has_flak {
            orders.extend(fire_at_will(boat, GunStation::Flak));
        }
        let mut events = Vec::new();
        step(&mut state, &orders, &mut events);
        let mut at_enemy = 0;
        for _ in 0..(120 * TPS) {
            events.clear();
            step(&mut state, &[], &mut events);
            for e in &events {
                if let SimEventKind::GunFired {
                    unit,
                    target: Some(t),
                    ..
                } = e.kind
                    && unit == boat
                {
                    assert!(
                        !spared.contains(&t),
                        "{set}: the boat fired on {} ({:?})",
                        state.units[t.index()].name,
                        state.units[t.index()].side
                    );
                    at_enemy += usize::from(t == enemy);
                }
            }
            for m in state.guns.mounts(boat) {
                assert!(
                    m.target().is_none_or(|t| !spared.contains(&t)),
                    "{set}: a {:?} mount laid on a friendly or neutral unit",
                    m.station
                );
            }
        }
        println!(
            "{set}: {} friendly and neutral units spared; {at_enemy} rounds at the enemy ship",
            spared.len()
        );
        assert!(at_enemy > 0, "{set}: the deck gun fired on the enemy ship");
    });
}

/// A surfaced enemy submarine is a target the deck gun takes when firing at will.
#[test]
#[ignore = "fault: the player's deck gun firing at will takes enemy ships only; a surfaced enemy boat is never offered"]
fn real_fixes_a_surfaced_enemy_boat_is_offered_to_the_deck_gun() {
    par_sets(|set, vfs| {
        let catalog = UnitCatalog::build(vfs);
        let (mut state, boat) = lone_slice(vfs, 2);
        let sub = spawn(
            &mut state,
            vfs,
            &catalog,
            SLICE_PLAYER_CLASS,
            Side::Allies,
            45.0,
            1500.0,
            None,
        );
        // Held on the surface, stopped.
        let hold = WorldOrder::Steer {
            unit: UnitRef::Id(sub.0),
            course_deg: 0.0,
            speed_kn: 0.0,
            depth: Some(0.0),
        };
        scenario_ops::apply(&mut state, None, &hold, &mut Vec::new()).unwrap();
        let mut events = Vec::new();
        step(
            &mut state,
            &fire_at_will(boat, GunStation::Deck),
            &mut events,
        );
        let mut taken = false;
        for _ in 0..(90 * TPS) {
            events.clear();
            step(&mut state, &[], &mut events);
            let surfaced = state.bodies[sub.index()].depth() < 2.0;
            let laid = state
                .guns
                .mounts(boat)
                .iter()
                .any(|m| m.station == GunStation::Deck && m.target() == Some(sub));
            let fired = events.iter().any(|e| {
                matches!(e.kind, SimEventKind::GunFired { unit, target, .. }
                    if unit == boat && target == Some(sub))
            });
            if state.tick.0 % (30 * TPS) == 0 {
                println!(
                    "{set}: {:.0} s: enemy boat at {:.1} m, held {}, laid {laid}",
                    state.tick.seconds(),
                    state.bodies[sub.index()].depth(),
                    state.sensors.holds(boat, sub)
                );
            }
            if surfaced && (laid || fired) {
                taken = true;
                break;
            }
        }
        println!("{set}: deck gun took the surfaced enemy boat: {taken}");
        assert!(taken, "{set}: the surfaced enemy boat was never engaged");
    });
}

/// The hit points of the men in `c` together.
fn room_hit_points(state: &SimState, boat: UnitId, c: Compartment) -> f64 {
    let crew = state.crew.get(boat).expect("crew");
    crew.members_in(c)
        .iter()
        .map(|&k| crew.members[usize::from(k)].hit_points)
        .sum()
}

/// A charge of `strength` going off `out` metres beyond one end of the boat (`aft`: the
/// stern), 3 m down.
fn blast_at_end(state: &SimState, boat: UnitId, aft: bool, strength: f64) -> SimEvent {
    let body = state.bodies[boat.index()];
    let half = state.damage.hull(boat).map_or(33.0, |h| h.length / 2.0);
    let along = if aft { -(half + 2.0) } else { half + 2.0 };
    SimEvent {
        tick: state.tick,
        kind: SimEventKind::Explosion {
            position: body.position + body.forward() * along + DVec3::new(0.0, -3.0, 0.0),
            strength,
        },
    }
}

/// Runs `seconds` with `first` the first tick's events.
fn run_with(state: &mut SimState, first: Vec<SimEvent>, seconds: u64) {
    let mut events = first;
    for _ in 0..(seconds * TPS) {
        step(state, &[], &mut events);
        events.clear();
    }
}

/// The aft torpedo room has its zone's hit points like the other rooms, and a charge off
/// the stern wounds its men as one off the bow wounds the bow room's.
#[test]
#[ignore]
fn real_fixes_the_aft_torpedo_room_crew_takes_hits_like_any_room() {
    par_sets(|set, vfs| {
        let mut lost = Vec::new();
        for (aft, room) in [
            (false, Compartment::BowTorpedo),
            (true, Compartment::SternTorpedo),
        ] {
            let (mut state, boat) = lone_slice(vfs, 4);
            run_with(&mut state, Vec::new(), 1);
            if state.crew.get(boat).unwrap().members_in(room).is_empty() {
                // A set whose watch leaves the room empty: man it.
                let man = Order {
                    unit: boat,
                    command: Command::Crew(CrewCommand::Man(room)),
                };
                step(&mut state, &[man], &mut Vec::new());
                run_with(&mut state, Vec::new(), 30);
            }
            let crew = state.crew.get(boat).unwrap();
            assert!(
                crew.room_hit_points(room) > 0.0,
                "{set}: {room:?} has no hit points"
            );
            assert!(
                !crew.members_in(room).is_empty(),
                "{set}: {room:?} unmanned"
            );
            let before = room_hit_points(&state, boat, room);
            let blast = blast_at_end(&state, boat, aft, 600.0);
            run_with(&mut state, vec![blast], 2);
            let after = room_hit_points(&state, boat, room);
            println!(
                "{set}: {room:?} ({} hit points): its men {before:.0} -> {after:.0} hit points",
                state.crew.get(boat).unwrap().room_hit_points(room)
            );
            lost.push(before - after);
        }
        assert!(
            lost[0] > 0.0,
            "{set}: the bow charge hurt nobody: test setup"
        );
        assert!(
            lost[1] > 0.0,
            "{set}: the aft torpedo room's men took no hits"
        );
    });
}

/// The damage-control team, manned and sent to a damaged room, shares the hits that
/// room's men take.
#[test]
#[ignore]
fn real_fixes_the_damage_control_team_takes_the_hits_of_its_room() {
    par_sets(|set, vfs| {
        let (mut state, boat) = lone_slice(vfs, 4);
        let room = Compartment::SternTorpedo;
        // A little damage to the room, so the team has work there.
        let hull = opensh_sim::damage::equipment::hull_index(room).unwrap();
        state.damage.set_compartment_damage(boat, hull, 0.3);
        run_with(&mut state, Vec::new(), 1);
        // The team manned, then sent to the room.
        let man = Order {
            unit: boat,
            command: Command::Crew(CrewCommand::Man(Compartment::DamageControl)),
        };
        step(&mut state, &[man], &mut Vec::new());
        run_with(&mut state, Vec::new(), 30);
        let order = Order {
            unit: boat,
            command: Command::Crew(CrewCommand::Repair(Some(room))),
        };
        step(&mut state, &[order], &mut Vec::new());
        let refused = state.crew.get(boat).unwrap().last_refusal();
        assert_eq!(refused, None, "{set}: the repair order was refused");
        for _ in 0..120 {
            if state.crew.get(boat).unwrap().team_at() == Some(room) {
                break;
            }
            run_with(&mut state, Vec::new(), 1);
        }
        let crew = state.crew.get(boat).unwrap();
        assert_eq!(
            crew.team_at(),
            Some(room),
            "{set}: the team went to {room:?} ({:?})",
            state.damage.repair_state(boat)
        );
        let team = crew.members_in(Compartment::DamageControl);
        assert!(!team.is_empty(), "{set}: no damage-control team");
        let hp = |s: &SimState| -> f64 {
            let c = s.crew.get(boat).unwrap();
            team.iter()
                .map(|&k| c.members[usize::from(k)].hit_points)
                .sum()
        };
        let before = hp(&state);
        let blast = blast_at_end(&state, boat, true, 600.0);
        run_with(&mut state, vec![blast], 2);
        let after = hp(&state);
        println!(
            "{set}: team of {} at {room:?}: {before:.0} -> {after:.0} hit points",
            team.len()
        );
        assert!(
            after < before,
            "{set}: the team took none of its room's hits"
        );
    });
}

/// A man's medal hit points stay his through hours at sea: resting in the bunks, a hurt
/// man heals up to his rank's hit points plus his medals', not to his rank's alone, and the
/// bonus is still his after eight hours.
#[test]
#[ignore]
fn real_fixes_medal_hit_points_last_through_a_patrol_and_a_bunk_watch() {
    par_sets(|set, vfs| {
        let (mut state, boat) = lone_slice(vfs, 5);
        run_with(&mut state, Vec::new(), 1);
        let crew = state.crew.get_mut(boat).unwrap();
        let k = [Compartment::BowQuarters, Compartment::SternQuarters]
            .into_iter()
            .find_map(|c| crew.members_in(c).first().copied())
            .unwrap_or_else(|| panic!("{set}: nobody in the bunks"));
        let m = &mut crew.members[usize::from(k)];
        m.hp_bonus = 10.0;
        let rank = crew.rules.rank(m.grade).hit_points;
        let whole = m.max_hit_points(&crew.rules.rank(m.grade));
        assert_eq!(whole, rank + 10.0, "{set}");
        // Hurt to below his rank's own hit points, not wounded.
        crew.members[usize::from(k)].hit_points = rank - 2.0;
        let mut events = Vec::new();
        for t in 0..(8 * 3600 * TPS) {
            events.clear();
            step(&mut state, &[], &mut events);
            if t % (60 * TPS) == 0 {
                let m = &state.crew.get(boat).unwrap().members[usize::from(k)];
                assert_eq!(m.hp_bonus, 10.0, "{set}: the bonus after {} s", t / TPS);
                assert!(m.hit_points <= whole, "{set}: above his whole hit points");
            }
        }
        let crew = state.crew.get(boat).unwrap();
        let m = &crew.members[usize::from(k)];
        println!(
            "{set}: after 8 h in {:?}: bonus {}, {} of {whole} hit points (rank {rank})",
            m.compartment, m.hp_bonus, m.hit_points
        );
        assert_eq!(m.hp_bonus, 10.0, "{set}");
        assert_eq!(m.max_hit_points(&crew.rules.rank(m.grade)), whole, "{set}");
        assert_eq!(m.hit_points, whole, "{set}: healed to rank plus medals");
    });
}

/// While fatigue is held (the compression above the watch limit) a wounded man is carried
/// from his station to a free bunk.
#[test]
#[ignore]
fn real_fixes_the_wounded_move_to_free_bunks_above_the_watch_compression() {
    par_sets(|set, vfs| {
        let (mut state, boat) = lone_slice(vfs, 6);
        run_with(&mut state, Vec::new(), 1);
        let crew = state.crew.get_mut(boat).unwrap();
        let k = crew.members_in(Compartment::BowTorpedo)[0];
        let hp = crew.members[usize::from(k)].hit_points;
        assert_eq!(crew.wound(k, hp), Some(Health::Wounded), "{set}");
        run_with(&mut state, Vec::new(), 1);
        assert_eq!(
            state.crew.get(boat).unwrap().members[usize::from(k)].compartment,
            Some(Compartment::BowTorpedo),
            "{set}: at ×1 he stays at his station"
        );
        let hold = Order {
            unit: boat,
            command: Command::HoldFatigue(true),
        };
        step(&mut state, &[hold], &mut Vec::new());
        run_with(&mut state, Vec::new(), 1);
        let at = state.crew.get(boat).unwrap().members[usize::from(k)].compartment;
        println!("{set}: the wounded man is in {at:?}");
        assert!(
            at.is_some_and(Compartment::is_quarters),
            "{set}: the wounded man stayed in {at:?}"
        );
    });
}

/// A ship foundering after two torpedo hits stops her screws: once they have stood still
/// for a while she makes no screw noise, and the dived boat's hydrophone loses her before
/// she is gone.
#[test]
#[ignore = "fault: a foundering ship whose screws have stopped is still heard; her screw noise follows her engine throttle, not her turning screws"]
fn real_fixes_a_sinking_ships_screws_stop_and_the_hydrophone_loses_her() {
    par_sets(|set, vfs| {
        let mut state = opensh_sim::mission::slice_scenario(vfs, 7)
            .expect("slice")
            .state;
        let boat = state.player().unwrap();
        let merchant = UnitId(1);
        let dive = Order {
            unit: boat,
            command: Command::Depth(30.0),
        };
        let mut events = Vec::new();
        step(&mut state, &[dive], &mut events);
        let heard = |s: &SimState| {
            s.sensors
                .acoustic
                .heard()
                .iter()
                .any(|h| h.target == merchant)
        };
        let mut t = 0;
        while !heard(&state) && t < 600 * TPS {
            events.clear();
            step(&mut state, &[], &mut events);
            t += 1;
        }
        assert!(
            heard(&state),
            "{set}: the hydrophone never heard the merchant"
        );
        let keel = state.bodies[merchant.index()].depth();
        let noise0 = opensh_sim::sensors::acoustic::unit_noise(&state, merchant, keel);
        // Two warheads into her side, a third of her length apart.
        let body = state.bodies[merchant.index()];
        events.clear();
        for along in [-20.0, 20.0] {
            let position = body.position + body.forward() * along + DVec3::new(0.0, -4.0, 0.0);
            events.push(SimEvent {
                tick: state.tick,
                kind: SimEventKind::TorpedoHit {
                    torpedo: merchant,
                    target: merchant,
                    position,
                },
            });
            events.push(SimEvent {
                tick: state.tick,
                kind: SimEventKind::Explosion {
                    position,
                    strength: 2000.0,
                },
            });
        }
        let (start, mut stopped, mut lost) = (state.tick.seconds(), None, None);
        let mut noise_after_stop: f64 = 0.0;
        for _ in 0..(900 * TPS) {
            step(&mut state, &[], &mut events);
            events.clear();
            if !state.units[merchant.index()].alive {
                break;
            }
            let now = state.tick.seconds() - start;
            // Her screws as the player sees them turn (the revolutions, flooding in them).
            let turning = opensh_sim::snapshot::view_shaft_share(&state, merchant) > 1e-6;
            if turning {
                stopped = None;
                continue;
            }
            let since = *stopped.get_or_insert(now);
            if now - since < 10.0 {
                continue;
            }
            let keel = state.bodies[merchant.index()].depth();
            noise_after_stop = noise_after_stop.max(opensh_sim::sensors::acoustic::unit_noise(
                &state, merchant, keel,
            ));
            if !heard(&state) {
                lost = Some(now);
                break;
            }
        }
        println!(
            "{set}: noise {noise0:.3} before the hits; screws stopped at {stopped:?} s, noise after {noise_after_stop:.3}, hydrophone lost her at {lost:?} s"
        );
        assert!(
            stopped.is_some(),
            "{set}: her screws never stopped while she floated"
        );
        assert!(
            noise_after_stop <= 1e-9,
            "{set}: stopped screws still make noise {noise_after_stop}"
        );
        assert!(
            lost.is_some(),
            "{set}: the hydrophone heard the foundering ship until she was gone"
        );
    });
}

/// The player's orders by second in the escort scenario: ahead standard, a turn, periscope
/// depth with the attack periscope up, a torpedo at the merchant, flank speed, a crash
/// dive. The escort hears the boat and hunts her.
fn escort_orders(second: u64, boat: UnitId) -> Vec<Order> {
    let c = match second {
        1 => vec![Command::Telegraph(EngineOrder::Standard)],
        20 => vec![Command::Course(1.0)],
        40 => vec![Command::Depth(12.0)],
        90 => vec![Command::Periscope {
            scope: Scope::Attack,
            extension: 1.0,
        }],
        120 => vec![Command::Fire {
            tube: 0,
            course: 0.8,
            depth: 3.0,
            speed_setting: 0,
        }],
        150 => vec![Command::Telegraph(EngineOrder::Flank)],
        200 => vec![Command::CrashDive],
        _ => Vec::new(),
    };
    c.into_iter()
        .map(|command| Order {
            unit: boat,
            command,
        })
        .collect()
}

/// One tick of the escort run with `extra` orders; its events.
fn escort_tick(state: &mut SimState, boat: UnitId, extra: &[Order]) -> Vec<SimEvent> {
    let mut orders = if state.tick.0.is_multiple_of(TPS) {
        escort_orders(state.tick.0 / TPS, boat)
    } else {
        Vec::new()
    };
    orders.extend_from_slice(extra);
    let mut events = Vec::new();
    step(state, &orders, &mut events);
    events
}

/// A contact the boat held and lost: the TDC refuses to lock it (unless it is in plain
/// sight) and the deck gun ordered at it never fires while no sensor holds it.
#[test]
#[ignore]
fn real_fixes_lock_and_engage_on_an_expired_contact_do_nothing() {
    let tried = AtomicBool::new(false);
    par_sets(|set, vfs| {
        let mut s = opensh_sim::asw::slice_escort_scenario(vfs, 3)
            .unwrap()
            .state;
        let boat = s.player().expect("the player's boat");
        let mut lost = None;
        while s.tick.0 < 600 * TPS {
            for e in escort_tick(&mut s, boat, &[]) {
                if let SimEventKind::ContactLost { observer, target } = e.kind
                    && observer == boat
                    && matches!(
                        s.units[target.index()].kind,
                        UnitKind::Ship | UnitKind::Submarine
                    )
                {
                    lost = Some(target);
                }
            }
            if let Some(t) = lost {
                if s.sensors.holds(boat, t) {
                    lost = None;
                } else {
                    break;
                }
            }
        }
        let Some(contact) = lost else {
            eprintln!("{set}: the boat lost no contact by 600 s");
            return;
        };
        tried.store(true, Ordering::Relaxed);
        let orders: Vec<Order> = [
            Command::Tdc(TdcCommand::Lock(Some(contact))),
            Command::Guns(GunCommand::Target {
                station: GunStation::Deck,
                target: Some(contact),
            }),
            Command::Guns(GunCommand::Mode {
                station: GunStation::Deck,
                mode: FireMode::FireAtWill,
            }),
        ]
        .into_iter()
        .map(|command| Order {
            unit: boat,
            command,
        })
        .collect();
        let in_sight = opensh_sim::tdc::sight::in_plain_sight(&s, boat, contact);
        let mut events = escort_tick(&mut s, boat, &orders);
        let locked = s.tdc.get(boat).and_then(|t| t.lock);
        println!(
            "{set}: contact {} lost at {:.0} s; in plain sight {in_sight}, locked {locked:?}",
            s.units[contact.index()].name,
            s.tick.seconds()
        );
        if !in_sight {
            assert_eq!(locked, None, "{set}: locked on a lapsed contact");
        }
        for _ in 0..(60 * TPS) {
            if !s.sensors.holds(boat, contact) {
                assert!(
                    !events.iter().any(|e| matches!(e.kind,
                        SimEventKind::GunFired { unit, target, .. }
                            if unit == boat && target == Some(contact))),
                    "{set}: fired on a contact nobody holds"
                );
            }
            events = escort_tick(&mut s, boat, &[]);
        }
    });
    if opensh_testkit::first_set().is_some() {
        assert!(
            tried.load(Ordering::Relaxed),
            "no set's boat lost a contact"
        );
    }
}
