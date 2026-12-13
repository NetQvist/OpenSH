//! Torpedo-tube doors that open and close with the simulation (`documentation/rendering/moving-parts.md`,
//! "Torpedo-tube doors"; data: `notes/formats/dat/unit-assembly.md`, "Torpedo-tube doors").
//!
//! The doors and their tracks come from the model ([`opensh_assets::doors`]: the unit's
//! `.sim` names each tube's shutter and cap, the `.dat` keys their motion). Each frame a
//! tube's door is posed at the share the simulation has it open (`UnitView::tube_doors`,
//! moving at `opensh_sim::weapons::DOOR_SECONDS`): that share of the clip's 5 s, so the
//! shutter in the hull turns away first and the cap behind it opens in the last two
//! seconds; closing runs the clip backwards. Everything under a door node moves with it.
//! [`World::draw_list`](super::World::draw_list) moves the scene instances, like the
//! control surfaces.

use std::ops::Range;

use glam::{Mat4, Vec3};
use opensh_assets::{DoorLeaf, Model, TubeDoor};
use opensh_render::DrawInstance;
use opensh_sim::snapshot::UnitView;

use super::World;

/// The door of one tube of a loaded model, ready to pose.
#[derive(Debug, Clone, PartialEq)]
pub struct DoorRig {
    /// Tube index (the simulation's tube order).
    pub tube: usize,
    /// The tube points aft.
    pub stern: bool,
    /// The tube mouth (model space): where a torpedo leaves.
    pub mouth: Vec3,
    /// The way it leaves (model space, unit).
    pub axis: Vec3,
    /// The door's clip length (s).
    duration: f32,
    /// Each moving part and the scene instances that move with it.
    leaves: Vec<(DoorLeaf, Vec<usize>)>,
}

impl DoorRig {
    /// The tube doors of a model; `parts` are the scene instances of each model part
    /// (`SceneImporter::add_model`). A leaf without drawn parts is dropped.
    pub fn of(model: &Model, doors: Vec<TubeDoor>, parts: &[Range<usize>]) -> Vec<DoorRig> {
        doors
            .into_iter()
            .map(|d| DoorRig {
                tube: d.tube,
                stern: d.stern,
                mouth: d.mouth,
                axis: d.axis,
                duration: d.duration,
                leaves: d
                    .leaves
                    .into_iter()
                    .map(|l| {
                        let instances: Vec<usize> = model
                            .parts
                            .iter()
                            .zip(parts)
                            .filter(|(p, _)| model.is_descendant(p.node, l.node))
                            .flat_map(|(_, r)| r.clone())
                            .collect();
                        (l, instances)
                    })
                    .filter(|(_, i)| !i.is_empty())
                    .collect(),
            })
            .collect()
    }

    /// The model-space motion of each leaf for the door open by `open` (0 shut ..= 1
    /// open), with the instances it moves.
    fn poses(&self, open: f32) -> impl Iterator<Item = (Mat4, &[usize])> {
        let t = f64::from(open.clamp(0.0, 1.0) * self.duration);
        self.leaves
            .iter()
            .map(move |(l, i)| (l.transform(t), i.as_slice()))
    }
}

impl World {
    /// The tube doors of a unit's model (empty without a model or doors).
    pub fn door_rigs(&self, unit: &UnitView) -> &[DoorRig] {
        match self.models.get(&unit.model) {
            Some(Some(m)) => &m.doors,
            _ => &[],
        }
    }

    /// Tube `tube`'s mouth and the way its torpedo leaves (model space), if the unit's
    /// model has that tube's door.
    pub fn tube_mouth(&self, unit: &UnitView, tube: usize) -> Option<(Vec3, Vec3)> {
        self.door_rigs(unit)
            .iter()
            .find(|r| r.tube == tube)
            .map(|r| (r.mouth, r.axis))
    }
}

/// Poses the tube doors of a unit's instances drawn from `first` on (its model's instances
/// in order) by how far each is open (`doors`, tube order); `transform` is the unit's pose.
/// Shut doors are left as drawn.
pub(super) fn pose_instances(
    out: &mut [DrawInstance],
    first: usize,
    rest: &[DrawInstance],
    rigs: &[DoorRig],
    doors: &[f32],
    transform: Mat4,
) {
    for rig in rigs {
        let open = doors.get(rig.tube).copied().unwrap_or(0.0);
        if !is_open(open) {
            continue;
        }
        for (motion, instances) in rig.poses(open) {
            let m = transform * motion;
            for &i in instances {
                if let (Some(d), Some(r)) = (out.get_mut(first + i), rest.get(i)) {
                    d.transform = m * r.transform;
                }
            }
        }
    }
}

/// A door share that moves the doors: a shut door (0, or a rounding hair above it) is
/// left exactly as modelled, flush with the hull.
fn is_open(open: f32) -> bool {
    open.is_finite() && open > SHUT_BELOW
}

/// Shares below this draw the door shut (1/10000 of the travel: well under a pixel).
const SHUT_BELOW: f32 = 1e-4;

#[cfg(test)]
mod tests {
    use glam::Quat;
    use opensh_assets::DoorPart;
    use opensh_assets::anim::{Key, NodeTrack};

    use super::*;

    fn rig() -> DoorRig {
        let mut track = NodeTrack::new("X_Door02_FRU_anim");
        track.rest_translation = Vec3::new(0.0, 0.0, -28.0);
        track.rotations = vec![
            Key {
                time: 0.0,
                value: Quat::IDENTITY,
            },
            Key {
                time: 5.0,
                value: Quat::from_rotation_y(1.5),
            },
        ];
        DoorRig {
            tube: 1,
            stern: false,
            mouth: Vec3::new(0.5, 0.0, -28.0),
            axis: Vec3::NEG_Z,
            duration: 5.0,
            leaves: vec![(
                DoorLeaf {
                    part: DoorPart::Cap,
                    node: 1,
                    parent: Mat4::IDENTITY,
                    track,
                },
                vec![0],
            )],
        }
    }

    #[test]
    fn a_shut_door_is_the_rest_pose() {
        let r = rig();
        for (motion, _) in r.poses(0.0) {
            assert!(motion.abs_diff_eq(Mat4::IDENTITY, 1e-6), "{motion}");
        }
        assert!(!is_open(0.0) && !is_open(1e-6) && !is_open(f32::NAN));
        assert!(is_open(0.01));
    }

    #[test]
    fn doors_follow_the_share_open() {
        let r = rig();
        let at = |open: f32| {
            let (m, i) = r.poses(open).next().unwrap();
            assert_eq!(i, &[0]);
            m.transform_point3(r.mouth)
        };
        // Shut: as drawn.
        assert!((at(0.0) - r.mouth).length() < 1e-5);
        // Open: the cap has swung about its node (0.5 m from it) by the clip's last key.
        let hinge = Vec3::new(0.0, 0.0, -28.0);
        let open = hinge + Quat::from_rotation_y(1.5) * Vec3::X * 0.5;
        assert!((at(1.0) - open).length() < 1e-4, "{}", at(1.0));
        assert!((at(3.0) - open).length() < 1e-4, "clamped");
        // Half open: half way through the clip.
        let mid = hinge + Quat::from_rotation_y(0.75) * Vec3::X * 0.5;
        assert!((at(0.5) - mid).length() < 1e-4, "{}", at(0.5));
    }
}
