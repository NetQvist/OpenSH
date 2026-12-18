use std::sync::Arc;

use glam::Quat;
use opensh_core::bounds::Aabb;

use super::*;
use crate::anim::Key;
use crate::model::{MeshAsset, ModelNode, Part};

#[test]
fn door_names_pick_shutters_and_caps() {
    use DoorPart::*;
    for (name, part) in [
        ("NSS_Uboat7c_Door01_FRU_anim", Some(Shutter)),
        ("NSS_Uboat7c_Door02_FLD_anim", Some(Cap)),
        ("NSS_Uboat7c_Door02_B_anim", Some(Cap)),
        ("NSS_Uboat21_Door01_FLM_anim01", Some(Shutter)),
        ("NSS_Uboat2A_EDoor_anim 03", Some(Shutter)),
        ("NSS_Uboat2A_IDoor_anim02", Some(Cap)),
        ("NSS_Uboat2D_DoorD_anim01", Some(Shutter)),
        ("NSS_Uboat2D_DoorD_B_anim02", Some(Cap)),
        ("SHD_NSS_Uboat7c_Door01_FRU_anim", None),
        ("NSS_Uboat7c_hatch_door", None),
        ("GunDoor_L", None),
        ("NSS_Uboat7c_plane_F", None),
    ] {
        assert_eq!(door_part_of_name(name), part, "{name}");
    }
}

fn slab(lo: Vec3, hi: Vec3) -> Arc<MeshAsset> {
    Arc::new(MeshAsset {
        positions: vec![lo, hi],
        bounds: Aabb::new(lo, hi),
        ..MeshAsset::default()
    })
}

/// A 60 m hull (bow at −Z) with one bow tube (shutter and cap) and one stern cap.
fn boat() -> (Model, Vec<NodeTrack>) {
    let node = |name: &str, parent, at: Vec3| ModelNode {
        name: name.into(),
        parent,
        local: Mat4::from_translation(at),
    };
    let nodes = vec![
        node("hull", None, Vec3::new(0.0, 1.0, 0.0)),
        node("X_Door01_FRU_anim", Some(0), Vec3::new(0.0, -1.0, -28.0)),
        node("X_Door02_FRU_anim", Some(0), Vec3::new(0.3, -1.0, -27.0)),
        node("X_Door02_B_anim", Some(0), Vec3::new(0.0, -1.0, 29.0)),
    ];
    let part = |n: usize, mesh| Part {
        name: nodes[n].name.clone(),
        node: n,
        transform: Mat4::from_translation(Vec3::new(0.0, 1.0, 0.0)) * nodes[n].local,
        mesh,
    };
    let parts = vec![
        part(
            0,
            slab(Vec3::new(-3.0, -4.0, -30.0), Vec3::new(3.0, 4.0, 30.0)),
        ),
        part(1, slab(Vec3::new(0.5, -0.5, 0.0), Vec3::new(0.6, 0.5, 2.0))),
        part(
            2,
            slab(Vec3::new(0.0, -0.3, -0.3), Vec3::new(0.2, 0.3, 0.3)),
        ),
        part(
            3,
            slab(Vec3::new(-0.3, -0.3, 0.0), Vec3::new(0.3, 0.3, 0.2)),
        ),
    ];
    let track = |name: &str, at: Vec3, keys: &[(f32, Quat)]| {
        let mut t = NodeTrack::new(name);
        t.rest_translation = at;
        t.rotations = keys
            .iter()
            .map(|&(time, value)| Key { time, value })
            .collect();
        t
    };
    let tracks = vec![
        track(
            "X_Door01_FRU_anim",
            nodes[1].local.w_axis.truncate(),
            &[(0.0, Quat::IDENTITY), (3.0, Quat::from_rotation_y(-0.35))],
        ),
        track(
            "X_Door02_FRU_anim",
            nodes[2].local.w_axis.truncate(),
            &[
                (0.0, Quat::IDENTITY),
                (2.667, Quat::IDENTITY),
                (5.0, Quat::from_rotation_y(1.6)),
            ],
        ),
        track(
            "X_Door02_B_anim",
            nodes[3].local.w_axis.truncate(),
            &[(0.0, Quat::IDENTITY), (5.0, Quat::from_rotation_x(-1.5))],
        ),
    ];
    (
        Model {
            nodes,
            parts,
            ..Model::default()
        },
        tracks,
    )
}

#[test]
fn listed_tubes_get_their_leaves_and_mouths() {
    let (model, tracks) = boat();
    let names = vec![
        TubeDoorNames {
            shutter: "X_Door01_FRU_anim".into(),
            cap: "x_door02_fru_anim".into(),
        },
        // Another boat's prefix: matched from `door` on.
        TubeDoorNames {
            shutter: String::new(),
            cap: "Y_Door02_B_anim".into(),
        },
        // Not in the model: left out.
        TubeDoorNames {
            shutter: "X_Door01_FLU_anim".into(),
            cap: "X_Door02_FLU_anim".into(),
        },
    ];
    let doors = doors_from(&model, &names, &tracks);
    assert_eq!(doors.len(), 2);
    let bow = &doors[0];
    assert_eq!(bow.tube, 0);
    assert!(!bow.stern);
    assert_eq!(bow.axis, Vec3::NEG_Z);
    assert_eq!(bow.leaves.len(), 2);
    assert_eq!(bow.duration, 5.0);
    // The cap's middle, lifted with the hull.
    assert!(
        (bow.mouth - Vec3::new(0.4, 0.0, -27.0)).length() < 1e-5,
        "{}",
        bow.mouth
    );
    let stern = &doors[1];
    assert_eq!((stern.tube, stern.stern, stern.axis), (1, true, Vec3::Z));
    assert_eq!(bow.time_at(0.5), 2.5);
    assert_eq!(bow.time_at(2.0), 5.0);
}

#[test]
fn leaves_move_about_their_node_and_rest_when_closed() {
    let (model, tracks) = boat();
    let names = vec![TubeDoorNames {
        shutter: "X_Door01_FRU_anim".into(),
        cap: "X_Door02_FRU_anim".into(),
    }];
    let door = &doors_from(&model, &names, &tracks)[0];
    let (shutter, cap) = (&door.leaves[0], &door.leaves[1]);
    assert_eq!(shutter.part, DoorPart::Shutter);
    assert!(shutter.transform(0.0).abs_diff_eq(Mat4::IDENTITY, 1e-5));
    // The shutter turns about the node's vertical axis: its pivot (model space) stays,
    // its aft end swings.
    let pivot = Vec3::new(0.0, 0.0, -28.0);
    let m = shutter.transform(3.0);
    assert!((m.transform_point3(pivot) - pivot).length() < 1e-4);
    let aft = pivot + Vec3::new(0.5, 0.0, 2.0);
    assert!((m.transform_point3(aft) - aft).length() > 0.5);
    // The cap holds until 2.67 s, then opens.
    assert!(cap.transform(2.0).abs_diff_eq(Mat4::IDENTITY, 1e-5));
    assert!(!cap.transform(4.0).abs_diff_eq(Mat4::IDENTITY, 1e-3));
}

#[test]
fn without_a_list_the_names_pair_caps_with_shutters() {
    let (model, tracks) = boat();
    let names = tubes_by_name(&model);
    assert_eq!(
        names,
        vec![
            TubeDoorNames {
                shutter: "X_Door01_FRU_anim".into(),
                cap: "X_Door02_FRU_anim".into(),
            },
            TubeDoorNames {
                shutter: String::new(),
                cap: "X_Door02_B_anim".into(),
            },
        ]
    );
    assert_eq!(doors_from(&model, &names, &tracks).len(), 2);
}

#[test]
fn doors_are_numbered_by_side_not_list_order() {
    let (model, tracks) = boat();
    // The stern door listed first: the bow tube is still tube 0.
    let names = vec![
        TubeDoorNames {
            shutter: String::new(),
            cap: "X_Door02_B_anim".into(),
        },
        TubeDoorNames {
            shutter: "X_Door01_FRU_anim".into(),
            cap: "X_Door02_FRU_anim".into(),
        },
    ];
    let doors = doors_from(&model, &names, &tracks);
    let sides: Vec<(usize, bool)> = doors.iter().map(|d| (d.tube, d.stern)).collect();
    assert_eq!(sides, [(0, false), (1, true)]);
}
