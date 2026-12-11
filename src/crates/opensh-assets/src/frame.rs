//! Conversion from the original's coordinate conventions to the engine frame (ADR 0011).
//!
//! Original (`notes/formats/dat.md`, "Rendering a model"): left-handed, +X starboard, +Y up,
//! +Z bow, 1 unit = 10 m; node transform `p_parent = R·p + t` with
//! `R = Rz(−rz)·Ry(−ry)·Rx(−rx)`; outward face normal `(v2 − v0) × (v1 − v0)`.
//!
//! Engine: right-handed, +Y up, metres. `p_engine = C·p` with `C = diag(10, 10, −10)`, so the
//! bow points to −Z and starboard stays +X. Matrices convert as `M_e = C·M_o·C⁻¹`. The mirror
//! flips cross products: with the original index order kept, the outward normal is
//! `(v1 − v0) × (v2 − v0)` — counter-clockwise front faces, no reordering.

use glam::{Mat3, Mat4, Vec3};

/// Metres per original length unit.
pub const UNIT_METRES: f32 = 10.0;

/// The conversion matrix `C` (original → engine), as an affine transform.
pub fn to_engine() -> Mat4 {
    Mat4::from_scale(Vec3::new(UNIT_METRES, UNIT_METRES, -UNIT_METRES))
}

/// A position in original units/frame to engine metres.
pub fn point(p: [f32; 3]) -> Vec3 {
    Vec3::new(p[0], p[1], -p[2]) * UNIT_METRES
}

/// A direction (e.g. a stored normal) to the engine frame, unit length if non-zero.
pub fn direction(d: [f32; 3]) -> Vec3 {
    Vec3::new(d[0], d[1], -d[2]).normalize_or_zero()
}

/// The original rotation matrix for Euler angles `(rx, ry, rz)` (original frame).
pub fn original_rotation(r: [f32; 3]) -> Mat3 {
    Mat3::from_rotation_z(-r[2]) * Mat3::from_rotation_y(-r[1]) * Mat3::from_rotation_x(-r[0])
}

/// A node's local transform (translation, Euler angles as stored) in the engine frame.
pub fn local_transform(translation: [f32; 3], rotation: [f32; 3]) -> Mat4 {
    let r = original_rotation(rotation);
    // C·R·C⁻¹ for the rotation (the scale cancels; the Z mirror conjugates it).
    let flip = Mat3::from_diagonal(Vec3::new(1.0, 1.0, -1.0));
    let r_e = flip * r * flip;
    Mat4::from_cols(
        r_e.x_axis.extend(0.0),
        r_e.y_axis.extend(0.0),
        r_e.z_axis.extend(0.0),
        point(translation).extend(1.0),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::FRAC_PI_2;

    fn close(a: Vec3, b: Vec3) -> bool {
        (a - b).length() < 1e-5
    }

    #[test]
    fn bow_starboard_up() {
        assert!(close(point([0.0, 0.0, 1.0]), Vec3::new(0.0, 0.0, -10.0)));
        assert!(close(point([1.0, 2.0, 0.0]), Vec3::new(10.0, 20.0, 0.0)));
    }

    #[test]
    fn heading_rotation_matches_note() {
        // dat.md: ry = +π/2 turns the bow (+Z) to port (−X). In the engine the bow is −Z.
        let m = local_transform([0.0; 3], [0.0, FRAC_PI_2, 0.0]);
        let bow = m.transform_vector3(point([0.0, 0.0, 1.0]));
        assert!(close(bow, point([-1.0, 0.0, 0.0])), "{bow}");
    }

    #[test]
    fn matches_conjugated_original_transform() {
        let (t, r) = ([1.0, -2.0, 3.0], [0.3, -0.7, 1.1]);
        let m_o = Mat4::from_translation(Vec3::from(t)) * Mat4::from_mat3(original_rotation(r));
        let m_e = to_engine() * m_o * to_engine().inverse();
        let p = [0.4, 0.5, -0.6];
        let via_original = point(m_o.transform_point3(Vec3::from(p)).to_array());
        assert!(close(
            local_transform(t, r).transform_point3(point(p)),
            via_original
        ));
        assert!(close(m_e.transform_point3(point(p)), via_original));
    }

    #[test]
    fn winding_becomes_counter_clockwise() {
        // A triangle whose original outward normal (v2−v0)×(v1−v0) is +Y.
        let v = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]];
        let o = |i: usize| Vec3::from(v[i]);
        assert!((o(2) - o(0)).cross(o(1) - o(0)).y > 0.0);
        let e: Vec<Vec3> = v.iter().map(|p| point(*p)).collect();
        let n = (e[1] - e[0]).cross(e[2] - e[0]);
        assert!(n.y > 0.0, "engine CCW normal must stay outward (+Y): {n}");
    }
}
