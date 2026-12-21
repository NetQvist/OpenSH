//! Periscope masts that rise and lower with the simulation's periscopes
//! (`documentation/rendering/periscope.md`, "Periscope masts"; data: `notes/formats/dat/unit-assembly.md`,
//! "Periscope masts").
//!
//! The masts and their figures come from the model ([`opensh_assets::masts`]: the conning
//! tower's `obj_Extensible` controllers, `type` 0 attack and 1 observation, with the travel
//! `max_height`). A mast rises along its node's up axis by its travel times the raised share
//! (`UnitView::periscopes`, the share the periscope view and the sensors use; the
//! simulation moves it over `MastSpec::full_time_at` its damage): 0 = housed (the model's
//! rest pose), 1 = fully raised. Everything under the node (the tube, its head, the OAE/GWX
//! rotating sleeve and pennant line) moves with it. A destroyed mast
//! (`UnitView::masts_destroyed`) is hidden with its whole subtree. The player's masts also
//! turn about their axes to where each periscope points ([`ScopeTurns`]: each scope its own
//! train, `View::scope_aim`).
//! [`World::draw_list`] moves the scene instances (the per-node draw path of the
//! propellers and gun mounts).

use std::ops::Range;

use glam::{Mat4, Vec3};
use opensh_assets::Model;
use opensh_assets::masts::{MastGeometry, periscope_masts};
use opensh_render::DrawInstance;
use opensh_sim::UnitId;
use opensh_sim::sensors::periscope::Scope;
use opensh_sim::snapshot::UnitView;

use super::World;

/// A unit's two masts as the simulation gives them, by [`Scope::index`]: the raised share
/// (`UnitView::periscopes`) and whether each is destroyed (`UnitView::masts_destroyed`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct MastStates {
    /// Raised share 0..=1 of each mast.
    pub extensions: [f64; 2],
    /// Each mast destroyed: not drawn.
    pub destroyed: [bool; 2],
}

impl MastStates {
    /// The masts of `unit`.
    pub fn of(unit: &UnitView) -> Self {
        Self {
            extensions: unit.periscopes,
            destroyed: unit.masts_destroyed,
        }
    }

    /// Whether the mast at index `k` must be posed: raised, modelled raised (`drop`),
    /// turned or destroyed (hidden).
    fn moves(&self, k: usize, drop: f32, turn: f64) -> bool {
        self.extensions[k] > 0.0 || drop > 0.0 || turn != 0.0 || self.destroyed[k]
    }
}

/// A transform that shrinks an instance to a point: how a destroyed mast stays out of
/// sight (instance indices stay valid for the later per-node passes).
fn hidden() -> Mat4 {
    Mat4::from_scale(Vec3::splat(1e-4))
}

/// A periscope mast of a loaded model, ready to raise.
#[derive(Debug, Clone, PartialEq)]
pub struct MastRig {
    /// Which periscope.
    pub scope: Scope,
    /// The mast's geometry and figures.
    pub geometry: MastGeometry,
    /// Scene instances that move with it.
    instances: Vec<usize>,
}

impl MastRig {
    /// The periscope masts of a model; `parts` are the scene instances of each model part
    /// (`SceneImporter::add_model`). A mast without drawn parts is skipped.
    pub fn of(model: &Model, parts: &[Range<usize>]) -> Vec<MastRig> {
        periscope_masts(model)
            .into_iter()
            .filter_map(|g| {
                let scope = *Scope::ALL.get(g.scope)?;
                let instances: Vec<usize> = model
                    .parts
                    .iter()
                    .zip(parts)
                    .filter(|(p, _)| g.nodes.contains(&p.node))
                    .flat_map(|(_, r)| r.clone())
                    .collect();
                (!instances.is_empty()).then_some(MastRig {
                    scope,
                    geometry: g,
                    instances,
                })
            })
            .collect()
    }

    /// The housed head (model space).
    pub fn head(&self) -> Vec3 {
        self.geometry.head
    }

    /// How far the mast stands raised above housed (m) at `extension`.
    pub fn lift(&self, extension: f64) -> f32 {
        extension.clamp(0.0, 1.0) as f32 * self.geometry.travel
    }

    /// The model-space move of the mast from its rest pose at `extension` (0 = housed:
    /// the rest pose, or `drop` down for a mast modelled raised), turned `turn` radians
    /// (relative to the bow, clockwise from above) about its own axis through the head.
    pub fn transform(&self, extension: f64, turn: f64) -> Mat4 {
        let rise = Mat4::from_translation(
            self.geometry.axis * (self.lift(extension) - self.geometry.drop),
        );
        if turn == 0.0 {
            return rise;
        }
        let pivot = self.geometry.head;
        rise * Mat4::from_translation(pivot)
            * Mat4::from_axis_angle(self.geometry.axis, -turn as f32)
            * Mat4::from_translation(-pivot)
    }

    /// The model-space move of the mast in state `states` turned `turn` radians
    /// ([`MastRig::transform`]; shrunk out of sight when the mast is destroyed).
    pub fn pose(&self, states: &MastStates, turn: f64) -> Mat4 {
        let k = self.scope.index();
        if states.destroyed[k] {
            hidden()
        } else {
            self.transform(states.extensions[k], turn)
        }
    }

    /// The head (model space) at `extension`.
    pub fn head_at(&self, extension: f64) -> Vec3 {
        self.geometry.head + self.geometry.axis * self.lift(extension)
    }

    /// Whether model node `node` rises with this mast.
    pub fn carries(&self, node: usize) -> bool {
        self.geometry.nodes.contains(&node)
    }
}

/// Where the player's periscopes point, for the drawn masts: each scope's own train
/// relative to the bow (radians, by [`Scope::index`]; `View::scope_aim`). The scopes'
/// state, not the camera's: it is the same in every view.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScopeTurns {
    /// The boat whose masts turn.
    pub unit: UnitId,
    /// Each scope's train relative to the bow (radians).
    pub relative: [f64; 2],
}

impl ScopeTurns {
    /// The trains of `view`'s periscopes on the boat `unit`.
    pub fn of(view: &crate::view::View, unit: UnitId) -> Self {
        Self {
            unit,
            relative: Scope::ALL.map(|s| view.scope_aim(s).look),
        }
    }

    /// The trains for `unit` (none for any other boat).
    pub fn for_unit(turns: Option<Self>, unit: UnitId) -> [f64; 2] {
        turns
            .filter(|t| t.unit == unit)
            .map_or([0.0; 2], |t| t.relative)
    }
}

/// The scene instances of a unit's masts that move, each with its model-space move, at the
/// unit's mast `states` and the scopes' `turns` (masts housed, whole and unturned in their
/// rest pose are left out; a destroyed mast's instances are shrunk out of sight).
fn lifts(
    rigs: &[MastRig],
    states: MastStates,
    turns: [f64; 2],
) -> impl Iterator<Item = (usize, Mat4)> + '_ {
    rigs.iter()
        .filter(move |r| {
            let k = r.scope.index();
            states.moves(k, r.geometry.drop, turns[k])
        })
        .flat_map(move |r| {
            let lift = r.pose(&states, turns[r.scope.index()]);
            r.instances.iter().map(move |&i| (i, lift))
        })
}

/// The model-space move of model node `node` by the masts in `states` and the scopes'
/// `turns` (identity when no mast carries it; shrunk out of sight on a destroyed mast, so
/// the pennant line on it goes with it).
pub(super) fn lift_of(rigs: &[MastRig], states: MastStates, turns: [f64; 2], node: usize) -> Mat4 {
    rigs.iter()
        .find(|r| r.carries(node))
        .map_or(Mat4::IDENTITY, |r| r.pose(&states, turns[r.scope.index()]))
}

/// Raises and turns the instances of a unit's masts drawn from `first` on (its model's
/// instances in order) by the unit's mast `states` and the scopes' `turns`, hiding a
/// destroyed mast; `transform` is the unit's pose.
pub(super) fn pose_instances(
    out: &mut [DrawInstance],
    first: usize,
    rest: &[DrawInstance],
    rigs: &[MastRig],
    states: MastStates,
    turns: [f64; 2],
    transform: Mat4,
) {
    for (i, lift) in lifts(rigs, states, turns) {
        if let (Some(d), Some(r)) = (out.get_mut(first + i), rest.get(i)) {
            d.transform = transform * lift * r.transform;
        }
    }
}

impl World {
    /// The periscope masts of a unit's model (empty without a model or masts).
    pub fn mast_rigs(&self, unit: &UnitView) -> &[MastRig] {
        self.loaded(unit).map_or(&[], |m| &m.masts)
    }

    /// Where periscope `scope`'s head stands on the unit's model at its present share
    /// (model space), if the model has that mast.
    pub fn mast_head(&self, unit: &UnitView, scope: Scope) -> Option<Vec3> {
        self.mast_rigs(unit)
            .iter()
            .find(|r| r.scope == scope)
            .map(|r| r.head_at(unit.periscopes[scope.index()]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_assets::{Extensible, MeshAsset, ModelNode, Part};
    use std::sync::Arc;

    /// A tower with an aft attack tube (5 m in 16.7 s) and a forward observation tube
    /// (2.5 m in 8.3 s), heads at 5.26 m, and a standard 5.3 m high that does not move.
    fn tower() -> Model {
        let tube = |z: f32| {
            Arc::new(MeshAsset {
                positions: vec![Vec3::new(-0.08, -3.5, z), Vec3::new(0.08, 5.26, z)],
                bounds: opensh_core::bounds::Aabb::new(
                    Vec3::new(-0.08, -3.5, z),
                    Vec3::new(0.08, 5.26, z),
                ),
                ..MeshAsset::default()
            })
        };
        let standard = Arc::new(MeshAsset {
            positions: vec![Vec3::new(-1.0, 4.0, -2.0), Vec3::new(1.0, 5.3, 0.0)],
            bounds: opensh_core::bounds::Aabb::new(
                Vec3::new(-1.0, 4.0, -2.0),
                Vec3::new(1.0, 5.3, 0.0),
            ),
            ..MeshAsset::default()
        });
        let node = |name: &str, parent| ModelNode {
            name: name.into(),
            parent,
            local: Mat4::IDENTITY,
        };
        let part = |name: &str, node, mesh: Arc<MeshAsset>| Part {
            name: name.into(),
            node,
            transform: Mat4::IDENTITY,
            mesh,
        };
        let ext = |node, kind, max_height, ext_time| Extensible {
            node,
            kind,
            max_height,
            ext_time,
            snorkel: false,
        };
        Model {
            nodes: vec![
                node("tower", None),
                node("periscop B", Some(0)),
                node("periscop F", Some(0)),
                node("standard", Some(0)),
            ],
            parts: vec![
                part("periscop B", 1, tube(-1.4)),
                part("periscop F", 2, tube(-3.8)),
                part("standard", 3, standard),
            ],
            extensibles: vec![ext(1, 0, 5.0, 16.7), ext(2, 1, 2.5, 8.3)],
            ..Model::default()
        }
    }

    /// Whole masts at `extensions`.
    fn shares(extensions: [f64; 2]) -> MastStates {
        MastStates {
            extensions,
            destroyed: [false; 2],
        }
    }

    #[test]
    fn the_head_follows_the_raised_share_by_each_masts_travel() {
        let rigs = MastRig::of(&tower(), &[0..1, 1..2, 2..3]);
        assert_eq!(rigs.len(), 2);
        let (attack, obs) = (&rigs[0], &rigs[1]);
        assert_eq!(
            (attack.scope, obs.scope),
            (Scope::Attack, Scope::Observation)
        );
        // Housed: the model's rest pose.
        assert_eq!(attack.transform(0.0, 0.0), Mat4::IDENTITY);
        assert_eq!(attack.head_at(0.0), attack.head());
        for e in [0.25, 0.5, 1.0] {
            let a = attack.head_at(e).y - attack.head().y;
            let o = obs.head_at(e).y - obs.head().y;
            assert!((a - e as f32 * 5.0).abs() < 1e-5, "{e}: {a}");
            assert!((o - e as f32 * 2.5).abs() < 1e-5, "{e}: {o}");
        }
        assert_eq!(attack.head_at(2.0), attack.head_at(1.0));
        assert!(attack.carries(1) && !attack.carries(2));

        // Drawn: only the raised mast's instances move.
        let moved: Vec<(usize, Mat4)> = lifts(&rigs, shares([0.5, 0.0]), [0.0; 2]).collect();
        assert_eq!(moved.len(), 1);
        assert_eq!(moved[0].0, 0);
        assert!((moved[0].1.w_axis.y - 2.5).abs() < 1e-5);
        assert!(lifts(&rigs, shares([0.0, 0.0]), [0.0; 2]).next().is_none());
    }

    #[test]
    fn each_mast_turns_with_its_own_scope_about_its_axis() {
        let rigs = MastRig::of(&tower(), &[0..1, 1..2, 2..3]);
        let (attack, obs) = (&rigs[0], &rigs[1]);
        let quarter = std::f64::consts::FRAC_PI_2;
        // Only the attack scope is turned: only its (housed) mast moves.
        let moved: Vec<(usize, Mat4)> = lifts(&rigs, shares([0.0; 2]), [quarter, 0.0]).collect();
        assert_eq!(moved.len(), 1);
        assert_eq!(moved[0].0, 0);
        // The head stays on the axis; a point ahead of it (−Z, the bow) swings to
        // starboard (+X) for a train of 90° to starboard.
        let m = attack.transform(1.0, quarter);
        let head = attack.head_at(1.0);
        assert!((m.transform_point3(attack.head()) - head).length() < 1e-5);
        let ahead = m.transform_point3(attack.head() + Vec3::NEG_Z);
        assert!((ahead - (head + Vec3::X)).length() < 1e-5, "{ahead}");
        // The observation mast keeps its own train.
        assert!(
            (obs.transform(0.5, -quarter)
                .transform_point3(obs.head() + Vec3::NEG_Z)
                - (obs.head_at(0.5) - Vec3::X))
                .length()
                < 1e-5
        );
    }

    #[test]
    fn a_destroyed_mast_is_hidden_with_its_subtree() {
        let rigs = MastRig::of(&tower(), &[0..1, 1..2, 2..3]);
        // The attack mast destroyed (housed by the simulation), the observation mast raised.
        let states = MastStates {
            extensions: [0.0, 1.0],
            destroyed: [true, false],
        };
        let moved: Vec<(usize, Mat4)> = lifts(&rigs, states, [0.0; 2]).collect();
        assert_eq!(moved.len(), 2);
        let (attack, obs) = (moved[0], moved[1]);
        assert_eq!((attack.0, obs.0), (0, 1));
        assert_eq!(attack.1, hidden());
        assert!((obs.1.w_axis.y - 2.5).abs() < 1e-5);
        // Every node under the destroyed mast (here its tube) goes with it; the standard
        // stays.
        assert_eq!(lift_of(&rigs, states, [0.0; 2], 1), hidden());
        assert_eq!(lift_of(&rigs, states, [0.0; 2], 3), Mat4::IDENTITY);
        // Shrunk to a point: the housed head collapses onto the model's origin.
        let head = hidden().transform_point3(rigs[0].head());
        assert!(head.length() < 1e-3, "{head}");
        // Whole again, it is drawn housed in its rest pose (left out).
        let whole: Vec<_> = lifts(&rigs, shares([0.0, 0.0]), [0.0; 2]).collect();
        assert!(whole.is_empty());
    }
}
