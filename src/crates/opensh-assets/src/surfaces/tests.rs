use std::sync::Arc;

use super::*;
use crate::model::{MeshAsset, ModelNode, Part};
use opensh_core::bounds::Aabb;

/// A box mesh from `lo` to `hi` (local space).
fn slab(lo: Vec3, hi: Vec3) -> Arc<MeshAsset> {
    Arc::new(MeshAsset {
        positions: vec![
            lo,
            hi,
            Vec3::new(lo.x, hi.y, lo.z),
            Vec3::new(hi.x, lo.y, hi.z),
        ],
        bounds: Aabb::new(lo, hi),
        ..MeshAsset::default()
    })
}

/// A boat 60 m long (bow at −Z) with twin rudders pivoted 0.4 m aft of their leading
/// edge, a bow plane pivoted at its origin, a stern plane whose node origin lies off
/// the surface, their shadow volumes and a sound anchor.
fn boat() -> Model {
    let node = |name: &str, parent, at: Vec3| ModelNode {
        name: name.into(),
        parent,
        local: Mat4::from_translation(at),
    };
    let rudder = |x: f32| {
        (
            Vec3::new(x, -3.0, 29.8),
            Vec3::new(-0.1, 0.0, -0.4),
            Vec3::new(0.1, 2.2, 1.1),
        )
    };
    let nodes = vec![
        node("hull", None, Vec3::ZERO),
        node("B_rudder_L", Some(0), rudder(-0.5).0),
        node("B_rudder_R", Some(0), rudder(0.5).0),
        node("B_plane_F", Some(0), Vec3::new(0.0, -2.5, -24.5)),
        node("B_plane_B", Some(0), Vec3::new(0.0, 0.0, 0.0)),
        node("SHD_rudder_L_B", Some(0), Vec3::ZERO),
        node("aud_rudder", Some(0), Vec3::ZERO),
    ];
    let part = |n: usize, mesh| Part {
        name: nodes[n].name.clone(),
        node: n,
        transform: nodes[n].local,
        mesh,
    };
    let r = rudder(0.0);
    let parts = vec![
        part(
            0,
            slab(Vec3::new(-3.0, -4.0, -30.0), Vec3::new(3.0, 5.0, 31.0)),
        ),
        part(1, slab(r.1, r.2)),
        part(2, slab(r.1, r.2)),
        part(
            3,
            slab(Vec3::new(-2.7, -0.1, -0.7), Vec3::new(2.7, 0.1, 1.6)),
        ),
        part(
            4,
            slab(Vec3::new(-2.0, -2.4, 28.4), Vec3::new(2.0, -2.1, 29.7)),
        ),
        part(5, slab(r.1, r.2)),
    ];
    Model {
        nodes,
        parts,
        ..Model::default()
    }
}

#[test]
fn names_pick_their_surfaces() {
    use SurfaceKind::*;
    for (name, kind) in [
        ("NSS_Uboat7c_rudder_L", Some(Rudder)),
        ("NSS_Uboat21_RUDER", Some(Rudder)),
        ("DF_ruder", Some(Rudder)),
        ("NSS_Uboat7c_plane_F", Some(BowPlanes)),
        ("NSS_Uboat2A_PLANE F", Some(BowPlanes)),
        ("NSS_Uboat21_FW_L PLANE", Some(BowPlanes)),
        ("NSS_Gato_FPlane_axis", Some(BowPlanes)),
        ("600_bowplanes", Some(BowPlanes)),
        ("NSS_Uboat7c_plane_B", Some(SternPlanes)),
        ("NSS_Uboat21_BK PLANES", Some(SternPlanes)),
        ("SHD_rudder_L_NSS_Uboat7c", None),
        ("SHD_NSS_Uboat9b_plane_F", None),
        ("aud_rudder", None),
        ("X_sup_rudder", None),
        ("Carrier_airplane_F", None),
        ("NSS_Uboat7c_propeller_L", None),
    ] {
        assert_eq!(kind_of_name(name), kind, "{name}");
    }
}

#[test]
fn listed_nodes_win_and_the_rest_come_by_name() {
    let m = boat();
    // The `.sim` lists the rudders only (as the mods' AI-only boats): the planes by name.
    let names = SurfaceNames {
        rudders: vec!["B_rudder_L".into(), " b_RUDDER_r ".into()],
        ..SurfaceNames::default()
    };
    let s = control_surfaces(&m, &names);
    let kinds: Vec<(SurfaceKind, usize)> = s.iter().map(|c| (c.kind, c.node)).collect();
    assert_eq!(
        kinds,
        [
            (SurfaceKind::Rudder, 1),
            (SurfaceKind::Rudder, 2),
            (SurfaceKind::BowPlanes, 3),
            (SurfaceKind::SternPlanes, 4),
        ]
    );
    // Nothing listed: every kind by name, shadows and sound anchors left out.
    let all = control_surfaces(&m, &SurfaceNames::default());
    assert_eq!(all.len(), 4);
}

#[test]
fn hinges_run_through_the_pivot_or_the_forward_quarter() {
    let s = control_surfaces(&boat(), &SurfaceNames::default());
    let rudder = s[0];
    // Pivoted at the node origin, 0.4 m aft of the leading edge, vertical.
    assert_eq!(rudder.axis, Vec3::Y);
    assert!((rudder.hinge - Vec3::new(-0.5, rudder.hinge.y, 29.8)).length() < 1e-5);
    assert!((rudder.chord_aft - 1.1).abs() < 1e-5);
    let bow = s[2];
    assert_eq!(bow.axis, Vec3::X);
    assert!((bow.hinge - Vec3::new(0.0, -2.5, -24.5)).length() < 1e-5);
    // The stern plane's node origin lies far forward of it: a quarter chord aft of the
    // leading edge, at the surface's middle height.
    let stern = s[3];
    assert!(
        (stern.hinge.z - (28.4 + 0.25 * 1.3)).abs() < 1e-4,
        "{}",
        stern.hinge
    );
    assert!((stern.hinge.y + 2.25).abs() < 1e-4);
    // A positive turn swings the trailing edge to starboard (rudder) and down (plane).
    let tail = Vec3::Z;
    assert!(
        Mat4::from_axis_angle(rudder.axis, 0.3)
            .transform_vector3(tail)
            .x
            > 0.0
    );
    assert!(
        Mat4::from_axis_angle(bow.axis, 0.3)
            .transform_vector3(tail)
            .y
            < 0.0
    );
    // No extent along the hull: no hinge.
    assert!(hinge_of(SurfaceKind::Rudder, Mat4::IDENTITY, &[Vec3::ZERO, Vec3::Y]).is_none());
}
