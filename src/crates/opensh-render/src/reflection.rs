//! The mirrored view of the planar sea reflection (pure CPU logic;
//! `documentation/rendering/reflections.md`): the camera reflected at the mean sea level,
//! from which the reflection pass draws hulls, buildings and the coast above the sea.

use glam::{Mat4, Vec3, Vec4};

use crate::bounds::Aabb;
use crate::camera::Camera;

/// The camera's view mirrored at a horizontal plane.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ReflectionView {
    /// World → clip of the mirrored view: the camera's view-projection after the mirror,
    /// so an object's reflection lands where the camera sees it in a flat sea (the
    /// winding of every triangle is flipped).
    pub view_proj: Mat4,
    /// The mirrored eye (below the plane).
    pub eye: Vec3,
    /// The mirrored eye's forward direction (unit).
    pub forward: Vec3,
    /// The mirror plane's height (the mean sea level, local y).
    pub level: f32,
    /// The projection's depth terms: reverse-Z depth `= p32 / d − p22` for view depth `d`.
    pub depth_terms: (f32, f32),
}

/// The reflection `y → 2·level − y`.
pub(crate) fn mirror(level: f32) -> Mat4 {
    Mat4::from_cols(
        Vec4::X,
        Vec4::NEG_Y,
        Vec4::Z,
        Vec4::new(0.0, 2.0 * level, 0.0, 1.0),
    )
}

impl ReflectionView {
    /// The view of `camera` (drawing at `aspect`) mirrored at `level`; `None` when the
    /// camera is not above the plane (nothing above the sea is reflected towards it).
    pub(crate) fn new(camera: &Camera, aspect: f32, level: f32) -> Option<Self> {
        let y = camera.position.y;
        if !y.is_finite() || y <= level || !aspect.is_finite() || aspect <= 0.0 {
            return None;
        }
        let m = mirror(level);
        let proj = camera.projection(aspect);
        let f = camera.forward();
        Some(Self {
            view_proj: camera.view_projection(aspect) * m,
            eye: m.transform_point3(camera.position),
            forward: Vec3::new(f.x, -f.y, f.z),
            level,
            depth_terms: (proj.w_axis.z, proj.z_axis.z),
        })
    }

    /// Whether an object with world bounds `b` may show in the reflection: some of it is
    /// above the plane (only that part is drawn).
    pub(crate) fn above(&self, b: &Aabb) -> bool {
        !b.is_empty() && b.max.y > self.level
    }

    /// View depth along the mirrored forward axis for a reverse-Z depth value.
    #[cfg(test)]
    fn view_depth(&self, depth: f32) -> f32 {
        let (p32, p22) = self.depth_terms;
        p32 / (depth + p22)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_point_above_the_sea_maps_to_its_mirror_image_on_screen() {
        let cam = Camera::look_at(
            Vec3::new(0.0, 10.0, 0.0),
            Vec3::new(0.0, 5.0, -100.0),
            0.8,
            0.5,
            10_000.0,
        );
        let level = -0.5;
        let r = ReflectionView::new(&cam, 16.0 / 9.0, level).unwrap();
        assert_eq!(r.eye, Vec3::new(0.0, -11.0, 0.0));
        assert!(r.forward.y > 0.0 && (r.forward.length() - 1.0).abs() < 1e-5);
        // A mast top 20 m up at 300 m: the reflection pass draws it where the camera sees
        // the point mirrored below the sea (its reflection in a flat sea).
        let top = Vec3::new(4.0, 20.0, -300.0);
        let mirrored = Vec3::new(4.0, 2.0 * level - 20.0, -300.0);
        let a = r.view_proj.project_point3(top);
        let b = cam.view_projection(16.0 / 9.0).project_point3(mirrored);
        assert!((a - b).length() < 1e-4, "{a} vs {b}");
        // The depth terms give back the view depth from the mirrored eye.
        let d = (top - r.eye).dot(r.forward);
        assert!(
            (r.view_depth(a.z) - d).abs() / d < 1e-3,
            "{} vs {d}",
            r.view_depth(a.z)
        );
        // Bounds wholly under the sea are not reflected; a hull through it is.
        let under = Aabb::new(Vec3::new(-1.0, -9.0, -1.0), Vec3::new(1.0, -1.0, 1.0));
        let hull = Aabb::new(Vec3::new(-1.0, -9.0, -1.0), Vec3::new(1.0, 6.0, 1.0));
        assert!(!r.above(&under) && r.above(&hull));
    }

    #[test]
    fn no_reflection_from_at_or_under_the_sea() {
        let cam = Camera::look_at(Vec3::new(0.0, -3.0, 0.0), Vec3::NEG_Z, 0.8, 0.1, 100.0);
        assert!(ReflectionView::new(&cam, 1.5, 0.0).is_none());
        assert!(ReflectionView::new(&cam, 1.5, -3.0).is_none());
        assert!(ReflectionView::new(&cam, 1.5, -3.5).is_some());
    }
}
