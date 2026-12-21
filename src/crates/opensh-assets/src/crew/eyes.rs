//! Eyes: the heads' `EyeBall` controllers (`notes/formats/controllers/dat-cameras.md`,
//! "EyeBall") and the viewer attention that aims them (`documentation/rendering/animation-crew.md`,
//! "Viewer attention").
//!
//! Every head of the three sets has two eye nodes (`<…_Eye01_L>`, `<…_Eye01_R>`) with
//! `UpLimit` 7, `DownLimit` 7, `RightLeftLimit` 18 and `TargetToTarget` 0.4. *Our reading*:
//! the limits are degrees of the eye's turn from looking straight ahead, `TargetToTarget`
//! the seconds the eyes take to move from one target to another.
//!
//! The eyes' target is the viewer (the drawn view's eye) unless the man's graph sent them
//! ahead (`EyeballSetTarget` without a target; `EyeballSetTarget CrtCamera` brings them back
//! to the viewer). The host gives each drawn figure the viewer per drawn frame
//! ([`Viewer`], `CrewSet::attend`); each eye then turns toward it within its limits, easing
//! from one target to the next over `TargetToTarget` ([`Attention::ease`]). The same input
//! says whether the viewer looks at the man ([`Viewer::looks_at`]: the graphs' `Camera`
//! condition). Presentation only: never part of the crew's recorded cues, so the game, its
//! saves and replays never depend on it.

use glam::{Mat4, Quat, Vec2, Vec3};
use opensh_formats::controllers::{self, Value};
use opensh_formats::scene::Scene;

use crate::anim::binding_key;

/// Controller class of an eye.
pub const EYE_CONTROLLER_CLASS: &str = "EyeBall";

/// The viewer looks at a man whose head is within this angle of the view's axis (degrees;
/// *ours*).
pub const LOOK_AT_DEGREES: f32 = 15.0;
/// ... and within this distance of the viewer's eye (m; *ours*).
pub const LOOK_AT_RANGE: f32 = 5.0;
/// How long after the drawn frame that saw it "looked at" holds for the man's ticks (s;
/// *ours*): a crew brought up to the game's time after a while undrawn (another room, the
/// boat dived) is not looked at meanwhile ([`Attention::expire`]).
pub const LOOKED_AT_HOLD: f64 = 0.5;

/// Where the eyes look (`EyeballSetTarget`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EyeTarget {
    /// The viewer (`CrtCamera`; every head's start).
    #[default]
    Viewer,
    /// Straight ahead (`EyeballSetTarget` without a target).
    Ahead,
}

impl EyeTarget {
    /// The target an `EyeballSetTarget` argument names: the viewer for `CrtCamera` (any
    /// name with `camera` in it), else ahead.
    pub fn of_arg(arg: &str) -> EyeTarget {
        if arg.to_ascii_lowercase().contains("camera") {
            EyeTarget::Viewer
        } else {
            EyeTarget::Ahead
        }
    }
}

/// The drawn view's eye as a figure sees it: its position and view direction in the
/// figure's socket space (up −Z; the figure faces −Y at no turn).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Viewer {
    /// The view's eye.
    pub eye: Vec3,
    /// The view's direction (unit length).
    pub forward: Vec3,
}

impl Viewer {
    /// The viewer of a view with its eye at `eye` looking along `forward` (both world space)
    /// for a figure whose socket is at `socket` (socket space → world); `None` for a
    /// degenerate transform or direction.
    pub fn in_socket(socket: Mat4, eye: Vec3, forward: Vec3) -> Option<Viewer> {
        let inv = socket.inverse();
        if !inv.is_finite() {
            return None;
        }
        let eye = inv.transform_point3(eye);
        let forward = inv.transform_vector3(forward).try_normalize()?;
        eye.is_finite().then_some(Viewer { eye, forward })
    }

    /// Whether the viewer looks at a man whose head is at `head` (same space): within
    /// [`LOOK_AT_RANGE`] of the eye and [`LOOK_AT_DEGREES`] of the view's axis.
    pub fn looks_at(&self, head: Vec3) -> bool {
        let d = head - self.eye;
        let len = d.length();
        if !len.is_finite() || len > LOOK_AT_RANGE {
            return false;
        }
        len < 1e-4 || d.dot(self.forward) / len >= LOOK_AT_DEGREES.to_radians().cos()
    }
}

/// A figure's viewer attention: whether the viewer looks at him, the eyes' target from his
/// graph and the eyes' gaze now. Presentation state, set per drawn frame.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Attention {
    /// The viewer looks at the man ([`Viewer::looks_at`]; the graphs' `Camera on`).
    pub looked_at: bool,
    /// Where his graph sends the eyes (`EyeballSetTarget`).
    pub target: EyeTarget,
    /// Each eye's gaze now (x: turn to the left, y: up; radians), in the figure's eye order.
    gaze: Vec<Vec2>,
    /// The gaze the eyes left their last target with.
    from: Vec<Vec2>,
    /// Game time the eyes left their last target; `None` before the first frame.
    since: Option<f64>,
    /// The eyes aim at the viewer (else ahead).
    aiming: bool,
    /// Game time of the last drawn frame that set [`Self::looked_at`] ([`Self::see`]).
    seen: Option<f64>,
}

impl Attention {
    /// Sets whether the viewer looks at the man in the drawn frame at game time `time`.
    pub fn see(&mut self, time: f64, looked_at: bool) {
        self.looked_at = looked_at;
        self.seen = time.is_finite().then_some(time);
    }

    /// Forgets "looked at" for a tick at game time `time` more than [`LOOKED_AT_HOLD`]
    /// after the drawn frame that saw it (the man was not drawn meanwhile).
    pub fn expire(&mut self, time: f64) {
        let fresh = self
            .seen
            .is_some_and(|s| (time - s).is_finite() && time - s <= LOOKED_AT_HOLD);
        if !fresh {
            self.looked_at = false;
        }
    }

    /// Each eye's gaze now (empty before the first frame; [`Self::ease`]).
    pub fn gaze(&self) -> &[Vec2] {
        &self.gaze
    }

    /// Moves the eyes on to game time `time`: `aiming` says whether they aim at the viewer
    /// (else ahead), `aims` gives per eye the gaze that target asks (within the eye's limits)
    /// and the eye's `TargetToTarget` seconds. When the target changes the eyes move from
    /// where they are to the new aim over those seconds (linearly, *ours*); while it stays
    /// they follow it.
    pub fn ease(&mut self, time: f64, aiming: bool, aims: &[(Vec2, f32)]) {
        if self.gaze.len() != aims.len() {
            self.gaze = vec![Vec2::ZERO; aims.len()];
            self.from = self.gaze.clone();
            self.since = None;
        }
        let time = if time.is_finite() { time } else { 0.0 };
        match self.since {
            Some(t) if aiming == self.aiming && time >= t => {}
            // A new target, the first frame, or time gone back (a replay seek): the move
            // starts from where the eyes are.
            _ => {
                self.from = self.gaze.clone();
                self.since = Some(time);
                self.aiming = aiming;
            }
        }
        let elapsed = (time - self.since.unwrap_or(time)) as f32;
        for ((g, from), &(aim, shift)) in self.gaze.iter_mut().zip(&self.from).zip(aims) {
            let w = if shift > 0.0 {
                (elapsed / shift).clamp(0.0, 1.0)
            } else {
                1.0
            };
            *g = from.lerp(aim, w);
        }
    }
}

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
    turn_about(world.w_axis.truncate(), forward, up, gaze) * world
}

/// The turn by `gaze` (see [`gaze_to`]) about the point `at`, for an eye looking along
/// `forward` with `up` (unit length, at right angles): applied before an eye's transform.
pub fn turn_about(at: Vec3, forward: Vec3, up: Vec3, gaze: Vec2) -> Mat4 {
    let side = forward.cross(up);
    let r = Quat::from_axis_angle(up, gaze.x) * Quat::from_axis_angle(side, gaze.y);
    Mat4::from_translation(at) * Mat4::from_quat(r) * Mat4::from_translation(-at)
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
    #[test]
    fn the_eyes_ease_between_targets_over_target_to_target() {
        let aim = Vec2::new(0.2, -0.1);
        let mut a = Attention::default();
        // First frame aiming at the viewer: from ahead, a quarter of the way after 0.1 s.
        a.ease(10.0, true, &[(aim, 0.4), (aim, 0.4)]);
        assert_eq!(a.gaze(), [Vec2::ZERO; 2]);
        a.ease(10.1, true, &[(aim, 0.4), (aim, 0.4)]);
        assert!(a.gaze()[0].distance(aim * 0.25) < 1e-5, "{:?}", a.gaze());
        a.ease(10.4, true, &[(aim, 0.4), (aim, 0.4)]);
        assert!(a.gaze()[1].distance(aim) < 1e-5);
        // The viewer moves: the eyes follow at once (the same target).
        let moved = Vec2::new(-0.1, 0.05);
        a.ease(10.45, true, &[(moved, 0.4), (moved, 0.4)]);
        assert!(a.gaze()[0].distance(moved) < 1e-5);
        // Sent ahead: back to straight ahead over 0.4 s from where they were.
        a.ease(11.0, false, &[(Vec2::ZERO, 0.4), (Vec2::ZERO, 0.4)]);
        assert!(a.gaze()[0].distance(moved) < 1e-5);
        a.ease(11.2, false, &[(Vec2::ZERO, 0.4), (Vec2::ZERO, 0.4)]);
        assert!(a.gaze()[0].distance(moved * 0.5) < 1e-5);
        a.ease(11.4, false, &[(Vec2::ZERO, 0.4), (Vec2::ZERO, 0.4)]);
        assert_eq!(a.gaze()[0], Vec2::ZERO);
    }

    #[test]
    fn looked_at_lapses_when_the_man_is_not_drawn() {
        let mut a = Attention::default();
        a.see(10.0, true);
        // The ticks up to the next drawn frame keep it.
        a.expire(10.0 + LOOKED_AT_HOLD);
        assert!(a.looked_at);
        // A catch-up after a while undrawn does not.
        a.expire(10.0 + LOOKED_AT_HOLD + 0.1);
        assert!(!a.looked_at);
        a.see(12.0, true);
        a.expire(f64::NAN);
        assert!(!a.looked_at);
    }

    #[test]
    fn the_viewer_looks_at_a_man_near_the_view_axis() {
        let v = Viewer {
            eye: Vec3::ZERO,
            forward: Vec3::NEG_Y,
        };
        assert!(v.looks_at(Vec3::new(0.0, -3.0, 0.0)));
        // 10° off at 4 m: looked at; 20° off: not; 6 m away on the axis: not.
        let off = |deg: f32, d: f32| {
            let a = deg.to_radians();
            Vec3::new(a.sin(), -a.cos(), 0.0) * d
        };
        assert!(v.looks_at(off(10.0, 4.0)));
        assert!(!v.looks_at(off(20.0, 4.0)));
        assert!(!v.looks_at(Vec3::new(0.0, -6.0, 0.0)));
        // Into a socket's space: a socket 2 m along +X sees the eye 2 m along its −X.
        let socket = Mat4::from_translation(Vec3::X * 2.0);
        let s = Viewer::in_socket(socket, Vec3::ZERO, Vec3::X).unwrap();
        assert!(s.eye.distance(Vec3::NEG_X * 2.0) < 1e-6 && s.looks_at(Vec3::ZERO));
        assert_eq!(EyeTarget::of_arg("CrtCamera"), EyeTarget::Viewer);
        assert_eq!(EyeTarget::of_arg(""), EyeTarget::Ahead);
    }
}
