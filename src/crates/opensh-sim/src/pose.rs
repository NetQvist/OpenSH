//! A unit's pose as the presentation sees it (mission frame), shared by the game's
//! interpolation, cameras, models, effects and sound: position, heading, pitch and roll,
//! plus the rotation of a pose and model points carried by it (engine frame: bow towards
//! −Z, up +Y).

use glam::{DVec3, Quat, Vec3};

use crate::UnitId;
use crate::snapshot::UnitView;

/// A unit's pose (mission frame), straight from a snapshot or interpolated between two.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UnitPose {
    /// The unit.
    pub id: UnitId,
    /// Position (metres).
    pub position: DVec3,
    /// Compass heading (radians).
    pub heading: f64,
    /// Pitch (radians, bow up positive).
    pub pitch: f64,
    /// Roll (radians, starboard down positive).
    pub roll: f64,
}

impl UnitPose {
    /// The pose of a snapshot unit.
    pub fn of(u: &UnitView) -> Self {
        Self {
            id: u.id,
            position: u.position,
            heading: u.heading,
            pitch: u.pitch,
            roll: u.roll,
        }
    }
}

/// The pose of unit `id` in `poses`, a list in id order (the interpolated poses of a
/// snapshot's units, [`crate::Snapshot::units`]' order): a binary search.
pub fn pose_in(poses: &[UnitPose], id: UnitId) -> Option<&UnitPose> {
    if let Some(p) = poses.get(id.index()).filter(|p| p.id == id) {
        return Some(p);
    }
    poses
        .binary_search_by_key(&id, |p| p.id)
        .ok()
        .map(|k| &poses[k])
}

/// Rotation of a unit pose: heading about +Y (compass sense), then pitch (bow up) and roll
/// (starboard down) about the unit's own axes.
pub fn pose_rotation(heading: f64, pitch: f64, roll: f64) -> Quat {
    Quat::from_rotation_y(-heading as f32)
        * Quat::from_rotation_x(pitch as f32)
        * Quat::from_rotation_z(-roll as f32)
}

/// A model point (model space, engine frame) of a unit at `pose`, in the mission frame.
pub fn pose_point(pose: &UnitPose, local: Vec3) -> DVec3 {
    pose.position + (pose_rotation(pose.heading, pose.pitch, pose.roll) * local).as_dvec3()
}
