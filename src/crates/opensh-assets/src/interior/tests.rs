use super::*;

#[test]
fn the_air_dial_shows_full_air_at_its_own_real_end() {
    // A set whose air dial reads 0..205 (GWX) shows full air at 205, stock's at 200.
    let dial = |hi: f32| Dial {
        node: 0,
        name: "air".into(),
        kind: 35,
        role: DialRole::CompressedAir,
        motion: DialMotion::Rotate,
        display: Vec2::new(0.0, 270.0),
        real: Vec2::new(0.0, hi),
        log_factor: 0.0,
        command: String::new(),
        bounds: None,
    };
    let state = InteriorState {
        compressed_air: 0.5,
        ..InteriorState::default()
    };
    assert_eq!(state.value(&dial(200.0)), Some(100.0));
    assert_eq!(state.value(&dial(205.0)), Some(102.5));
}

#[test]
fn eye_angle_is_the_vertical_field() {
    let eye = Eye {
        camera: 3,
        name: "InteriorFore".into(),
        node: 0,
        transform: Mat4::IDENTITY,
        mount: Mat4::IDENTITY,
        fov_deg: 75.0,
        clip: Vec2::new(0.1, 20.0),
        free: false,
        yaw_limits: None,
        pitch_limits: None,
        links: Vec::new(),
    };
    assert!((eye.fov_y().to_degrees() - 75.0).abs() < 1e-4);
    // About 90° across at 4:3 (Hor+: more at wider screens).
    let across = 2.0 * ((eye.fov_y() * 0.5).tan() * 4.0 / 3.0).atan();
    assert!((across.to_degrees() - 91.0).abs() < 1.0);
}

fn dial(motion: DialMotion, display: [f32; 2], real: [f32; 2]) -> Dial {
    Dial {
        node: 0,
        name: "ac_test".into(),
        kind: 0,
        role: DialRole::Depth,
        motion,
        display: Vec2::from(display),
        real: Vec2::from(real),
        log_factor: 0.0,
        command: String::new(),
        bounds: None,
    }
}

#[test]
fn dial_maps_and_clamps() {
    let d = dial(DialMotion::Rotate, [-130.0, 130.0], [0.0, 25.0]);
    assert_eq!(d.display_for(0.0), -130.0);
    assert_eq!(d.display_for(25.0), 130.0);
    assert!((d.display_for(12.5)).abs() < 1e-4);
    assert_eq!(d.display_for(100.0), 130.0, "clamped");
    // A backwards real range (rudder 35..-35).
    let r = dial(DialMotion::Rotate, [-95.0, 95.0], [35.0, -35.0]);
    assert_eq!(r.display_for(35.0), -95.0);
    assert_eq!(r.display_for(-35.0), 95.0);
}

#[test]
fn full_turn_dials_wrap() {
    let minutes = dial(DialMotion::Rotate, [0.0, 360.0], [0.0, 60.0]);
    assert!((minutes.display_for(75.0) - 90.0).abs() < 1e-3);
    let hours = dial(DialMotion::Rotate, [0.0, 720.0], [0.0, 24.0]);
    assert!((hours.display_for(18.0) - 540.0).abs() < 1e-3);
}

#[test]
fn rotate_is_clockwise_from_the_face_and_slide_moves_along_z() {
    let d = dial(DialMotion::Rotate, [0.0, 90.0], [0.0, 1.0]);
    // Seen from +X with +Y up, engine −Z (the needle at rest, original +Z) is to the
    // right; a clockwise quarter turn takes it down to −Y.
    let tip = d
        .local_for(Mat4::IDENTITY, 1.0)
        .transform_vector3(Vec3::NEG_Z);
    assert!((tip - Vec3::NEG_Y).length() < 1e-5, "{tip}");
    let s = dial(DialMotion::Slide, [0.0, -0.78], [-30.0, 30.0]);
    let p = s
        .local_for(Mat4::IDENTITY, 30.0)
        .transform_point3(Vec3::ZERO);
    assert!((p - Vec3::new(0.0, 0.0, 0.78)).length() < 1e-5);
}

#[test]
fn state_values_by_role_type_and_name() {
    let mut s = InteriorState {
        depth_m: 4.0,
        clock_hours: 10.25,
        ..Default::default()
    };
    let mut d = dial(DialMotion::Rotate, [0.0, 360.0], [0.0, 60.0]);
    assert_eq!(s.value(&d), Some(4.0));
    d.role = DialRole::ClockMinutes;
    assert_eq!(s.value(&d), Some(15.0));
    d.role = DialRole::Other(26);
    d.kind = 26;
    assert_eq!(s.value(&d), None);
    s.by_type.insert(26, 3000.0);
    assert_eq!(s.value(&d), Some(3000.0));
    s.by_name.insert("ac_test".into(), 1.0);
    assert_eq!(s.value(&d), Some(1.0));
}

#[test]
fn roles_and_rooms() {
    assert_eq!(DialRole::from_type(0), DialRole::Depth);
    assert_eq!(DialRole::from_type(44), DialRole::Telegraph(1));
    assert_eq!(DialRole::from_type(50), DialRole::TubeSwitch(3));
    assert_eq!(DialRole::from_type(26), DialRole::Other(26));
    assert_eq!(Room::parse("RR"), Some(Room::Radio));
    assert_eq!(
        room_path("7", Room::Command, "dat"),
        format!("data/Interior/{FOLDER_PREFIX}7/{FOLDER_PREFIX}7_CR.dat")
    );
}

#[test]
fn hull_attitude_signs() {
    let starboard_down = HullAttitude {
        roll: 0.2,
        pitch: 0.0,
    }
    .rotation()
        * Vec3::X;
    assert!(starboard_down.y < 0.0);
    let bow_up = HullAttitude {
        roll: 0.0,
        pitch: 0.2,
    }
    .rotation()
        * Vec3::NEG_Z;
    assert!(bow_up.y > 0.0);
}

fn empty() -> Interior {
    Interior {
        boat: "7".into(),
        room: Room::Command,
        model: Model::default(),
        origin: Vec3::ZERO,
        eyes: Vec::new(),
        dials: Vec::new(),
        pendulums: Vec::new(),
        lamps: Vec::new(),
        billboards: Vec::new(),
        light: RoomLight::default(),
        fog: None,
        flicker: Vec::new(),
        reactions: Default::default(),
        hidden: Vec::new(),
        free_camera: None,
        clickables: Vec::new(),
        fittings: Vec::new(),
        props: Vec::new(),
        switches: Vec::new(),
    }
}

/// A bulb part and a glass part sharing the wall's material: each gets variants per
/// state (shared between parts of the same look), the wall's material stays as it is,
/// and the state picks them.
#[test]
fn switched_parts_get_a_variant_per_state() {
    use crate::model::{MaterialAsset, MeshAsset, Part, Submesh};
    let mesh = std::sync::Arc::new(MeshAsset {
        submeshes: vec![Submesh {
            material: 0,
            first_index: 0,
            index_count: 3,
        }],
        ..MeshAsset::default()
    });
    let part = |node| Part {
        name: String::new(),
        node,
        transform: Mat4::IDENTITY,
        mesh: mesh.clone(),
    };
    let mut model = Model {
        materials: vec![MaterialAsset::fallback()],
        parts: vec![part(0), part(1), part(2), part(3)],
        ..Model::default()
    };
    let bulb = |n| {
        crate::statetex::SelfColor::from_controller(&crate::statetex::tests::bulb(1, n)).unwrap()
    };
    let change =
        crate::statetex::TextureChange::from_controller(&crate::statetex::tests::glass(1)).unwrap();
    let switches = material_switches(&mut model, &[(1, bulb(0)), (2, bulb(4))], &[(3, change)]);
    assert_eq!(switches.len(), 3);
    // Three colours, shared by both bulbs; one cracked glass.
    assert_eq!(model.materials.len(), 1 + 3 + 1);
    assert_eq!(model.materials[0], MaterialAsset::fallback());
    let (b0, b1, g) = (&switches[0], &switches[1], &switches[2]);
    assert_eq!((b0.part, b0.drive), (1, SwitchDrive::Lamp(0)));
    assert_eq!(b1.drive, SwitchDrive::Lamp(4));
    assert_eq!(b0.states, b1.states);
    let red = &model.materials[b0.states[1][0].1];
    assert_eq!(red.emissive, Vec3::X * BULB_GLOW);
    assert!(red.emissive_untinted);
    assert_eq!(g.states[0], vec![(0, 0)]);
    assert_eq!(
        model.materials[g.states[1][0].1].uv_offset,
        Vec2::splat(0.5)
    );

    let mut state = InteriorState::default();
    assert_eq!(
        (b0.state(&state), b1.state(&state), g.state(&state)),
        (0, 0, 0)
    );
    state.lamps.insert(0, 2);
    state.lamps.insert(4, 7);
    state.glass_cracked = true;
    assert_eq!(
        (b0.state(&state), b1.state(&state), g.state(&state)),
        (2, 2, 1)
    );
}

#[test]
fn flicker_steps() {
    let i = Interior {
        flicker: vec![vec![(0.1, 0.5), (2.0, 0.5)]],
        ..empty()
    };
    assert_eq!(i.flicker_level(0, 0.2), 0.1);
    assert_eq!(i.flicker_level(0, 0.7), 2.0);
    assert_eq!(i.flicker_level(0, 5.0), 1.0);
    assert_eq!(i.flicker_level(3, 0.0), 1.0);
}

#[test]
fn pendulum_settles_along_gravity() {
    let model = Model {
        nodes: vec![crate::model::ModelNode {
            name: "salam".into(),
            parent: None,
            local: Mat4::from_translation(Vec3::new(0.0, 2.0, 0.0)),
        }],
        ..Model::default()
    };
    let i = Interior {
        pendulums: vec![Pendulum {
            node: 0,
            length_m: 0.3,
        }],
        model,
        ..empty()
    };
    let mut pose = InteriorPose::new(&i);
    let hull = HullAttitude {
        roll: 0.3,
        pitch: 0.0,
    };
    // Upright, then heeled: the item swings over and settles (lightly damped: a couple
    // of minutes).
    pose.record_hull(0.0, HullAttitude::default());
    pose.update(&i, &InteriorState::default(), 0.0);
    for k in 1..(120 * 60) {
        let t = f64::from(k) / 60.0;
        pose.record_hull(t, hull);
        pose.update(&i, &InteriorState::default(), t);
    }
    // In the world (room tilted by the hull) the item hangs straight down.
    let hang = pose.world()[0].transform_vector3(Vec3::NEG_Y);
    let world_hang = hull.rotation() * hang;
    assert!((world_hang - Vec3::NEG_Y).length() < 0.02, "{world_hang}");
    // The pivot stays put.
    let pivot = pose.world()[0].w_axis.truncate();
    assert!((pivot - Vec3::new(0.0, 2.0, 0.0)).length() < 1e-4);
}

/// A room with one hanging item of `length_m` on node 0, hung 2 m up.
fn hanging(length_m: f32) -> Interior {
    let model = Model {
        nodes: vec![crate::model::ModelNode {
            name: "lamp".into(),
            parent: None,
            local: Mat4::from_translation(Vec3::new(0.0, 2.0, 0.0)),
        }],
        ..Model::default()
    };
    Interior {
        pendulums: vec![Pendulum { node: 0, length_m }],
        model,
        ..empty()
    }
}

/// The item's swing from hanging straight down the room (radians).
fn swing_angle(pose: &InteriorPose) -> f32 {
    let hang = pose.world()[0].transform_vector3(Vec3::NEG_Y).normalize();
    hang.dot(Vec3::NEG_Y).clamp(-1.0, 1.0).acos()
}

#[test]
fn stiffness_factors_are_seeded_by_node() {
    let k: Vec<f32> = (0..64).map(stiffness_factor).collect();
    assert!(k.iter().all(|k| (1.0..2.0).contains(k)));
    assert_eq!(stiffness_factor(5), stiffness_factor(5));
    // Items do not swing in step: the factors spread over the range.
    let (lo, hi) = k
        .iter()
        .fold((2.0f32, 1.0f32), |(l, h), &v| (l.min(v), h.max(v)));
    assert!(lo < 1.2 && hi > 1.8, "{lo} {hi}");
}

/// A 1 m lamp tipped 10° swings down to 1° after ln 10 / (ζ ω) seconds, ω = √(9.81 k):
/// with ζ = 0.016 between 33 s (k = 2) and 46 s (k = 1).
#[test]
fn a_tipped_lamp_decays_slowly() {
    let i = hanging(1.0);
    let mut pose = InteriorPose::new(&i);
    let state = InteriorState::default();
    // Hanging at rest with the hull heeled 10°, then the hull comes upright: the lamp is
    // 10° off and let go.
    let heeled = HullAttitude {
        roll: 10f32.to_radians(),
        pitch: 0.0,
    };
    pose.record_hull(0.0, heeled);
    pose.update(&i, &state, 0.0);
    assert!((swing_angle(&pose) - 10f32.to_radians()).abs() < 1e-3);
    let mut last_over = 0.0;
    let mut peak: f32 = 0.0;
    for k in 1..(90 * 60) {
        let t = f64::from(k) / 60.0;
        pose.record_hull(t, HullAttitude::default());
        pose.update(&i, &state, t);
        let a = swing_angle(&pose);
        peak = peak.max(a);
        if a > 1f32.to_radians() {
            last_over = t;
        }
    }
    let omega = (9.81 * stiffness_factor(0)).sqrt();
    let expected = f64::from(10f32.ln() / (PENDULUM_DAMPING * omega));
    assert!(
        peak < 10.05f32.to_radians(),
        "never swings wider: {}",
        peak.to_degrees()
    );
    assert!(
        (expected - 2.0..=expected + 0.5).contains(&last_over),
        "below 1° after {last_over:.1} s, expected about {expected:.1} s"
    );
    assert!((32.0..47.0).contains(&last_over), "{last_over}");
    // Lengthened memory: the leftover swing of a room shown again is below what shows.
    assert!(pose.memory() > expected * 2.0, "{}", pose.memory());
}

/// Records a hull steaming north whose speed grows at `accel` m/s² from `t0`, at the
/// simulation's 20 Hz, up to `until` s.
fn record_surge(pose: &mut InteriorPose, accel: f64, until: f64) {
    let mut k = 0;
    loop {
        let t = f64::from(k) * 0.05;
        if t > until {
            break;
        }
        // Heading 0 = north = −Z in the world.
        let z = -(5.0 * t + 0.5 * accel * t * t);
        pose.record_motion(t, glam::DVec3::new(100.0, 0.0, z), 0.0);
        k += 1;
    }
}

#[test]
fn the_hull_accelerating_swings_the_items_aft() {
    let i = hanging(0.3);
    let state = InteriorState::default();
    let mut pose = InteriorPose::new(&i);
    // Gaining speed at a third of a g for a minute: the item leans aft by atan(1/3).
    record_surge(&mut pose, 9.81 / 3.0, 60.0);
    for k in 0..=3600 {
        let t = f64::from(k) / 60.0;
        pose.record_hull(t, HullAttitude::default());
        pose.update(&i, &state, t);
    }
    let hang = pose.world()[0].transform_vector3(Vec3::NEG_Y).normalize();
    let lean = (hang.z / -hang.y).atan();
    assert!(hang.z > 0.0, "aft (+Z): {hang}");
    assert!(
        (lean - (1.0f32 / 3.0).atan()).abs() < 0.03,
        "{}",
        lean.to_degrees()
    );
}

#[test]
fn blasts_push_at_most_one_g() {
    let i = hanging(0.3);
    let state = InteriorState::default();
    let swing_after = |push: f32| {
        let mut pose = InteriorPose::new(&i);
        pose.record_blast(1.0, Vec3::X * push);
        let mut widest: f32 = 0.0;
        for k in 0..=240 {
            let t = f64::from(k) / 60.0;
            pose.record_hull(t, HullAttitude::default());
            pose.update(&i, &state, t);
            widest = widest.max(swing_angle(&pose));
        }
        widest
    };
    let one_g = swing_after(9.81);
    assert!(one_g > 2f32.to_radians(), "a blast swings the item");
    assert_eq!(swing_after(5.0 * 9.81), one_g, "capped at 1 g");
    assert!(swing_after(0.3 * 9.81) < one_g);
}

/// The swing at a time is the same whether the room was shown all along or only at the
/// end, with the hull's acceleration and a blast recorded in between.
#[test]
fn the_forced_swing_does_not_depend_on_being_shown() {
    let i = hanging(0.4);
    let state = InteriorState::default();
    let run = |shown: &dyn Fn(usize) -> bool| {
        let mut pose = InteriorPose::new(&i);
        for k in 0..=1200usize {
            let t = k as f64 / 60.0;
            if k % 3 == 0 {
                let s = t;
                let p = glam::DVec3::new(3.0 * s.sin(), 0.5 * (2.0 * s).sin(), -4.0 * s);
                pose.record_motion(t, p, 0.2 * s);
            }
            if k == 300 {
                pose.record_blast(t, Vec3::new(4.0, 2.0, -1.0));
            }
            pose.record_hull(
                t,
                HullAttitude {
                    roll: 0.1 * (t as f32).sin(),
                    pitch: 0.02,
                },
            );
            if shown(k) {
                pose.update(&i, &state, t);
            }
        }
        (pose.world()[0], pose.pendulum_steps())
    };
    let (always, _) = run(&|_| true);
    let (once, steps) = run(&|k| k == 1200);
    let (twice, _) = run(&|k| k == 200 || k == 1200);
    assert!(always.abs_diff_eq(once, 1e-6), "{always} vs {once}");
    assert!(always.abs_diff_eq(twice, 1e-6));
    assert!(steps > 0);
}
