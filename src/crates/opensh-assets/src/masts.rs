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
use opensh_core::bounds::Aabb;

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
        let Some(Aabb { max, .. }) = model.subtree_bounds(e.node) else {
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
                .map(|p| p.transform.transform_point3(p.mesh.bounds.max).y)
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

/// What raises a mast that can cut the water ([`WaterlineMast`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MastRaise {
    /// A periscope (0 attack, 1 observation): its head rises by its travel times the
    /// periscope's raised share.
    Periscope(usize),
    /// Any other mast (aerial and radar masts, the snorkel, a snorkel-like mast): it stands
    /// as the model draws it.
    Fixed,
}

/// A mast that leaves its own feather on the sea where its head stands above the water
/// (`documentation/rendering/effects/wake-wash-and-cost.md`, "Mast feathers").
#[derive(Debug, Clone, PartialEq)]
pub struct WaterlineMast {
    /// What raises it.
    pub raise: MastRaise,
    /// Its head housed (model space; a fixed mast's as drawn): over the mast's node, at
    /// the top of its geometry.
    pub head: Vec3,
    /// Direction it rises (model space, unit).
    pub axis: Vec3,
    /// Full travel (m; 0 for a fixed mast).
    pub travel: f32,
    /// Breadth (m) of the mast's own geometry (its node's parts, not what rides on it):
    /// the x extent, the boat's beam direction.
    pub width: f32,
}

impl WaterlineMast {
    /// The head (model space) at the raised share `share` (ignored for a fixed mast).
    pub fn head_at(&self, share: f64) -> Vec3 {
        self.head + self.axis * (share.clamp(0.0, 1.0) as f32 * self.travel)
    }
}

/// Every mast of a model that can cut the water: the periscopes ([`periscope_masts`]) and
/// the other `obj_Extensible` / `obj_Snorkel` parts that draw geometry (aerial and radar
/// masts, `type` 3; a snorkel; a snorkel-like `type` 5), each at most once.
pub fn waterline_masts(model: &Model) -> Vec<WaterlineMast> {
    let own_width = |node: usize| {
        crate::model::bounds_of(model.parts.iter().filter(|p| p.node == node))
            .or_else(|| model.subtree_bounds(node))
            .map_or(0.0, |b| b.max.x - b.min.x)
    };
    let periscopes = periscope_masts(model);
    let mut out: Vec<WaterlineMast> = periscopes
        .iter()
        .map(|m| WaterlineMast {
            raise: MastRaise::Periscope(m.scope),
            head: m.head,
            axis: m.axis,
            travel: m.travel,
            width: own_width(m.node),
        })
        .collect();
    let on_periscope = |node: usize| periscopes.iter().any(|m| m.nodes.contains(&node));
    let mut seen: Vec<usize> = Vec::new();
    for e in &model.extensibles {
        if matches!(e.kind, 0 | 1) || on_periscope(e.node) || seen.contains(&e.node) {
            continue;
        }
        seen.push(e.node);
        let Some(Aabb { min: lo, max: hi }) = model.subtree_bounds(e.node) else {
            continue;
        };
        out.push(WaterlineMast {
            raise: MastRaise::Fixed,
            head: Vec3::new(0.5 * (lo.x + hi.x), hi.y, 0.5 * (lo.z + hi.z)),
            axis: Vec3::Y,
            travel: 0.0,
            width: own_width(e.node),
        });
    }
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
                bounds: Aabb::new(Vec3::new(-0.08, top - 8.76, z), Vec3::new(0.08, top, z)),
                ..MeshAsset::default()
            })
        };
        let standard = Arc::new(MeshAsset {
            positions: vec![Vec3::new(-1.0, 4.0, -2.0), Vec3::new(1.0, 5.3, 0.0)],
            bounds: Aabb::new(Vec3::new(-1.0, 4.0, -2.0), Vec3::new(1.0, 5.3, 0.0)),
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

    #[test]
    fn every_extensible_mast_can_cut_the_water() {
        // Both periscopes (raised by their share) and the standard as a fixed aerial mast.
        let mut model = tower(5.26);
        model.extensibles.push(Extensible {
            node: 4,
            kind: 3,
            max_height: 0.0,
            ext_time: 10.0,
            snorkel: false,
        });
        let m = waterline_masts(&model);
        assert_eq!(m.len(), 3);
        assert_eq!(m[0].raise, MastRaise::Periscope(0));
        assert_eq!(m[1].raise, MastRaise::Periscope(1));
        assert!((m[0].head_at(0.5).y - (5.26 + 2.5)).abs() < 1e-4);
        assert!((m[1].head_at(1.0).y - (5.26 + 2.5)).abs() < 1e-4);
        assert!((m[0].width - 0.16).abs() < 1e-4, "{}", m[0].width);
        assert_eq!(m[2].raise, MastRaise::Fixed);
        assert_eq!(m[2].head_at(1.0), Vec3::new(0.0, 5.3, -1.0));
        assert!((m[2].width - 2.0).abs() < 1e-4);
    }
}
