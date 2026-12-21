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
//!
//! A snorkel is an `obj_Snorkel` controller (an embedded `obj_Extensible`): on the boat's own
//! model (the XXI's) or on the equipment her `.eqp` mounts on the `SNK` point (the VII and
//! IX). [`snorkel_mast`] gives its node, how it moves ([`SnorkelKind`]: a node standing
//! upright rises along its axis by `max_height`, any other swings about its foot from its
//! stowed angle up to vertical), its time `ext_time` and its head, for the renderer and the
//! simulation alike.

use std::ops::Range;

use glam::{Mat4, Vec3};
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

/// A snorkel node whose up axis has more than this upward component stands upright and
/// rises along it ([`SnorkelKind::Vertical`]; about 25° from vertical); any other is hinged.
/// *Reference.*
pub const UPRIGHT: f32 = 0.9;

/// How a snorkel mast moves ([`snorkel_mast`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SnorkelKind {
    /// The node stands upright ([`UPRIGHT`]): it rises along its axis by its travel
    /// (`max_height`), like a periscope (the XXI's).
    Vertical,
    /// The node lies along the casing: it swings about its foot from its stowed angle up to
    /// vertical (the VII's and IX's, mounted on the `SNK` point).
    Hinged,
}

/// The snorkel mast of a model ([`snorkel_mast`]).
#[derive(Debug, Clone, PartialEq)]
pub struct SnorkelGeometry {
    /// The snorkel's node (index into [`Model::nodes`]).
    pub node: usize,
    /// The node and its subtree (pre-order), which move with it.
    pub nodes: Range<usize>,
    /// How it moves.
    pub kind: SnorkelKind,
    /// The node's up axis at rest (model space, unit): along the mast from its foot.
    pub axis: Vec3,
    /// The node's origin at rest (model space): the mast's foot, where a hinged mast turns.
    pub pivot: Vec3,
    /// How far the mast reaches from its foot along its axis (m): the farthest point of its
    /// geometry.
    pub reach: f32,
    /// Full travel of a vertical mast (m, `max_height`; 0 for the hinged ones in the data).
    pub travel: f32,
    /// Time for the full travel or swing (s, `ext_time`).
    pub ext_time: f32,
}

impl SnorkelGeometry {
    /// The axis' angle above the horizontal at rest (radians; about π/2 for a vertical mast,
    /// about 0 for one lying along the casing).
    pub fn stowed(&self) -> f32 {
        self.axis.y.clamp(-1.0, 1.0).asin()
    }

    /// The axis a hinged mast turns about (model space, unit, horizontal): the one that
    /// swings its axis up towards vertical.
    pub fn hinge(&self) -> Vec3 {
        let h = self.axis.cross(Vec3::Y).normalize_or_zero();
        if h == Vec3::ZERO { Vec3::X } else { h }
    }

    /// The model-space move of the mast from its rest pose at the raised share `level`
    /// (0 = stowed, the rest pose; 1 = fully raised): a vertical mast lifted `level ×
    /// travel` along its axis, a hinged one turned `level × (π/2 − stowed)` about its
    /// [`hinge`](Self::hinge) through its foot.
    pub fn transform(&self, level: f64) -> Mat4 {
        let l = level.clamp(0.0, 1.0) as f32;
        match self.kind {
            SnorkelKind::Vertical => Mat4::from_translation(self.axis * (l * self.travel)),
            SnorkelKind::Hinged => {
                let angle = l * (std::f32::consts::FRAC_PI_2 - self.stowed());
                Mat4::from_translation(self.pivot)
                    * Mat4::from_axis_angle(self.hinge(), angle)
                    * Mat4::from_translation(-self.pivot)
            }
        }
    }

    /// The head at rest (model space): the far end of the mast along its axis.
    pub fn head(&self) -> Vec3 {
        self.pivot + self.axis * self.reach
    }

    /// The head (model space) at the raised share `level`.
    pub fn head_at(&self, level: f64) -> Vec3 {
        self.transform(level).transform_point3(self.head())
    }
}

/// The snorkel mast of a model: the first `obj_Snorkel` controller whose node draws
/// geometry, its kind from its node's up axis ([`UPRIGHT`]), its reach from its subtree's
/// geometry. `None` without one (a boat without a snorkel, or one whose snorkel equipment
/// carries no controller).
pub fn snorkel_mast(model: &Model) -> Option<SnorkelGeometry> {
    let world = worlds(model);
    model
        .extensibles
        .iter()
        .filter(|e| e.snorkel)
        .find_map(|e| {
            let w = world.get(e.node).copied().unwrap_or_default();
            let axis = w.transform_vector3(Vec3::Y).normalize_or_zero();
            let axis = if axis == Vec3::ZERO { Vec3::Y } else { axis };
            let pivot = w.w_axis.truncate();
            let nodes = subtree(model, e.node);
            let reach = model
                .parts
                .iter()
                .filter(|p| nodes.contains(&p.node))
                .flat_map(|p| {
                    let Aabb { min: a, max: b } = p.mesh.bounds;
                    (0..8).map(move |i| {
                        let corner = Vec3::new(
                            if i & 1 == 0 { a.x } else { b.x },
                            if i & 2 == 0 { a.y } else { b.y },
                            if i & 4 == 0 { a.z } else { b.z },
                        );
                        (p.transform.transform_point3(corner) - pivot).dot(axis)
                    })
                })
                .reduce(f32::max)?;
            Some(SnorkelGeometry {
                node: e.node,
                nodes,
                kind: if axis.y > UPRIGHT {
                    SnorkelKind::Vertical
                } else {
                    SnorkelKind::Hinged
                },
                axis,
                pivot,
                reach: reach.max(0.0),
                travel: e.max_height.max(0.0),
                ext_time: e.ext_time,
            })
        })
}

/// What raises a mast that can cut the water ([`WaterlineMast`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MastRaise {
    /// A periscope (0 attack, 1 observation): its head rises by its travel times the
    /// periscope's raised share.
    Periscope(usize),
    /// The snorkel ([`snorkel_mast`]): its head lifted (vertical) or swung up (hinged) by
    /// the snorkel's raised share ([`WaterlineMast::snorkel`]).
    Snorkel,
    /// Any other mast (aerial and radar masts, a snorkel-like mast): its feather stands
    /// where the model draws it at rest.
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
    /// The snorkel's geometry ([`MastRaise::Snorkel`]): its head at a raised share
    /// ([`SnorkelGeometry::head_at`]); `None` for any other mast.
    pub snorkel: Option<SnorkelGeometry>,
}

impl WaterlineMast {
    /// The head (model space) at the raised share `share` (ignored for a fixed mast): a
    /// snorkel's lifted or swung by its geometry, any other's along its axis.
    pub fn head_at(&self, share: f64) -> Vec3 {
        match &self.snorkel {
            Some(s) => s.head_at(share),
            None => self.head + self.axis * (share.clamp(0.0, 1.0) as f32 * self.travel),
        }
    }
}

/// Every mast of a model that can cut the water: the periscopes ([`periscope_masts`]), the
/// snorkel ([`snorkel_mast`], vertical or hinged, [`MastRaise::Snorkel`]) and the other
/// `obj_Extensible` / `obj_Snorkel` parts that draw geometry (aerial and radar masts,
/// `type` 3; a snorkel-like `type` 5), each at most once.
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
            snorkel: None,
        })
        .collect();
    let on_periscope = |node: usize| periscopes.iter().any(|m| m.nodes.contains(&node));
    let mut seen: Vec<usize> = Vec::new();
    // The snorkel: its head where its raised share puts it.
    if let Some(s) = snorkel_mast(model) {
        seen.push(s.node);
        out.push(WaterlineMast {
            raise: MastRaise::Snorkel,
            head: s.head(),
            axis: s.axis,
            travel: s.travel,
            width: own_width(s.node),
            snorkel: Some(s),
        });
    }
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
            snorkel: None,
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

    /// A hull node with a snorkel node under it at `foot`, turned `local` (its geometry
    /// 0..6.5 m along its own up axis), its `obj_Snorkel` 0 m / 10 s, and a child piece
    /// riding on it.
    fn snorkel_boat(foot: Vec3, local: Mat4, max_height: f32) -> Model {
        let tube = Arc::new(MeshAsset {
            positions: vec![Vec3::new(-0.15, 0.0, -0.3), Vec3::new(0.15, 6.5, 0.3)],
            bounds: Aabb::new(Vec3::new(-0.15, 0.0, -0.3), Vec3::new(0.15, 6.5, 0.3)),
            ..MeshAsset::default()
        });
        let at = Mat4::from_translation(foot) * local;
        Model {
            nodes: vec![
                ModelNode {
                    name: "hull".into(),
                    parent: None,
                    local: Mat4::IDENTITY,
                },
                ModelNode {
                    name: "snorkel".into(),
                    parent: Some(0),
                    local: at,
                },
                ModelNode {
                    name: "wake".into(),
                    parent: Some(1),
                    local: Mat4::IDENTITY,
                },
            ],
            parts: vec![Part {
                name: "snorkel".into(),
                node: 1,
                transform: at,
                mesh: tube,
            }],
            extensibles: vec![Extensible {
                node: 1,
                kind: 5,
                max_height,
                ext_time: 10.0,
                snorkel: true,
            }],
            ..Model::default()
        }
    }

    #[test]
    fn a_snorkel_lying_along_the_casing_swings_up_to_vertical_about_its_foot() {
        // Mounted lying forward (its up axis turned to −Z, the bow) at 1.2 m.
        let foot = Vec3::new(-1.15, 1.2, -4.1);
        let lying = Mat4::from_rotation_x(-std::f32::consts::FRAC_PI_2);
        let s = snorkel_mast(&snorkel_boat(foot, lying, 0.0)).unwrap();
        assert_eq!(s.kind, SnorkelKind::Hinged);
        assert_eq!((s.node, s.nodes.clone()), (1, 1..3));
        assert!((s.axis - Vec3::NEG_Z).length() < 1e-5, "{}", s.axis);
        assert!(s.stowed().abs() < 1e-5);
        assert!((s.reach - 6.5).abs() < 1e-4);
        assert_eq!(s.ext_time, 10.0);
        // Stowed: the rest pose, the head 6.5 m forward along the deck.
        assert!(s.transform(0.0).abs_diff_eq(Mat4::IDENTITY, 1e-6));
        assert!((s.head() - (foot + Vec3::new(0.0, 0.0, -6.5))).length() < 1e-4);
        // Fully raised: standing straight up over its foot (90°), the foot unmoved.
        assert!((s.head_at(1.0) - (foot + Vec3::new(0.0, 6.5, 0.0))).length() < 1e-4);
        assert!((s.transform(1.0).transform_point3(foot) - foot).length() < 1e-5);
        // Half way: 45°.
        let h = s.head_at(0.5) - foot;
        assert!((h.y - h.z.abs()).abs() < 1e-4 && h.z < 0.0, "{h}");
        // Stowed tilted up 10°: it swings the remaining 80°.
        let tilted = Mat4::from_rotation_x(-80f32.to_radians());
        let t = snorkel_mast(&snorkel_boat(foot, tilted, 0.0)).unwrap();
        assert_eq!(t.kind, SnorkelKind::Hinged);
        assert!((t.stowed() - 10f32.to_radians()).abs() < 1e-5);
        assert!((t.head_at(1.0) - (foot + Vec3::new(0.0, 6.5, 0.0))).length() < 1e-4);
        // Its feather's head swings with it: along the deck stowed, over its foot raised.
        let w = waterline_masts(&snorkel_boat(foot, lying, 0.0));
        assert_eq!(w.len(), 1);
        assert_eq!(w[0].raise, MastRaise::Snorkel);
        assert!((w[0].head_at(0.0) - s.head()).length() < 1e-5);
        assert!((w[0].head_at(1.0) - s.head_at(1.0)).length() < 1e-5);
    }

    #[test]
    fn an_upright_snorkel_rises_along_its_axis_by_its_travel() {
        let foot = Vec3::new(0.95, -1.3, -0.1);
        let model = snorkel_boat(foot, Mat4::IDENTITY, 5.0);
        let s = snorkel_mast(&model).unwrap();
        assert_eq!(s.kind, SnorkelKind::Vertical);
        assert_eq!((s.travel, s.ext_time), (5.0, 10.0));
        assert!((s.head().y - 5.2).abs() < 1e-4);
        assert!((s.head_at(0.5).y - 7.7).abs() < 1e-4);
        assert!((s.head_at(1.0).y - 10.2).abs() < 1e-4);
        assert_eq!(s.head_at(2.0), s.head_at(1.0));
        // About 20° from vertical still counts as upright (dot 0.94); 30° does not.
        let lean = |deg: f32| {
            snorkel_mast(&snorkel_boat(
                foot,
                Mat4::from_rotation_x(deg.to_radians()),
                5.0,
            ))
            .unwrap()
            .kind
        };
        assert_eq!(lean(20.0), SnorkelKind::Vertical);
        assert_eq!(lean(30.0), SnorkelKind::Hinged);
        // A vertical snorkel's feather rises with it.
        let w = waterline_masts(&model);
        assert_eq!(w.len(), 1);
        assert_eq!(w[0].raise, MastRaise::Snorkel);
        assert!((w[0].head_at(1.0).y - 10.2).abs() < 1e-4);
        // Only an `obj_Snorkel` makes a snorkel (a `type` 5 halyard does not).
        let mut halyard = model;
        halyard.extensibles[0].snorkel = false;
        assert!(snorkel_mast(&halyard).is_none());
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
