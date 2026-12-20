use super::*;
use crate::physics::{HullDims, KNOT, Propulsion, ShipParams};
use crate::state::{Side, UnitClass};
use crate::{Body, Order, step};

fn class(params: ClassParams) -> UnitClass {
    UnitClass {
        name: "unit".into(),
        model: String::new(),
        params,
    }
}

/// The player's boat (deck gun and one flak gun) with a merchant 1.5 km north, the
/// boat's reference point `depth` m under the sea.
fn world(depth: f64) -> (SimState, UnitId, UnitId) {
    let mut state = SimState::new(3);
    let hull = HullDims {
        length: 67.1,
        beam: 6.2,
        draught: 4.8,
    };
    let b = state.add_class(class(ClassParams::Submarine(SubmarineParams {
        ship: ShipParams {
            hull,
            mass: 761.0e3,
            propulsion: Propulsion {
                max_speed: 17.0 * KNOT,
                ..Propulsion::default()
            },
            ..ShipParams::default()
        },
        submerged_mass: 865.0e3,
        ..SubmarineParams::default()
    })));
    let s = state.add_class(class(ClassParams::Ship(ShipParams {
        hull: HullDims {
            length: 78.3,
            beam: 10.6,
            draught: 6.8,
        },
        mass: 2.325e6,
        unit_type: 102,
        ..ShipParams::default()
    })));
    let boat = state.spawn(
        "boat",
        UnitKind::Submarine,
        Side::Axis,
        b,
        true,
        Body {
            position: DVec3::new(0.0, -depth, 0.0),
            ..Body::default()
        },
    );
    let ship = state.spawn(
        "ship",
        UnitKind::Ship,
        Side::Allies,
        s,
        false,
        Body {
            position: DVec3::new(0.0, 0.0, -1500.0),
            ..Body::default()
        },
    );
    state.guns.set_mounts(
        boat,
        vec![
            Arc::new(GunParams::stand_in_deck_gun()),
            Arc::new(GunParams::stand_in_flak()),
        ],
    );
    (state, boat, ship)
}

fn man_and_fire(state: &mut SimState, boat: UnitId, ship: UnitId, events: &mut Vec<SimEvent>) {
    let mut orders = Vec::new();
    for station in [GunStation::Deck, GunStation::Flak] {
        for c in [
            GunCommand::Man {
                station,
                manned: true,
            },
            GunCommand::Target {
                station,
                target: Some(ship),
            },
            GunCommand::Mode {
                station,
                mode: FireMode::FireAtWill,
            },
        ] {
            orders.push(Order {
                unit: boat,
                command: Command::Guns(c),
            });
        }
    }
    step(state, &orders, events);
}

fn fired(events: &[SimEvent]) -> usize {
    events
        .iter()
        .filter(|e| matches!(e.kind, SimEventKind::GunFired { .. }))
        .count()
}

/// Holds the boat at `depth` for `seconds` (no physics order keeps her there).
fn hold(state: &mut SimState, boat: UnitId, depth: f64, seconds: f64, ev: &mut Vec<SimEvent>) {
    for _ in 0..(seconds / DT).round() as u64 {
        state.bodies[boat.index()].position.y = -depth;
        step(state, &[], ev);
    }
}

#[test]
fn submerged_guns_cannot_be_manned_aimed_or_fired() {
    // At periscope depth (and just awash, the casing under) nothing is manned, laid
    // or fired, whatever the scripted orders.
    for depth in [1.0, 7.5] {
        let (mut state, boat, ship) = world(depth);
        let mut events = Vec::new();
        man_and_fire(&mut state, boat, ship, &mut events);
        hold(&mut state, boat, depth, 60.0, &mut events);
        assert_eq!(fired(&events), 0, "{depth} m");
        let row = &state.guns.rows[boat.index()];
        assert_eq!(row.manned, [false; 2], "{depth} m");
        assert!(row.mounts.iter().all(|m| m.target.is_none()), "{depth} m");
        assert!(
            station_views(&state, boat)
                .iter()
                .all(|v| !v.ready && !v.firing),
            "{depth} m"
        );
    }
}

/// The surfaced boat at the origin, an AI escort `north` m north of it with `gun`, and an
/// enemy patrol aircraft; the escort has had 20 s to see both. Returns (state, escort,
/// boat, plane).
fn escort_scene(north: f64, gun: GunParams) -> (SimState, UnitId, UnitId, UnitId) {
    let (mut state, boat, ship) = world(0.0);
    state.bodies[ship.index()].position = DVec3::new(0.0, 0.0, -80_000.0);
    let e = state.add_class(class(ClassParams::Ship(ShipParams {
        hull: HullDims {
            length: 100.0,
            beam: 10.0,
            draught: 3.5,
        },
        mass: 1.8e6,
        unit_type: 4,
        ..ShipParams::default()
    })));
    let escort = state.spawn(
        "escort",
        UnitKind::Ship,
        Side::Allies,
        e,
        false,
        Body {
            position: DVec3::new(0.0, 0.0, -north),
            ..Body::default()
        },
    );
    let p = state.add_class(UnitClass {
        name: "plane".into(),
        model: String::new(),
        params: ClassParams::Aircraft(crate::air::AircraftParams::stand_in_patrol()),
    });
    let plane = state.spawn(
        "plane",
        UnitKind::Aircraft,
        Side::Axis,
        p,
        false,
        Body {
            position: DVec3::new(500.0, 300.0, -north),
            speed: 60.0,
            ..Body::default()
        },
    );
    state.guns.set_mounts(escort, vec![Arc::new(gun)]);
    let mut events = Vec::new();
    for _ in 0..(20.0 / DT) as u64 {
        state.bodies[plane.index()].position = DVec3::new(500.0, 300.0, -north);
        state.bodies[escort.index()].position = DVec3::new(0.0, 0.0, -north);
        state.bodies[boat.index()].position = DVec3::ZERO;
        step(&mut state, &[], &mut events);
    }
    (state, escort, boat, plane)
}

/// The escort's flak target with the aircraft `plane_range` m from the escort.
fn flak_target(
    state: &mut SimState,
    escort: UnitId,
    plane: UnitId,
    plane_range: f64,
) -> Option<UnitId> {
    let at = state.bodies[escort.index()].position;
    state.bodies[plane.index()].position = at + DVec3::new(plane_range, 300.0, 0.0);
    let m = state.guns.mounts(escort)[0].clone();
    choose_target(state, escort, &m)
}

#[test]
fn ai_flak_has_one_open_fire_distance_and_ranks_aircraft_first() {
    // The observer, 2026-12-13: `[AI AA guns] Max fire range` for aircraft and a surfaced
    // boat alike, an aircraft ranks higher, the weapon's rated range does not hold the
    // gunners back. A short-ranged flak mount (800 m rated).
    let mut flak = GunParams::stand_in_flak();
    flak.max_range = 800.0;
    flak.table = ballistics::RangeTable::new(flak.muzzle_speed, 800.0, 45.0, 75.0);
    let (mut state, escort, boat, plane) = escort_scene(900.0, flak);
    assert!(
        state.sensors.holds(escort, boat),
        "the escort sees the boat"
    );
    assert!(
        state.sensors.holds(escort, plane),
        "the escort sees the aircraft"
    );
    let open = state.guns.ai.aa.max_fire_range;
    assert_eq!(open, 1000.0);
    // Aircraft within the distance first; beyond it the boat (900 m, past the rated 800).
    assert_eq!(flak_target(&mut state, escort, plane, 950.0), Some(plane));
    assert_eq!(flak_target(&mut state, escort, plane, 1500.0), Some(boat));
    // The boat beyond the distance: nothing.
    state.bodies[escort.index()].position = DVec3::new(0.0, 0.0, -1100.0);
    assert_eq!(flak_target(&mut state, escort, plane, 1500.0), None);
    // A pack's longer distance (OAE 2500 m) holds for aircraft too.
    state.guns.ai.aa.max_fire_range = 2500.0;
    assert_eq!(flak_target(&mut state, escort, plane, 2400.0), Some(plane));
    assert_eq!(flak_target(&mut state, escort, plane, 2600.0), Some(boat));
}

#[test]
fn ai_main_guns_fire_beyond_their_reach_and_fall_short() {
    // Open-fire distance `[AI Cannons] Max fire range` (6000 m stock) is the only limit;
    // a gun rated for 1000 m fires at the boat 1500 m off and its rounds fall short.
    let mut gun = GunParams::stand_in_ship_gun();
    gun.max_range = 1000.0;
    gun.table = ballistics::RangeTable::new(gun.muzzle_speed, 1000.0, 30.0, 30.0);
    let (mut state, escort, boat, plane) = escort_scene(1500.0, gun);
    state.units[plane.index()].alive = false;
    assert_eq!(surface_reach(&state, escort), Some(6000.0));
    let mut events = Vec::new();
    let mut shells = Vec::new();
    for _ in 0..(60.0 / DT) as u64 {
        step(&mut state, &[], &mut events);
        for sh in &state.guns.shells {
            if sh.shooter == escort && !shells.iter().any(|s: &Shell| s.fired == sh.fired) {
                shells.push(sh.clone());
            }
        }
    }
    assert!(!shells.is_empty(), "the escort opens fire");
    for sh in &shells {
        assert_eq!(sh.outcome, ShellOutcome::Water);
        assert!(horizontal(sh.end - sh.origin) < 1300.0, "{:?}", sh.end);
    }
    assert!(state.damage.integrity(boat) >= 1.0 - 1e-9);
}

#[test]
fn crew_rating_scales_the_pause_and_the_spread() {
    // The observer's table (2026-12-13): rating → skill, spread share, pause share.
    for (rating, skill, spread, pause) in [
        (0, 0.2, 0.8, 1.0),
        (1, 0.4, 0.6, 0.8),
        (2, 0.6, 0.4, 0.6),
        (3, 0.8, 0.2, 0.4),
        (4, 1.0, 0.0, 0.2),
    ] {
        let s = crate::asw::Skill::from_rating(rating).0;
        assert!((s - skill).abs() < 1e-9, "rating {rating}: skill {s}");
        assert!(
            (skill_error_factor(s) - spread).abs() < 1e-9,
            "rating {rating}: spread"
        );
        assert!(
            (skill_pause_factor(s) - pause).abs() < 1e-9,
            "rating {rating}: pause"
        );
    }
    assert!((crate::asw::Skill::default().0 - DEFAULT_SKILL).abs() < 1e-9);
    // A unit takes its rating; without one, the default.
    let (mut state, escort, _boat, _plane) = escort_scene(900.0, GunParams::stand_in_ship_gun());
    assert!((crate::asw::crew_skill(&state, escort) - 0.8).abs() < 1e-9);
    crate::asw::set_crew_rating(&mut state, escort, 0);
    assert!((crate::asw::crew_skill(&state, escort) - 0.2).abs() < 1e-9);
}

#[test]
fn aim_points_cover_the_silhouette_by_area() {
    // A VIIC-sized boat: 67 m × 1.3 m of hull and casing, 8 m × 3.5 m of tower.
    let (mut tower, mut n) = (0, 0);
    for a in 0..20 {
        for b in 0..5 {
            let (u, v, w) = (f64::from(a) / 20.0 + 0.025, f64::from(b) / 5.0, 0.5);
            let (along, height) = silhouette_aim(67.0, 4.8, u, v, w);
            n += 1;
            if height > BOAT_DECK {
                tower += 1;
                assert!(along.abs() <= TOWER_HALF && height <= 4.8);
            } else {
                assert!(along.abs() <= 33.5 && height >= 0.0);
            }
        }
    }
    // The tower is 28 of 115 m² seen from the side: about a quarter of the points.
    let share = f64::from(tower) / f64::from(n);
    assert!((0.2..=0.3).contains(&share), "{share}");
}

#[test]
fn volleys_of_at_most_ten_then_reload() {
    // A 20 mm with a 60-round magazine, 0.1 s a round, 2 s reload: six volleys of ten,
    // a pause after each, the reload after the last.
    let mut gun = GunParams::stand_in_flak();
    gun.clip = 60;
    gun.round_interval = 0.1;
    gun.reload = 2.0;
    let mut m = Mount::new(Arc::new(gun));
    let mut waits = Vec::new();
    for _ in 0..60 {
        let before = m.cooldown;
        after_round(&mut m, 3.0, false);
        waits.push(m.cooldown - before);
    }
    let pauses: Vec<usize> = (0..60).filter(|&k| waits[k] > 0.15).collect();
    assert_eq!(pauses, [9, 19, 29, 39, 49, 59]);
    assert!((waits[9] - 3.1).abs() < 1e-9, "a volley's pause");
    assert!(
        (waits[59] - (0.1 + 2.0 + 3.0)).abs() < 1e-9,
        "reload and pause"
    );
    assert_eq!(m.in_clip, 60);
    // A twin 4-inch (clip 2, 1 s, reload 3 s): both rounds, then the reload.
    let mut gun = GunParams::stand_in_ship_gun();
    gun.clip = 2;
    gun.round_interval = 1.0;
    gun.reload = 3.0;
    let mut m = Mount::new(Arc::new(gun));
    after_round(&mut m, 0.0, false);
    assert!((m.cooldown - 1.0).abs() < 1e-9);
    after_round(&mut m, 0.0, false);
    assert!((m.cooldown - 5.0).abs() < 1e-9);
}

#[test]
fn a_badly_damaged_mount_fires_its_load_and_falls_silent() {
    let mut gun = GunParams::stand_in_flak();
    gun.clip = 4;
    let mut m = Mount::new(Arc::new(gun));
    for _ in 0..4 {
        after_round(&mut m, 0.0, true);
    }
    assert_eq!(m.in_clip, 0, "no reload");
    // In a fight: an escort's damaged 4-inch fires the round in its breech, then no more.
    let (mut state, escort, _boat, plane) = escort_scene(900.0, GunParams::stand_in_ship_gun());
    state.units[plane.index()].alive = false;
    state.guns.rows[escort.index()].mounts[0].health = 0.2;
    let mut events = Vec::new();
    for _ in 0..(60.0 / DT) as u64 {
        step(&mut state, &[], &mut events);
    }
    assert_eq!(fired(&events), 1);
    // Repaired, it reloads and fires again.
    state.guns.rows[escort.index()].mounts[0].health = 1.0;
    events.clear();
    for _ in 0..(60.0 / DT) as u64 {
        step(&mut state, &[], &mut events);
    }
    assert!(fired(&events) > 1);
}

#[test]
fn a_mount_without_a_shell_never_fires() {
    // The mods' directors and range finders: rounds in the magazine, no shell link.
    let (mut state, boat, ship) = world(0.0);
    let mut prop = GunParams::stand_in_deck_gun();
    for slot in &mut prop.ammo {
        slot.shell = None;
        slot.amount = 1000;
    }
    let prop = Arc::new(prop);
    state.guns.set_mounts(boat, vec![prop.clone()]);
    state.guns.set_mounts(ship, vec![prop]);
    assert_eq!(surface_reach(&state, ship), None);
    let mut events = Vec::new();
    man_and_fire(&mut state, boat, ship, &mut events);
    hold(&mut state, boat, 0.0, 30.0, &mut events);
    assert_eq!(fired(&events), 0);
}

#[test]
fn surfaced_guns_fire_and_a_dive_sends_the_crews_below() {
    let (mut state, boat, ship) = world(0.0);
    let mut events = Vec::new();
    man_and_fire(&mut state, boat, ship, &mut events);
    hold(&mut state, boat, 0.0, 60.0, &mut events);
    assert!(fired(&events) > 0, "surfaced: the deck gun fires");
    // Pushed under without a dive order (no deck clearing): the men are gone at once
    // and stay gone when she comes up again.
    hold(&mut state, boat, 3.0, 1.0, &mut events);
    events.clear();
    hold(&mut state, boat, 3.0, 30.0, &mut events);
    assert_eq!(fired(&events), 0, "under: no rounds");
    hold(&mut state, boat, 0.0, 60.0, &mut events);
    assert_eq!(
        fired(&events),
        0,
        "surfaced again: the guns wait to be manned"
    );
    assert_eq!(state.guns.rows[boat.index()].manned, [false; 2]);
}

/// The player's boat with the deck gun fire-at-will, the merchant `north` m away.
fn player_scene(north: f64) -> (SimState, UnitId, UnitId) {
    let (mut state, boat, ship) = world(0.0);
    state.bodies[ship.index()].position = DVec3::new(0.0, 0.0, -north);
    let mut events = Vec::new();
    let orders: Vec<Order> = [GunStation::Deck, GunStation::Flak]
        .into_iter()
        .flat_map(|station| {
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
        })
        .map(|c| Order {
            unit: boat,
            command: Command::Guns(c),
        })
        .collect();
    step(&mut state, &orders, &mut events);
    state.sensors.environment.sea_state = 0.0;
    (state, boat, ship)
}

fn order(state: &mut SimState, boat: UnitId, c: GunCommand) {
    let mut events = Vec::new();
    apply_order(
        state,
        Order {
            unit: boat,
            command: Command::Guns(c),
        },
        &mut events,
    );
}

#[test]
fn the_engagement_range_holds_fire_beyond_it_and_opens_within() {
    let (mut state, boat, ship) = player_scene(2000.0);
    let m = state.guns.mounts(boat)[0].clone();
    // Hold the sensor contact by hand: the scene has had one step only.
    let row = &state.guns.rows[boat.index()];
    assert_eq!(row.engage, [None; 2]);
    order(
        &mut state,
        boat,
        GunCommand::Engage {
            station: GunStation::Deck,
            range: Some(DECK_ENGAGE_RANGES[0]),
        },
    );
    assert_eq!(station_views(&state, boat)[0].engage, Some(1000.0));
    assert_eq!(state.guns.rows[boat.index()].engage[0], Some(1000.0));
    // An ordered target beyond the range is not engaged, within it is.
    order(
        &mut state,
        boat,
        GunCommand::Target {
            station: GunStation::Deck,
            target: Some(ship),
        },
    );
    assert_eq!(choose_target(&state, boat, &m), None);
    state.bodies[ship.index()].position = DVec3::new(0.0, 0.0, -900.0);
    assert_eq!(choose_target(&state, boat, &m), Some(ship));
    order(
        &mut state,
        boat,
        GunCommand::Engage {
            station: GunStation::Deck,
            range: None,
        },
    );
    state.bodies[ship.index()].position = DVec3::new(0.0, 0.0, -2000.0);
    assert_eq!(choose_target(&state, boat, &m), Some(ship));
}

/// Two aircraft with the given unit types, a bomber at 600 m and a fighter at 900 m from
/// the origin; returns (state, nearer, farther).
fn two_planes(near_type: i32, far_type: i32) -> (SimState, UnitId, UnitId) {
    let (mut state, _boat, _ship) = world(0.0);
    let mut spawn = |ty: i32, x: f64| {
        let mut p = crate::air::AircraftParams::stand_in_patrol();
        p.unit_type = ty;
        let c = state.add_class(class(ClassParams::Aircraft(p)));
        state.spawn(
            "plane",
            UnitKind::Aircraft,
            Side::Allies,
            c,
            false,
            Body {
                position: DVec3::new(x, 300.0, 0.0),
                ..Body::default()
            },
        )
    };
    let near = spawn(near_type, 600.0);
    let far = spawn(far_type, 900.0);
    (state, near, far)
}

#[test]
fn air_priority_picks_the_preferred_type_over_a_nearer_one() {
    let (state, bomber, fighter) = two_planes(302, 300);
    let both = || [bomber, fighter].into_iter();
    let pick = |p| pick_aircraft(&state, DVec3::ZERO, p, both());
    assert_eq!(pick(AirPriority::Any), Some(bomber));
    assert_eq!(pick(AirPriority::Fighters), Some(fighter));
    assert_eq!(pick(AirPriority::Bombers), Some(bomber));
    let (state, fighter, bomber) = two_planes(300, 301);
    let pick = |p| pick_aircraft(&state, DVec3::ZERO, p, [fighter, bomber].into_iter());
    assert_eq!(pick(AirPriority::Bombers), Some(bomber));
    // Nothing of the kind: the nearest.
    let (state, a, b) = two_planes(304, 304);
    assert_eq!(
        pick_aircraft(
            &state,
            DVec3::ZERO,
            AirPriority::Fighters,
            [a, b].into_iter()
        ),
        Some(a)
    );
}

#[test]
fn air_priority_closing_takes_the_aircraft_coming_in() {
    let (mut state, near, far) = two_planes(300, 300);
    // The nearer flies away (heading +x, east), the farther towards the boat.
    state.bodies[near.index()].speed = 50.0;
    state.bodies[near.index()].heading = crate::air::flight::bearing(DVec3::ZERO, DVec3::X);
    state.bodies[far.index()].speed = 50.0;
    state.bodies[far.index()].heading = crate::air::flight::bearing(DVec3::X, DVec3::ZERO);
    let p = pick_aircraft(
        &state,
        DVec3::ZERO,
        AirPriority::Closing,
        [near, far].into_iter(),
    );
    let outbound = {
        let b = &state.bodies[near.index()];
        (b.forward() * b.speed).dot(-b.position) < 0.0
    };
    assert!(outbound);
    assert_eq!(p, Some(far));
}

#[test]
fn aim_points_set_the_laid_height() {
    let h = 12.5;
    assert_eq!(aim_height(AimPoint::Hull, h), AIM_HEIGHT);
    assert_eq!(aim_height(AimPoint::Weapons, h), AIM_HEIGHT);
    assert_eq!(aim_height(AimPoint::Waterline, h), 0.0);
    let deck = aim_height(AimPoint::CommandDeck, h);
    assert!(deck > AIM_HEIGHT && deck < SHIP_TARGET_HEIGHT * h);
    // The orders are stored and read back.
    let (mut state, boat, _ship) = player_scene(2000.0);
    order(
        &mut state,
        boat,
        GunCommand::Aim {
            station: GunStation::Deck,
            aim: AimPoint::CommandDeck,
        },
    );
    order(
        &mut state,
        boat,
        GunCommand::AirTargets {
            priority: AirPriority::Bombers,
        },
    );
    let views = station_views(&state, boat);
    assert_eq!(views[0].aim, AimPoint::CommandDeck);
    assert!(views.iter().all(|v| v.air == AirPriority::Bombers));
}

/// A fleet scene for the AI's ship targets: no player's boat, an Axis battleship
/// (`UnitType` 11) at the origin heading north with `gun`. Returns (state, battleship).
fn fleet(gun: GunParams) -> (SimState, UnitId) {
    let mut state = SimState::new(5);
    let bb = add_ship(&mut state, 11, Side::Axis, DVec3::ZERO);
    state.guns.set_mounts(bb, vec![Arc::new(gun)]);
    (state, bb)
}

/// Spawns an AI ship of `unit_type` on `side` at `at`.
fn add_ship(state: &mut SimState, unit_type: i32, side: Side, at: DVec3) -> UnitId {
    let c = state.add_class(class(ClassParams::Ship(ShipParams {
        hull: HullDims {
            length: 120.0,
            beam: 14.0,
            draught: 5.0,
        },
        mass: 5.0e6,
        unit_type,
        ..ShipParams::default()
    })));
    state.spawn(
        "ship",
        UnitKind::Ship,
        side,
        c,
        false,
        Body {
            position: at,
            ..Body::default()
        },
    )
}

/// The target of `id`'s first mount, with every unit in `held` held by its eyes.
fn ai_pick(state: &mut SimState, id: UnitId, held: &[UnitId]) -> Option<UnitId> {
    for &t in held {
        state.sensors.force_hold(id, t);
    }
    let m = state.guns.mounts(id)[0].clone();
    choose_target(state, id, &m)
}

/// A point `d` m from the origin on compass bearing `deg` (0 north = −Z, 90 east).
fn on_bearing(deg: f64, d: f64) -> DVec3 {
    let a = deg.to_radians();
    DVec3::new(a.sin() * d, 0.0, -a.cos() * d)
}

#[test]
fn an_ai_battleship_engages_a_held_hostile_ship() {
    // twoteam/ai_escorts_spec_two_team.md 5.1 (A): AI ships' guns fire at hostile ships
    // their eyes hold, not only at surfaced boats.
    let (mut state, bb) = fleet(GunParams::stand_in_ship_gun());
    let dd = add_ship(&mut state, 4, Side::Allies, on_bearing(0.0, 2000.0));
    // Not held: nothing.
    assert_eq!(ai_pick(&mut state, bb, &[]), None);
    assert_eq!(ai_pick(&mut state, bb, &[dd]), Some(dd));
    // A friendly ship held is no target.
    let friend = add_ship(&mut state, 4, Side::Axis, on_bearing(0.0, 1000.0));
    assert_eq!(ai_pick(&mut state, bb, &[dd, friend]), Some(dd));
}

#[test]
fn ai_guns_prefer_boats_and_escorts_over_heavy_warships_among_what_they_bear_on() {
    // 5.1 (A): a surface gun prefers submarines and escorts (4), merchants (3), heavy
    // warships (1); among the contacts it bears on the preferred, then the nearest.
    let (mut state, bb) = fleet(GunParams::stand_in_ship_gun());
    let heavy = add_ship(&mut state, 11, Side::Allies, on_bearing(0.0, 1000.0));
    let merchant = add_ship(&mut state, 102, Side::Allies, on_bearing(1.0, 1500.0));
    let escort = add_ship(&mut state, 4, Side::Allies, on_bearing(-1.0, 3000.0));
    assert_eq!(ai_pick(&mut state, bb, &[heavy]), Some(heavy));
    assert_eq!(ai_pick(&mut state, bb, &[heavy, merchant]), Some(merchant));
    assert_eq!(
        ai_pick(&mut state, bb, &[heavy, merchant, escort]),
        Some(escort)
    );
    // Two escorts: the nearer.
    let near = add_ship(&mut state, 3, Side::Allies, on_bearing(2.0, 2500.0));
    assert_eq!(ai_pick(&mut state, bb, &[escort, near]), Some(near));
    // A surfaced boat ranks with escorts; a dived one is no target unless a periscope of
    // hers stands out of the water (5.1 (A): a raised periscope is shot at).
    let (mut state, boat, ship) = world(0.0);
    state.bodies[ship.index()].position = on_bearing(0.0, 80_000.0);
    state.bodies[boat.index()].position = on_bearing(0.0, 2000.0);
    let heavy = add_ship(&mut state, 11, Side::Allies, DVec3::ZERO);
    let axis_heavy = add_ship(&mut state, 11, Side::Axis, on_bearing(0.0, 1000.0));
    state
        .guns
        .set_mounts(heavy, vec![Arc::new(GunParams::stand_in_ship_gun())]);
    assert_eq!(ai_pick(&mut state, heavy, &[boat, axis_heavy]), Some(boat));
    // Awash after a blow, deeper than "surfaced" but her tower plainly out: still a target.
    state.bodies[boat.index()].position.y = -0.8;
    assert!(!SubmarineParams::surfaced(&state.bodies[boat.index()]));
    assert_eq!(ai_pick(&mut state, heavy, &[boat, axis_heavy]), Some(boat));
    // Whatever of her shows is shot at: the tower top just out of the water, not once it
    // is under.
    let tower = state.damage.hull(boat).expect("hull").height;
    state.bodies[boat.index()].position.y = -(tower - 0.3);
    assert_eq!(ai_pick(&mut state, heavy, &[boat, axis_heavy]), Some(boat));
    state.bodies[boat.index()].position.y = -(tower + 0.3);
    assert_eq!(
        ai_pick(&mut state, heavy, &[boat, axis_heavy]),
        Some(axis_heavy)
    );
    state.bodies[boat.index()].position.y = -12.0;
    assert_eq!(
        ai_pick(&mut state, heavy, &[boat, axis_heavy]),
        Some(axis_heavy)
    );
    let attack = crate::sensors::periscope::Scope::Attack;
    let depth = scope_depth(&mut state, boat);
    state.bodies[boat.index()].position.y = -depth;
    assert_eq!(ai_pick(&mut state, heavy, &[boat, axis_heavy]), Some(boat));
    state.sensors.periscopes.set(boat, attack, 0.0);
    assert_eq!(
        ai_pick(&mut state, heavy, &[boat, axis_heavy]),
        Some(axis_heavy)
    );
}

/// The deepest depth (m, reference point) at which `boat`, dived, shows her fully raised
/// attack periscope above the water; the periscope is left raised.
fn scope_depth(state: &mut SimState, boat: UnitId) -> f64 {
    state
        .sensors
        .periscopes
        .set(boat, crate::sensors::periscope::Scope::Attack, 1.0);
    let mut depth = 30.0;
    loop {
        state.bodies[boat.index()].position.y = -depth;
        let dived = !SubmarineParams::surfaced(&state.bodies[boat.index()]);
        if dived && crate::sensors::periscope::head_exposed(state, boat) {
            return depth;
        }
        assert!(depth > 1.0 && dived, "no depth shows the periscope dived");
        depth -= 0.5;
    }
}

#[test]
fn ai_guns_fire_at_a_raised_periscope_and_never_hit_the_hull_under_it() {
    // 5.1 (A): an escort that sees a dived boat's raised periscope fires at it; the rounds
    // fall round the periscope or strike its mast, never the hull under the water.
    let (mut state, escort, boat, plane) = escort_scene(800.0, GunParams::stand_in_ship_gun());
    state.units[plane.index()].alive = false;
    let attack = crate::sensors::periscope::Scope::Attack;
    let depth = scope_depth(&mut state, boat);
    let mut events = Vec::new();
    let mut outcomes = Vec::new();
    for _ in 0..(120.0 / DT) as u64 {
        state.bodies[boat.index()].position = DVec3::new(0.0, -depth, 0.0);
        state.sensors.periscopes.set(boat, attack, 1.0);
        state.sensors.force_hold(escort, boat);
        step(&mut state, &[], &mut events);
        for sh in &state.guns.shells {
            if sh.shooter == escort && !outcomes.iter().any(|(f, _)| *f == sh.fired) {
                outcomes.push((sh.fired, sh.outcome));
            }
        }
    }
    assert!(!outcomes.is_empty(), "the escort fires at the periscope");
    // A round finds the mast or the water, never the hull under it.
    assert!(
        outcomes
            .iter()
            .all(|(_, o)| matches!(o, ShellOutcome::Mast { .. } | ShellOutcome::Water)),
        "{outcomes:?}"
    );
    assert_eq!(state.damage.integrity(boat), 1.0);
    // Periscope down: the guns fall silent.
    state.sensors.periscopes.set(boat, attack, 0.0);
    events.clear();
    for _ in 0..(30.0 / DT) as u64 {
        state.bodies[boat.index()].position = DVec3::new(0.0, -depth, 0.0);
        step(&mut state, &[], &mut events);
    }
    let late = events
        .iter()
        .filter(|e| matches!(e.kind, SimEventKind::GunFired { unit, target: Some(t), .. } if unit == escort && t == boat && e.tick.seconds() > state.tick.seconds() - 20.0))
        .count();
    assert_eq!(late, 0, "no fire once the periscope is down");
}

#[test]
fn ai_guns_take_what_they_bear_on_else_the_least_training() {
    // 5.1 (A): the contacts the gun bears on without training come first; bearing on
    // none, the one needing the least training. The mount lies trained on the bow.
    let (mut state, bb) = fleet(GunParams::stand_in_ship_gun());
    let heavy = add_ship(&mut state, 11, Side::Allies, on_bearing(0.0, 2000.0));
    let escort = add_ship(&mut state, 4, Side::Allies, on_bearing(90.0, 1000.0));
    assert_eq!(ai_pick(&mut state, bb, &[heavy, escort]), Some(heavy));
    state.bodies[heavy.index()].position = on_bearing(120.0, 2000.0);
    assert_eq!(ai_pick(&mut state, bb, &[heavy, escort]), Some(escort));
    // Outside the mount's arc: never.
    let mut gun = GunParams::stand_in_ship_gun();
    gun.traverse = (-60.0, 60.0);
    let (mut state, bb) = fleet(gun);
    let escort = add_ship(&mut state, 4, Side::Allies, on_bearing(150.0, 1000.0));
    assert_eq!(ai_pick(&mut state, bb, &[escort]), None);
}

#[test]
fn ai_surface_guns_fire_at_aircraft_only_with_aa_rounds() {
    // 5.1 (A): a surface gun without AA rounds never fires at aircraft; with them an
    // aircraft (2) ranks over a heavy warship (1).
    let spawn_plane = |state: &mut SimState| {
        let p = state.add_class(UnitClass {
            name: "plane".into(),
            model: String::new(),
            params: ClassParams::Aircraft(crate::air::AircraftParams::stand_in_patrol()),
        });
        state.spawn(
            "plane",
            UnitKind::Aircraft,
            Side::Allies,
            p,
            false,
            Body {
                position: on_bearing(0.0, 1500.0) + DVec3::Y * 300.0,
                ..Body::default()
            },
        )
    };
    let (mut state, bb) = fleet(GunParams::stand_in_ship_gun());
    let plane = spawn_plane(&mut state);
    assert_eq!(ai_pick(&mut state, bb, &[plane]), None);
    let heavy = add_ship(&mut state, 11, Side::Allies, on_bearing(0.0, 1000.0));
    assert_eq!(ai_pick(&mut state, bb, &[plane, heavy]), Some(heavy));
    // The deck gun's stand-in carries 40 AA rounds.
    let (mut state, bb) = fleet(GunParams::stand_in_deck_gun());
    let plane = spawn_plane(&mut state);
    let heavy = add_ship(&mut state, 11, Side::Allies, on_bearing(0.0, 1000.0));
    assert_eq!(ai_pick(&mut state, bb, &[plane, heavy]), Some(plane));
}

#[test]
fn ai_guns_hold_fire_beyond_the_open_fire_distance_and_unalerted_merchants_hold() {
    let (mut state, bb) = fleet(GunParams::stand_in_ship_gun());
    let open = state.guns.ai.cannons.max_fire_range;
    let dd = add_ship(&mut state, 4, Side::Allies, on_bearing(0.0, open + 100.0));
    assert_eq!(ai_pick(&mut state, bb, &[dd]), None);
    state.bodies[dd.index()].position = on_bearing(0.0, open - 100.0);
    assert_eq!(ai_pick(&mut state, bb, &[dd]), Some(dd));
    // An armed merchant holds fire on a held enemy ship until it is alerted.
    let merchant = add_ship(&mut state, 102, Side::Allies, DVec3::ZERO);
    state
        .guns
        .set_mounts(merchant, vec![Arc::new(GunParams::stand_in_ship_gun())]);
    state.bodies[bb.index()].position = on_bearing(0.0, 2000.0);
    assert_eq!(ai_pick(&mut state, merchant, &[bb]), None);
    let tick = state.tick;
    state.ai.alert(merchant, tick);
    assert_eq!(ai_pick(&mut state, merchant, &[bb]), Some(bb));
}

#[test]
fn an_ai_battleship_opens_fire_on_an_enemy_destroyer() {
    // The whole chain: its eyes gain the destroyer, its detection round picks it, the
    // turret trains and lays, rounds fly.
    let (mut state, bb) = fleet(GunParams::stand_in_ship_gun());
    let dd = add_ship(&mut state, 4, Side::Allies, on_bearing(30.0, 2500.0));
    let mut events = Vec::new();
    for _ in 0..(90.0 / DT) as u64 {
        step(&mut state, &[], &mut events);
    }
    let at_dd = events
        .iter()
        .filter(|e| {
            matches!(e.kind, SimEventKind::GunFired { unit, target, .. }
                if unit == bb && target == Some(dd))
        })
        .count();
    assert!(at_dd > 0, "the battleship fires at the destroyer");
}

#[test]
fn the_ai_laying_error_spread_shrinks_with_skill() {
    // Evenly within ± `Max error angle` × (1 − skill), in training and in elevation: the
    // extreme draws reach the edge, the middle draw is dead on; elite crews have none.
    let max_deg: f64 = 3.0;
    let mut last = f64::INFINITY;
    for rating in 0..=4 {
        let skill = crate::asw::Skill::from_rating(rating).0;
        let edge = max_deg.to_radians() * (1.0 - skill);
        let (lo_t, lo_e) = ai_laying_error(max_deg, skill, 1.0, [0.0, 0.0]);
        let (hi_t, hi_e) = ai_laying_error(max_deg, skill, 1.0, [1.0, 1.0]);
        assert!((lo_t + edge).abs() < 1e-12 && (lo_e + edge).abs() < 1e-12);
        assert!((hi_t - edge).abs() < 1e-12 && (hi_e - edge).abs() < 1e-12);
        assert_eq!(ai_laying_error(max_deg, skill, 1.0, [0.5, 0.5]), (0.0, 0.0));
        // Evenly spread: the mean absolute error is half the edge.
        let n = 1000;
        let mean = (0..n)
            .map(|k| {
                let u = (f64::from(k) + 0.5) / f64::from(n);
                ai_laying_error(max_deg, skill, 1.0, [u, 0.5]).0.abs()
            })
            .sum::<f64>()
            / f64::from(n);
        assert!((mean - 0.5 * edge).abs() < 1e-6, "rating {rating}: {mean}");
        assert!(edge < last, "rating {rating}: the spread shrinks");
        last = edge;
    }
    assert_eq!(last, 0.0, "elite crews lay dead on");
}

#[test]
fn ai_aim_points_lie_on_the_box_above_the_water() {
    // A 78 m merchant, keel 6.8 m under the sea, top 12 m above it, her box's middle 1 m
    // aft of her reference point.
    for (u, v) in [(0.0, 0.0), (1.0, 1.0), (0.5, 0.5), (0.2, 0.9)] {
        let (along, height) = ai_aim_point(-1.0, 78.0, -6.8, 12.0, u, v);
        assert!(
            (along + 1.0).abs() <= AI_AIM_LENGTH_SHARE * 78.0 + 1e-9,
            "{along}"
        );
        assert!((0.0..=12.0).contains(&height), "{height}");
    }
    assert_eq!(
        ai_aim_point(0.0, 78.0, -6.8, 12.0, 1.0, 0.0),
        (0.45 * 78.0, 0.0)
    );
    // A box resting above the sea (a raised hull part) is laid on from its bottom.
    assert_eq!(ai_aim_point(0.0, 10.0, 2.0, 6.0, 0.5, 0.0), (0.0, 2.0));
    // A boat wholly under the water: her highest point.
    assert_eq!(ai_aim_point(0.0, 67.0, -12.0, -1.5, 0.3, 0.7).1, -1.5);
}

#[test]
fn the_ai_burst_and_pause_law() {
    // Pause = ((1 − skill) + 0.2) × a random part of `Max fire wait`.
    for (skill, share) in [(0.2, 1.0), (0.6, 0.6), (0.8, 0.4), (1.0, 0.2)] {
        assert!((ai_pause(12.0, skill, 1.0) - 12.0 * share).abs() < 1e-12);
        assert!((ai_pause(12.0, skill, 0.25) - 3.0 * share).abs() < 1e-12);
        assert_eq!(ai_pause(12.0, skill, 0.0), 0.0);
    }
    // Bursts of at most 10 from a 25-round load: 10, 10, 5; the gun's own round time inside
    // a burst, the round time plus the pause after it, the reload plus the pause after the
    // load.
    let mut gun = GunParams::stand_in_flak();
    gun.clip = 25;
    gun.round_interval = 0.2;
    gun.reload = 4.0;
    let mut m = Mount::new(Arc::new(gun));
    let pause = ai_pause(7.0, 0.8, 0.5);
    let mut waits = Vec::new();
    for _ in 0..25 {
        let before = m.cooldown;
        after_round(&mut m, pause, false);
        waits.push(m.cooldown - before);
    }
    let ends: Vec<usize> = (0..25).filter(|&k| waits[k] > 0.25).collect();
    assert_eq!(ends, [9, 19, 24]);
    assert!((waits[0] - 0.2).abs() < 1e-12);
    assert!((waits[9] - (0.2 + pause)).abs() < 1e-12);
    assert!((waits[24] - (0.2 + 4.0 + pause)).abs() < 1e-12);
    assert_eq!(m.volleys, 3);
}

#[test]
fn no_ai_gunnery_warm_up_by_default() {
    // Faithful: the first volley at a target lays as well as the hundredth. The extra
    // `ai_gunnery_warmup` (on in OpenSH+) restores the ranging: 10 × at the first volley,
    // falling to 1 × by the 40th; light flak never ranges.
    use crate::fidelity::{Fidelity, Profile, Switch};
    let (mut state, escort, _boat, _plane) = escort_scene(900.0, GunParams::stand_in_ship_gun());
    assert!(!state.fidelity.on(Switch::AiGunneryWarmup));
    state.guns.rows[escort.index()].mounts[0].ranged = 0;
    assert_eq!(ai_error_scale(&state, escort, 0, GunRole::Surface), 1.0);
    state.set_fidelity(Fidelity::new(Profile::OpenShPlus));
    assert_eq!(ai_error_scale(&state, escort, 0, GunRole::Surface), 10.0);
    assert_eq!(
        ai_error_scale(&state, escort, 0, GunRole::AntiAircraft),
        1.0
    );
    state.guns.rows[escort.index()].mounts[0].ranged = 20;
    assert!((ai_error_scale(&state, escort, 0, GunRole::Surface) - 5.5).abs() < 1e-12);
    state.guns.rows[escort.index()].mounts[0].ranged = 40;
    assert_eq!(ai_error_scale(&state, escort, 0, GunRole::Surface), 1.0);
    let mut only_warmup = Fidelity::default();
    only_warmup.set(Switch::AiGunneryWarmup, true);
    state.set_fidelity(only_warmup);
    state.guns.rows[escort.index()].mounts[0].ranged = 0;
    assert_eq!(ai_error_scale(&state, escort, 0, GunRole::Surface), 10.0);
}

/// Runs the escort scene for `seconds` with the escort's crew at `rating`, the boat held
/// surfaced: (rounds fired at the boat, all flown as shells, hits on the boat).
fn shell_the_boat(rating: i64, seconds: f64) -> (usize, bool, usize) {
    let (mut state, escort, boat, plane) = escort_scene(900.0, GunParams::stand_in_ship_gun());
    state.units[plane.index()].alive = false;
    crate::asw::set_crew_rating(&mut state, escort, rating);
    let mut events = Vec::new();
    let mut seen: Vec<Tick> = Vec::new();
    let mut flown = true;
    for _ in 0..(seconds / DT) as u64 {
        state.bodies[boat.index()].position = DVec3::ZERO;
        state.bodies[escort.index()].position = DVec3::new(0.0, 0.0, -900.0);
        state.sensors.force_hold(escort, boat);
        step(&mut state, &[], &mut events);
        for sh in state.guns.shells.iter().filter(|s| s.shooter == escort) {
            if sh.fired == state.tick && !seen.contains(&sh.fired) {
                seen.push(sh.fired);
                flown &= sh.flight.is_some();
            }
        }
    }
    let fired = events
        .iter()
        .filter(|e| matches!(e.kind, SimEventKind::GunFired { unit, target: Some(t), .. } if unit == escort && t == boat))
        .count();
    let hits = events
        .iter()
        .filter(|e| matches!(e.kind, SimEventKind::ShellHit { shooter, target, .. } if shooter == escort && target == boat))
        .count();
    (fired, flown, hits)
}

#[test]
fn ai_rounds_fly_as_shells_and_strike_the_hull_they_meet() {
    // An elite crew lays dead on a point of the boat's box: its rounds, flown as real
    // shells, strike her; a green crew's spread over ± 2.4° at 900 m mostly misses.
    let (fired, flown, elite) = shell_the_boat(4, 90.0);
    assert!(fired > 0, "the escort fires");
    assert!(flown, "every round flies as a shell");
    assert!(
        elite > 0,
        "an elite crew strikes the boat ({elite} of {fired})"
    );
    let (green_fired, _, green) = shell_the_boat(0, 90.0);
    assert!(green_fired > 0);
    let share = |h: usize, f: usize| h as f64 / f as f64;
    assert!(
        share(green, green_fired) < share(elite, fired),
        "green {green}/{green_fired}, elite {elite}/{fired}"
    );
}

#[test]
fn a_flown_round_strikes_the_first_box_on_its_path_or_splashes() {
    // A level round 2 m up flying north at 700 m/s, a 10 m box 200 m ahead.
    let flight = |y: f64| Flight {
        at: DVec3::new(0.0, y, 0.0),
        velocity: DVec3::new(0.0, 0.0, -700.0),
        drag: 0.0,
        fuse: NO_FUSE,
        reach: NO_FUSE,
    };
    let mark = HullMark::of(&crate::state::Body {
        position: DVec3::new(0.0, 0.0, -200.0),
        ..crate::state::Body::default()
    });
    let parts = [PartBox {
        centre: DVec3::new(0.0, 1.0, 0.0),
        half: DVec3::new(5.0, 4.0, 3.0),
        part: Part::Hull,
    }];
    let fly = |mut f: Flight, lowest: f64| {
        for n in 0..200 {
            match surface_advance(&mut f, n as f64 * DT, lowest, &mark, &parts) {
                Strike::Flying => {}
                end => return end,
            }
        }
        Strike::Flying
    };
    // Struck on the near face (the box's after end faces the gun: 5 m from her middle).
    match fly(flight(2.0), 0.0) {
        Strike::Struck(Part::Hull, local, world) => {
            assert!((local.x + 5.0).abs() < 1e-6, "{local}");
            assert!((world.z + 195.0).abs() < 1e-6, "{world}");
        }
        other => panic!("{other:?}"),
    }
    // Over the top (6 m up): it passes and falls far beyond.
    match fly(flight(6.0), 0.0) {
        Strike::Water(p) => assert!(p.z < -300.0, "{p}"),
        other => panic!("{other:?}"),
    }
    // Planned: where it falls with nothing in the way.
    let (end, ticks) = surface_plan(flight(6.0));
    assert!(end.z < -300.0 && ticks > 1, "{end} {ticks}");
    // Coming down just short of the box (meeting the sea about 190 m out): a fused round
    // bursts on the water, solid shot runs on under it into the hull.
    let dropping = flight(0.36);
    assert!(matches!(fly(dropping, 0.0), Strike::Water(_)));
    assert!(matches!(
        fly(dropping, -UNDERWATER_HIT),
        Strike::Struck(Part::Hull, ..)
    ));
}
