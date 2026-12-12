//! Periscope masts that rise and lower with the simulation's periscopes
//! (`documentation/rendering.md`, "Periscope masts"; data: `notes/formats/dat.md`,
//! "Periscope masts").
//!
//! Every boat's conning tower carries its two periscopes as nodes named `…periscop F…`
//! (forward: the observation periscope, mount point `cfg#O03`) and `…periscop B…` (aft:
//! the attack periscope, `cfg#O02`), each a long tube whose rest pose is housed, its head
//! level with the top of the standard. The data gives no travel (no animation keys or
//! limits on these nodes), so a mast rises along its node's up axis by the simulation's
//! [`TRAVEL`] times the raised share (`UnitView::periscopes`, the same share the periscope
//! view and the sensors use): 0 = the model's rest pose, 1 = fully raised. Everything
//! hanging under the node (the tube, its head, the OAE/GWX rotating sleeve and pennant
//! line) moves with it. [`World::draw_list`] moves the scene instances (the per-node draw
//! path of the propellers and gun mounts).

use std::ops::Range;

use glam::{Mat4, Vec3};
use opensh_assets::Model;
use opensh_render::DrawInstance;
use opensh_sim::sensors::periscope::{Scope, TRAVEL};
use opensh_sim::snapshot::UnitView;

use super::World;

/// A periscope mast of a loaded model, ready to raise.
#[derive(Debug, Clone, PartialEq)]
pub struct MastRig {
    /// Which periscope.
    pub scope: Scope,
    /// Model nodes of the mast (pre-order: the node and its subtree).
    nodes: Range<usize>,
    /// Scene instances that move with it.
    instances: Vec<usize>,
    /// Direction it rises (model space, unit): the node's up axis.
    pub axis: Vec3,
    /// The head at rest (housed; model space): the top of the mast's geometry.
    pub head: Vec3,
}

/// Lower-case node name with spaces as `_`.
fn key(name: &str) -> String {
    name.trim().to_ascii_lowercase().replace(' ', "_")
}

/// Whether a node is a periscope mast: `…periscop…` in its name, not a helper (dummy,
/// shadow, reflection, wake or spray anchor).
fn is_mast_node(name: &str) -> bool {
    let n = key(name);
    n.contains("periscop")
        && ![
            "dummy", "dmy", "shd_", "reflect", "shipwake", "spray", "cfg#",
        ]
        .iter()
        .any(|h| n.contains(h))
}

/// Which periscope a mast node is: its `cfg#O02` (attack) / `cfg#O03` (observation) mount
/// point below it, else the name's `B` (aft: attack) / `F` (forward: observation).
fn scope_of(model: &Model, node: usize, nodes: &Range<usize>) -> Option<Scope> {
    for i in nodes.clone() {
        let n = key(&model.nodes[i].name);
        if n.starts_with("cfg#o02") {
            return Some(Scope::Attack);
        }
        if n.starts_with("cfg#o03") {
            return Some(Scope::Observation);
        }
    }
    let n = key(&model.nodes[node].name);
    let tail = n.split("periscop").nth(1)?;
    let tail = tail.trim_start_matches(['e', '_']);
    match tail.chars().next()? {
        'b' => Some(Scope::Attack),
        'f' => Some(Scope::Observation),
        _ => None,
    }
}

/// The nodes `node` and below: pre-order puts a subtree in one run of indices.
fn subtree(model: &Model, node: usize) -> Range<usize> {
    let end = (node + 1..model.nodes.len())
        .find(|&i| !model.is_descendant(i, node))
        .unwrap_or(model.nodes.len());
    node..end
}

impl MastRig {
    /// The periscope masts of a model (at most one per scope; a mast without drawn parts
    /// is skipped); `parts` are the scene instances of each model part
    /// (`SceneImporter::add_model`).
    pub fn of(model: &Model, parts: &[Range<usize>]) -> Vec<MastRig> {
        let world = opensh_app::sinking::node_transforms(model);
        let mut out: Vec<MastRig> = Vec::new();
        for (node, n) in model.nodes.iter().enumerate() {
            if !is_mast_node(&n.name) || out.iter().any(|r| r.nodes.contains(&node)) {
                continue;
            }
            let nodes = subtree(model, node);
            let Some(scope) = scope_of(model, node, &nodes) else {
                continue;
            };
            if out.iter().any(|r| r.scope == scope) {
                continue;
            }
            let mut instances = Vec::new();
            for (p, range) in model.parts.iter().zip(parts) {
                if nodes.contains(&p.node) {
                    instances.extend(range.clone());
                }
            }
            let Some((_, max)) = model.subtree_bounds(node) else {
                continue;
            };
            if instances.is_empty() {
                continue;
            }
            let axis = world
                .get(node)
                .map(|w| w.transform_vector3(Vec3::Y).normalize_or_zero())
                .filter(|a| *a != Vec3::ZERO)
                .unwrap_or(Vec3::Y);
            let base = world.get(node).map_or(Vec3::ZERO, |w| w.w_axis.truncate());
            out.push(MastRig {
                scope,
                nodes,
                instances,
                axis,
                head: Vec3::new(base.x, max.y, base.z),
            });
        }
        out.sort_by_key(|r| r.scope.index());
        out
    }

    /// The model-space move of the mast raised `extension` (0 = housed, the rest pose;
    /// 1 = fully raised, [`TRAVEL`] up its axis).
    pub fn transform(&self, extension: f64) -> Mat4 {
        Mat4::from_translation(self.axis * self.lift(extension))
    }

    /// How far the mast stands raised (m) at `extension`.
    pub fn lift(&self, extension: f64) -> f32 {
        (extension.clamp(0.0, 1.0) * TRAVEL) as f32
    }

    /// The head (model space) at `extension`.
    pub fn head_at(&self, extension: f64) -> Vec3 {
        self.head + self.axis * self.lift(extension)
    }

    /// Whether model node `node` rises with this mast.
    pub fn carries(&self, node: usize) -> bool {
        self.nodes.contains(&node)
    }
}

/// The scene instances of a unit's masts that move, each with its model-space lift, at the
/// unit's periscope shares (housed masts are left out: they keep the rest pose).
fn lifts(rigs: &[MastRig], extensions: [f64; 2]) -> impl Iterator<Item = (usize, Mat4)> + '_ {
    rigs.iter()
        .filter(move |r| extensions[r.scope.index()] > 0.0)
        .flat_map(move |r| {
            let lift = r.transform(extensions[r.scope.index()]);
            r.instances.iter().map(move |&i| (i, lift))
        })
}

/// Raises the instances of a unit's masts drawn from `first` on (its model's instances in
/// order) by the unit's periscope shares; `transform` is the unit's pose.
pub(super) fn pose_instances(
    out: &mut [DrawInstance],
    first: usize,
    rest: &[DrawInstance],
    rigs: &[MastRig],
    extensions: [f64; 2],
    transform: Mat4,
) {
    for (i, lift) in lifts(rigs, extensions) {
        if let (Some(d), Some(r)) = (out.get_mut(first + i), rest.get(i)) {
            d.transform = transform * lift * r.transform;
        }
    }
}

impl World {
    /// The periscope masts of a unit's model (empty without a model or masts).
    pub fn mast_rigs(&self, unit: &UnitView) -> &[MastRig] {
        match self.models.get(&unit.model) {
            Some(Some(m)) => &m.masts,
            _ => &[],
        }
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
    use opensh_assets::{MeshAsset, ModelNode, Part};
    use std::sync::Arc;

    /// A tower with an aft (attack) and a forward (observation) periscope tube, each with
    /// its mount point and a shadow helper, and a rail that does not move.
    fn tower() -> Model {
        let tube = |z: f32| {
            Arc::new(MeshAsset {
                positions: vec![Vec3::new(-0.08, -3.5, z), Vec3::new(0.08, 5.26, z)],
                bounds: (Vec3::new(-0.08, -3.5, z), Vec3::new(0.08, 5.26, z)),
                ..MeshAsset::default()
            })
        };
        let rail = Arc::new(MeshAsset {
            positions: vec![Vec3::new(-1.0, 4.0, -2.0), Vec3::new(1.0, 5.0, 0.0)],
            bounds: (Vec3::new(-1.0, 4.0, -2.0), Vec3::new(1.0, 5.0, 0.0)),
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
        Model {
            nodes: vec![
                node("Turm7c_3_int_coning7c_High", None),
                node("Turm7c_3_periscop B_High", Some(0)),
                node("Dummy_Turm7c_3_periscop_B_High", Some(1)),
                node("cfg#O02_Turm7c_3_High", Some(1)),
                node("Turm7c_3_periscop F_High", Some(0)),
                node("cfg#O03_Turm7c_3_High", Some(4)),
                node("Turm7c_3_rail", Some(0)),
            ],
            parts: vec![
                part("Turm7c_3_periscop B_High", 1, tube(-1.4)),
                part("Turm7c_3_periscop F_High", 4, tube(-3.8)),
                part("Turm7c_3_rail", 6, rail),
            ],
            ..Model::default()
        }
    }

    #[test]
    fn masts_are_found_with_their_scope() {
        let model = tower();
        let rigs = MastRig::of(&model, &[0..1, 1..2, 2..3]);
        assert_eq!(rigs.len(), 2);
        assert_eq!(rigs[0].scope, Scope::Attack);
        assert_eq!(rigs[0].instances, vec![0]);
        assert_eq!(rigs[1].scope, Scope::Observation);
        assert_eq!(rigs[1].instances, vec![1]);
        assert!((rigs[0].head.y - 5.26).abs() < 1e-5);
        assert!(rigs[0].carries(2) && !rigs[0].carries(4));
        // Names alone decide without the mount points.
        assert!(is_mast_node("NSS_Uboat21_PERISCOP_F"));
        assert!(!is_mast_node("Turm7c_3_periscop B_ShipWake"));
        assert!(!is_mast_node("SHD_Turm7c_1_periscop F_High"));
        let bare = Model {
            nodes: vec![ModelNode {
                name: "NSS_Uboat21_PERISCOP_B".into(),
                parent: None,
                local: Mat4::IDENTITY,
            }],
            ..Model::default()
        };
        assert_eq!(scope_of(&bare, 0, &(0..1)), Some(Scope::Attack));
    }

    #[test]
    fn the_head_follows_the_raised_share() {
        let model = tower();
        let rigs = MastRig::of(&model, &[0..1, 1..2, 2..3]);
        let attack = &rigs[0];
        // Housed: the model's rest pose.
        assert_eq!(attack.transform(0.0), Mat4::IDENTITY);
        assert_eq!(attack.head_at(0.0), attack.head);
        for e in [0.25, 0.5, 1.0] {
            let h = attack.head_at(e).y - attack.head.y;
            assert!((f64::from(h) - e * TRAVEL).abs() < 1e-5, "{e}: {h}");
        }
        // Beyond the travel it stays fully raised.
        assert_eq!(attack.head_at(2.0), attack.head_at(1.0));

        // Drawn: only the raised mast's instances move.
        let moved: Vec<(usize, Mat4)> = lifts(&rigs, [0.5, 0.0]).collect();
        assert_eq!(moved.len(), 1);
        assert_eq!(moved[0].0, 0);
        let lift = moved[0].1.w_axis;
        assert!((f64::from(lift.y) - 0.5 * TRAVEL).abs() < 1e-5 && lift.x == 0.0);
        assert!(lifts(&rigs, [0.0, 0.0]).next().is_none());
    }
}
