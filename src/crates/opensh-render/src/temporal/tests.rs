use super::*;

#[test]
fn halton_jitter_is_centred_and_covers_the_pixel() {
    assert_eq!(halton(1, 2), 0.5);
    assert_eq!(halton(2, 2), 0.25);
    assert!((halton(1, 3) - 1.0 / 3.0).abs() < 1e-6);
    let n = 8;
    let mean = (0..n).map(|i| jitter(i, n)).sum::<Vec2>() / n as f32;
    assert!(mean.length() < 0.1, "{mean}");
    for i in 0..64 {
        let j = jitter(i, 16);
        assert!(j.x.abs() < 0.5 && j.y.abs() < 0.5);
    }
    assert_eq!(jitter(3, 8), jitter(11, 8));
    assert_eq!(phase_count((1920, 1080), (1920, 1080)), 8);
    assert_eq!(phase_count((960, 540), (1920, 1080)), 32);
}

#[test]
fn jitter_matrix_moves_the_image_by_pixels() {
    let m = jitter_matrix(Vec2::new(0.5, 0.25), (100, 50));
    let p = m * glam::Vec4::new(0.0, 0.0, 0.5, 2.0);
    // Half a pixel right is 0.01 in NDC, a quarter pixel down −0.01 (times w).
    assert!((p.x / p.w - 0.01).abs() < 1e-6 && (p.y / p.w + 0.01).abs() < 1e-6);
}

#[test]
fn instances_match_by_mesh_and_order_when_the_list_changes() {
    use crate::handle::Slots;
    use crate::renderer::{MaterialKind, MeshKind};
    let mut meshes = Slots::<MeshKind, ()>::default();
    let (m1, m2) = (meshes.insert(()), meshes.insert(()));
    let material = Slots::<MaterialKind, ()>::default().insert(());
    let at = |mesh, x: f32| DrawInstance {
        mesh,
        material,
        transform: Mat4::from_translation(Vec3::new(x, 0.0, 0.0)),
    };
    let camera = Camera::look_at(Vec3::new(0.0, 2.0, 10.0), Vec3::ZERO, 0.8, 0.1, 1e4);
    let mut t = TemporalView::default();
    let mut moving = Vec::new();
    let none = std::collections::HashSet::new();
    let mut frame = |list: &[DrawInstance]| {
        t.begin(
            &camera,
            DVec3::ZERO,
            ((64, 32), (64, 32)),
            true,
            1.0,
            list,
            &none,
            &mut moving,
        );
        moving.iter().map(|m| m.1.current[3][0]).collect::<Vec<_>>()
    };
    frame(&[at(m1, 1.0), at(m1, 2.0), at(m2, 3.0)]);
    // The same list: nothing moves.
    assert!(frame(&[at(m1, 1.0), at(m1, 2.0), at(m2, 3.0)]).is_empty());
    // Reordered, one more and one moved: each matched with the previous instance of its
    // mesh with as many before it; the new one has no previous (not moving).
    let moved = frame(&[at(m2, 3.0), at(m1, 1.0), at(m1, 2.5), at(m1, 9.0)]);
    assert_eq!(moved, vec![2.5]);
    // Shorter, the same up to its end.
    assert!(frame(&[at(m2, 3.0), at(m1, 1.0)]).is_empty());
}

#[test]
fn moving_instances_and_cuts() {
    use crate::handle::Slots;
    use crate::renderer::{MaterialKind, MeshKind};
    let mesh = Slots::<MeshKind, ()>::default().insert(());
    let material = Slots::<MaterialKind, ()>::default().insert(());
    let camera = Camera::look_at(Vec3::new(0.0, 2.0, 10.0), Vec3::ZERO, 0.8, 0.1, 1e4);
    let still = DrawInstance {
        mesh,
        material,
        transform: Mat4::from_translation(Vec3::new(5.0, 0.0, 0.0)),
    };
    let mut t = TemporalView::default();
    let mut moving = Vec::new();
    let none = std::collections::HashSet::new();
    let size = ((64, 32), (64, 32));
    let f = t.begin(
        &camera,
        DVec3::ZERO,
        size,
        true,
        1.0,
        &[still],
        &none,
        &mut moving,
    );
    assert!(moving.is_empty());
    assert_eq!(f.taa.jitter[3], 1.0, "no history yet");
    // The origin moves 3 m along x; the static instance's render transform moves back
    // by as much: still not moving. A second instance moves on its own.
    let origin = DVec3::new(3.0, 0.0, 0.0);
    let shifted = DrawInstance {
        transform: Mat4::from_translation(Vec3::new(2.0, 0.0, 0.0)),
        ..still
    };
    let f = t.begin(
        &camera,
        origin,
        size,
        true,
        1.0,
        &[shifted],
        &none,
        &mut moving,
    );
    assert!(moving.is_empty(), "{moving:?}");
    // The reprojection takes this frame's clip space to the previous: a world point.
    let world = DVec3::new(4.0, 1.0, -2.0);
    let aspect = 2.0;
    let cur = camera.view_projection(aspect) * (world - origin).as_vec3().extend(1.0);
    let prev = camera.view_projection(aspect) * world.as_vec3().extend(1.0);
    let back = Mat4::from_cols_array_2d(&f.velocity.reproject) * (cur / cur.w);
    assert!(
        ((back / back.w) - (prev / prev.w)).length() < 1e-4,
        "{back} {prev}"
    );
    let moved = DrawInstance {
        transform: Mat4::from_translation(Vec3::new(2.5, 0.0, 0.0)),
        ..still
    };
    t.begin(
        &camera,
        origin,
        size,
        true,
        1.0,
        &[moved],
        &none,
        &mut moving,
    );
    assert_eq!(moving.len(), 1);
    // Still again, but its mesh changed shape (a morph): drawn for its vertices' motion.
    t.begin(
        &camera,
        origin,
        size,
        true,
        1.0,
        &[moved],
        &none,
        &mut moving,
    );
    assert!(moving.is_empty());
    let morphed = std::collections::HashSet::from([mesh]);
    t.begin(
        &camera,
        origin,
        size,
        true,
        1.0,
        &[moved],
        &morphed,
        &mut moving,
    );
    assert_eq!(moving.len(), 1);
    assert_eq!(moving[0].1.current, moving[0].1.previous);
    // A jump of the camera is a cut.
    let far = Camera {
        position: Vec3::new(0.0, 2.0, 500.0),
        ..camera
    };
    let f = t.begin(&far, origin, size, true, 1.0, &[moved], &none, &mut moving);
    assert!(moving.is_empty());
    assert_eq!(f.velocity.reproject, Mat4::IDENTITY.to_cols_array_2d());
}
