//! Axis-aligned bounding boxes (engine frame, ADR 0011).

use glam::{Mat4, Vec3};

/// Axis-aligned bounding box. The empty box has `min > max` and is the identity of
/// [`Aabb::union`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Aabb {
    /// Minimum corner.
    pub min: Vec3,
    /// Maximum corner.
    pub max: Vec3,
}

impl Aabb {
    /// The empty box.
    pub const EMPTY: Aabb = Aabb {
        min: Vec3::splat(f32::INFINITY),
        max: Vec3::splat(f32::NEG_INFINITY),
    };

    /// Box spanning two corners (in any order).
    pub fn new(a: Vec3, b: Vec3) -> Self {
        Self {
            min: a.min(b),
            max: a.max(b),
        }
    }

    /// Smallest box containing all points (empty for no points).
    pub fn from_points(points: impl IntoIterator<Item = Vec3>) -> Self {
        points.into_iter().fold(Self::EMPTY, |b, p| Self {
            min: b.min.min(p),
            max: b.max.max(p),
        })
    }

    /// `true` if the box contains no point.
    pub fn is_empty(&self) -> bool {
        self.min.cmpgt(self.max).any()
    }

    /// Smallest box containing both.
    pub fn union(self, other: Aabb) -> Aabb {
        Self {
            min: self.min.min(other.min),
            max: self.max.max(other.max),
        }
    }

    /// Centre point (undefined for the empty box).
    pub fn center(&self) -> Vec3 {
        (self.min + self.max) * 0.5
    }

    /// Radius of the bounding sphere around [`Aabb::center`].
    pub fn radius(&self) -> f32 {
        if self.is_empty() {
            0.0
        } else {
            (self.max - self.min).length() * 0.5
        }
    }

    /// Box containing the eight transformed corners.
    pub fn transformed(&self, m: Mat4) -> Aabb {
        if self.is_empty() {
            return *self;
        }
        Self::from_points((0..8).map(|i| {
            let c = Vec3::new(
                if i & 1 == 0 { self.min.x } else { self.max.x },
                if i & 2 == 0 { self.min.y } else { self.max.y },
                if i & 4 == 0 { self.min.z } else { self.max.z },
            );
            m.transform_point3(c)
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_and_union() {
        assert!(Aabb::EMPTY.is_empty());
        let a = Aabb::new(Vec3::ONE, Vec3::ZERO);
        assert!(!a.is_empty());
        assert_eq!(Aabb::EMPTY.union(a), a);
        assert_eq!(a.center(), Vec3::splat(0.5));
        assert!((a.radius() - 3f32.sqrt() / 2.0).abs() < 1e-6);
    }

    #[test]
    fn transformed_rotation() {
        let a = Aabb::new(Vec3::ZERO, Vec3::new(2.0, 1.0, 1.0));
        let r = a.transformed(Mat4::from_rotation_y(std::f32::consts::FRAC_PI_2));
        assert!((r.min - Vec3::new(0.0, 0.0, -2.0)).abs().max_element() < 1e-5);
        assert!((r.max - Vec3::new(1.0, 1.0, 0.0)).abs().max_element() < 1e-5);
    }
}
