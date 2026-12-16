use super::*;
use glam::{Vec2, Vec3, Vec4};
use opensh_assets::{Part, Submesh};

/// A posed mesh written through the kept vertex order gives the vertices and bounds
/// that compacting it again and interleaving it gives (`submesh_data`, `write_mesh`).
#[test]
fn kept_vertex_order_writes_what_compacting_writes() {
    let mesh = MeshAsset {
        positions: (0..6).map(|i| Vec3::new(i as f32, 1.0, -2.0)).collect(),
        normals: vec![Vec3::Y; 6],
        uv0: (0..6).map(|i| Vec2::new(0.1 * i as f32, 0.5)).collect(),
        uv1: Some((0..6).map(|i| Vec2::new(0.5, 0.2 * i as f32)).collect()),
        // Shared and out-of-order vertices, a triangle naming a missing vertex.
        indices: vec![4, 1, 2, 2, 1, 0, 5, 3, 2, 9, 0, 1],
        submeshes: vec![
            Submesh {
                material: 0,
                first_index: 0,
                index_count: 6,
            },
            Submesh {
                material: 1,
                first_index: 6,
                index_count: 6,
            },
        ],
        bounds: crate::bounds::Aabb::new(Vec3::ZERO, Vec3::ONE),
    };
    let mut posed = mesh.clone();
    for (i, p) in posed.positions.iter_mut().enumerate() {
        *p += Vec3::new(0.25, -0.5 * i as f32, 3.0);
    }
    for n in &mut posed.normals {
        *n = Vec3::new(0.6, 0.8, 0.0);
    }
    let mut scratch = Vec::new();
    for sub in 0..2 {
        let (order, _) = submesh_parts(&mesh, sub, "t").expect("submesh");
        let bounds = Posed::of(&posed)
            .gather(&order, &mut scratch)
            .expect("gathered");
        let data = submesh_data(&posed, sub, "t").expect("submesh");
        let want = crate::gpu::interleave(&data);
        assert_eq!(
            bytemuck::cast_slice::<_, u8>(&scratch),
            bytemuck::cast_slice::<_, u8>(&want)
        );
        assert_eq!(bounds, data.bounds());
    }
    // A position that is not finite is refused, as `MeshData::validate` refuses it.
    posed.positions[1].x = f32::NAN;
    let (order, _) = submesh_parts(&mesh, 0, "t").expect("submesh");
    assert!(Posed::of(&posed).gather(&order, &mut scratch).is_none());
}

#[test]
fn splits_submeshes_and_shares_meshes() {
    let mesh = Arc::new(MeshAsset {
        positions: vec![Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::Z],
        normals: vec![Vec3::Y; 4],
        uv0: vec![Vec2::ZERO; 4],
        uv1: None,
        indices: vec![0, 1, 2, 0, 2, 3],
        submeshes: vec![
            Submesh {
                material: 0,
                first_index: 0,
                index_count: 3,
            },
            Submesh {
                material: 1,
                first_index: 3,
                index_count: 3,
            },
        ],
        bounds: crate::bounds::Aabb::new(Vec3::ZERO, Vec3::ONE),
    });
    let part = |name: &str| Part {
        name: name.into(),
        node: 0,
        transform: Mat4::IDENTITY,
        mesh: mesh.clone(),
    };
    let mut grey = MaterialAsset::fallback();
    grey.base_color = Vec4::splat(0.5);
    let model = Model {
        parts: vec![part("a"), part("b")],
        materials: vec![grey.clone(), grey],
        ..Model::default()
    };
    let mut imp = SceneImporter::new();
    let world = Mat4::from_translation(Vec3::X);
    let map = imp.add_model(&model, world);
    let mut scene = imp.finish();
    assert_eq!(map.parts, [0..2, 2..4]);
    // Moving part "b" rewrites only its two instances, with the model's placement.
    let moved = Mat4::from_translation(Vec3::Y);
    map.update_desc([Mat4::IDENTITY, moved], &mut scene.instances);
    assert_eq!(scene.instances[1].transform, world);
    assert_eq!(scene.instances[3].transform, world * moved);
    assert_eq!(
        scene.meshes.len(),
        2,
        "shared mesh converted once per submesh"
    );
    assert_eq!(scene.instances.len(), 4);
    assert_eq!(scene.meshes[1].indices, [0, 1, 2]);
    assert_eq!(scene.meshes[1].positions, [Vec3::ZERO, Vec3::Y, Vec3::Z]);
    scene.validate().unwrap();
}

#[test]
fn sharing_geometry_converts_equal_meshes_once() {
    let mesh = |x: f32| {
        Arc::new(MeshAsset {
            positions: vec![Vec3::ZERO, Vec3::X * x, Vec3::Y],
            normals: vec![Vec3::Z; 3],
            uv0: vec![Vec2::ZERO; 3],
            uv1: None,
            indices: vec![0, 1, 2],
            submeshes: vec![Submesh {
                material: 0,
                first_index: 0,
                index_count: 3,
            }],
            bounds: crate::bounds::Aabb::new(Vec3::ZERO, Vec3::ONE),
        })
    };
    let part = |mesh| Part {
        name: "p".into(),
        node: 0,
        transform: Mat4::IDENTITY,
        mesh,
    };
    // Two meshes of their own with the same vertices, and a third that differs.
    let model = Model {
        parts: vec![part(mesh(1.0)), part(mesh(1.0)), part(mesh(2.0))],
        materials: vec![MaterialAsset::fallback()],
        ..Model::default()
    };
    let meshes = |mut imp: SceneImporter| {
        imp.add_model(&model, Mat4::IDENTITY);
        let scene = imp.finish();
        let used: Vec<_> = scene.instances.iter().map(|i| i.mesh).collect();
        (scene.meshes.len(), used)
    };
    assert_eq!(meshes(SceneImporter::new()), (3, vec![0, 1, 2]));
    assert_eq!(
        meshes(SceneImporter::sharing_geometry()),
        (2, vec![0, 0, 1])
    );
    // Shared by content: shared with other scenes too; a plain importer shares none.
    let mut imp = SceneImporter::sharing_geometry();
    imp.add_model(&model, Mat4::IDENTITY);
    assert_eq!(imp.finish().shared_meshes, [true, true]);
    let mut imp = SceneImporter::new();
    imp.add_model(&model, Mat4::IDENTITY);
    assert!(imp.finish().shared_meshes.is_empty());
    // A mesh kept apart (a morph writes it) gets a mesh of its own, not shared.
    let mut imp = SceneImporter::sharing_geometry();
    imp.keep_own(&model.parts[1].mesh);
    imp.add_model(&model, Mat4::IDENTITY);
    let scene = imp.finish();
    let used: Vec<_> = scene.instances.iter().map(|i| i.mesh).collect();
    assert_eq!(used, [0, 1, 2]);
    assert_eq!(scene.shared_meshes, [true, false, true]);
}

#[test]
fn bad_submesh_data_is_skipped_not_fatal() {
    let sub = |material, first_index, index_count| Submesh {
        material,
        first_index,
        index_count,
    };
    let mesh = Arc::new(MeshAsset {
        positions: vec![Vec3::ZERO, Vec3::X, Vec3::Y],
        normals: vec![Vec3::Y; 3],
        uv0: vec![Vec2::ZERO; 3],
        uv1: None,
        indices: vec![0, 1, 2, 0, 1, 9],
        submeshes: vec![
            sub(0, 0, 3),   // fine
            sub(5, 0, 3),   // material beyond the model's list
            sub(0, 3, 3),   // vertex 9 does not exist
            sub(0, 3, 300), // range past the index buffer
        ],
        bounds: crate::bounds::Aabb::new(Vec3::ZERO, Vec3::ONE),
    });
    let model = Model {
        parts: vec![Part {
            name: "bad".into(),
            node: 0,
            transform: Mat4::IDENTITY,
            mesh,
        }],
        materials: vec![MaterialAsset::fallback()],
        ..Model::default()
    };
    let mut imp = SceneImporter::new();
    let map = imp.add_model(&model, Mat4::IDENTITY);
    let scene = imp.finish();
    assert_eq!(map.parts, vec![0..1]);
    assert_eq!(scene.instances.len(), 1);
    scene.validate().unwrap();
}
