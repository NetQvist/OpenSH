//! Procedural meshes (quad, box, UV sphere) in the engine frame with CCW front faces.
//!
//! Used by the demo scene, tests and debug visualisation.

use glam::{Vec2, Vec3};

use crate::scene::MeshData;

/// A quad centred at `center` spanning `±half_u` and `±half_v`; its front face (CCW) points
/// along `half_u × half_v`. UVs go from (0, 0) at the `-u +v` corner to (`uv_scale`,
/// `uv_scale`) at the `+u -v` corner, so an image appears upright when `half_v` points up.
pub fn quad(center: Vec3, half_u: Vec3, half_v: Vec3, uv_scale: f32) -> MeshData {
    let mut m = MeshData {
        label: "quad".into(),
        ..Default::default()
    };
    append_quad(&mut m, center, half_u, half_v, uv_scale);
    m
}

fn append_quad(m: &mut MeshData, center: Vec3, half_u: Vec3, half_v: Vec3, uv_scale: f32) {
    let normal = half_u.cross(half_v).normalize_or_zero();
    let base = m.positions.len() as u32;
    let s = uv_scale;
    m.positions.extend([
        center - half_u - half_v,
        center + half_u - half_v,
        center + half_u + half_v,
        center - half_u + half_v,
    ]);
    m.normals.extend([normal; 4]);
    m.uv0.extend([
        Vec2::new(0.0, s),
        Vec2::new(s, s),
        Vec2::new(s, 0.0),
        Vec2::new(0.0, 0.0),
    ]);
    m.indices
        .extend([0, 1, 2, 0, 2, 3].into_iter().map(|i| base + i));
}

/// Axis-aligned box centred at the origin with half extents `half`; each face carries the
/// full 0..1 UV range, upright for the side faces.
pub fn cuboid(half: Vec3) -> MeshData {
    let mut m = MeshData {
        label: "box".into(),
        ..Default::default()
    };
    let (x, y, z) = (Vec3::X * half.x, Vec3::Y * half.y, Vec3::Z * half.z);
    // (centre, u, v) with u × v = outward normal.
    for (c, u, v) in [
        (z, x, y),
        (-z, -x, y),
        (x, -z, y),
        (-x, z, y),
        (y, x, -z),
        (-y, x, z),
    ] {
        append_quad(&mut m, c, u, v, 1.0);
    }
    m
}

/// UV sphere of `radius` around the origin. `u` runs around +Y starting at +Z towards +X,
/// `v` from the north pole (0) to the south pole (1).
pub fn uv_sphere(radius: f32, slices: u32, stacks: u32) -> MeshData {
    let slices = slices.max(3);
    let stacks = stacks.max(2);
    let mut m = MeshData {
        label: "sphere".into(),
        ..Default::default()
    };
    for i in 0..=stacks {
        let v = i as f32 / stacks as f32;
        let theta = v * std::f32::consts::PI;
        for j in 0..=slices {
            let u = j as f32 / slices as f32;
            let phi = u * std::f32::consts::TAU;
            let n = Vec3::new(
                theta.sin() * phi.sin(),
                theta.cos(),
                theta.sin() * phi.cos(),
            );
            m.positions.push(n * radius);
            m.normals.push(n);
            m.uv0.push(Vec2::new(u, v));
        }
    }
    let row = slices + 1;
    for i in 0..stacks {
        for j in 0..slices {
            let a = i * row + j;
            let b = a + row;
            let c = b + 1;
            let d = a + 1;
            // Skip the degenerate triangles at the poles.
            if i != stacks - 1 {
                m.indices.extend([a, b, c]);
            }
            if i != 0 {
                m.indices.extend([a, c, d]);
            }
        }
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every triangle's geometric normal agrees with its vertex normals (CCW front faces).
    fn assert_ccw_outward(m: &MeshData) {
        m.validate().unwrap();
        for t in m.indices.chunks(3) {
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| m.positions[i as usize]);
            let geometric = (b - a).cross(c - a);
            let shading: Vec3 = t.iter().map(|&i| m.normals[i as usize]).sum();
            assert!(geometric.dot(shading) > 0.0, "{}: {t:?}", m.label);
        }
    }

    #[test]
    fn primitives_are_valid_and_ccw() {
        assert_ccw_outward(&quad(Vec3::ZERO, Vec3::X, Vec3::Y, 1.0));
        assert_ccw_outward(&cuboid(Vec3::new(1.0, 2.0, 3.0)));
        assert_ccw_outward(&uv_sphere(1.5, 16, 8));
    }

    #[test]
    fn quad_faces_and_uvs() {
        let q = quad(Vec3::ZERO, Vec3::X, Vec3::Y, 2.0);
        assert_eq!(q.normals[0], Vec3::Z);
        // Top-left corner (−x, +y) has uv (0, 0).
        let tl = q
            .positions
            .iter()
            .position(|p| *p == Vec3::new(-1.0, 1.0, 0.0))
            .unwrap();
        assert_eq!(q.uv0[tl], Vec2::ZERO);
        let c = cuboid(Vec3::ONE);
        assert_eq!(c.indices.len(), 36);
        assert_eq!(c.bounds().max, Vec3::ONE);
    }
}
