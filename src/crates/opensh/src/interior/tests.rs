use super::*;

/// The rooms built one after another (before [`build_station_rooms`] built them side
/// by side): each place's first choice with its eye point, then the others.
fn build_station_rooms_in_turn(
    vfs: &Vfs,
    cache: &mut AssetCache,
    kit: &mut CrewKit,
    boat: &str,
) -> Vec<Built> {
    let mut built: Vec<Built> = Vec::new();
    let rooms = interior::rooms_of(vfs, boat);
    for place in PLACES {
        for (room, camera) in room_for(place, &rooms) {
            let i = match built.iter().position(|b| b.room == room) {
                Some(i) => i,
                None => match build_room(vfs, cache, kit, boat, room) {
                    Ok(b) => {
                        built.push(b);
                        built.len() - 1
                    }
                    Err(_) => break,
                },
            };
            if eye_of(&built[i].view, camera).is_some() {
                break;
            }
        }
    }
    for room in rooms {
        if built.iter().any(|b| b.room == room) {
            continue;
        }
        if let Ok(b) = build_room(vfs, cache, kit, boat, room) {
            built.push(b);
        }
    }
    built
}

/// The station rooms built side by side are the rooms built one after another: the
/// same rooms in the same order with the same scenes (models, crews, textures).
#[test]
#[ignore = "needs OPENSH_DATA (and optionally OPENSH_DATA_OAE/_GWX)"]
fn real_loading_station_rooms_match_building_in_turn() {
    opensh_testkit::par_sets(|set, vfs| {
        for boat in ["7", "9"] {
            if !interior::boat_types(vfs).iter().any(|b| b == boat) {
                continue;
            }
            let new = |f: fn(&Vfs, &mut AssetCache, &mut CrewKit, &str) -> Vec<Built>| {
                let mut cache = AssetCache::new();
                cache.set_capacity(FEW_MODELS_CACHE_BYTES, FEW_MODELS_CACHE_BYTES);
                f(vfs, &mut cache, &mut CrewKit::new(), boat)
            };
            let side = new(build_station_rooms);
            let turn = new(build_station_rooms_in_turn);
            let rooms = |b: &[Built]| b.iter().map(|b| b.room).collect::<Vec<_>>();
            assert_eq!(rooms(&side), rooms(&turn), "{set} type {boat}: rooms");
            for (a, b) in side.iter().zip(&turn) {
                assert!(a.scene == b.scene, "{set} type {boat} {:?}: scene", a.room);
            }
            println!("{set} type {boat}: {:?} as built in turn", rooms(&side));
        }
    });
}

/// The control room's clock source lands in the room, a few metres from the first eye (the
/// frame's origin); GWX's type VII control room has no clock node, so no position.
#[test]
#[ignore = "needs OPENSH_DATA (and optionally OPENSH_DATA_OAE/_GWX)"]
fn real_room_clock_source_is_in_the_room() {
    use crate::interior::build::room_sources;
    let name = opensh_gamesound::interface::ROOM_CLOCK;
    opensh_testkit::par_sets(|set, vfs| {
        let mut cache = AssetCache::new();
        let data = Interior::load(vfs, &mut cache, "7", Room::Command).expect("type 7 CR");
        let sounds = room_sources(vfs, &mut cache, "7", Room::Command, data.origin);
        let clock = sounds
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, p)| *p);
        println!(
            "{set}: type 7 CR clock {clock:?} ({} sources)",
            sounds.len()
        );
        if set.eq_ignore_ascii_case("gwx") {
            assert!(clock.is_none(), "{set}: no clock node in the room");
        } else {
            let p = clock.unwrap_or_else(|| panic!("{set}: clock source"));
            let d = p.length();
            assert!(d > 0.2 && d < 12.0, "{set}: clock {d} m from the first eye");
            let (min, max) = data.model.bounds().map(|b| (b.min, b.max)).unwrap();
            assert!(
                p.cmpge(min - glam::Vec3::splat(1.0)).all()
                    && p.cmple(max + glam::Vec3::splat(1.0)).all(),
                "{set}: clock {p} outside the room {min}..{max}"
            );
        }
        // The radio room and the conning tower have none.
        for room in [Room::ConningTower, Room::Radio] {
            if let Ok(d) = Interior::load(vfs, &mut cache, "7", room) {
                let s = room_sources(vfs, &mut cache, "7", room, d.origin);
                assert!(
                    s.iter().all(|(n, _)| !n.eq_ignore_ascii_case(name)),
                    "{set} {room:?}"
                );
            }
        }
    });
}

#[test]
fn places_pick_their_rooms() {
    let all = [Room::Command, Room::ConningTower, Room::Radio];
    assert_eq!(
        room_for(Place::CommandRoom, &all)[0],
        (Room::Command, Some(3))
    );
    assert_eq!(
        room_for(Place::CommandFree, &all)[0],
        (Room::Command, Some(4))
    );
    assert_eq!(place_of_station("command-free"), Some(Place::CommandFree));
    assert_eq!(room_for(Place::RadioRoom, &all)[0], (Room::Radio, Some(8)));
    // Type 2: the radio room's eyes are in the command room.
    assert_eq!(
        room_for(Place::RadioRoom, &[Room::Command])[0],
        (Room::Command, Some(8))
    );
    // A clicked eye point: whichever room has it.
    assert_eq!(
        room_for(Place::Camera(15), &all)[1],
        (Room::ConningTower, Some(15))
    );
    assert_eq!(boat_folder("SSTypeVIIC"), "7");
    assert_eq!(boat_folder("SSTypeXXI"), "21");
}

#[test]
fn gauges_follow_the_boat() {
    let p = PlayerView {
        keel_depth: 42.0,
        answered_telegraph: EngineOrder::Full,
        max_speed_submerged: 4.0,
        surfaced: false,
        battery: 0.5,
        ..PlayerView::default()
    };
    let g = gauges(&p, None, 25.5);
    assert_eq!(g.depth_m, 42.0);
    assert_eq!(g.telegraph, [9.0, 9.0]);
    assert!((g.clock_hours - 1.5).abs() < 1e-6);
    assert_eq!(telegraph_step(EngineOrder::Stop), 5.0);
}

/// The bulbs follow the tubes, the telegraph, the battery and the torpedo computer; the
/// glass cracks with a heavily damaged command room.
#[test]
fn lamps_follow_the_boat() {
    use opensh_assets::statetex::lamp_variable as v;
    use opensh_sim::weapons::TubeView;
    let tube = |index, loaded: bool, reload_seconds| TubeView {
        index,
        loaded: loaded.then(|| "G7e".to_string()),
        reload_seconds,
        ..TubeView::default()
    };
    let p = PlayerView {
        tubes: vec![
            tube(0, true, 0.0),
            tube(1, false, 30.0),
            tube(2, false, 0.0),
        ],
        answered_telegraph: EngineOrder::HalfAstern,
        on_diesels: false,
        shaft_share: 0.4,
        ..PlayerView::default()
    };
    let lamps = lamp_states(&p);
    assert_eq!(lamps[&v::TUBE_FIRST], 2);
    assert_eq!(lamps[&(v::TUBE_FIRST + 1)], 1);
    assert_eq!(lamps[&(v::TUBE_FIRST + 2)], 0);
    assert!(!lamps.contains_key(&(v::TUBE_FIRST + 3)));
    assert_eq!(lamps[&v::TELEGRAPH_PORT], 1);
    assert_eq!(lamps[&v::BATTERY_FIRST], 1);
    assert_eq!(lamps[&v::AUTO_UPDATE], 0);
    assert_eq!(lamps[&v::PATTERN_TORPEDO], 0);
    assert!(!glass_cracked(&p));
    let ahead = PlayerView {
        answered_telegraph: EngineOrder::Full,
        on_diesels: true,
        ..p
    };
    let lamps = lamp_states(&ahead);
    assert_eq!(
        (lamps[&v::TELEGRAPH_STARBOARD], lamps[&v::BATTERY_FIRST]),
        (0, 0)
    );
}
