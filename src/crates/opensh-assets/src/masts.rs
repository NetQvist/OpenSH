//! Periscope masts of an assembled boat model (`notes/formats/dat/unit-assembly.md`, "Periscope masts";
//! `notes/formats/sim/objects.md`, `obj_Extensible`).
//!
//! A conning tower's `.sim` (the XXI's own `.sim`) puts an `obj_Extensible` controller on
//! each periscope tube node: `type` 0 the attack periscope (the aft `…periscop B…` tube,
//! mount point `cfg#O02`), 1 the observation periscope (the forward `F` tube, `cfg#O03`),
//! `max_height` its travel (m) and `ext_time` the time for the full travel (s). The tube's
//! rest pose is housed; [`periscope_masts`] gives each mast's housed head, the direction it
//! rises and its travel, for the renderer (moving the tube) and the simulation (the head's
//! height above the boat's reference point) alike.

use std::ops::Range;

use glam::Vec3;

use crate::model::Model;

/// A mast whose head stands more than this above the rest of its tower (m) is modelled
/// raised (the OAE/GWX VIIF's, 4.6 m; the housed heads of the other towers stand at most
/// 0.6 m above it, a type IID's). *Our threshold.*
pub const RAISED_AT_REST: f32 = 1.5;

/// A periscope mast of a model.
#[derive(Debug, Clone, PartialEq)]
pub struct MastGeometry {
    /// 0 attack, 1 observation (the controller's `type`).
    pub scope: usize,
    /// The tube node (index into [`Model::nodes`]).
    pub node: usize,
    /// The node and its subtree (pre-order), which move with it.
    pub nodes: Range<usize>,
    /// Direction it rises (model space, unit): the node's up axis.
    pub axis: Vec3,
    /// The head housed (model space, metres; y = height above the model's origin, the
    /// boat's reference point at the waterline).
    pub head: Vec3,
    /// How far the rest pose stands raised (m; 0 but for a mast modelled raised).
    pub drop: f32,
    /// Full travel (m, `max_height`).
    pub travel: f32,
    /// Time for the full travel (s, `ext_time`).
    pub ext_time: f32,
}

/// The nodes `node` and below: pre-order puts a subtree in one run of indices.
fn subtree(model: &Model, node: usize) -> Range<usize> {
    let end = (node + 1..model.nodes.len())
        .find(|&i| !model.is_descendant(i, node))
        .unwrap_or(model.nodes.len());
    node..end
}

/// Model-space rest transforms of all nodes.
fn worlds(model: &Model) -> Vec<glam::Mat4> {
    let mut out: Vec<glam::Mat4> = Vec::with_capacity(model.nodes.len());
    for n in &model.nodes {
        let parent = n.parent.and_then(|p| out.get(p)).copied();
        out.push(parent.map_or(n.local, |p| p * n.local));
    }
    out
}

/// The attack and observation masts of a model (at most one each, the first found), from
/// its `obj_Extensible` controllers of `type` 0 and 1 whose node draws geometry.
pub fn periscope_masts(model: &Model) -> Vec<MastGeometry> {
    let world = worlds(model);
    let mast_nodes: Vec<Range<usize>> = model
        .extensibles
        .iter()
        .filter(|e| matches!(e.kind, 0 | 1))
        .map(|e| subtree(model, e.node))
        .collect();
    let on_mast = |node: usize| mast_nodes.iter().any(|r| r.contains(&node));
    let mut out: Vec<MastGeometry> = Vec::new();
    for e in &model.extensibles {
        let scope = match e.kind {
            0 => 0,
            1 => 1,
            _ => continue,
        };
        if out.iter().any(|m| m.scope == scope) {
            continue;
        }
        let Some((_, max)) = model.subtree_bounds(e.node) else {
            continue;
        };
        let w = world.get(e.node).copied().unwrap_or_default();
        let axis = w.transform_vector3(Vec3::Y).normalize_or_zero();
        let axis = if axis == Vec3::ZERO { Vec3::Y } else { axis };
        let base = w.w_axis.truncate();
        // A mast modelled standing well above everything else of its tower (the VIIF's)
        // is raised at rest: housed, its head comes down to the tower's top.
        let tower_top = model.nodes[e.node].parent.and_then(|t| {
            model
                .parts
                .iter()
                .filter(|p| model.is_descendant(p.node, t) && !on_mast(p.node))
                .map(|p| p.transform.transform_point3(p.mesh.bounds.1).y)
                .reduce(f32::max)
        });
        let drop = tower_top
            .map(|t| max.y - t)
            .filter(|&d| d > RAISED_AT_REST)
            .unwrap_or(0.0);
        out.push(MastGeometry {
            scope,
            node: e.node,
            nodes: subtree(model, e.node),
            axis,
            head: Vec3::new(base.x, max.y - drop, base.z),
            drop,
            travel: e.max_height.max(0.0),
            ext_time: e.ext_time,
        });
    }
    out.sort_by_key(|m| m.scope);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Extensible, MeshAsset, ModelNode, Part};
    use glam::Mat4;
    use std::sync::Arc;

    /// A tower (standard 5.3 m high) with an aft attack tube (top at `attack_top`) and a
    /// forward observation tube (top 5.26 m), each with its `obj_Extensible`.
    fn tower(attack_top: f32) -> Model {
        let tube = |z: f32, top: f32| {
            Arc::new(MeshAsset {
                positions: vec![Vec3::new(-0.08, top - 8.76, z), Vec3::new(0.08, top, z)],
                bounds: (Vec3::new(-0.08, top - 8.76, z), Vec3::new(0.08, top, z)),
                ..MeshAsset::default()
            })
        };
        let standard = Arc::new(MeshAsset {
            positions: vec![Vec3::new(-1.0, 4.0, -2.0), Vec3::new(1.0, 5.3, 0.0)],
            bounds: (Vec3::new(-1.0, 4.0, -2.0), Vec3::new(1.0, 5.3, 0.0)),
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
                node("cfg#O02", Some(1)),
                node("periscop F", Some(0)),
                node("standard", Some(0)),
            ],
            parts: vec![
                part("periscop B", 1, tube(-1.4, attack_top)),
                part("periscop F", 3, tube(-3.8, 5.26)),
                part("standard", 4, standard),
            ],
            extensibles: vec![ext(1, 0, 5.0, 16.7), ext(3, 1, 2.5, 8.3)],
            ..Model::default()
        }
    }

    #[test]
    fn masts_come_from_the_extensible_controllers() {
        let m = periscope_masts(&tower(5.26));
        assert_eq!(m.len(), 2);
        assert_eq!((m[0].scope, m[0].node, m[0].nodes.clone()), (0, 1, 1..3));
        assert_eq!((m[0].travel, m[0].ext_time), (5.0, 16.7));
        assert_eq!((m[1].scope, m[1].travel, m[1].ext_time), (1, 2.5, 8.3));
        assert!((m[0].head.y - 5.26).abs() < 1e-5 && m[0].drop == 0.0);
        assert_eq!(m[0].axis, Vec3::Y);
        // Modelled raised: housed at the tower's top.
        let r = periscope_masts(&tower(10.44));
        assert!((r[0].drop - 5.14).abs() < 1e-4, "{}", r[0].drop);
        assert!((r[0].head.y - 5.3).abs() < 1e-4);
    }
}
