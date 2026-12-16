use super::*;
use opensh_assets::Focusable;
use std::f32::consts::FRAC_PI_2;

fn clickable(command: &str, cameras: Vec<i32>, bounds: Option<(Vec3, Vec3)>) -> Clickable {
    Clickable {
        focusable: Focusable {
            node: 0,
            command: command.into(),
            tooltip: 0,
            param: 0,
            cameras,
        },
        bounds: bounds.map(|(a, b)| Aabb::new(a, b)),
        position: Vec3::new(0.0, -1.0, -3.0),
    }
}

fn target(h: Option<Hover>) -> Option<Target> {
    h.and_then(|h| h.target)
}

/// The eye at the room's origin looking along −Z.
fn camera() -> Camera {
    Camera {
        position: Vec3::ZERO,
        rotation: glam::Quat::IDENTITY,
        fov_y: 1.0,
        near: 0.05,
        far: 100.0,
    }
}

#[test]
fn commands_name_their_targets() {
    assert_eq!(
        target_of_command("Navigation_map"),
        Some(Target::Station(Station::NavigationMap))
    );
    assert_eq!(
        target_of_command(" Conning tower camera "),
        Some(Target::Camera(CAMERA_CONNING_TOWER))
    );
    assert_eq!(
        target_of_command("Weapons officer"),
        Some(Target::Officer(Officer::Weapons))
    );
    assert_eq!(
        target_of_command("Navigation_officer"),
        Some(Target::Officer(Officer::Navigator))
    );
    assert_eq!(
        target_of_command("Toggle_TDC_autoupdate"),
        Some(Target::Command("toggle_tdc_autoupdate".into()))
    );
    assert_eq!(
        target_of_command("Toggle_open_close_torpedo_tube"),
        Some(Target::Command("toggle_open_close_torpedo_tube".into()))
    );
    assert_eq!(
        target_of_command("Recognition_manual"),
        Some(Target::RecognitionManual)
    );
    assert_eq!(
        target_of_command("Radar_toggle_sweep_focus"),
        Some(Target::Command("radar_toggle_sweep_focus".into()))
    );
    let mut tube = clickable("Toggle_open_close_torpedo_tube", vec![13], None).focusable;
    tube.param = 4;
    assert_eq!(target_of(&tube), Some(Target::TubeDoor(4)));
    tube.param = -1;
    assert_eq!(target_of(&tube), None);
    // The sound station's turning buttons turn its dial (`crate::hydrophone`).
    for c in ["Sonar_rotate_left", "Sonar_rotate_right", "Sonar_rotate"] {
        assert!(target_of_command(c).is_some(), "{c}");
    }
    assert_eq!(target_of_command(""), None);
}

#[test]
fn a_ray_picks_the_nearest_active_object() {
    let hull = HullAttitude::default();
    let ahead = (Vec3::new(-0.2, -0.2, -2.2), Vec3::new(0.2, 0.2, -1.8));
    let behind = (Vec3::new(-0.5, -0.5, -4.5), Vec3::new(0.5, 0.5, -3.5));
    let clicks: Vec<RoomClick> = [
        clickable("Attack_map", vec![3], Some(ahead)),
        clickable("Navigation_map", vec![3, 12], Some(behind)),
    ]
    .iter()
    .filter_map(room_click)
    .collect();
    let at = |eye| {
        target(pick(
            &clicks,
            &camera(),
            hull,
            eye,
            (400.0, 300.0),
            (800, 600),
        ))
    };
    assert_eq!(at(Some(3)), Some(Target::Station(Station::AttackMap)));
    // The attack map is not active at camera 12: the one behind it answers.
    assert_eq!(at(Some(12)), Some(Target::Station(Station::NavigationMap)));
    assert_eq!(at(Some(4)), None);
    // The free camera: every object.
    assert_eq!(at(None), Some(Target::Station(Station::AttackMap)));
    // A box round the eye hides nothing.
    let mut round = clicks.clone();
    round.push(
        room_click(&clickable(
            "Crew_control",
            vec![],
            Some((Vec3::splat(-0.5), Vec3::splat(0.5))),
        ))
        .unwrap(),
    );
    assert_eq!(
        target(pick(
            &round,
            &camera(),
            hull,
            Some(3),
            (400.0, 300.0),
            (800, 600)
        )),
        Some(Target::Station(Station::AttackMap))
    );
    // Off to the side: nothing.
    assert_eq!(
        pick(&clicks, &camera(), hull, Some(3), (20.0, 300.0), (800, 600)),
        None
    );
}

#[test]
fn an_officer_is_a_standing_man_at_his_socket() {
    let c = room_click(&clickable("Navigation officer", vec![3], None)).unwrap();
    assert_eq!(c.target, Some(Target::Officer(Officer::Navigator)));
    assert!(c.figure);
    // The socket 1 m below and 3 m ahead of the eye: the man's chest is straight ahead.
    assert!(c.bounds.ray_hit(Vec3::ZERO, Vec3::NEG_Z).is_some());
    // He is picked, but a chart table behind him wins.
    let hull = HullAttitude::default();
    let mut clicks = vec![c];
    let at = |clicks: &[RoomClick]| {
        target(pick(
            clicks,
            &camera(),
            hull,
            Some(3),
            (400.0, 300.0),
            (800, 600),
        ))
    };
    assert_eq!(at(&clicks), Some(Target::Officer(Officer::Navigator)));
    let table = (Vec3::new(-0.5, -0.5, -4.5), Vec3::new(0.5, 0.5, -3.5));
    clicks.push(room_click(&clickable("Navigation_map", vec![3], Some(table))).unwrap());
    assert_eq!(at(&clicks), Some(Target::Station(Station::NavigationMap)));
    // A book lying on the table (just inside its box) is the book.
    let book = (Vec3::new(-0.1, -0.05, -3.7), Vec3::new(0.1, 0.05, -3.52));
    clicks.push(room_click(&clickable("Captain log", vec![3], Some(book))).unwrap());
    assert_eq!(at(&clicks), Some(Target::Station(Station::CaptainsLog)));
}

#[test]
fn the_pick_follows_the_tilted_room() {
    // The room rolled 90° about the eye's view axis: an object to the room's right is
    // drawn above the eye.
    let hull = HullAttitude {
        roll: FRAC_PI_2,
        pitch: 0.0,
    };
    let right = (Vec3::new(0.8, -0.2, -2.2), Vec3::new(1.2, 0.2, -1.8));
    let clicks = vec![room_click(&clickable("Crew_control", vec![], Some(right))).unwrap()];
    let world = Mat4::from_quat(hull.rotation()).transform_point3(Vec3::new(1.0, 0.0, -2.0));
    // Where the box's centre is drawn, in window pixels (the camera does not follow).
    let cam = camera();
    let view = cam.rotation.inverse() * world;
    let f = (cam.fov_y * 0.5).tan();
    let (aspect, w, h) = (800.0 / 600.0, 800.0, 600.0);
    let x = (view.x / -view.z / (f * aspect) + 1.0) * 0.5 * w;
    let y = (1.0 - view.y / -view.z / f) * 0.5 * h;
    assert_eq!(
        target(pick(
            &clicks,
            &cam,
            hull,
            None,
            (f64::from(x), f64::from(y)),
            (800, 600)
        )),
        Some(Target::Station(Station::Crew))
    );
}

#[test]
fn a_gauge_shows_its_tooltip_but_hides_no_target() {
    let hull = HullAttitude::default();
    let near = (Vec3::new(-0.2, -0.2, -2.2), Vec3::new(0.2, 0.2, -1.8));
    let far = (Vec3::new(-0.5, -0.5, -4.5), Vec3::new(0.5, 0.5, -3.5));
    let mut gauge = clickable("", vec![3], Some(near));
    gauge.focusable.tooltip = 1834;
    let mut map = clickable("Attack_map", vec![3], Some(far));
    map.focusable.tooltip = 2154;
    // No command, no tooltip: nothing.
    assert!(room_click(&clickable("", vec![3], Some(near))).is_none());
    let at =
        |clicks: &[RoomClick]| pick(clicks, &camera(), hull, Some(3), (400.0, 300.0), (800, 600));
    let gauge = room_click(&gauge).unwrap();
    assert_eq!(
        at(std::slice::from_ref(&gauge)),
        Some(Hover {
            target: None,
            tooltip: 1834
        })
    );
    let clicks = vec![gauge, room_click(&map).unwrap()];
    assert_eq!(
        at(&clicks),
        Some(Hover {
            target: Some(Target::Station(Station::AttackMap)),
            tooltip: 2154
        })
    );
}
