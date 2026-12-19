use super::*;

#[test]
fn each_periscope_keeps_its_own_aim() {
    let mut v = View::default();
    v.set_mode(ViewMode::Periscope);
    v.turn_optic(0.8, 0.1);
    v.zoom_step(1);
    let attack = v.aim();
    assert!(attack.look > 0.0 && attack.zoomed);
    // The observation periscope has not moved.
    v.set_mode(ViewMode::ObsPeriscope);
    assert_eq!(v.aim(), Aim::default());
    assert_eq!(v.scope_aim(Scope::Attack), attack);
    v.turn_optic(-0.3, 0.0);
    let obs = v.aim();
    // Through another view and back: each scope where it was left.
    v.set_mode(ViewMode::Bridge);
    v.set_mode(ViewMode::Periscope);
    assert_eq!(v.aim(), attack);
    assert_eq!(v.scope_aim(Scope::Observation), obs);
    v.enter_gun(ViewMode::DeckGun, None);
    v.set_mode(ViewMode::ObsPeriscope);
    assert_eq!(v.aim(), obs);
    assert_eq!(v.scope_aim(Scope::Attack), attack);
}

#[test]
fn zoom_steps_hold_at_the_ends_and_tab_wraps() {
    let mut v = View {
        mode: ViewMode::Periscope,
        ..View::default()
    };
    v.zoom_step(1);
    assert!(v.zoomed);
    v.zoom_step(1);
    assert!(v.zoomed);
    v.zoom_step(-1);
    assert!(!v.zoomed);
    v.mode = ViewMode::DeckGun;
    let top = v.gun_zoom_steps() - 1;
    for _ in 0..5 {
        v.zoom_step(1);
    }
    assert_eq!(v.gun_zoom, top);
    v.cycle_zoom();
    assert_eq!(v.gun_zoom, 0);
    // The stock ship camera has one level: nothing changes.
    v.mode = ViewMode::Ship;
    v.zoom_step(1);
    v.cycle_zoom();
    assert_eq!(v.ship_zoom, 0);
    assert_eq!(v.ship_magnification(), 1.0);
}

#[test]
fn view_to_heading_looks_over_the_bow() {
    let heading = 1.0;
    let mut v = View {
        mode: ViewMode::Uzo,
        look: 2.5,
        ..View::default()
    };
    v.look_ahead(heading);
    assert!(v.look.abs() < 1e-9);
    v.mode = ViewMode::External;
    v.look_ahead(heading);
    let f = v.frame(&[boat(heading)], Some(UnitId(0)));
    assert!((f.bearing - heading).abs() < 1e-3, "{}", f.bearing);
    v.mode = ViewMode::Ship;
    v.look_ahead(heading);
    let f = v.frame(&[boat(heading)], Some(UnitId(0)));
    assert!((f.bearing - heading).abs() < 1e-3, "{}", f.bearing);
}

fn boat(heading: f64) -> UnitPose {
    UnitPose {
        id: UnitId(0),
        position: DVec3::new(1.0e6, -11.0, -2.0e6),
        heading,
        pitch: 0.0,
        roll: 0.0,
    }
}

#[test]
fn periscope_looks_along_the_heading() {
    let view = View {
        mode: ViewMode::Periscope,
        ..View::default()
    };
    let f = view.frame(&[boat(90f64.to_radians())], Some(UnitId(0)));
    assert!((f.bearing - 90f64.to_radians()).abs() < 1e-9);
    assert_eq!(view.magnification(), 1.5);
    assert!(f.camera.fov_y < DEFAULT_FOV_Y * 1.1);
    let fwd = f.camera.forward();
    assert!((fwd - Vec3::X).length() < 1e-5, "{fwd}");
    assert_eq!(
        f.origin,
        DVec3::new(1.0e6, -11.0 + PERISCOPE_HEIGHT, -2.0e6)
    );
    // The own boat is drawn through the periscope (its deck, bow and wake).
    assert_eq!(f.hidden, None);
    assert!((bearing_of(fwd) - f.bearing).abs() < 1e-5);
}

#[test]
fn bridge_rise_is_smooth_on_both_bows_and_leaves_optics_on_the_mount() {
    let mount = DVec3::new(0.1, 5.2, -1.0);
    let b = boat(0.0);
    let frame = |degrees: f64, zoomed: bool| {
        View {
            mode: ViewMode::Bridge,
            bridge_eye: Some(mount),
            look: degrees.to_radians(),
            zoomed,
            ..View::default()
        }
        .frame(&[b], Some(b.id))
    };
    let ahead = b.position + mount;
    assert_eq!(frame(0.0, false).origin, ahead);
    let starboard = frame(45.0, false);
    let rise = starboard.origin.y - ahead.y;
    assert!(rise > 0.0 && rise < 0.2);
    assert_eq!(starboard.origin, frame(315.0, false).origin);
    assert_eq!(starboard.origin, frame(90.0, false).origin);
    assert!((ahead.y..starboard.origin.y).contains(&frame(30.0, false).origin.y));
    let glasses = frame(45.0, true);
    assert_eq!(glasses.origin, ahead);
    assert_eq!(starboard.camera.forward(), glasses.camera.forward());
}

#[test]
fn own_boat_drawn_in_the_optics_and_on_the_bridge() {
    let poses = [boat(0.0)];
    for mode in [
        ViewMode::Periscope,
        ViewMode::ObsPeriscope,
        ViewMode::Bridge,
        ViewMode::External,
    ] {
        let view = View {
            mode,
            ..View::default()
        };
        assert_eq!(view.frame(&poses, Some(UnitId(0))).hidden, None, "{mode:?}");
    }
    // The UZO without the model's mount would look from inside the tower.
    let uzo = View {
        mode: ViewMode::Uzo,
        ..View::default()
    };
    assert_eq!(uzo.frame(&poses, Some(UnitId(0))).hidden, Some(UnitId(0)));
}

#[test]
fn periscope_eye_at_the_scopes_drawn_head_riding_with_the_hull() {
    // The attack scope's head 1.4 m forward of the reference point, 10.5 m up; the
    // boat heading east: the eye stands 1.4 m east of it.
    let view = View {
        mode: ViewMode::Periscope,
        periscope_height: 3.0,
        periscope_eye: Some(DVec3::new(0.0, 10.5, -1.4)),
        ..View::default()
    };
    let b = boat(std::f64::consts::FRAC_PI_2);
    let f = view.frame(&[b], Some(UnitId(0)));
    let d = f.origin - b.position;
    assert!((d - DVec3::new(1.4, 10.5, 0.0)).length() < 1e-5, "{d}");
    // Its own boat stays drawn (the deck, bow and wake are seen).
    assert_eq!(f.hidden, None);
    // Without the model's mast: straight above the reference point.
    let level = View {
        periscope_eye: None,
        ..view
    };
    let d = level.frame(&[b], Some(UnitId(0))).origin - b.position;
    assert!((d - DVec3::new(0.0, 3.0, 0.0)).length() < 1e-9, "{d}");
}

#[test]
fn the_horizon_rocks_with_the_hull() {
    let view = View {
        mode: ViewMode::Bridge,
        ..View::default()
    };
    let mut b = boat(0.0);
    let level = view.frame(&[b], Some(UnitId(0))).camera.rotation;
    b.roll = 0.2;
    let rolled = view.frame(&[b], Some(UnitId(0))).camera.rotation;
    // Looking ahead, the view's up turns about the line of sight by the share of the
    // roll; the bearing stays.
    let (up0, up1) = (level * Vec3::Y, rolled * Vec3::Y);
    let angle = up0.angle_between(up1);
    assert!(
        (f64::from(angle) - 0.2 * HULL_TILT_SHARE).abs() < 1e-3,
        "{angle}"
    );
    let (f0, f1) = (level * Vec3::NEG_Z, rolled * Vec3::NEG_Z);
    assert!(f0.angle_between(f1) < 1e-3);
}

#[test]
fn stabilised_aiming_views_hold_the_horizon() {
    let mut view = View {
        mode: ViewMode::Uzo,
        ..View::default()
    };
    let mut b = boat(0.0);
    let level = view.frame(&[b], Some(UnitId(0))).camera.rotation;
    b.roll = 0.2;
    let up = |v: &View| v.frame(&[b], Some(UnitId(0))).camera.rotation * Vec3::Y;
    assert!((level * Vec3::Y).angle_between(up(&view)) < 1e-4);
    // "No stabilize view": the optic rocks with the hull as the bridge does.
    view.stabilize = false;
    let angle = (level * Vec3::Y).angle_between(up(&view));
    assert!(
        (f64::from(angle) - 0.2 * HULL_TILT_SHARE).abs() < 1e-3,
        "{angle}"
    );
}

#[test]
fn periscope_eye_at_the_head_height() {
    // A head 0.5 m under the water: the camera is under the sea level too.
    let view = View {
        mode: ViewMode::Periscope,
        periscope_height: 10.5,
        ..View::default()
    };
    let f = view.frame(&[boat(0.0)], Some(UnitId(0)));
    assert!((f.origin.y - (-0.5)).abs() < 1e-9, "{}", f.origin.y);
}

#[test]
fn the_camera_on_a_sunk_ship_stays_at_the_surface() {
    let view = View {
        mode: ViewMode::External,
        focus: Some(UnitId(1)),
        ..View::default()
    };
    let own = boat(0.0);
    let wreck = UnitPose {
        id: UnitId(1),
        position: DVec3::new(500.0, -140.0, 0.0),
        ..boat(0.0)
    };
    let f = view.frame(&[own, wreck], Some(UnitId(0)));
    assert_eq!(f.origin, DVec3::new(500.0, SUNK_FOCUS_HEIGHT, 0.0));
    // The own boat dived is followed down.
    let mine = View {
        focus: Some(UnitId(0)),
        ..view
    };
    let f = mine.frame(&[own, wreck], Some(UnitId(0)));
    assert!((f.origin.y - (own.position.y + 2.0)).abs() < 1e-9);
}

#[test]
fn external_orbits_the_focus_and_falls_back() {
    let view = View {
        mode: ViewMode::Bridge,
        ..View::default()
    };
    let f = view.frame(&[boat(0.0)], None);
    assert_eq!(f.mode, ViewMode::External);
    assert_eq!(f.origin, DVec3::new(1.0e6, -9.0, -2.0e6));
    assert!((bearing_of(f.camera.forward()) - f.bearing).abs() < 1e-5);
}

fn hold(view: &mut View, m: FreeMove, seconds: f64) {
    // Frames of 10 ms.
    let n = (seconds / 0.01).round() as usize;
    for _ in 0..n {
        view.fly(m, 0.01);
    }
}

fn free_at_start(heading: f64) -> (View, UnitPose) {
    let b = UnitPose {
        position: DVec3::new(1000.0, -11.0, -2000.0),
        ..boat(heading)
    };
    let mut view = View::default();
    view.enter_free(&[b], Some(UnitId(0)));
    (view, b)
}

#[test]
fn free_camera_starts_above_the_boat_looking_forward() {
    let (view, b) = free_at_start(90f64.to_radians());
    assert_eq!(view.mode, ViewMode::Free);
    assert!((view.free_eye.x - (b.position.x + FREE_START_AHEAD)).abs() < 1e-9);
    assert!((view.free_eye.z - b.position.z).abs() < 1e-9);
    assert_eq!(view.free_eye.y, FREE_START_HEIGHT);
    assert!((view.free_yaw - 90f64.to_radians()).abs() < 1e-9);
    assert_eq!(view.free_pitch, 0.0);
    assert!(!ViewMode::Free.first_person() && !ViewMode::Ship.first_person());
    // Without a boat: where the orbit camera is.
    let mut v = View {
        mode: ViewMode::Periscope,
        ..View::default()
    };
    let poses = [boat(0.0)];
    let orbit = View::default().frame(&poses, None);
    v.enter_free(&poses, None);
    let f = v.frame(&poses, None);
    assert!(
        (f.origin + f.camera.position.as_dvec3()
            - (orbit.origin + orbit.camera.position.as_dvec3()))
        .length()
            < 1e-3
    );
}

#[test]
fn f12_again_brings_the_free_camera_back_above_the_boat() {
    let (mut view, b) = free_at_start(0.0);
    let start = (view.free_eye, view.free_yaw);
    view.free_eye += DVec3::new(800.0, 20.0, 300.0);
    view.free_yaw += 1.0;
    let moved = UnitPose {
        position: b.position + DVec3::new(0.0, 0.0, -500.0),
        ..b
    };
    view.enter_free(&[moved], Some(UnitId(0)));
    assert_eq!(view.mode, ViewMode::Free);
    assert!((view.free_eye - (start.0 + DVec3::new(0.0, 0.0, -500.0))).length() < 1e-9);
    assert!((view.free_yaw - start.1).abs() < 1e-12);
}

#[test]
fn free_camera_stays_put_while_the_boat_moves_and_the_ship_camera_follows() {
    let (free, b) = free_at_start(0.0);
    let mut ship = View::default();
    ship.enter_ship();
    let moved = UnitPose {
        position: b.position + DVec3::new(0.0, 0.0, -500.0),
        ..b
    };
    let f0 = free.frame(&[b], Some(UnitId(0)));
    let f1 = free.frame(&[moved], Some(UnitId(0)));
    assert_eq!(f0.origin, f1.origin);
    assert_eq!(f0.camera, f1.camera);
    let s0 = ship.frame(&[b], Some(UnitId(0)));
    let s1 = ship.frame(&[moved], Some(UnitId(0)));
    assert_eq!(s1.mode, ViewMode::Ship);
    let d =
        (s1.origin + s1.camera.position.as_dvec3()) - (s0.origin + s0.camera.position.as_dvec3());
    assert!((d - DVec3::new(0.0, 0.0, -500.0)).length() < 1e-3, "{d}");
    // Turning the boat swings the ship camera round with it.
    let turned = UnitPose {
        heading: std::f64::consts::PI,
        ..b
    };
    let s2 = ship.frame(&[turned], Some(UnitId(0)));
    let (fa, fb) = (s2.camera.forward(), s0.camera.forward());
    assert!((fa.x + fb.x).abs() < 1e-3 && (fa.z + fb.z).abs() < 1e-3 && (fa.y - fb.y).abs() < 1e-3);
    // Without a boat the ship camera falls back to the orbit.
    assert_eq!(ship.frame(&[b], None).mode, ViewMode::External);
}

#[test]
fn ship_camera_starts_on_the_starboard_beam_of_the_ship_it_rides() {
    let (_, b) = free_at_start(0.0);
    let east = UnitPose {
        heading: std::f64::consts::FRAC_PI_2,
        ..b
    };
    let other = UnitPose {
        id: UnitId(1),
        position: b.position + DVec3::new(800.0, 0.0, 0.0),
        heading: 0.0,
        ..b
    };
    let mut ship = View::default();
    ship.enter_ship();
    // The boat heads east: its starboard side faces south (+z); the camera looks north
    // at it, so the bow (east) lies to the right.
    let f = ship.frame(&[east, other], Some(UnitId(0)));
    let eye = f.origin + f.camera.position.as_dvec3() - east.position;
    assert!(eye.z > 80.0 && eye.x.abs() < 1.0 && eye.y > 0.0, "{eye}");
    let right = f.camera.forward().cross(Vec3::Y);
    assert!(right.x > 0.9, "bow to the right: {right}");
    // `,` puts it on another ship, again on its starboard beam (heading north: east).
    ship.ship_on(Some(UnitId(1)));
    let f = ship.frame(&[east, other], Some(UnitId(0)));
    let eye = f.origin + f.camera.position.as_dvec3() - other.position;
    assert!(eye.x > 80.0 && eye.z.abs() < 1.0, "{eye}");
}

#[test]
fn forward_ramp_hits_the_owners_marks() {
    let fwd = FreeMove {
        forward: 1.0,
        ..FreeMove::default()
    };
    // Stem about 30-35 m ahead of the start: 0.2 s still over the deck, 0.6 s just short
    // of the stem, 0.7 s a boat's width past it.
    let ahead = |t: f64| {
        let (mut v, _) = free_at_start(0.0);
        let z0 = v.free_eye.z;
        hold(&mut v, fwd, t);
        z0 - v.free_eye.z
    };
    let (a, b, c) = (ahead(0.2), ahead(0.6), ahead(0.7));
    assert!((1.0..8.0).contains(&a), "{a}");
    assert!((24.0..33.0).contains(&b), "{b}");
    assert!((35.0..45.0).contains(&c), "{c}");
    // Faster than proportional.
    assert!(c - b > b - a || c - b > 2.0 * a);
    // Back for 0.25 s: about the tower (a few metres behind the start).
    let (mut v, _) = free_at_start(0.0);
    let z0 = v.free_eye.z;
    hold(
        &mut v,
        FreeMove {
            forward: -1.0,
            ..FreeMove::default()
        },
        0.25,
    );
    assert!((3.0..8.0).contains(&(v.free_eye.z - z0)));
    // Releasing the key resets the ramp.
    v.fly(FreeMove::default(), 0.01);
    assert_eq!(v.free_fwd, (0.0, 0.0));
}

#[test]
fn free_camera_turns_half_a_circle_in_3_3_seconds() {
    let right = FreeMove {
        turn: 1.0,
        ..FreeMove::default()
    };
    let turned = |t: f64| {
        let (mut v, _) = free_at_start(0.0);
        hold(&mut v, right, t);
        v.free_yaw.to_degrees()
    };
    assert!((turned(3.3) - 180.0).abs() < 5.0, "{}", turned(3.3));
    assert!(turned(2.75) < 160.0 && turned(2.75) > 140.0);
    // Left is the other way; the position does not change.
    let (mut v, _) = free_at_start(0.0);
    let eye = v.free_eye;
    hold(
        &mut v,
        FreeMove {
            turn: -1.0,
            ..FreeMove::default()
        },
        1.0,
    );
    assert!(v.free_yaw > std::f64::consts::PI && v.free_eye == eye);
}

#[test]
fn end_lowers_the_free_camera_1_5_m_per_0_1_s() {
    let end = FreeMove {
        rise: -1.0,
        ..FreeMove::default()
    };
    let (mut v, _) = free_at_start(0.0);
    assert_eq!(v.free_eye.y, FREE_START_HEIGHT);
    // 1.5 m per 0.1 s of key, smoothly: under the water from the start height.
    let mut heights = vec![v.free_eye.y];
    for _ in 0..6 {
        hold(&mut v, end, 0.1);
        heights.push(v.free_eye.y);
    }
    for w in heights.windows(2) {
        assert!((w[0] - w[1] - FREE_STEP_HEIGHT).abs() < 1e-9, "{heights:?}");
    }
    assert!(heights[6] < 0.0, "{heights:?}");
    // Home raises it again; the height limits hold.
    hold(
        &mut v,
        FreeMove {
            rise: 1.0,
            ..FreeMove::default()
        },
        100.0,
    );
    assert_eq!(v.free_eye.y, FREE_HEIGHT.1);
    hold(&mut v, end, 100.0);
    assert_eq!(v.free_eye.y, FREE_HEIGHT.0);
}

#[test]
fn drag_turns_the_free_view_and_swings_the_ship_camera() {
    let (mut v, _) = free_at_start(0.5);
    let yaw = v.free_yaw;
    // Right and up: turns right (the bearing grows) and looks up.
    v.drag(30.0, -40.0);
    assert!((v.free_yaw - yaw).rem_euclid(TAU) > 0.0 && (v.free_yaw - yaw).rem_euclid(TAU) < 1.0);
    assert!(v.free_pitch > 0.0);
    // The wheel moves along the view: looking down, scrolling back climbs and backs.
    v.free_pitch = -0.5;
    v.free_eye.y = 20.0;
    let before = v.free_eye;
    v.wheel(-1.0);
    assert!(v.free_eye.y > before.y, "backs up the view line");
    v.wheel(2.0);
    assert!(v.free_eye.y < before.y, "forward goes down the view line");
    v.wheel(3.0);
    let mut ship = View::default();
    ship.enter_ship();
    let (d, y) = (ship.ship_distance, ship.ship_yaw);
    ship.wheel(5.0);
    assert_eq!(ship.ship_distance, d);
    // A short downward drag gives a high view looking down about 45 degrees (from the
    // start's 21).
    ship.drag(0.0, 100.0);
    assert!((ship.ship_pitch.to_degrees() - 45.0).abs() < 15.0 && ship.ship_yaw == y);
    // Home moves it away.
    ship.ship_move(1.0, 1.0);
    assert!(ship.ship_distance > d);
}

/// The compass bearing and the elevation the view looks along.
fn look_of(v: &View) -> (f64, f64) {
    let f = v.frame(&[boat(0.0)], Some(UnitId(0)));
    let fwd = f.camera.forward();
    (bearing_of(fwd), f64::from(fwd.y.clamp(-1.0, 1.0)).asin())
}

#[test]
fn every_drag_turns_the_view_the_way_the_mouse_moves() {
    let (mut free, _) = free_at_start(0.0);
    free.free_yaw = 1.0;
    let mut views = vec![free];
    for mode in [
        ViewMode::External,
        ViewMode::Ship,
        ViewMode::Bridge,
        ViewMode::Periscope,
        ViewMode::ObsPeriscope,
        ViewMode::Uzo,
        ViewMode::DeckGun,
        ViewMode::Flak,
    ] {
        let mut v = View::default();
        match mode {
            ViewMode::Ship => v.enter_ship(),
            ViewMode::DeckGun | ViewMode::Flak => v.enter_gun(mode, Some(0)),
            _ => v.set_mode(mode),
        }
        views.push(v);
    }
    // The binoculars and a zoomed periscope too.
    let mut zoomed = views[4].clone();
    zoomed.zoomed = true;
    views.push(zoomed);
    for v in views {
        let (b0, p0) = look_of(&v);
        let turn = |dx: f32, dy: f32| {
            let mut w = v.clone();
            w.drag(dx, dy);
            let (b, p) = look_of(&w);
            // Signed bearing change in (−π, π].
            let db = (b - b0 + std::f64::consts::PI).rem_euclid(TAU) - std::f64::consts::PI;
            (db, p - p0)
        };
        let mode = v.mode;
        assert!(turn(-10.0, 0.0).0 < 0.0, "{mode:?}: left drag turns left");
        assert!(turn(10.0, 0.0).0 > 0.0, "{mode:?}: right drag turns right");
        assert!(turn(0.0, -10.0).1 > 0.0, "{mode:?}: up drag looks up");
        assert!(turn(0.0, 10.0).1 < 0.0, "{mode:?}: down drag looks down");
    }
    // The mouse turns an optic the same way as the arrow keys (+ right, + up).
    let (yaw, pitch) = drag_turn(-5.0, -5.0, 0.01);
    assert!(yaw < 0.0 && pitch > 0.0);
}

#[test]
fn camera_labels() {
    let free = View {
        mode: ViewMode::Free,
        ..View::default()
    };
    let ship = View {
        mode: ViewMode::Ship,
        ..View::default()
    };
    assert_eq!(free.title_string(), Some(3701));
    assert_eq!(ship.title_string(), Some(3714));
    assert_eq!(View::default().title_string(), None);
}

#[test]
fn cycling_wraps() {
    let ids = [UnitId(0), UnitId(2), UnitId(5)];
    assert_eq!(cycle(&ids, Some(UnitId(5)), true), Some(UnitId(0)));
    assert_eq!(cycle(&ids, Some(UnitId(0)), false), Some(UnitId(5)));
    assert_eq!(cycle(&ids, None, true), Some(UnitId(0)));
    assert_eq!(cycle(&[], None, true), None);
}
