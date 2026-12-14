//! Eyes: the heads' `EyeBall` controllers (`notes/formats/controllers/dat-cameras.md`,
//! "EyeBall") and the aim of the eye nodes at a target. The data's only target is the
//! player's eye (`EyeballSetTarget CrtCamera`), which never feeds the crew (the camera does
//! not affect the world): the figures' eyes look ahead, and nothing aims them yet.
//!
//! Every head of the three sets has two eye nodes (`<…_Eye01_L>`, `<…_Eye01_R>`) with
//! `UpLimit` 7, `DownLimit` 7, `RightLeftLimit` 18 and `TargetToTarget` 0.4. *Our reading*:
//! the limits are degrees of the eye's turn from looking straight ahead, `TargetToTarget`
//! the seconds the eyes take to move from one target to another.

use glam::{Mat4, Quat, Vec2, Vec3};
use opensh_formats::controllers::{self, Value};
use opensh_formats::scene::Scene;

use crate::anim::binding_key;

/// Controller class of an eye.
pub const EYE_CONTROLLER_CLASS: &str = "EyeBall";

/// One eye of a head (an `EyeBall` controller on its node).
#[derive(Debug, Clone, PartialEq)]
pub struct EyeBall {
    /// The eye node's binding name (`OFF_Eye01_L`).
    pub node: String,
    /// Most the eye turns up (`UpLimit`; radians).
    pub up: f32,
    /// Most the eye turns down (`DownLimit`; radians).
    pub down: f32,
    /// Most the eye turns to either side (`RightLeftLimit`; radians).
    pub side: f32,
    /// Seconds from one target to another (`TargetToTarget`).
    pub shift: f32,
}

impl EyeBall {
    /// The eyes of a head file's scene.
    pub fn of_scene(scene: &Scene) -> Vec<EyeBall> {
        scene
            .controllers
            .iter()
            .filter(|c| c.class == EYE_CONTROLLER_CLASS)
            .filter_map(|c| {
                let node = binding_key(scene.name(c.target)?).to_string();
                let body = controllers::decode(c).ok()?;
                let tree = body.tree()?;
                let f = |k: &str| {
                    tree.get(k)
                        .and_then(Value::as_f32)
                        .filter(|v| v.is_finite() && *v >= 0.0)
                        .unwrap_or(0.0)
                };
                Some(EyeBall {
                    node,
                    up: f("UpLimit").to_radians(),
                    down: f("DownLimit").to_radians(),
                    side: f("RightLeftLimit").to_radians(),
                    shift: f("TargetToTarget"),
                })
            })
            .collect()
    }

    /// The gaze within the eye's limits (x: turn to the left, y: up; radians).
    pub fn clamp(&self, gaze: Vec2) -> Vec2 {
        Vec2::new(
            gaze.x.clamp(-self.side, self.side),
            gaze.y.clamp(-self.down, self.up),
        )
    }

    /// Fastest gaze change (radians per second): across the full side-to-side range in
    /// [`EyeBall::shift`] seconds.
    pub fn rate(&self) -> f32 {
        if self.shift > 0.0 {
            2.0 * self.side.max(self.up) / self.shift
        } else {
            f32::INFINITY
        }
    }
}

/// The gaze (x: turn about `up` to the left, y: up) from an eye at `eye` whose head looks
/// along `forward` to a point `target` (all in one space; `forward` and `up` unit length,
/// at right angles). `None` when the target is at the eye.
pub fn gaze_to(eye: Vec3, forward: Vec3, up: Vec3, target: Vec3) -> Option<Vec2> {
    let d = (target - eye).try_normalize()?;
    let flat = (d - up * d.dot(up)).try_normalize().unwrap_or(forward);
    let yaw = up.dot(forward.cross(flat)).atan2(forward.dot(flat));
    let pitch = d.dot(up).clamp(-1.0, 1.0).asin();
    Some(Vec2::new(yaw, pitch))
}

/// The world transform of an eye turned by `gaze` (see [`gaze_to`]) about its own centre.
pub fn turned(world: Mat4, forward: Vec3, up: Vec3, gaze: Vec2) -> Mat4 {
    let at = world.w_axis.truncate();
    let side = forward.cross(up);
    let r = Quat::from_axis_angle(up, gaze.x) * Quat::from_axis_angle(side, gaze.y);
    Mat4::from_translation(at) * Mat4::from_quat(r) * Mat4::from_translation(-at) * world
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gaze_turns_to_the_target_within_limits() {
        let eye = EyeBall {
            node: "E".into(),
            up: 7f32.to_radians(),
            down: 7f32.to_radians(),
            side: 18f32.to_radians(),
            shift: 0.4,
        };
        // Head looks along −Z, up +Y; a target ahead, to the left and above.
        let g = gaze_to(Vec3::ZERO, Vec3::NEG_Z, Vec3::Y, Vec3::new(-1.0, 1.0, -1.0)).unwrap();
        assert!(g.x > 0.0 && g.y > 0.0, "{g}");
        let c = eye.clamp(g);
        assert!((c.x - eye.side).abs() < 1e-6 && (c.y - eye.up).abs() < 1e-6);
        // Turning by the gaze points the forward axis at a target within the limits.
        let small = gaze_to(
            Vec3::ZERO,
            Vec3::NEG_Z,
            Vec3::Y,
            Vec3::new(-0.1, 0.05, -1.0),
        )
        .unwrap();
        let m = turned(Mat4::IDENTITY, Vec3::NEG_Z, Vec3::Y, small);
        let f = m.transform_vector3(Vec3::NEG_Z);
        let want = Vec3::new(-0.1, 0.05, -1.0).normalize();
        assert!(f.distance(want) < 1e-3, "{f} vs {want}");
        assert!((eye.rate() - 2.0 * 18f32.to_radians() / 0.4).abs() < 1e-4);
    }
}
