//! Radar aerials that turn (`documentation/rendering/moving-parts.md`, "Radar aerials";
//! data: [`opensh_assets::aerials`]).
//!
//! A boat's revolving radar set (the packs' FuMO 30, 61, 64 on the tower mast) turns its
//! antenna to the simulation's beam bearing (`UnitView::radar_aerial`): round once a sweep
//! while it searches, resting on the bearing it focuses on, standing where it stopped when
//! switched off. A ship's aerial with a looping keyframe track turns on its own clock
//! while the ship is afloat ([`super::PropellerPhases::aerial_time`]) and stops when it is
//! lost. Fixed sets (stock's sets, the forward GEMA) do not turn. Everything under the
//! aerial's node moves with it; [`World::draw_list`](super::World::draw_list) moves the
//! scene instances like the gun mounts and masts.

use std::ops::Range;

use glam::Mat4;
use opensh_assets::Model;
use opensh_assets::aerials::{Aerial, AerialDrive};
use opensh_render::DrawInstance;
use opensh_sim::snapshot::UnitView;

/// A turning aerial of a loaded model with the scene instances that turn with it.
#[derive(Debug, Clone, PartialEq)]
pub struct AerialRig {
    aerial: Aerial,
    instances: Vec<usize>,
}

impl AerialRig {
    /// The rigs of a model's aerials; `parts` are the scene instances of each model part
    /// (`SceneImporter::add_model`). An aerial without drawn parts is dropped.
    pub fn of(model: &Model, aerials: Vec<Aerial>, parts: &[Range<usize>]) -> Vec<AerialRig> {
        aerials
            .into_iter()
            .map(|aerial| {
                let instances = model
                    .parts
                    .iter()
                    .zip(parts)
                    .filter(|(p, _)| model.is_descendant(p.node, aerial.node))
                    .flat_map(|(_, r)| r.clone())
                    .collect();
                AerialRig { aerial, instances }
            })
            .filter(|r| !r.instances.is_empty())
            .collect()
    }

    /// The model-space motion for `unit` with the ship clock at `clock` seconds; `None`
    /// leaves the aerial at rest (no beam).
    fn motion(&self, unit: &UnitView, clock: f64) -> Option<Mat4> {
        match self.aerial.drive {
            AerialDrive::Beam => unit.radar_aerial.map(|b| self.aerial.transform(b)),
            AerialDrive::Loop { .. } => Some(self.aerial.transform(clock)),
        }
    }
}

/// Turns the aerials of a unit's instances drawn from `first` on (its model's instances in
/// order); `clock` is the unit's aerial clock, `transform` its pose.
pub(super) fn pose_instances(
    out: &mut [DrawInstance],
    first: usize,
    rest: &[DrawInstance],
    rigs: &[AerialRig],
    unit: &UnitView,
    clock: f64,
    transform: Mat4,
) {
    for rig in rigs {
        let Some(motion) = rig.motion(unit, clock) else {
            continue;
        };
        let m = transform * motion;
        for &i in &rig.instances {
            if let (Some(d), Some(r)) = (out.get_mut(first + i), rest.get(i)) {
                d.transform = m * r.transform;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;
    use opensh_assets::{MeshAsset, ModelNode, Part};
    use std::sync::Arc;

    #[test]
    fn the_antenna_follows_the_beam_and_rests_without_one() {
        let node = |name: &str, parent, local| ModelNode {
            name: name.into(),
            parent,
            local,
        };
        let model = Model {
            nodes: vec![
                node("hull", None, Mat4::IDENTITY),
                node("<fmo_ant>", Some(0), Mat4::from_translation(Vec3::Y * 5.0)),
            ],
            parts: vec![Part {
                name: "ant".into(),
                node: 1,
                transform: Mat4::IDENTITY,
                mesh: Arc::new(MeshAsset::default()),
            }],
            ..Model::default()
        };
        let aerials = opensh_assets::aerials::aerials_of(
            &model,
            Vec::new(),
            &[("<fmo_ant>".into(), "<fmo_ant>".into())],
        );
        let parts = [std::ops::Range { start: 0, end: 1 }];
        let rigs = AerialRig::of(&model, aerials, &parts);
        assert_eq!(rigs.len(), 1);
        let mut unit = UnitView::default();
        assert_eq!(rigs[0].motion(&unit, 3.0), None, "no beam: at rest");
        unit.radar_aerial = Some(std::f64::consts::FRAC_PI_2);
        let m = rigs[0].motion(&unit, 0.0).unwrap();
        // Ahead of the mast, beam to starboard: the antenna's front swings to starboard.
        let p = m.transform_point3(Vec3::new(0.0, 5.0, -1.0));
        assert!((p - Vec3::new(1.0, 5.0, 0.0)).length() < 1e-5, "{p}");
    }
}
