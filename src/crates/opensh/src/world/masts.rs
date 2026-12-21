//! Periscope and snorkel masts that rise and lower with the simulation's masts
//! (`documentation/rendering/periscope.md`, "Periscope masts", "Snorkel mast"; data:
//! `notes/formats/dat/unit-assembly.md`, "Periscope masts").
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
//!
//! The snorkel mast ([`opensh_assets::masts::snorkel_mast`]: the model's `obj_Snorkel`, the
//! XXI's own or the equipment on the VII's and IX's `SNK` point) moves with the
//! simulation's snorkel level (`UnitView::snorkel`): a vertical one rises along its axis by
//! `level × max_height`, a hinged one turns about its foot from its stowed angle up to
//! vertical. A destroyed snorkel (`UnitView::snorkel_destroyed`) is hidden with its
//! subtree.
//! [`World::draw_list`] moves the scene instances (the per-node draw path of the
//! propellers and gun mounts).

use std::ops::Range;

use glam::{Mat4, Vec3};
use opensh_assets::Model;
use opensh_assets::masts::{MastGeometry, SnorkelGeometry, periscope_masts, snorkel_mast};
use opensh_render::DrawInstance;
use opensh_sim::UnitId;
use opensh_sim::sensors::periscope::Scope;
use opensh_sim::snapshot::UnitView;

use super::World;

/// A unit's masts as the simulation gives them: the two periscopes by [`Scope::index`] (the
/// raised share, `UnitView::periscopes`, and whether each is destroyed,
/// `UnitView::masts_destroyed`) and the snorkel (`UnitView::snorkel`,
/// `UnitView::snorkel_destroyed`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct MastStates {
    /// Raised share 0..=1 of each periscope mast.
    pub extensions: [f64; 2],
    /// Each periscope mast destroyed: not drawn.
    pub destroyed: [bool; 2],
    /// Raised share 0..=1 of the snorkel.
    pub snorkel: f64,
    /// The snorkel destroyed: not drawn.
    pub snorkel_destroyed: bool,
}

impl MastStates {
    /// The masts of `unit`.
    pub fn of(unit: &UnitView) -> Self {
        Self {
            extensions: unit.periscopes,
            destroyed: unit.masts_destroyed,
            snorkel: unit.snorkel,
            snorkel_destroyed: unit.snorkel_destroyed,
        }
    }

    /// The raised share and the destroyed flag of `mast`.
    fn of_mast(&self, mast: &RigMast) -> (f64, bool) {
        match mast {
            RigMast::Periscope { scope, .. } => {
                let k = scope.index();
                (self.extensions[k], self.destroyed[k])
            }
            RigMast::Snorkel(_) => (self.snorkel, self.snorkel_destroyed),
        }
    }
}

/// A transform that shrinks an instance to a point: how a destroyed mast stays out of
/// sight (instance indices stay valid for the later per-node passes).
fn hidden() -> Mat4 {
    Mat4::from_scale(Vec3::splat(1e-4))
}

/// What a [`MastRig`] moves.
#[derive(Debug, Clone, PartialEq)]
pub enum RigMast {
    /// A periscope mast.
    Periscope {
        /// Which periscope.
        scope: Scope,
        /// The mast's geometry and figures.
        geometry: MastGeometry,
    },
    /// The snorkel mast.
    Snorkel(SnorkelGeometry),
}

/// A periscope or snorkel mast of a loaded model, ready to raise.
#[derive(Debug, Clone, PartialEq)]
pub struct MastRig {
    /// The mast.
    pub mast: RigMast,
    /// Scene instances that move with it.
    instances: Vec<usize>,
}

impl MastRig {
    /// The periscope masts and the snorkel of a model; `parts` are the scene instances of
    /// each model part (`SceneImporter::add_model`). A mast without drawn parts is skipped.
    pub fn of(model: &Model, parts: &[Range<usize>]) -> Vec<MastRig> {
        let instances = |nodes: &Range<usize>| -> Vec<usize> {
            model
                .parts
                .iter()
                .zip(parts)
                .filter(|(p, _)| nodes.contains(&p.node))
                .flat_map(|(_, r)| r.clone())
                .collect()
        };
        let periscopes = periscope_masts(model).into_iter().filter_map(|g| {
            let scope = *Scope::ALL.get(g.scope)?;
            Some(MastRig {
                instances: instances(&g.nodes),
                mast: RigMast::Periscope { scope, geometry: g },
            })
        });
        let snorkel = snorkel_mast(model).map(|g| MastRig {
            instances: instances(&g.nodes),
            mast: RigMast::Snorkel(g),
        });
        periscopes
            .chain(snorkel)
            .filter(|r| !r.instances.is_empty())
            .collect()
    }

    /// Which periscope (`None` for the snorkel).
    pub fn scope(&self) -> Option<Scope> {
        match self.mast {
            RigMast::Periscope { scope, .. } => Some(scope),
            RigMast::Snorkel(_) => None,
        }
    }

    /// The periscope mast's geometry (`None` for the snorkel).
    pub fn periscope(&self) -> Option<&MastGeometry> {
        match &self.mast {
            RigMast::Periscope { geometry, .. } => Some(geometry),
            RigMast::Snorkel(_) => None,
        }
    }

    /// The snorkel's geometry (`None` for a periscope).
    pub fn snorkel(&self) -> Option<&SnorkelGeometry> {
        match &self.mast {
            RigMast::Snorkel(g) => Some(g),
            RigMast::Periscope { .. } => None,
        }
    }

    /// The housed (stowed) head (model space).
    pub fn head(&self) -> Vec3 {
        match &self.mast {
            RigMast::Periscope { geometry, .. } => geometry.head,
            RigMast::Snorkel(g) => g.head(),
        }
    }

    /// How far a periscope mast stands raised above housed (m) at `extension` (0 for the
    /// snorkel, which [`MastRig::transform`] moves its own way).
    pub fn lift(&self, extension: f64) -> f32 {
        self.periscope()
            .map_or(0.0, |g| extension.clamp(0.0, 1.0) as f32 * g.travel)
    }

    /// How far the rest pose stands raised (m; 0 but for a periscope modelled raised).
    fn drop(&self) -> f32 {
        self.periscope().map_or(0.0, |g| g.drop)
    }

    /// The model-space move of the mast from its rest pose at `extension` (0 = housed:
    /// the rest pose, or `drop` down for a periscope modelled raised), a periscope turned
    /// `turn` radians (relative to the bow, clockwise from above) about its own axis through
    /// the head; the snorkel lifted or swung up by its kind
    /// (`SnorkelGeometry::transform`; it does not turn).
    pub fn transform(&self, extension: f64, turn: f64) -> Mat4 {
        let geometry = match &self.mast {
            RigMast::Periscope { geometry, .. } => geometry,
            RigMast::Snorkel(g) => return g.transform(extension),
        };
        let rise = Mat4::from_translation(geometry.axis * (self.lift(extension) - geometry.drop));
        if turn == 0.0 {
            return rise;
        }
        let pivot = geometry.head;
        rise * Mat4::from_translation(pivot)
            * Mat4::from_axis_angle(geometry.axis, -turn as f32)
            * Mat4::from_translation(-pivot)
    }

    /// This mast's train among the scopes' `turns` (0 for the snorkel).
    fn turn(&self, turns: [f64; 2]) -> f64 {
        self.scope().map_or(0.0, |s| turns[s.index()])
    }

    /// The model-space move of the mast in state `states` turned by the scopes' `turns`
    /// ([`MastRig::transform`]; shrunk out of sight when the mast is destroyed).
    pub fn pose(&self, states: &MastStates, turns: [f64; 2]) -> Mat4 {
        let (extension, destroyed) = states.of_mast(&self.mast);
        if destroyed {
            hidden()
        } else {
            self.transform(extension, self.turn(turns))
        }
    }

    /// Whether the mast must be posed in `states` with the scopes' `turns`: raised,
    /// modelled raised (`drop`), turned or destroyed (hidden).
    fn moves(&self, states: &MastStates, turns: [f64; 2]) -> bool {
        let (extension, destroyed) = states.of_mast(&self.mast);
        extension > 0.0 || self.drop() > 0.0 || self.turn(turns) != 0.0 || destroyed
    }

    /// The head (model space) at `extension`.
    pub fn head_at(&self, extension: f64) -> Vec3 {
        match &self.mast {
            RigMast::Periscope { geometry, .. } => {
                geometry.head + geometry.axis * self.lift(extension)
            }
            RigMast::Snorkel(g) => g.head_at(extension),
        }
    }

    /// Whether model node `node` moves with this mast.
    pub fn carries(&self, node: usize) -> bool {
        match &self.mast {
            RigMast::Periscope { geometry, .. } => geometry.nodes.contains(&node),
            RigMast::Snorkel(g) => g.nodes.contains(&node),
        }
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
        .filter(move |r| r.moves(&states, turns))
        .flat_map(move |r| {
            let lift = r.pose(&states, turns);
            r.instances.iter().map(move |&i| (i, lift))
        })
}

/// The model-space move of model node `node` by the masts in `states` and the scopes'
/// `turns` (identity when no mast carries it; shrunk out of sight on a destroyed mast, so
/// the pennant line on it goes with it).
pub(super) fn lift_of(rigs: &[MastRig], states: MastStates, turns: [f64; 2], node: usize) -> Mat4 {
    rigs.iter()
        .find(|r| r.carries(node))
        .map_or(Mat4::IDENTITY, |r| r.pose(&states, turns))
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
    /// The periscope and snorkel masts of a unit's model (empty without a model or masts).
    pub fn mast_rigs(&self, unit: &UnitView) -> &[MastRig] {
        self.loaded(unit).map_or(&[], |m| &m.masts)
    }

    /// Where periscope `scope`'s head stands on the unit's model at its present share
    /// (model space), if the model has that mast.
    pub fn mast_head(&self, unit: &UnitView, scope: Scope) -> Option<Vec3> {
        self.mast_rigs(unit)
            .iter()
            .find(|r| r.scope() == Some(scope))
            .map(|r| r.head_at(unit.periscopes[scope.index()]))
    }

    /// Where the snorkel's head stands on the unit's model at its present level (model
    /// space), if the model has a snorkel mast.
    pub fn snorkel_head(&self, unit: &UnitView) -> Option<Vec3> {
        self.mast_rigs(unit)
            .iter()
            .find(|r| r.snorkel().is_some())
            .map(|r| r.head_at(unit.snorkel))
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
            ..MastStates::default()
        }
    }

    #[test]
    fn the_head_follows_the_raised_share_by_each_masts_travel() {
        let rigs = MastRig::of(&tower(), &[0..1, 1..2, 2..3]);
        assert_eq!(rigs.len(), 2);
        let (attack, obs) = (&rigs[0], &rigs[1]);
        assert_eq!(
            (attack.scope(), obs.scope()),
            (Some(Scope::Attack), Some(Scope::Observation))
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
            ..MastStates::default()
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

    /// The tower with a snorkel lying forward along the casing from its foot at 1.2 m
    /// (6.5 m long, 0 m / 10 s), mounted on its own node with a piece riding on it.
    fn tower_with_snorkel() -> Model {
        let mut m = tower();
        let foot = Vec3::new(-1.15, 1.2, -4.1);
        let at = Mat4::from_translation(foot) * Mat4::from_rotation_x(-std::f32::consts::FRAC_PI_2);
        let tube = Arc::new(MeshAsset {
            positions: vec![Vec3::new(-0.15, 0.0, -0.3), Vec3::new(0.15, 6.5, 0.3)],
            bounds: opensh_core::bounds::Aabb::new(
                Vec3::new(-0.15, 0.0, -0.3),
                Vec3::new(0.15, 6.5, 0.3),
            ),
            ..MeshAsset::default()
        });
        m.nodes.push(ModelNode {
            name: "snorkel".into(),
            parent: Some(0),
            local: at,
        });
        m.parts.push(Part {
            name: "snorkel".into(),
            node: 4,
            transform: at,
            mesh: tube,
        });
        m.extensibles.push(Extensible {
            node: 4,
            kind: 5,
            max_height: 0.0,
            ext_time: 10.0,
            snorkel: true,
        });
        m
    }

    #[test]
    fn the_snorkel_swings_up_with_its_level_and_hides_when_destroyed() {
        let rigs = MastRig::of(&tower_with_snorkel(), &[0..1, 1..2, 2..3, 3..4]);
        assert_eq!(rigs.len(), 3);
        let snorkel = &rigs[2];
        assert_eq!(snorkel.scope(), None);
        assert!(snorkel.snorkel().is_some() && snorkel.carries(4) && !snorkel.carries(3));
        // Stowed: the rest pose, left out; only the periscopes would move.
        assert!(
            lifts(&rigs, MastStates::default(), [0.0; 2])
                .next()
                .is_none()
        );
        // Fully raised: standing upright over its foot; it does not turn with the scopes.
        let up = MastStates {
            snorkel: 1.0,
            ..MastStates::default()
        };
        let moved: Vec<(usize, Mat4)> = lifts(&rigs, up, [1.0, 1.0]).collect();
        let snk: Vec<_> = moved.iter().filter(|(i, _)| *i == 3).collect();
        assert_eq!(snk.len(), 1);
        let head = snk[0].1.transform_point3(snorkel.head());
        assert!(
            (head - Vec3::new(-1.15, 7.7, -4.1)).length() < 1e-4,
            "{head}"
        );
        assert!((snorkel.head_at(1.0) - head).length() < 1e-4);
        // Destroyed: hidden with its subtree.
        let gone = MastStates {
            snorkel_destroyed: true,
            ..MastStates::default()
        };
        assert_eq!(lift_of(&rigs, gone, [0.0; 2], 4), hidden());
        assert_eq!(lift_of(&rigs, gone, [0.0; 2], 3), Mat4::IDENTITY);
    }
}
