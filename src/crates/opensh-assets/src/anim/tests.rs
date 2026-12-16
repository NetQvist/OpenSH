use super::*;
use crate::model::{ModelNode, Part};
use std::f32::consts::{FRAC_PI_2, PI};

fn key<T>(time: f32, value: T) -> Key<T> {
    Key { time, value }
}

fn close(a: Mat4, b: Mat4) -> bool {
    a.abs_diff_eq(b, 1e-5)
}

#[test]
fn linear_positions_and_holds() {
    let mut t = NodeTrack::new("n");
    t.rest_translation = Vec3::splat(9.0);
    assert_eq!(t.translation_at(0.3), Vec3::splat(9.0), "no keys: rest");
    t.positions = vec![key(1.0, Vec3::ZERO), key(3.0, Vec3::new(4.0, 0.0, -2.0))];
    assert_eq!(t.translation_at(0.0), Vec3::ZERO, "before the first key");
    assert_eq!(t.translation_at(2.0), Vec3::new(2.0, 0.0, -1.0));
    assert_eq!(
        t.translation_at(3.5),
        Vec3::new(4.0, 0.0, -2.0),
        "after the last"
    );
    assert_eq!(t.translation_at(f64::NAN), Vec3::ZERO);
    // Equal times: the later key wins from that time on.
    t.positions.insert(1, key(1.0, Vec3::X));
    assert_eq!(t.translation_at(1.0), Vec3::X);
}

#[test]
fn slerp_rotations_take_the_short_arc() {
    let mut t = NodeTrack::new("n");
    t.rotations = vec![
        key(0.0, Quat::IDENTITY),
        key(1.0, Quat::from_rotation_y(FRAC_PI_2)),
        // 180° stored with the opposite sign: still the 90° arc onwards, no spin back.
        key(2.0, -Quat::from_rotation_y(PI)),
    ];
    let half = t.rotation_at(0.5);
    // Compare by |dot| (glam's angle_between uses an approximate acos).
    let near = |a: Quat, b: Quat| a.dot(b).abs() > 1.0 - 1e-6;
    assert!(near(half, Quat::from_rotation_y(FRAC_PI_2 / 2.0)), "{half}");
    let later = t.rotation_at(1.5);
    assert!(near(later, Quat::from_rotation_y(0.75 * PI)), "{later}");
}

#[test]
fn pivots_wrap_the_animated_transform() {
    let mut t = NodeTrack::new("n");
    t.pre = Mat4::from_translation(Vec3::new(0.0, -1.0, 0.0));
    t.post = Mat4::from_translation(Vec3::new(2.0, 0.0, 0.0));
    t.rotations = vec![
        key(0.0, Quat::IDENTITY),
        key(1.0, Quat::from_rotation_y(PI)),
    ];
    // The pivot point (post origin) rotates about the animated frame's origin.
    let p = t.local_at(1.0).transform_point3(Vec3::ZERO);
    assert!(p.abs_diff_eq(Vec3::new(-2.0, -1.0, 0.0), 1e-5), "{p}");
    assert!(close(t.rest_local(), t.pre * t.post));
}

fn clip(tracks: Vec<NodeTrack>) -> Arc<Clip> {
    Arc::new(Clip {
        name: "c".into(),
        source: "test".into(),
        tracks,
        morphs: vec![],
        unresolved: vec![],
    })
}

#[test]
fn duration_and_wrap() {
    let mut t = NodeTrack::new("n");
    t.positions = vec![key(0.0, Vec3::ZERO), key(2.0, Vec3::X)];
    let c = clip(vec![t]);
    assert_eq!(c.duration(), 2.0);
    assert_eq!(c.time(5.0, Wrap::Loop), 1.0);
    assert_eq!(c.time(-0.5, Wrap::Loop), 1.5);
    assert_eq!(c.time(5.0, Wrap::Clamp), 2.0);
    let d = Driver {
        min: -10.0,
        max: 60.0,
    };
    assert_eq!(d.time_for(-10.0, &c), 0.0);
    assert_eq!(d.time_for(25.0, &c), 1.0);
    assert_eq!(d.time_for(90.0, &c), 2.0);
    assert_eq!(c.sample(1.0)[0].w_axis.x, 0.5);
}

#[test]
fn binding_keys() {
    assert_eq!(binding_key("<Body> "), "Body");
    assert_eq!(binding_key("<Body>105_DM"), "Body");
    assert_eq!(binding_key(" plain "), "plain");
    assert_eq!(binding_key("a>b<"), "a>b<");
}

/// root → arm (bracketed name, animated) → hand (part); plus an unrelated root.
fn model() -> Model {
    let node = |name: &str, parent, local| ModelNode {
        name: name.into(),
        parent,
        local,
    };
    let arm_local = Mat4::from_translation(Vec3::new(0.0, 1.0, 0.0));
    let hand_local = Mat4::from_translation(Vec3::new(1.0, 0.0, 0.0));
    let mut m = Model {
        nodes: vec![
            node("root", None, Mat4::IDENTITY),
            node("<Arm> ", Some(0), arm_local),
            node("hand", Some(1), hand_local),
            node("<Arm>", None, Mat4::IDENTITY),
        ],
        ..Model::default()
    };
    m.parts.push(Part {
        name: "hand".into(),
        node: 2,
        transform: arm_local * hand_local,
        mesh: Arc::default(),
    });
    m
}

#[test]
fn hierarchy_follows_the_animated_parent() {
    let m = model();
    let mut arm = NodeTrack::new("arm");
    arm.rest_translation = Vec3::new(0.0, 1.0, 0.0);
    arm.rotations = vec![
        key(0.0, Quat::IDENTITY),
        key(1.0, Quat::from_rotation_y(FRAC_PI_2)),
    ];
    let mut missing = NodeTrack::new("nothing");
    missing.rest_translation = Vec3::ONE;
    let b = ClipBinding::new(&m, clip(vec![arm, missing]), 0, None).unwrap();
    assert_eq!(
        b.targets,
        [Some(1), None],
        "first match below the root only"
    );
    assert_eq!(b.bound_count(), 1);
    assert!(b.adjust.iter().all(|a| *a == Mat4::IDENTITY));

    let mut pose = Pose::new(&m);
    let rest: Vec<Mat4> = pose.part_transforms(&m).collect();
    assert!(close(rest[0], m.parts[0].transform));
    pose.apply(&b, 1.0);
    pose.compose(&m);
    let hand = pose.part_transforms(&m).next().unwrap();
    // The hand (1 m along the arm's +X) swings to −Z when the arm turns +90° about Y.
    let p = hand.transform_point3(Vec3::ZERO);
    assert!(p.abs_diff_eq(Vec3::new(0.0, 1.0, -1.0), 1e-5), "{p}");
    pose.reset(&m);
    assert!(close(pose.world()[2], m.parts[0].transform));
    // A root elsewhere binds the other `<Arm>`.
    let other = ClipBinding::new(&m, clip(vec![NodeTrack::new("ARM")]), 3, None).unwrap();
    assert_eq!(other.targets, [Some(3)]);
    assert!(ClipBinding::new(&m, clip(vec![NodeTrack::new("x")]), 0, None).is_none());
}

#[test]
fn adjustment_keeps_the_stored_rest_pose() {
    let m = model();
    let mut arm = NodeTrack::new("Arm");
    arm.rest_translation = Vec3::new(0.0, 2.0, 0.0); // disagrees with the stored node
    let b = ClipBinding::new(&m, clip(vec![arm]), 0, None).unwrap();
    let mut pose = Pose::new(&m);
    pose.apply(&b, 0.0);
    pose.compose(&m);
    assert!(close(pose.world()[1], m.nodes[1].local));
}
