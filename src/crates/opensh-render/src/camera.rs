//! Cameras: perspective projection with reverse-Z, orbit helper and bounding-box framing.
//!
//! Conventions (`documentation/rendering/frame.md`, "Camera"): engine frame (ADR 0011); a camera
//! looks along its local −Z with +Y up. Projections are **reverse-Z** (near plane → depth 1,
//! far plane → depth 0) with a 32-bit float depth buffer and a `Greater` depth test, which
//! gives nearly uniform precision over large view distances (open sea). The vertical field
//! of view is fixed and the horizontal one follows the aspect ratio (Hor+, ADR 0008).

use glam::{Mat4, Quat, Vec3};

use crate::bounds::Aabb;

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

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec4;

    #[test]
    fn fly_matches_orbit_and_moves() {
        let orbit = Orbit {
            target: Vec3::new(1.0, 2.0, 3.0),
            yaw: 0.7,
            pitch: 0.4,
            distance: 10.0,
            fov_y: DEFAULT_FOV_Y,
        };
        let a = orbit.camera(5.0);
        let mut fly = FlyCamera::from_orbit(&orbit);
        let b = fly.camera(a.near, a.far);
        assert!(approx(a.position, b.position));
        assert!(approx(a.forward(), b.forward()));
        assert!(approx(a.rotation * Vec3::Y, b.rotation * Vec3::Y));
        let back = fly.to_orbit(10.0);
        assert!(approx(back.target, orbit.target));
        // Yaw 0, level: forward is −Z, right is +X; positive yaw turns left (towards −X).
        fly.yaw = 0.0;
        fly.pitch = 0.0;
        fly.position = Vec3::ZERO;
        fly.translate(2.0, 3.0, 1.0);
        assert!(approx(fly.position, Vec3::new(3.0, 1.0, -2.0)));
        fly.look(0.1, 0.0);
        assert!(fly.forward().x < 0.0);
        fly.look(0.0, 10.0);
        assert_eq!(fly.pitch, MAX_PITCH);
    }

    #[test]
    fn ray_projects_back_to_its_screen_point() {
        let c = Camera::look_at(Vec3::new(1.0, 2.0, 5.0), Vec3::ZERO, 0.8, 0.1, 100.0);
        assert!(approx(c.ray(0.0, 0.0, 1.5), c.forward()));
        let p = c.position + c.ray(0.4, -0.3, 1.5) * 10.0;
        let clip = c.view_projection(1.5) * p.extend(1.0);
        assert!((clip.x / clip.w - 0.4).abs() < 1e-4);
        assert!((clip.y / clip.w + 0.3).abs() < 1e-4);
    }

    fn approx(a: Vec3, b: Vec3) -> bool {
        (a - b).abs().max_element() < 1e-4
    }

    #[test]
    fn look_at_orientation() {
        let c = Camera::look_at(
            Vec3::new(0.0, 0.0, 5.0),
            Vec3::ZERO,
            DEFAULT_FOV_Y,
            0.1,
            100.0,
        );
        assert!(approx(c.forward(), Vec3::NEG_Z));
        assert!(approx(c.rotation * Vec3::Y, Vec3::Y));
        let c = Camera::look_at(
            Vec3::new(5.0, 0.0, 0.0),
            Vec3::ZERO,
            DEFAULT_FOV_Y,
            0.1,
            100.0,
        );
        assert!(approx(c.forward(), Vec3::NEG_X));
        // Straight down still gives a valid orientation.
        let c = Camera::look_at(
            Vec3::new(0.0, 5.0, 0.0),
            Vec3::ZERO,
            DEFAULT_FOV_Y,
            0.1,
            100.0,
        );
        assert!(approx(c.forward(), Vec3::NEG_Y));
    }

    #[test]
    fn reverse_z_depth() {
        let c = Camera::look_at(Vec3::ZERO, Vec3::NEG_Z, DEFAULT_FOV_Y, 0.5, 100.0);
        let vp = c.view_projection(16.0 / 9.0);
        let depth = |z: f32| {
            let p = vp * Vec4::new(0.0, 0.0, z, 1.0);
            p.z / p.w
        };
        assert!((depth(-0.5) - 1.0).abs() < 1e-5, "near → 1");
        assert!(depth(-100.0).abs() < 1e-5, "far → 0");
        assert!(depth(-1.0) > depth(-2.0), "closer is greater");
    }

    #[test]
    fn right_is_positive_x_on_screen() {
        let c = Camera::look_at(
            Vec3::new(0.0, 0.0, 5.0),
            Vec3::ZERO,
            DEFAULT_FOV_Y,
            0.1,
            100.0,
        );
        let p = c.view_projection(1.0) * Vec4::new(1.0, 1.0, 0.0, 1.0);
        assert!(p.x / p.w > 0.0 && p.y / p.w > 0.0);
    }

    #[test]
    fn orbit_yaw_and_pitch() {
        let o = Orbit {
            target: Vec3::ZERO,
            yaw: 0.0,
            pitch: 0.0,
            distance: 2.0,
            fov_y: DEFAULT_FOV_Y,
        };
        assert!(approx(o.eye(), Vec3::new(0.0, 0.0, 2.0)));
        let o = Orbit {
            yaw: std::f32::consts::FRAC_PI_2,
            ..o
        };
        assert!(approx(o.eye(), Vec3::new(2.0, 0.0, 0.0)));
        let o = Orbit {
            pitch: std::f32::consts::FRAC_PI_2,
            ..o
        };
        assert!(
            o.eye().y > 1.99 && o.eye().y < 2.0,
            "pitch clamped below 90°"
        );
    }

    #[test]
    fn rotate_and_zoom_clamp() {
        let mut o = Orbit {
            target: Vec3::ZERO,
            yaw: 0.0,
            pitch: 0.0,
            distance: 2.0,
            fov_y: DEFAULT_FOV_Y,
        };
        o.rotate(-1.0, 10.0);
        assert!(o.yaw > 0.0 && o.pitch == MAX_PITCH);
        o.zoom(0.0);
        assert_eq!(o.distance, 0.05);
    }

    #[test]
    fn orbit_drag_pans_the_view_with_the_mouse() {
        let o = Orbit {
            target: Vec3::ZERO,
            yaw: 0.3,
            pitch: 0.2,
            distance: 10.0,
            fov_y: DEFAULT_FOV_Y,
        };
        let forward = |o: &Orbit| (o.target - o.eye()).normalize();
        // Looking from above: a turn to the left is anticlockwise (right × forward up).
        let f0 = forward(&o);
        let mut left = o;
        left.drag(-20.0, 0.0, 0.01);
        assert!(f0.cross(forward(&left)).y > 0.0, "left drag pans left");
        let mut right = o;
        right.drag(20.0, 0.0, 0.01);
        assert!(f0.cross(forward(&right)).y < 0.0, "right drag pans right");
        let mut up = o;
        up.drag(0.0, -20.0, 0.01);
        assert!(forward(&up).y > f0.y, "up drag looks up");
        // The fly camera alike.
        let fly = FlyCamera::from_orbit(&o);
        let f0 = fly.forward();
        let mut left = fly;
        left.drag(-20.0, 0.0, 0.01);
        assert!(
            f0.cross(left.forward()).y > 0.0,
            "fly: left drag turns left"
        );
        let mut up = fly;
        up.drag(0.0, -20.0, 0.01);
        assert!(up.forward().y > f0.y, "fly: up drag looks up");
    }

    #[test]
    fn framing_fits_sphere() {
        let b = Aabb::new(Vec3::splat(-1.0), Vec3::splat(1.0));
        let r = b.radius();
        for aspect in [4.0 / 3.0, 16.0 / 9.0, 21.0 / 9.0, 0.5] {
            let o = Orbit::frame(b, 0.3, 0.4, DEFAULT_FOV_Y, aspect);
            let cam = o.camera(r);
            let vp = cam.view_projection(aspect);
            // Corners of the box project inside the viewport and depth range.
            for i in 0..8 {
                let c = Vec3::new(
                    if i & 1 == 0 { -1.0 } else { 1.0 },
                    if i & 2 == 0 { -1.0 } else { 1.0 },
                    if i & 4 == 0 { -1.0 } else { 1.0 },
                );
                let p = vp * c.extend(1.0);
                let n = p.truncate() / p.w;
                assert!(n.x.abs() <= 1.0 && n.y.abs() <= 1.0, "{aspect}: {n}");
                assert!(n.z > 0.0 && n.z < 1.0);
            }
        }
    }
}
