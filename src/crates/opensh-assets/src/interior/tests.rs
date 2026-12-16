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
        hidden: Vec::new(),
        free_camera: None,
        clickables: Vec::new(),
        fittings: Vec::new(),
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
    // Upright, then heeled: the item swings over and settles.
    pose.record_hull(0.0, HullAttitude::default());
    pose.update(&i, &InteriorState::default(), 0.0);
    for k in 1..600 {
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
