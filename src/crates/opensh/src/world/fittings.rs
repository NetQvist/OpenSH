//! The boat's fittings on its model: the radio aerial rises and turns, the flag goes up,
//! the crew on deck come up, as the simulation has them (`documentation/rendering/moving-parts.md`,
//! "Fittings"; data: `notes/formats/dat/unit-assembly.md`, "Fittings").
//!
//! The rigs come from the model ([`opensh_assets::fittings`]: the packs' state-graph nodes
//! and their clips). Each frame the player's boat is posed from its fitting state in the
//! snapshot (`PlayerView::fittings`): up or down, and the simulation seconds since the
//! last change ([`Fittings::since`]), so the clips play over simulation time whatever the
//! camera does. [`World::draw_list`](super::World::draw_list) moves the scene instances
//! under the moved nodes, like the doors and masts. OAE's pennant line is posed the same
//! way from the window's pennant state ([`FittingsPose::pennants`], `super::pennants`).

use std::ops::Range;
use std::sync::Arc;

use glam::Mat4;
use opensh_assets::Model;
use opensh_assets::fittings::{FittingPart, FittingRig};
use opensh_render::DrawInstance;
use opensh_sim::fittings::{Fitting, Fittings};
use opensh_sim::state::UnitId;

/// The fitting state a frame poses (the player's boat).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FittingsPose {
    /// The boat.
    pub unit: UnitId,
    /// Its fittings.
    pub fittings: Fittings,
    /// Simulation time now (s).
    pub now: f64,
    /// The pennant line: up, and the simulation seconds since it last changed.
    pub pennants: (bool, f64),
}

impl FittingsPose {
    /// The player's fittings in a snapshot, at the snapshot's time (the pennants down).
    pub fn of(snap: &opensh_sim::snapshot::Snapshot) -> Option<FittingsPose> {
        snap.player.as_ref().map(|p| FittingsPose {
            unit: p.id,
            fittings: p.fittings,
            now: snap.tick.seconds(),
            pennants: (false, f64::INFINITY),
        })
    }

    /// A part's state: up, and the seconds since it last changed.
    pub fn state(&self, part: FittingPart) -> (bool, f64) {
        match fitting_of(part) {
            Some(f) => (self.fittings.is_up(f), self.fittings.since(f, self.now)),
            None => self.pennants,
        }
    }
}

/// The simulation's fitting a model part shows (the hatches are in the rooms; the pennants
/// are the window's).
pub fn fitting_of(part: FittingPart) -> Option<Fitting> {
    Some(match part {
        FittingPart::Aerial => Fitting::Aerial,
        FittingPart::Flag => Fitting::Flag,
        FittingPart::DeckCrew => Fitting::CrewOnDeck,
        FittingPart::Hatch => Fitting::Hatches,
        FittingPart::Pennants => return None,
    })
}

/// The moving fittings of a loaded model.
#[derive(Debug, Clone, Default)]
pub struct FittingRigs {
    rigs: Vec<FittingRig>,
    /// The model's node tree (no parts).
    nodes: Arc<Model>,
    /// Rest model-space transforms of the nodes.
    worlds: Vec<Mat4>,
    /// Per node: the scene instances hanging on it.
    instances: Vec<Vec<usize>>,
}

impl FittingRigs {
    /// The fittings of `model` (`rigs` from [`opensh_assets::fittings::fitting_rigs`]);
    /// `parts` are the scene instances of each model part. Empty without rigs.
    pub fn of(model: &Model, rigs: Vec<FittingRig>, parts: &[Range<usize>]) -> FittingRigs {
        if rigs.is_empty() {
            return FittingRigs::default();
        }
        let mut instances = vec![Vec::new(); model.nodes.len()];
        for (p, r) in model.parts.iter().zip(parts) {
            if let Some(list) = instances.get_mut(p.node) {
                list.extend(r.clone());
            }
        }
        FittingRigs {
            rigs,
            nodes: Arc::new(Model {
                nodes: model.nodes.clone(),
                ..Model::default()
            }),
            worlds: super::node_transforms(model),
            instances,
        }
    }

    /// Whether the model has any.
    pub fn is_empty(&self) -> bool {
        self.rigs.is_empty()
    }

    /// The rigs.
    pub fn rigs(&self) -> &[FittingRig] {
        &self.rigs
    }

    /// Poses the instances of the unit drawn from `first` on (its model's instances in
    /// order) by its fittings, on top of what moved them already (a fitting on a raised
    /// periscope: OAE's pennant line). Fittings at rest are left as drawn.
    pub(super) fn pose_instances(
        &self,
        out: &mut [DrawInstance],
        first: usize,
        rest: &[DrawInstance],
        fittings: &FittingsPose,
    ) {
        for rig in &self.rigs {
            let (up, since) = fittings.state(rig.part);
            for (node, motion) in rig.motions(&self.nodes, &self.worlds, up, since) {
                for &i in self.instances.get(node).map_or(&[][..], Vec::as_slice) {
                    if let (Some(d), Some(r)) = (out.get_mut(first + i), rest.get(i)) {
                        // Drawn as `transform · moved · rest`: `· rest⁻¹ · motion · rest`
                        // puts the fitting's model-space motion under the earlier move.
                        d.transform = d.transform * r.transform.inverse() * motion * r.transform;
                    }
                }
            }
        }
    }
}

impl FittingRigs {
    /// The model-space motion of node `node` by the pennant line (identity at rest).
    pub fn pennant_motion(&self, node: usize, fittings: &FittingsPose) -> Mat4 {
        let (up, since) = fittings.pennants;
        self.rigs
            .iter()
            .filter(|r| r.part == FittingPart::Pennants)
            .flat_map(|r| r.motions(&self.nodes, &self.worlds, up, since))
            .find(|(n, _)| *n == node)
            .map_or(Mat4::IDENTITY, |(_, m)| m)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_part_has_its_fitting() {
        assert_eq!(fitting_of(FittingPart::Aerial), Some(Fitting::Aerial));
        assert_eq!(fitting_of(FittingPart::Flag), Some(Fitting::Flag));
        assert_eq!(fitting_of(FittingPart::DeckCrew), Some(Fitting::CrewOnDeck));
        assert_eq!(fitting_of(FittingPart::Hatch), Some(Fitting::Hatches));
        assert_eq!(fitting_of(FittingPart::Pennants), None);
        assert!(FittingRigs::default().is_empty());
    }
}
