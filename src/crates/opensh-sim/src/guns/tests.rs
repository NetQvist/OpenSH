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
