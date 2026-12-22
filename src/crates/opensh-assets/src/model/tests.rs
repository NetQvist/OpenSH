use super::*;
use opensh_formats::scene::{Face, UvChannel};

/// A unit cube in the original frame (left-handed), outward winding per notes/formats/dat/README.md.
fn cube() -> Mesh {
    let p = |x: f32, y: f32, z: f32| [x, y, z];
    let positions = vec![
        p(0.0, 0.0, 0.0),
        p(1.0, 0.0, 0.0),
        p(1.0, 1.0, 0.0),
        p(0.0, 1.0, 0.0),
        p(0.0, 0.0, 1.0),
        p(1.0, 0.0, 1.0),
        p(1.0, 1.0, 1.0),
        p(0.0, 1.0, 1.0),
    ];
    // Quads as (a, b, c, d) counter-clockwise seen from outside in a RIGHT-handed view;
    // the original (left-handed) outward rule (v2−v0)×(v1−v0) needs the reverse order.
    let quads = [
        [0, 3, 2, 1], // z = 0
        [4, 5, 6, 7], // z = 1
        [0, 1, 5, 4], // y = 0
        [3, 7, 6, 2], // y = 1
        [0, 4, 7, 3], // x = 0
        [1, 2, 6, 5], // x = 1
    ];
    let mut faces = Vec::new();
    for q in quads {
        for tri in [[q[0], q[1], q[2]], [q[0], q[2], q[3]]] {
            // Reverse for the left-handed outward rule.
            faces.push(Face {
                positions: [tri[0], tri[2], tri[1]],
                uvs: [0, 1, 2],
                material: 0,
            });
        }
    }
    Mesh {
        id: ObjectId(1),
        unknown8: 0,
        positions,
        faces,
        uvs: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]],
        uv_channels: vec![],
        normals: None,
    }
}

#[test]
fn original_outward_rule_holds_for_fixture() {
    let m = cube();
    let centre = Vec3::splat(0.5);
    for f in &m.faces {
        let [a, b, c] = f.positions.map(|i| Vec3::from(m.positions[i as usize]));
        let n = (c - a).cross(b - a);
        assert!(
            n.dot(a - centre) > 0.0,
            "fixture face not outward in original rule"
        );
    }
}

#[test]
fn emblem_slots_are_the_cfg_e_materials() {
    assert!(is_emblem_slot("cfg#E01"));
    assert!(is_emblem_slot("CFG#e02 "));
    assert!(!is_emblem_slot("cfg#E"));
    assert!(!is_emblem_slot("cfg#H01_NSS_Uboat21_High"));
    assert!(!is_emblem_slot("emblem"));
}

#[test]
fn engine_faces_are_ccw_outward_and_normals_point_out() {
    let built = build_mesh(&cube(), &[0], 0, None);
    assert_eq!(built.indices.len(), 36);
    let centre = Vec3::new(5.0, 5.0, -5.0);
    for t in built.indices.chunks(3) {
        let [a, b, c] = [t[0], t[1], t[2]].map(|i| built.positions[i as usize]);
        let n = (b - a).cross(c - a);
        assert!(
            n.dot((a + b + c) / 3.0 - centre) > 0.0,
            "face not CCW-outward"
        );
    }
    for (p, n) in built.positions.iter().zip(&built.normals) {
        assert!(n.dot(*p - centre) > 0.0, "vertex normal points inward");
        assert!((n.length() - 1.0).abs() < 1e-5);
    }
    assert_eq!(
        built.bounds,
        Aabb::new(Vec3::new(0.0, 0.0, -10.0), Vec3::new(10.0, 10.0, 0.0))
    );
}

#[test]
fn groups_by_material_and_splits_uv1() {
    let mut m = cube();
    for (i, f) in m.faces.iter_mut().enumerate() {
        f.material = (i % 2) as u8;
    }
    m.uv_channels.push(UvChannel {
        channel: 2,
        faces: vec![[0, 1, 2]; m.faces.len()],
    });
    let built = build_mesh(&m, &[7, 3], 0, Some(2));
    assert_eq!(built.submeshes.len(), 2);
    assert_eq!(built.submeshes[0].material, 3);
    assert_eq!(built.submeshes[0].index_count, 18);
    assert!(
        built
            .uv1
            .as_ref()
            .is_some_and(|u| u.len() == built.positions.len())
    );
    // Missing slot → fallback material.
    let built = build_mesh(&m, &[], 9, None);
    assert_eq!(built.submeshes[0].material, 9);
}

/// A 2×1 light map: black (an atlas gap) and white.
fn two_texel_map() -> TextureAsset {
    TextureAsset {
        name: "lm".into(),
        width: 2,
        height: 1,
        rgba: vec![0, 0, 0, 255, 255, 255, 255, 255],
        ..TextureAsset::default()
    }
}

#[test]
fn bump_maps_are_b_files() {
    assert!(is_bump_map("01_OFF_Body01_B.tga") && is_bump_map("hat_up_b.TGA"));
    assert!(!is_bump_map("Hull_LM.tga") && !is_bump_map("b.tga"));
}

#[test]
fn light_map_texels_wrap_and_mean_skips_gaps() {
    let map = two_texel_map();
    assert_eq!(texel_linear(&map, 0.25, 0.5), Vec3::ZERO);
    assert_eq!(texel_linear(&map, 0.75, 0.5), Vec3::ONE);
    assert_eq!(texel_linear(&map, -0.25, 3.5), Vec3::ONE);
    assert_eq!(mean_light_level(&map), Vec3::ONE);
    let black = TextureAsset {
        rgba: vec![0, 0, 0, 255],
        width: 1,
        ..two_texel_map()
    };
    assert_eq!(mean_light_level(&black), Vec3::ONE);
}
