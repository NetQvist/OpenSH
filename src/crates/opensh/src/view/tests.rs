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
    // Looking ahead, the view's up turns about the line of sight by the whole roll (the
    // bridge camera's chain has no mechanical pendulum: it rides rigidly with the hull);
    // the bearing stays.
    let (up0, up1) = (level * Vec3::Y, rolled * Vec3::Y);
    let angle = up0.angle_between(up1);
    assert!((f64::from(angle) - 0.2).abs() < 1e-3, "{angle}");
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
    assert!((f64::from(angle) - 0.2).abs() < 1e-3, "{angle}");
}

/// A pendulum let go at `start` radians of roll: the times it crosses zero going either
/// way and the largest swing past zero, over `seconds` in 60 Hz frames.
fn free_swing(p: &station_eye::Pendulum, start: f64, seconds: f64) -> (Vec<f64>, f64) {
    let mut s = station_eye::Swing {
        angle: [0.0, start],
        rate: [0.0; 2],
    };
    let (dt, mut t) = (1.0 / 60.0, 0.0);
    let (mut crossings, mut overshoot) = (Vec::new(), 0.0_f64);
    while t < seconds {
        let before = s.angle[1];
        s.advance(p, [0.0; 2], 1.0, dt);
        t += dt;
        if before.signum() != s.angle[1].signum() && before != 0.0 {
            crossings.push(t);
        }
        if s.angle[1] < 0.0 {
            overshoot = overshoot.max(-s.angle[1]);
        }
    }
    (crossings, overshoot)
}

#[test]
fn pendulum_period_and_damping_follow_the_controller() {
    // Elasticity 1: the spring g, a period of about 2 s.
    let light = station_eye::Pendulum::new(1.0, 0.05, 90.0, 0.5);
    assert!((light.spring() - 9.81).abs() < 1e-12);
    assert!((light.period() - 2.006).abs() < 1e-3);
    let (crossings, _) = free_swing(&light, 0.1, 8.0);
    let period = crossings[3] - crossings[1];
    assert!((period - light.period()).abs() < 0.05, "{period}");
    // Dumper 0.7: damping 2√spring × 0.7, one small overshoot (about 4.6 % for that
    // ratio) and still after.
    let heavy = station_eye::Pendulum::new(1.0, 0.7, 90.0, 0.5);
    assert!((heavy.damping() - 2.0 * 9.81_f64.sqrt() * 0.7).abs() < 1e-12);
    let (_, overshoot) = free_swing(&heavy, 0.1, 6.0);
    assert!((overshoot / 0.1 - 0.046).abs() < 0.015, "{overshoot}");
}

#[test]
fn a_frame_is_cut_into_steps_of_at_most_a_thirtieth() {
    let p = station_eye::Pendulum::new(50.0, 0.9, 45.0, 0.2);
    let start = station_eye::Swing {
        angle: [0.0, 0.05],
        rate: [0.3, 0.0],
    };
    let mut once = start;
    once.advance(&p, [0.0; 2], 1.0, 0.2);
    let mut steps = start;
    for _ in 0..6 {
        steps.advance(&p, [0.0; 2], 1.0, 1.0 / 30.0);
    }
    assert_eq!(once, steps);
    // Held at MaxAngle, the rate stopped there.
    let mut hard = station_eye::Swing::default();
    hard.push([1.0, 0.0], 1.0e4);
    hard.advance(&p, [0.0; 2], 1.0, 1.0 / 30.0);
    assert!((hard.angle[0] - 45f64.to_radians()).abs() < 1e-12);
    assert_eq!(hard.rate[0], 0.0);
}

/// A still mount at the origin, the hull rolled by `roll`, at time `at`.
fn still_mount(at: f64, roll: f64) -> station_eye::Mount {
    station_eye::Mount {
        at,
        position: DVec3::ZERO,
        hull: opensh_sim::pose::pose_rotation(0.0, 0.0, roll).as_dquat(),
    }
}

#[test]
fn a_shock_kick_decays() {
    let sway = station_eye::STOCK_CAMERAS.deck_gun.sway;
    let mut state = station_eye::SwayState::default();
    state.advance(&sway, &still_mount(0.0, 0.0));
    // A blast 10 m to starboard at the waterline.
    state.jolt(station_eye::Jolt {
        at: 0.05,
        from: DVec3::new(10.0, 0.0, 0.0),
        kind: station_eye::JoltKind::Blast { impact: 250.0 },
    });
    let mut peak = 0.0_f64;
    let mut t = 0.0;
    while t < 1.5 {
        t += 1.0 / 60.0;
        state.advance(&sway, &still_mount(t, 0.0));
        peak = peak.max(state.kick_swing()[1].abs());
    }
    assert!(peak > 1e-3, "{peak}");
    assert!(state.kick_swing()[1].abs() < 0.01 * peak);
    assert_eq!(state.kick_swing()[0], 0.0);
    assert!(state.pending().is_empty());
    // The push: min(impact × Coef × 0.2, 50).
    let shock = sway.shock.unwrap();
    assert!((shock.shock_push(250.0) - 10.0).abs() < 1e-12);
    assert_eq!(shock.shock_push(1.0e6), 50.0);
}

#[test]
fn a_mechanical_pendulum_hangs_plumb_in_a_heeled_hull() {
    let sway = station_eye::CameraSway {
        mech: Some(station_eye::Pendulum::new(1.0, 0.7, 45.0, 0.5)),
        shock: None,
    };
    let mut state = station_eye::SwayState::default();
    state.advance(&sway, &still_mount(0.0, 0.0));
    // The hull heels 0.2 rad and stays: the camera swings back to level within seconds.
    let mut t = 0.0;
    while t < 6.0 {
        t += 1.0 / 60.0;
        state.advance(&sway, &still_mount(t, 0.2));
    }
    assert!(
        (state.hull_swing()[1] + 0.2).abs() < 1e-3,
        "{:?}",
        state.hull_swing()
    );
    // A camera without one rides rigidly with the hull.
    let mut rigid = station_eye::SwayState::default();
    rigid.advance(&station_eye::CameraSway::NONE, &still_mount(0.0, 0.2));
    rigid.advance(&station_eye::CameraSway::NONE, &still_mount(0.1, 0.2));
    assert_eq!(rigid.hull_swing(), [0.0; 2]);
}

fn blast_snapshot(t: u64) -> opensh_sim::Snapshot {
    use opensh_sim::snapshot::{PlayerView, UnitView};
    let b = boat(0.0);
    opensh_sim::Snapshot {
        index: Default::default(),
        removed_oil: Vec::new(),
        tick: opensh_sim::Tick(t),
        units: vec![UnitView {
            id: b.id,
            kind: opensh_sim::UnitKind::Submarine,
            position: b.position,
            ..UnitView::default()
        }],
        player: Some(PlayerView {
            id: b.id,
            ..PlayerView::default()
        }),
        contacts: Vec::new(),
        depth_charges: Vec::new(),
        weather: None,
        sea_scale: Default::default(),
        hazards: Default::default(),
        land: Vec::new(),
        clock_shift_s: 0,
    }
}

#[test]
fn a_near_blast_kicks_even_a_stabilised_view_and_fades_the_screen() {
    let b = boat(0.0);
    let mut view = View {
        mode: ViewMode::Uzo,
        ..View::default()
    };
    let level = view.frame(&[b], Some(b.id)).camera.rotation;
    view.advance_sway(&[b], Some(b.id), 0.0);
    let snap = blast_snapshot(1);
    let blast = opensh_sim::SimEvent {
        tick: snap.tick,
        kind: opensh_sim::SimEventKind::Explosion {
            position: b.position + DVec3::new(15.0, 0.0, 0.0),
            strength: 1000.0,
        },
    };
    view.on_events(&[blast], &snap);
    let at = snap.tick.seconds();
    assert_eq!(view.near_blasts.len(), 1);
    // A far one is not near.
    let far = opensh_sim::SimEvent {
        tick: snap.tick,
        kind: opensh_sim::SimEventKind::Explosion {
            position: b.position + DVec3::new(500.0, 0.0, 0.0),
            strength: 1000.0,
        },
    };
    view.on_events(&[far], &snap);
    assert_eq!(view.near_blasts.len(), 1);
    // The UZO has no shock pendulum of its own: it borrows the deck gun's.
    assert_eq!(
        view.camera_sway().shock,
        station_eye::STOCK_CAMERAS.deck_gun.sway.shock
    );
    let mut t = 0.0;
    let mut kicked = 0.0_f32;
    while t < at + 0.3 {
        t += 1.0 / 60.0;
        view.advance_sway(&[b], Some(b.id), t);
        let up = view.frame(&[b], Some(b.id)).camera.rotation * Vec3::Y;
        kicked = kicked.max((level * Vec3::Y).angle_between(up));
    }
    assert!(kicked > 1e-3, "{kicked}");
    // The fade: two stages, down then back.
    let closeness = view.near_blasts[0].1;
    let depth = (FADE_DEPTH * closeness) as f32;
    assert_eq!(view.screen_fade(at - 0.01), 0.0);
    assert!((view.screen_fade(at + FADE_DOWN) - depth).abs() < 1e-6);
    assert!((view.screen_fade(at + FADE_DOWN * 0.5) - 0.5 * depth).abs() < 1e-6);
    assert!((view.screen_fade(at + FADE_DOWN + 0.5 * FADE_BACK) - 0.5 * depth).abs() < 1e-6);
    assert_eq!(view.screen_fade(at + FADE_DOWN + FADE_BACK), 0.0);
}

#[test]
fn the_blast_fade_has_two_stages() {
    assert_eq!(frame::blast_fade(-0.1), 0.0);
    assert_eq!(frame::blast_fade(0.0), 0.0);
    assert!((frame::blast_fade(FADE_DOWN) - 1.0).abs() < 1e-12);
    assert!((frame::blast_fade(FADE_DOWN + FADE_BACK * 0.25) - 0.75).abs() < 1e-12);
    assert_eq!(frame::blast_fade(FADE_DOWN + FADE_BACK), 0.0);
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
    assert_eq!(v.free_eye.y, v.free_caps().max_height_m);
    hold(&mut v, end, 300.0);
    assert_eq!(v.free_eye.y, FREE_DEPTH);
}

#[test]
fn the_free_camera_keeps_its_data_caps() {
    // The stock `FreeMove`: `MaxAngle` 89°, `MaxHeight` 70 model units (700 m).
    let (mut v, _) = free_at_start(0.0);
    assert_eq!(v.free_caps().max_height_m, 700.0);
    let up = FreeMove {
        tilt: 1.0,
        rise: 1.0,
        ..FreeMove::default()
    };
    hold(&mut v, up, 60.0);
    assert!((v.free_pitch - 89f64.to_radians()).abs() < 1e-12);
    assert_eq!(v.free_eye.y, 700.0);
    // The drag and the wheel keep them too.
    v.drag(0.0, 10_000.0);
    assert!((v.free_pitch + 89f64.to_radians()).abs() < 1e-12);
    v.free_pitch = 0.5;
    v.wheel(1_000.0);
    assert_eq!(v.free_eye.y, 700.0);
    // A set's own caps.
    let mut cams = station_eye::STOCK_CAMERAS;
    cams.free.caps = station_eye::FreeCaps {
        max_angle_deg: 45.0,
        max_height_m: 100_000.0,
    };
    v.cameras = Arc::new(cams);
    hold(&mut v, up, 10.0);
    assert!((v.free_pitch - 45f64.to_radians()).abs() < 1e-12);
    assert!(v.free_eye.y > 700.0);
}

/// A boat rolled 20° to starboard and her bow 5° up, heading `heading`.
fn rolling(heading: f64) -> UnitPose {
    UnitPose {
        roll: 20f64.to_radians(),
        pitch: 5f64.to_radians(),
        ..boat(heading)
    }
}

#[test]
fn tight_levels_the_horizon_and_loose_tilts_with_the_ship() {
    let b = rolling(0.3);
    let mut v = View::default();
    v.enter_ship();
    // Every set's ship camera starts level (`FollowParent` follows the heading only).
    assert!(!v.ship_loose);
    let level = v.frame(&[b], Some(UnitId(0)));
    let up = level.camera.rotation * Vec3::Y;
    // Level: the picture's right axis lies in the horizontal plane.
    assert!((level.camera.rotation * Vec3::X).y.abs() < 1e-5, "{up}");
    v.toggle_ship_tight();
    assert!(v.ship_loose);
    let tilted = v.frame(&[b], Some(UnitId(0)));
    let hull = opensh_sim::pose::pose_rotation(b.heading, b.pitch, b.roll)
        * opensh_sim::pose::pose_rotation(b.heading, 0.0, 0.0).inverse();
    let want = hull * (level.camera.rotation * Vec3::Y);
    let got = tilted.camera.rotation * Vec3::Y;
    assert!((got - want).length() < 1e-5, "{got} {want}");
    assert!((tilted.camera.rotation * Vec3::X).y.abs() > 0.05);
    // The azimuth from the bow is the same in both: the eye seen from above stands where it
    // did when the hull is upright.
    let upright = boat(0.3);
    let a = v.frame(&[upright], Some(UnitId(0)));
    v.toggle_ship_tight();
    let c = v.frame(&[upright], Some(UnitId(0)));
    assert!((a.camera.position - c.camera.position).length() < 1e-4);
    // Turning the ship swings the camera with her in both modes.
    for loose in [false, true] {
        v.ship_loose = loose;
        let f0 = v.frame(&[boat(0.0)], Some(UnitId(0)));
        let f1 = v.frame(&[boat(1.0)], Some(UnitId(0)));
        let turn = (f1.bearing - f0.bearing).rem_euclid(TAU);
        assert!((turn - 1.0).abs() < 1e-4, "{loose}: {turn}");
    }
}

#[test]
fn a_targetable_ship_camera_locks_onto_its_target() {
    let own = boat(0.0);
    // A target due east of the boat.
    let target = UnitPose {
        id: UnitId(3),
        position: own.position + DVec3::new(2_000.0, 0.0, 0.0),
        ..boat(0.0)
    };
    let mut v = View::default();
    v.enter_ship();
    v.look_target = Some(UnitId(3));
    // Every set's ship camera is not `Targetable`: the target changes nothing.
    let free = v.frame(&[own, target], Some(UnitId(0)));
    v.look_target = None;
    assert_eq!(free, v.frame(&[own, target], Some(UnitId(0))));
    let mut cams = station_eye::STOCK_CAMERAS;
    cams.ship.turn.targetable = true;
    v.cameras = Arc::new(cams);
    v.look_target = Some(UnitId(3));
    let f = v.frame(&[own, target], Some(UnitId(0)));
    assert!(
        (f.bearing - std::f64::consts::FRAC_PI_2).abs() < 1e-4,
        "{}",
        f.bearing
    );
}

#[test]
fn keyed_ship_turning_follows_the_keys_over_a_tenth_of_a_second() {
    // One step: the rate moves min(1, 10 dt) of the way.
    assert!((approach_rate(0.0, 1.0, 0.05) - 0.5).abs() < 1e-12);
    assert_eq!(approach_rate(0.2, 1.0, 0.5), 1.0);
    assert_eq!(approach_rate(0.2, 1.0, 0.0), 0.2);
    let right = FreeMove {
        turn: 1.0,
        ..FreeMove::default()
    };
    let full = 120f64.to_radians();
    // The same turn at 30 and at 120 frames a second.
    let mut turned = Vec::new();
    for fps in [30.0, 120.0] {
        let mut v = View::default();
        v.enter_ship();
        let y0 = v.ship_yaw;
        for _ in 0..(2.0 * fps) as usize {
            v.ship_keys(right, 1.0 / fps);
        }
        assert!((v.ship_rate.0 - full).abs() < 1e-6);
        turned.push(f64::from(y0 - v.ship_yaw).rem_euclid(TAU));
    }
    // Two seconds at full input less about a tenth of a second's start.
    assert!((turned[0] - turned[1]).abs() < 0.1, "{turned:?}");
    assert!(
        (turned[1] - (2.0 * full - 0.1 * full)).abs() < 0.05,
        "{turned:?}"
    );
    // Released, it stops over the same time; outside the ship camera nothing moves.
    let mut v = View::default();
    v.enter_ship();
    v.ship_rate = (full, 0.0);
    v.ship_keys(FreeMove::default(), 0.5);
    assert_eq!(v.ship_rate.0, 0.0);
    let mut other = View::default();
    other.ship_keys(right, 1.0);
    assert_eq!(other.ship_rate, (0.0, 0.0));
    // Tilting up lowers the eye, within the orbit's limit.
    let mut v = View::default();
    v.enter_ship();
    let up = FreeMove {
        tilt: 1.0,
        ..FreeMove::default()
    };
    for _ in 0..600 {
        v.ship_keys(up, 0.01);
    }
    // The eye's lowest is the camera's highest elevation turned over.
    let lowest = -v.cameras.ship.clamp_pitch(10.0) as f32;
    assert!((v.ship_pitch - lowest).abs() < 1e-6 && lowest < 0.0);
    // A camera with narrower limits: looking up at most 30°, down 10°, 40° either side of
    // the bow; the keys stop there.
    let mut cams = station_eye::STOCK_CAMERAS;
    cams.ship.pitch_deg = (-10.0, 30.0);
    cams.ship.turn.azimuth_deg = (-40.0, 40.0);
    let mut v = View {
        cameras: Arc::new(cams),
        ..View::default()
    };
    v.enter_ship();
    v.ship_yaw = 0.0;
    let up_right = FreeMove {
        turn: 1.0,
        tilt: 1.0,
        ..FreeMove::default()
    };
    for _ in 0..600 {
        v.ship_keys(up_right, 0.01);
    }
    assert!((f64::from(v.ship_pitch) + 30f64.to_radians()).abs() < 1e-6);
    let look = -f64::from(v.ship_yaw);
    assert!((opensh_core::angle::wrap_pi(look) - 40f64.to_radians()).abs() < 1e-6);
    let down = FreeMove {
        tilt: -1.0,
        ..FreeMove::default()
    };
    for _ in 0..600 {
        v.ship_keys(down, 0.01);
    }
    assert!((f64::from(v.ship_pitch) - 10f64.to_radians()).abs() < 1e-6);
}

#[test]
fn the_lens_effects_follow_the_active_camera() {
    let mut v = View::default();
    // Stock: the periscopes carry them, the bridge, guns, ship and free cameras do not.
    for (mode, some) in [
        (ViewMode::Periscope, true),
        (ViewMode::ObsPeriscope, true),
        (ViewMode::Uzo, false),
        (ViewMode::Bridge, false),
        (ViewMode::DeckGun, false),
        (ViewMode::Ship, false),
        (ViewMode::Free, false),
        (ViewMode::External, false),
    ] {
        v.mode = mode;
        assert_eq!(v.lens_effects().is_some(), some, "{mode:?}");
    }
    let fx = station_eye::CameraEffects {
        drops_s: 15.0,
        blur_s: 15.0,
        radius_m: 1.0,
    };
    let mut cams = station_eye::STOCK_CAMERAS;
    cams.optic_effects.binocular = Some(fx);
    v.cameras = Arc::new(cams);
    v.mode = ViewMode::Bridge;
    assert_eq!(v.lens_effects(), None);
    v.zoomed = true;
    assert_eq!(v.lens_effects(), Some(fx));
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

/// Units for the camera filter: the boat (0), a ship held (1), an undetected ship (2), a
/// ship known only by radio (3, never in the contact list), a held torpedo (4) and a held
/// sinking ship (5).
fn camera_units() -> Vec<opensh_sim::snapshot::UnitView> {
    use opensh_sim::UnitKind;
    use opensh_sim::snapshot::UnitView;
    let unit = |id: u32, kind: UnitKind, alive: bool| UnitView {
        id: UnitId(id),
        kind,
        alive,
        ..UnitView::default()
    };
    vec![
        unit(0, UnitKind::Submarine, true),
        unit(1, UnitKind::Ship, true),
        unit(2, UnitKind::Ship, true),
        unit(3, UnitKind::Ship, true),
        unit(4, UnitKind::Torpedo, true),
        unit(5, UnitKind::Ship, false),
    ]
}

fn held(ids: &[u32]) -> Vec<UnitId> {
    ids.iter().map(|&i| UnitId(i)).collect()
}

#[test]
fn the_external_camera_steps_through_the_boat_and_held_contacts_only() {
    let units = camera_units();
    let not_torpedo = |u: &opensh_sim::snapshot::UnitView| u.kind != opensh_sim::UnitKind::Torpedo;
    let ids = held_units(&units, Some(UnitId(0)), &held(&[1, 4, 5]), not_torpedo);
    // The undetected ship (2) and the radio-only one (3) are skipped, the torpedo is not
    // picked, the held sinking ship stays.
    assert_eq!(ids, [UnitId(0), UnitId(1), UnitId(5)]);
    // From the boat the next key reaches the held ship, then the sinking one, then back.
    assert_eq!(cycle(&ids, Some(UnitId(0)), true), Some(UnitId(1)));
    assert_eq!(cycle(&ids, Some(UnitId(1)), true), Some(UnitId(5)));
    assert_eq!(cycle(&ids, Some(UnitId(5)), true), Some(UnitId(0)));
}

#[test]
fn the_own_boat_is_always_in_the_camera_list() {
    let units = camera_units();
    // Even where the pick would refuse its kind, and whether or not it is a contact.
    let ships_only = |u: &opensh_sim::snapshot::UnitView| u.kind == opensh_sim::UnitKind::Ship;
    let ids = held_units(&units, Some(UnitId(0)), &held(&[0, 2]), ships_only);
    assert_eq!(ids, [UnitId(0), UnitId(2)]);
}

#[test]
fn with_no_contacts_the_camera_stays_on_the_boat() {
    let units = camera_units();
    let ids = held_units(&units, Some(UnitId(0)), &[], |_| true);
    assert_eq!(ids, [UnitId(0)]);
    assert_eq!(cycle(&ids, Some(UnitId(0)), true), Some(UnitId(0)));
    assert_eq!(cycle(&ids, Some(UnitId(0)), false), Some(UnitId(0)));
    // A focus left on a unit no longer held comes back to the boat.
    assert_eq!(cycle(&ids, Some(UnitId(2)), true), Some(UnitId(0)));
}

#[test]
fn every_own_sensor_holds_units_for_the_camera() {
    use opensh_sim::sensors::acoustic::{
        Aspect, ContactClass, RangeClass, SoundContactView, SpeedClass,
    };
    use opensh_sim::sensors::radar::{RadarContactView, RadarView};
    use opensh_sim::snapshot::PlayerView;
    let sound = |id: u32| SoundContactView {
        target: UnitId(id),
        bearing: 0.0,
        class: ContactClass::Merchant,
        speed: SpeedClass::Slow,
        closing: false,
        aspect: Aspect::default(),
        range: RangeClass::Long,
    };
    let echo = |id: u32| RadarContactView {
        target: UnitId(id),
        bearing: 0.0,
        range: 5000.0,
        kind: opensh_sim::UnitKind::Ship,
        age: 0.0,
    };
    let radar = RadarView {
        name: String::new(),
        on: true,
        working: true,
        beam: 0.0,
        previous_beam: 0.0,
        beam_width: 0.1,
        mode: Default::default(),
        max_range: 10_000.0,
        windows: Vec::new(),
        revolving: true,
        contacts: vec![echo(6), echo(1)],
        clutter: Default::default(),
        clutter_range: 0.0,
    };
    let snap = opensh_sim::Snapshot {
        contacts: vec![opensh_sim::sensors::ContactView {
            target: UnitId(1),
            bearing: 0.0,
            range: 1000.0,
        }],
        player: Some(PlayerView {
            sound_contacts: vec![sound(7), sound(1)],
            radar: Some(radar),
            ..PlayerView::default()
        }),
        ..opensh_sim::Snapshot::default()
    };
    // The watch's (1), the hydrophone's (7) and the radar's (6) contacts, once each and in
    // id order; a unit known only by radio is in none of the lists.
    assert_eq!(own_sensor_contacts(&snap), held(&[1, 6, 7]));
    assert!(own_sensor_contacts(&opensh_sim::Snapshot::default()).is_empty());
}

#[test]
fn without_a_player_boat_the_camera_steps_through_every_picked_unit() {
    let units = camera_units();
    let not_torpedo = |u: &opensh_sim::snapshot::UnitView| u.kind != opensh_sim::UnitKind::Torpedo;
    let ids = held_units(&units, None, &[], not_torpedo);
    assert_eq!(ids, held(&[0, 1, 2, 3, 5]));
}
