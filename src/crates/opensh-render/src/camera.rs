//! Cameras: perspective projection with reverse-Z, orbit helper and bounding-box framing.
//!
//! Conventions (`documentation/rendering/frame.md`, "Camera"): engine frame (ADR 0011); a camera
//! looks along its local −Z with +Y up. Projections are **reverse-Z** (near plane → depth 1,
//! far plane → depth 0) with a 32-bit float depth buffer and a `Greater` depth test, which
//! gives nearly uniform precision over large view distances (open sea). The vertical field
//! of view is fixed and the horizontal one follows the aspect ratio (Hor+, ADR 0008).

use glam::{Mat4, Quat, Vec3};

use crate::bounds::Aabb;

#[cfg(test)]
mod tests;

/// Default vertical field of view (radians), 50°.
pub const DEFAULT_FOV_Y: f32 = 50.0 * std::f32::consts::PI / 180.0;

/// A perspective camera.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
    /// Eye position (world, metres).
    pub position: Vec3,
    /// Orientation; the camera looks along `rotation * -Z` with up `rotation * +Y`.
    pub rotation: Quat,
    /// Vertical field of view in radians.
    pub fov_y: f32,
    /// Near plane distance (> 0).
    pub near: f32,
    /// Far plane distance (> near).
    pub far: f32,
}

impl Camera {
    /// Camera at `eye` looking at `target`, with world +Y as up (falls back to +Z when looking
    /// straight up or down).
    pub fn look_at(eye: Vec3, target: Vec3, fov_y: f32, near: f32, far: f32) -> Self {
        let forward = (target - eye).try_normalize().unwrap_or(Vec3::NEG_Z);
        let up = if forward.cross(Vec3::Y).length_squared() < 1e-8 {
            Vec3::Z
        } else {
            Vec3::Y
        };
        let rotation = glam::camera::model::look_to_quat(forward, up, Vec3::NEG_Z, Vec3::Y);
        Self {
            position: eye,
            rotation,
            fov_y,
            near,
            far,
        }
    }

    /// Unit view direction.
    pub fn forward(&self) -> Vec3 {
        self.rotation * Vec3::NEG_Z
    }

    /// World → view matrix.
    pub fn view(&self) -> Mat4 {
        Mat4::from_rotation_translation(self.rotation, self.position).inverse()
    }

    /// View → clip matrix, reverse-Z (depth 1 at `near`, 0 at `far`), for `aspect` =
    /// width / height.
    pub fn projection(&self, aspect: f32) -> Mat4 {
        // Swapping near and far in a standard [0, 1] projection yields reverse-Z.
        glam::camera::rh::proj::directx::perspective(
            self.fov_y,
            aspect.max(1e-6),
            self.far,
            self.near,
        )
    }

    /// World → clip matrix.
    pub fn view_projection(&self, aspect: f32) -> Mat4 {
        self.projection(aspect) * self.view()
    }

    /// Unit world direction of the ray from the eye through a screen point in normalised
    /// device coordinates (x right, y up, both −1..1) at `aspect` = width / height: what
    /// the mouse points at.
    pub fn ray(&self, ndc_x: f32, ndc_y: f32, aspect: f32) -> Vec3 {
        let t = (self.fov_y * 0.5).tan();
        let local = Vec3::new(ndc_x * t * aspect.max(1e-6), ndc_y * t, -1.0);
        (self.rotation * local).normalize()
    }
}

/// An orbit around a target point: what the viewer's mouse controls manipulate.
///
/// `yaw` rotates around +Y (0 = camera on the +Z side of the target looking towards −Z,
/// positive = counter-clockwise seen from above, i.e. towards +X); `pitch` is the elevation
/// above the horizontal plane (positive = camera above the target looking down).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Orbit {
    /// Point looked at.
    pub target: Vec3,
    /// Azimuth in radians.
    pub yaw: f32,
    /// Elevation in radians, clamped to ±89° when converted.
    pub pitch: f32,
    /// Distance from the target in metres.
    pub distance: f32,
    /// Vertical field of view in radians.
    pub fov_y: f32,
}

/// Largest pitch magnitude (radians) an orbit camera uses.
pub const MAX_PITCH: f32 = 89.0 * std::f32::consts::PI / 180.0;

impl Orbit {
    /// Orbit around the centre of `bounds` at the smallest distance at which all eight box
    /// corners are inside the view at `aspect` (width / height), plus a 5 % margin.
    pub fn frame(bounds: Aabb, yaw: f32, pitch: f32, fov_y: f32, aspect: f32) -> Self {
        let mut orbit = Self {
            target: if bounds.is_empty() {
                Vec3::ZERO
            } else {
                bounds.center()
            },
            yaw,
            pitch,
            distance: 1.0,
            fov_y,
        };
        if bounds.is_empty() {
            return orbit;
        }
        // Camera basis for this yaw/pitch; `back` points from the target to the eye.
        let back = (orbit.eye() - orbit.target).normalize();
        let right = Vec3::Y.cross(back).try_normalize().unwrap_or(Vec3::X);
        let up = back.cross(right);
        let tan_y = (fov_y * 0.5).tan();
        let tan_x = tan_y * aspect;
        let half = (bounds.max - bounds.min) * 0.5;
        let mut distance = 1e-3f32;
        for i in 0..8 {
            let p = Vec3::new(
                if i & 1 == 0 { -half.x } else { half.x },
                if i & 2 == 0 { -half.y } else { half.y },
                if i & 4 == 0 { -half.z } else { half.z },
            ) * 1.05;
            // Depth of the corner from the eye is `distance - p·back`; it must satisfy
            // |p·right| <= depth·tan_x and |p·up| <= depth·tan_y.
            let need = (p.dot(right).abs() / tan_x).max(p.dot(up).abs() / tan_y) + p.dot(back);
            distance = distance.max(need);
        }
        orbit.distance = distance;
        orbit
    }

    /// Rotates by `d_yaw` and `d_pitch` radians (pitch stays within ±[`MAX_PITCH`]).
    pub fn rotate(&mut self, d_yaw: f32, d_pitch: f32) {
        self.yaw = (self.yaw + d_yaw).rem_euclid(std::f32::consts::TAU);
        self.pitch = (self.pitch + d_pitch).clamp(-MAX_PITCH, MAX_PITCH);
    }

    /// A mouse drag of `dx`, `dy` pixels (screen: right and down positive) at `rad_per_px`.
    /// Never inverted: the view turns the way the mouse moves. Dragging right swings the
    /// eye so the view pans right (the view's bearing is `-yaw`); dragging up lowers the eye
    /// so the view tilts up.
    pub fn drag(&mut self, dx: f32, dy: f32, rad_per_px: f32) {
        self.rotate(-dx * rad_per_px, dy * rad_per_px);
    }

    /// Multiplies the distance by `factor` (clamped to a small positive minimum).
    pub fn zoom(&mut self, factor: f32) {
        self.distance = (self.distance * factor).max(0.05);
    }

    /// Eye position.
    pub fn eye(&self) -> Vec3 {
        let pitch = self.pitch.clamp(-MAX_PITCH, MAX_PITCH);
        let dir = Vec3::new(
            pitch.cos() * self.yaw.sin(),
            pitch.sin(),
            pitch.cos() * self.yaw.cos(),
        );
        self.target + dir * self.distance
    }

    /// Camera for this orbit. Near/far are derived from the distance and `scene_radius` so
    /// the whole scene stays inside the depth range.
    pub fn camera(&self, scene_radius: f32) -> Camera {
        let near = (self.distance * 0.002).max(0.01);
        let far = (self.distance + 2.0 * scene_radius.max(1.0)).max(near * 2.0);
        Camera::look_at(self.eye(), self.target, self.fov_y, near, far)
    }
}

/// First-person ("fly") camera: a free position with yaw and pitch, no roll.
///
/// `yaw` uses the same sense as [`Orbit::yaw`] (0 = looking towards −Z, positive turns the
/// view towards −X, i.e. counter-clockwise seen from above); `pitch` is positive when looking
/// up, limited to ±[`MAX_PITCH`]. Converting an orbit keeps the exact view
/// ([`FlyCamera::from_orbit`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FlyCamera {
    /// Eye position (world, metres).
    pub position: Vec3,
    /// Heading in radians.
    pub yaw: f32,
    /// Elevation of the view direction in radians (positive = up).
    pub pitch: f32,
    /// Vertical field of view in radians.
    pub fov_y: f32,
}

impl FlyCamera {
    /// The fly camera seeing exactly what `orbit` sees.
    pub fn from_orbit(orbit: &Orbit) -> Self {
        Self {
            position: orbit.eye(),
            yaw: orbit.yaw,
            pitch: -orbit.pitch.clamp(-MAX_PITCH, MAX_PITCH),
            fov_y: orbit.fov_y,
        }
    }

    /// An orbit with the same view, around the point `distance` metres ahead.
    pub fn to_orbit(&self, distance: f32) -> Orbit {
        Orbit {
            target: self.position + self.forward() * distance,
            yaw: self.yaw,
            pitch: -self.pitch,
            distance,
            fov_y: self.fov_y,
        }
    }

    /// Orientation (camera looks along `rotation * -Z`).
    pub fn rotation(&self) -> Quat {
        Quat::from_rotation_y(self.yaw) * Quat::from_rotation_x(self.pitch)
    }

    /// Unit view direction.
    pub fn forward(&self) -> Vec3 {
        self.rotation() * Vec3::NEG_Z
    }

    /// Unit horizontal right vector (independent of pitch).
    pub fn right(&self) -> Vec3 {
        Quat::from_rotation_y(self.yaw) * Vec3::X
    }

    /// Turns by `d_yaw` (positive = left) and `d_pitch` (positive = up) radians.
    pub fn look(&mut self, d_yaw: f32, d_pitch: f32) {
        self.yaw = (self.yaw + d_yaw).rem_euclid(std::f32::consts::TAU);
        self.pitch = (self.pitch + d_pitch).clamp(-MAX_PITCH, MAX_PITCH);
    }

    /// Mouse look by `dx`, `dy` pixels (screen: right and down positive) at `rad_per_px`.
    /// Never inverted: dragging left turns the view left, up turns it up.
    pub fn drag(&mut self, dx: f32, dy: f32, rad_per_px: f32) {
        self.look(-dx * rad_per_px, -dy * rad_per_px);
    }

    /// Moves `forward` metres along the view direction, `right` metres along the
    /// horizontal right vector and `up` metres along world +Y.
    pub fn translate(&mut self, forward: f32, right: f32, up: f32) {
        self.position += self.forward() * forward + self.right() * right + Vec3::Y * up;
    }

    /// Camera for this view with the given depth range.
    pub fn camera(&self, near: f32, far: f32) -> Camera {
        Camera {
            position: self.position,
            rotation: self.rotation(),
            fov_y: self.fov_y,
            near,
            far,
        }
    }
}
