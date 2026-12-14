//! Culling of drawn instances (pure CPU logic; `documentation/rendering/frame.md`,
//! "Culling"): view-frustum tests of world bounds against a camera or a shadow cascade, and
//! the projected-size test that drops small parts far away.
//!
//! Culling is pure rendering: it decides only what is drawn, never what exists or what the
//! simulation sees (`instructions/code-conventions.md`, "Camera state never feeds world
//! state").

use glam::{Mat4, Vec3, Vec4};

use crate::bounds::Aabb;
use crate::camera::Camera;

/// Instances whose bounding sphere is at least this radius (metres) are never dropped for
/// their projected size: whole hulls, buildings and large structures stay drawn at any
/// distance within the view range; only fittings, guns, crew, debris and the like go.
/// *Our choice* (`documentation/open-values.md`).
pub const SMALL_PART_RADIUS: f32 = 4.0;

/// How the renderer culls instances ([`crate::Renderer::set_cull_settings`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CullSettings {
    /// Skip instances outside the view frustum (main and secondary views) and shadow
    /// casters outside each cascade's volume. Pixel-identical to drawing them.
    pub frustum: bool,
    /// Skip small parts (bounding radius under [`SMALL_PART_RADIUS`]) whose bounding
    /// sphere covers fewer than this many pixels across on screen; 0 turns it off. Also
    /// drops them from the shadow maps.
    pub detail_pixels: f32,
}

impl CullSettings {
    /// Draw everything (the reference for the pixel-identity tests and before/after
    /// measurements).
    pub const OFF: Self = Self {
        frustum: false,
        detail_pixels: 0.0,
    };
}

impl Default for CullSettings {
    /// Frustum culling on; small parts dropped below one pixel (*our choice*).
    fn default() -> Self {
        Self {
            frustum: true,
            detail_pixels: 1.0,
        }
    }
}

/// The six planes of a clip volume, each `(n, d)` with `n · p + d ≥ 0` inside.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Frustum {
    planes: [Vec4; 6],
}

impl Frustum {
    /// The clip volume of `view_proj` with depth in `0..=w` (standard or reverse-Z,
    /// perspective or orthographic): `−w ≤ x, y ≤ w`, `0 ≤ z ≤ w`.
    pub(crate) fn from_matrix(view_proj: Mat4) -> Self {
        let m = view_proj.transpose();
        let (r0, r1, r2, r3) = (m.x_axis, m.y_axis, m.z_axis, m.w_axis);
        let planes = [r3 + r0, r3 - r0, r3 + r1, r3 - r1, r2, r3 - r2].map(|p| {
            let len = p.truncate().length();
            if len > 0.0 { p / len } else { p }
        });
        Self { planes }
    }

    /// `false` only if `b` lies wholly outside one plane (conservative: a box near a
    /// corner of the volume may pass while outside it). A small slack keeps boxes that
    /// only touch a plane.
    pub(crate) fn intersects(&self, b: &Aabb) -> bool {
        if b.is_empty() {
            return false;
        }
        self.planes.iter().all(|p| {
            let n = p.truncate();
            // The box corner farthest along the plane's normal.
            let far = Vec3::select(n.cmpge(Vec3::ZERO), b.max, b.min);
            n.dot(far) + p.w >= -(1e-3 + 1e-5 * p.w.abs())
        })
    }
}

/// What a view keeps: its frustum and the projected-size test.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ViewCull {
    frustum: Option<Frustum>,
    eye: Vec3,
    /// Pixels per metre at one metre distance (0 = no size test).
    pixels_per_metre: f32,
    detail_pixels: f32,
}

impl ViewCull {
    /// For `camera` drawing a `width` × `height` image.
    pub(crate) fn new(camera: &Camera, width: u32, height: u32, s: CullSettings) -> Self {
        let aspect = width as f32 / height.max(1) as f32;
        let tan = (0.5 * camera.fov_y).tan().max(1e-6);
        Self {
            frustum: s
                .frustum
                .then(|| Frustum::from_matrix(camera.view_projection(aspect))),
            eye: camera.position,
            pixels_per_metre: 0.5 * height as f32 / tan,
            detail_pixels: s.detail_pixels.max(0.0),
        }
    }

    /// `true` if `b` (world bounds) is a small part covering fewer pixels than the
    /// threshold: dropped from this view and from the shadow maps.
    pub(crate) fn too_small(&self, b: &Aabb) -> bool {
        if self.detail_pixels <= 0.0 || b.is_empty() {
            return false;
        }
        let r = b.radius();
        if r >= SMALL_PART_RADIUS {
            return false;
        }
        let dist = b.center().distance(self.eye);
        // Never inside or right at the sphere (near the eye it is large anyway).
        dist > r && 2.0 * r * self.pixels_per_metre < self.detail_pixels * dist
    }

    /// `true` if `b` (world bounds) may show in the view's frustum.
    pub(crate) fn in_view(&self, b: &Aabb) -> bool {
        self.frustum.as_ref().is_none_or(|f| f.intersects(b))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn camera() -> Camera {
        // At the origin looking along −Z.
        Camera::look_at(Vec3::ZERO, Vec3::NEG_Z, 1.0, 0.1, 1000.0)
    }

    fn cube(at: Vec3, half: f32) -> Aabb {
        Aabb::new(at - Vec3::splat(half), at + Vec3::splat(half))
    }

    #[test]
    fn behind_the_camera_is_culled_partly_in_view_is_kept() {
        let v = ViewCull::new(&camera(), 1920, 1080, CullSettings::default());
        assert!(v.in_view(&cube(Vec3::new(0.0, 0.0, -50.0), 5.0)));
        assert!(!v.in_view(&cube(Vec3::new(0.0, 0.0, 50.0), 5.0)));
        // Mostly behind, its bow reaching past the eye into view.
        assert!(v.in_view(&Aabb::new(
            Vec3::new(-2.0, -2.0, -3.0),
            Vec3::new(2.0, 2.0, 80.0)
        )));
        // Far to the side, outside the horizontal field of view.
        assert!(!v.in_view(&cube(Vec3::new(500.0, 0.0, -50.0), 5.0)));
        // Beyond the far plane.
        assert!(!v.in_view(&cube(Vec3::new(0.0, 0.0, -1100.0), 5.0)));
        // Off: everything stays.
        let off = ViewCull::new(&camera(), 1920, 1080, CullSettings::OFF);
        assert!(off.in_view(&cube(Vec3::new(0.0, 0.0, 50.0), 5.0)));
    }

    #[test]
    fn orthographic_volume() {
        let m = glam::camera::rh::proj::directx::orthographic(-10.0, 10.0, -10.0, 10.0, 0.0, 100.0);
        let f = Frustum::from_matrix(m);
        assert!(f.intersects(&cube(Vec3::new(0.0, 0.0, -50.0), 1.0)));
        assert!(f.intersects(&cube(Vec3::new(10.5, 0.0, -50.0), 1.0)));
        assert!(!f.intersects(&cube(Vec3::new(12.0, 0.0, -50.0), 1.0)));
        assert!(!f.intersects(&cube(Vec3::new(0.0, 0.0, -102.0), 1.0)));
        assert!(!f.intersects(&Aabb::EMPTY));
    }

    #[test]
    fn small_parts_far_away_are_dropped_whole_hulls_never() {
        let v = ViewCull::new(&camera(), 1920, 1080, CullSettings::default());
        // A 1 m crew figure: ~990 px/m at 1 m; dropped beyond ~1.7 km (sphere ≈ 1.7 m).
        let crew = |z: f32| cube(Vec3::new(0.0, 0.0, -z), 0.5);
        assert!(!v.too_small(&crew(100.0)));
        assert!(v.too_small(&crew(5000.0)));
        // A hull, however far.
        let hull = Aabb::new(
            Vec3::new(-5.0, 0.0, -20_000.0),
            Vec3::new(5.0, 10.0, -19_900.0),
        );
        assert!(!v.too_small(&hull));
        // Off.
        let off = ViewCull::new(&camera(), 1920, 1080, CullSettings::OFF);
        assert!(!off.too_small(&crew(5000.0)));
    }
}
