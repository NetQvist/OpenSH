//! Converting a raw mesh to an engine mesh.

use super::*;

/// Converts a raw mesh to an engine mesh: one vertex per distinct (position, UV, UV1)
/// index triple, angle-weighted normals per position index (or stored `NORM`), triangles
/// grouped by material.
pub fn build_mesh(
    mesh: &Mesh,
    material_slots: &[usize],
    fallback_material: usize,
    light_channel: Option<u32>,
) -> MeshAsset {
    let positions: Vec<Vec3> = mesh.positions.iter().map(|&p| frame::point(p)).collect();
    let normals = match &mesh.normals {
        Some(stored) => stored.iter().map(|&n| frame::direction(n)).collect(),
        None => angle_weighted_normals(&positions, mesh),
    };
    let uv1_faces = light_channel.and_then(|ch| {
        mesh.uv_channels
            .iter()
            .find(|c| u32::from(c.channel) == ch)
            .map(|c| &c.faces)
    });
    let uv = |i: u16| {
        mesh.uvs
            .get(i as usize)
            .map_or(Vec2::ZERO, |&[u, v]| Vec2::new(u, v))
    };

    // Faces sorted by resolved material (stable, so file order is kept within a material).
    let mut order: Vec<(usize, usize)> = mesh
        .faces
        .iter()
        .enumerate()
        .map(|(i, f)| {
            let m = material_slots
                .get(f.material as usize)
                .copied()
                .unwrap_or(fallback_material);
            (m, i)
        })
        .collect();
    order.sort_by_key(|&(m, _)| m);

    let mut out = MeshAsset {
        uv1: uv1_faces.map(|_| Vec::new()),
        ..MeshAsset::default()
    };
    let mut vertex_of: HashMap<(u16, u16, u16), u32> = HashMap::new();
    for (material, face_index) in order {
        let face = &mesh.faces[face_index];
        if face
            .positions
            .iter()
            .any(|&p| p as usize >= positions.len())
        {
            continue;
        }
        if out.submeshes.last().is_none_or(|s| s.material != material) {
            out.submeshes.push(Submesh {
                material,
                first_index: out.indices.len() as u32,
                index_count: 0,
            });
        }
        for corner in 0..3 {
            let p = face.positions[corner];
            let t = face.uvs[corner];
            let t1 = uv1_faces
                .and_then(|f| f.get(face_index))
                .map_or(u16::MAX, |f| f[corner]);
            let next = out.positions.len() as u32;
            let index = *vertex_of.entry((p, t, t1)).or_insert_with(|| {
                out.positions.push(positions[p as usize]);
                out.normals.push(normals[p as usize]);
                out.uv0.push(uv(t));
                if let Some(uv1) = out.uv1.as_mut() {
                    uv1.push(if t1 == u16::MAX { Vec2::ZERO } else { uv(t1) });
                }
                next
            });
            out.indices.push(index);
        }
        if let Some(s) = out.submeshes.last_mut() {
            s.index_count += 3;
        }
    }
    let lo = out
        .positions
        .iter()
        .copied()
        .reduce(Vec3::min)
        .unwrap_or(Vec3::ZERO);
    let hi = out
        .positions
        .iter()
        .copied()
        .reduce(Vec3::max)
        .unwrap_or(Vec3::ZERO);
    out.bounds = opensh_core::bounds::Aabb { min: lo, max: hi };
    out
}

/// Per-position normals: angle-weighted average of the outward unit face normals of all
/// faces using the position index (`notes/formats/dat/README.md`, "Smoothing"). Engine frame: the outward normal
/// of a face is `(v1 − v0) × (v2 − v0)`.
pub(crate) fn angle_weighted_normals(positions: &[Vec3], mesh: &Mesh) -> Vec<Vec3> {
    let mut acc = vec![Vec3::ZERO; positions.len()];
    for f in &mesh.faces {
        let idx = f.positions.map(|i| i as usize);
        if idx.iter().any(|&i| i >= positions.len()) {
            continue;
        }
        let [a, b, c] = idx.map(|i| positions[i]);
        let n = (b - a).cross(c - a);
        if n.length_squared() <= f32::EPSILON * f32::EPSILON {
            continue;
        }
        let n = n.normalize();
        for (k, &i) in idx.iter().enumerate() {
            let p = [a, b, c][k];
            let e1 = ([a, b, c][(k + 1) % 3] - p).normalize_or_zero();
            let e2 = ([a, b, c][(k + 2) % 3] - p).normalize_or_zero();
            let angle = e1.dot(e2).clamp(-1.0, 1.0).acos();
            acc[i] += n * angle;
        }
    }
    acc.into_iter()
        .map(|n| n.try_normalize().unwrap_or(Vec3::Y))
        .collect()
}

/// Whether a texture file name is a bump map (`<name>_B.<ext>`).
pub(super) fn is_bump_map(name: &str) -> bool {
    let stem = opensh_vfs::without_extension(name);
    stem.len() > 2 && stem.to_ascii_lowercase().ends_with("_b")
}
