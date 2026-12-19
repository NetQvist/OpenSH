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
//!
//! Stowed fittings are not drawn ([`FittingRigs::hide_stowed`]): every pack's lowered pose
//! (the graphs' idle state, the down clip's end) puts the crew on deck and their ropes 2–3 m
//! down inside the casing, the flag and its staff 5–6 m down inside the tower (GWX's
//! another 5.79 m lower) and the pennant line 4–6 m down; drawn there, they stand inside
//! the hull for a camera that goes in (*ours*). They are drawn throughout their up and down
//! clips. Every unit with the rigs hides them while stowed (another boat's fittings are
//! never raised). The aerial (stowed in the tower top, its tip flush with it or a few
//! centimetres out) and the rooms' hatches stay drawn. Drawing only: nothing here feeds
//! the simulation.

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
    /// Per scene instance: the rig whose stowing hides it ([`NOT_HIDDEN`]: none).
    stow: Vec<u8>,
    /// Per rig: whether its stowed pose (the down clip's end) differs from the stored one.
    stowed_moves: Vec<bool>,
}

/// [`FittingRigs::stow`] of an instance no stowed fitting hides.
const NOT_HIDDEN: u8 = u8::MAX;
/// Rigs of a model whose parts can be hidden (the first ones; the packs' boats have at most
/// five).
const MAX_HIDDEN_RIGS: usize = 64;

/// Whether a stowed fitting of this kind is not drawn: the flag, the crew on deck and the
/// pennant line (not the aerial in the tower top, nor the rooms' hatches).
pub fn hidden_when_stowed(part: FittingPart) -> bool {
    matches!(
        part,
        FittingPart::Flag | FittingPart::DeckCrew | FittingPart::Pennants
    )
}

impl FittingRigs {
    /// The fittings of `model` (`rigs` from [`opensh_assets::fittings::fitting_rigs`]);
    /// `parts` are the scene instances of each model part. Empty without rigs.
    pub fn of(model: &Model, rigs: Vec<FittingRig>, parts: &[Range<usize>]) -> FittingRigs {
        if rigs.is_empty() {
            return FittingRigs::default();
        }
        let mut instances = vec![Vec::new(); model.nodes.len()];
        let mut stow = vec![NOT_HIDDEN; parts.iter().map(|r| r.end).max().unwrap_or(0)];
        for (p, r) in model.parts.iter().zip(parts) {
            if let Some(list) = instances.get_mut(p.node) {
                list.extend(r.clone());
            }
            let rig = rigs
                .iter()
                .take(MAX_HIDDEN_RIGS)
                .position(|g| hidden_when_stowed(g.part) && model.is_descendant(p.node, g.node));
            if let Some(k) = rig {
                for i in r.clone() {
                    stow[i] = k as u8;
                }
            }
        }
        let nodes = Arc::new(Model {
            nodes: model.nodes.clone(),
            ..Model::default()
        });
        let worlds = super::node_transforms(model);
        let stowed_moves = rigs
            .iter()
            .map(|r| {
                r.motions(&nodes, &worlds, false, f64::INFINITY)
                    .iter()
                    .any(|(_, m)| !m.abs_diff_eq(Mat4::IDENTITY, 1e-4))
            })
            .collect();
        FittingRigs {
            stow,
            stowed_moves,
            rigs,
            nodes,
            worlds,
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
    /// periscope: OAE's pennant line). Stowed fittings are left alone where they are not
    /// drawn or stow at the stored pose; others take their down clip's end.
    pub(super) fn pose_instances(
        &self,
        out: &mut [DrawInstance],
        first: usize,
        rest: &[DrawInstance],
        fittings: &FittingsPose,
    ) {
        for (rig, &moves) in self.rigs.iter().zip(&self.stowed_moves) {
            let (up, since) = fittings.state(rig.part);
            // Stowed: not drawn (`Self::hide_stowed`) or at the stored pose; nothing to pose.
            if rig.at_rest(up, since) && (hidden_when_stowed(rig.part) || !moves) {
                continue;
            }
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
    /// Takes out of the unit's instances drawn from `first` on (its model's instances in
    /// order, then anything after them, which is kept) the parts of its stowed fittings
    /// (by `fittings`; `None`, another unit than the player's: all stowed). In place,
    /// keeping the order; call after the posing that addresses the instances by index.
    pub(super) fn hide_stowed(
        &self,
        out: &mut Vec<DrawInstance>,
        first: usize,
        fittings: Option<&FittingsPose>,
    ) {
        // Which rigs are stowed (a bit per rig; no allocation).
        let mut hide = 0u64;
        for (k, rig) in self.rigs.iter().enumerate().take(MAX_HIDDEN_RIGS) {
            let (up, since) = fittings.map_or((false, f64::INFINITY), |f| f.state(rig.part));
            if hidden_when_stowed(rig.part) && rig.at_rest(up, since) {
                hide |= 1 << k;
            }
        }
        if hide == 0 || first > out.len() {
            return;
        }
        let mut kept = first;
        for i in first..out.len() {
            let k = self.stow.get(i - first).copied().unwrap_or(NOT_HIDDEN);
            if k != NOT_HIDDEN && hide & (1 << k) != 0 {
                continue;
            }
            out.swap(kept, i);
            kept += 1;
        }
        out.truncate(kept);
    }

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
        // Stowed inside the hull or tower: not drawn; the aerial and hatches stay.
        assert!(hidden_when_stowed(FittingPart::Flag));
        assert!(hidden_when_stowed(FittingPart::DeckCrew));
        assert!(hidden_when_stowed(FittingPart::Pennants));
        assert!(!hidden_when_stowed(FittingPart::Aerial));
        assert!(!hidden_when_stowed(FittingPart::Hatch));
    }
}
