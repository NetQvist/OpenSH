//! Control surfaces of a ship or boat model: rudders, bow planes and stern planes, each with
//! the hinge it turns about (`notes/formats/dat/unit-assembly.md`, "Control surfaces").
//!
//! The unit's same-stem `.sim` names the nodes (`notes/formats/sim/README.md`): `Rudders.Objects`
//! of its `unit_Ship` (embedded in `unit_Submarine`), `Front_diveplane.Objects` and
//! `Rear_diveplane.Objects` of `unit_Submarine`. A kind the `.sim` names no node of (the mods'
//! AI-only boats list only their rudders) falls back to the node names ([`kind_of_name`]).
//!
//! The hinge comes from the node's geometry ([`hinge_of`]): the axis is model Y for a rudder
//! and model X for a plane, through the node's origin when the modellers put it on the
//! surface's forward part (where the stock and gwx surfaces are pivoted), else through the
//! leading part of the geometry.
//!
//! A diving plane whose node is turned about the vertical (the XXI's bow planes, about 80°,
//! lying flat along the casing) is modelled folded ([`PlaneFold`]): its node's turn undone
//! rigs it out across the hull, and the hinge is taken from that rigged-out pose.

use glam::{Mat4, Vec3};
use opensh_formats::controllers::{self, Value};
use opensh_vfs::Vfs;

use crate::model::{AssetCache, Model};

/// What a control surface does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SurfaceKind {
    /// A rudder: turns about a vertical hinge.
    Rudder,
    /// A forward diving plane: turns about a transverse hinge.
    BowPlanes,
    /// An after diving plane: turns about a transverse hinge.
    SternPlanes,
}

/// The node names of a unit's control surfaces as its `.sim` lists them (empty entries and
/// the `<marker>` placeholder dropped).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SurfaceNames {
    /// `Rudders.Objects`.
    pub rudders: Vec<String>,
    /// `Front_diveplane.Objects`.
    pub bow_planes: Vec<String>,
    /// `Rear_diveplane.Objects`.
    pub stern_planes: Vec<String>,
}

impl SurfaceNames {
    /// The names listed for `kind`.
    pub fn of(&self, kind: SurfaceKind) -> &[String] {
        match kind {
            SurfaceKind::Rudder => &self.rudders,
            SurfaceKind::BowPlanes => &self.bow_planes,
            SurfaceKind::SternPlanes => &self.stern_planes,
        }
    }

    /// No surface listed.
    pub fn is_empty(&self) -> bool {
        self.rudders.is_empty() && self.bow_planes.is_empty() && self.stern_planes.is_empty()
    }
}

/// A control surface of a model and its hinge (model space, engine frame: +X starboard,
/// +Y up, −Z bow).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ControlSurface {
    /// What it does.
    pub kind: SurfaceKind,
    /// The node that turns, its subtree with it (index into [`Model::nodes`]).
    pub node: usize,
    /// A point on the hinge line.
    pub hinge: Vec3,
    /// The hinge axis (unit): +Y for a rudder, +X for a plane, so that a positive turn
    /// about it swings the trailing edge (aft, +Z) to starboard (rudder) or down (plane).
    pub axis: Vec3,
    /// The surface's extent aft of the hinge (m; its chord behind the hinge), rigged out.
    pub chord_aft: f32,
    /// How a plane modelled folded rigs out (`None`: modelled out, the usual case).
    pub fold: Option<PlaneFold>,
}

/// A diving plane modelled folded against the hull: the node's own turn about the vertical
/// lays it along the casing, so turning the model's pose by `angle` about `axis` through
/// `pivot` (the node's origin) undoes it and rigs the plane out across the hull
/// (`notes/formats/dat/unit-assembly.md`, "Control surfaces"). Model space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlaneFold {
    /// The node's origin, the point the plane swings about.
    pub pivot: Vec3,
    /// The swing axis (unit; about model Y).
    pub axis: Vec3,
    /// The swing from the modelled (folded) pose to rigged out (radians).
    pub angle: f32,
}

impl PlaneFold {
    /// The least turn of a plane node about the vertical read as a fold (radians, 10°;
    /// *ours*: the XXI's are 80°, every other plane node of the three sets is unturned).
    pub const MIN_ANGLE: f32 = 10.0 * std::f32::consts::PI / 180.0;

    /// The fold of a plane node with the model-space transform `world` and node-local
    /// transform `local`: `Some` when the node is turned about the vertical (axis within
    /// about 25° of Y) by at least [`Self::MIN_ANGLE`].
    pub fn of_node(world: Mat4, local: Mat4) -> Option<PlaneFold> {
        let (_, own, _) = local.to_scale_rotation_translation();
        let (_, parent, _) = (world * local.inverse()).to_scale_rotation_translation();
        // The node's own turn seen in model axes, undone.
        let undo = parent * own.inverse() * parent.inverse();
        let (axis, angle) = undo.to_axis_angle();
        // The short way round.
        let angle = if angle > std::f32::consts::PI {
            angle - std::f32::consts::TAU
        } else {
            angle
        };
        (angle.abs() >= Self::MIN_ANGLE && axis.y.abs() > 0.9).then_some(PlaneFold {
            pivot: world.w_axis.truncate(),
            axis,
            angle,
        })
    }

    /// The model-space turn rigging the plane `out` of the way (0 as modelled, folded ..=
    /// 1 out).
    pub fn transform(&self, out: f32) -> Mat4 {
        Mat4::from_translation(self.pivot)
            * Mat4::from_axis_angle(self.axis, self.angle * out.clamp(0.0, 1.0))
            * Mat4::from_translation(-self.pivot)
    }
}

/// Reads the control surfaces' node names from the same-stem `.sim` of `dat_path` (empty
/// when there is none or it lists none).
pub fn surface_names(vfs: &Vfs, cache: &mut AssetCache, dat_path: &str) -> SurfaceNames {
    let sim = opensh_vfs::sibling(dat_path, "sim");
    let mut out = SurfaceNames::default();
    if !vfs.exists(&sim) {
        return out;
    }
    let Ok(scene) = cache.scene(vfs, &sim) else {
        return out;
    };
    for c in &scene.controllers {
        let class = c.class.as_str();
        let prefix = if class.eq_ignore_ascii_case("unit_Ship") {
            ""
        } else if class.eq_ignore_ascii_case("unit_Submarine") {
            "unit_Ship."
        } else {
            continue;
        };
        let Ok(body) = controllers::decode(c) else {
            tracing::debug!("{sim}: undecodable {class}");
            continue;
        };
        let Some(t) = body.tree() else { continue };
        let list = |key: &str| -> Vec<String> {
            t.get(key)
                .and_then(Value::as_strings)
                .map(|l| {
                    l.filter(|s| !s.trim().is_empty() && s.trim() != "<marker>")
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default()
        };
        out.rudders
            .extend(list(&format!("{prefix}Rudders.Objects")));
        out.bow_planes.extend(list("Front_diveplane.Objects"));
        out.stern_planes.extend(list("Rear_diveplane.Objects"));
    }
    out
}

/// A node name for matching: lower case, trimmed, runs of spaces as one `_`.
pub(crate) fn match_name(name: &str) -> String {
    name.split_whitespace()
        .collect::<Vec<_>>()
        .join("_")
        .to_ascii_lowercase()
}

/// The surface a node name stands for, for a kind the unit's `.sim` lists none of: `rudder`
/// / `ruder`, and `plane` with a forward token (`f`, `fw`, `front`, `bow`, or `fplane`,
/// `bowplane…`) or an after one (`b`, `bk`, `back`, `rear`, `stern`, or `bplane`,
/// `sternplane…`). Shadow volumes (`SHD_…`), reflection proxies, sound anchors (`aud_…`)
/// and brackets (`…sup…`) are none.
pub fn kind_of_name(name: &str) -> Option<SurfaceKind> {
    let n = match_name(name);
    if n.starts_with("aud_") || n.contains("shd_") || n.contains("reflect") || n.contains("sup") {
        return None;
    }
    if n.contains("rudder") || n.contains("ruder") {
        return Some(SurfaceKind::Rudder);
    }
    if !n.contains("plane") || n.contains("airplane") {
        return None;
    }
    let tokens: Vec<&str> = n.split(|c: char| !c.is_ascii_alphanumeric()).collect();
    let has = |t: &[&str]| {
        tokens
            .iter()
            .any(|x| t.contains(x) || t.iter().any(|p| p.len() > 2 && x.starts_with(p)))
    };
    if has(&["f", "fw", "front", "bow", "fplane", "bowplane"]) {
        Some(SurfaceKind::BowPlanes)
    } else if has(&["b", "bk", "back", "rear", "stern", "bplane", "sternplane"]) {
        Some(SurfaceKind::SternPlanes)
    } else {
        None
    }
}

/// The model's node for a listed name: exact, else trimmed and case-insensitive with runs
/// of spaces alike.
pub(crate) fn find_node(model: &Model, name: &str) -> Option<usize> {
    model.nodes.iter().position(|n| n.name == name).or_else(|| {
        let want = match_name(name);
        model.nodes.iter().position(|n| match_name(&n.name) == want)
    })
}

/// The model-space transform of every node (parents precede children).
pub(crate) fn node_worlds(model: &Model) -> Vec<Mat4> {
    let mut out: Vec<Mat4> = Vec::with_capacity(model.nodes.len());
    for n in &model.nodes {
        let parent = n.parent.and_then(|p| out.get(p)).copied();
        out.push(parent.map_or(n.local, |p| p * n.local));
    }
    out
}

/// The hinge of a surface of `kind` whose node has the model-space transform `node` and
/// whose geometry (model space) is `points`: `(hinge point, chord aft of it)`.
///
/// The hinge runs along model Y (rudder) or X (plane). It goes through the node's origin
/// when that lies within the surface's length and in its forward half (the modellers'
/// pivot); else through the point a quarter of the length aft of the leading edge (the
/// stock of a balanced surface, our choice), at the middle of the surface across.
pub fn hinge_of(kind: SurfaceKind, node: Mat4, points: &[Vec3]) -> Option<(Vec3, f32)> {
    let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    for p in points {
        lo = lo.min(*p);
        hi = hi.max(*p);
    }
    if points.is_empty() || !lo.is_finite() || !hi.is_finite() {
        return None;
    }
    let length = hi.z - lo.z;
    // A surface without extent along the hull (a flat placeholder) has no hinge.
    if length < 0.05 {
        return None;
    }
    let origin = node.w_axis.truncate();
    let centre = 0.5 * (lo + hi);
    // The bow is −Z: the leading edge is the smallest z.
    let pivoted = origin.z >= lo.z - 0.05 * length && origin.z <= centre.z + 0.05 * length;
    let along = if pivoted {
        origin.z.clamp(lo.z, hi.z)
    } else {
        lo.z + 0.25 * length
    };
    let hinge = match kind {
        // A vertical hinge: across (x) at the surface's middle or the pivot.
        SurfaceKind::Rudder => {
            let x = if pivoted && origin.x >= lo.x && origin.x <= hi.x {
                origin.x
            } else {
                centre.x
            };
            Vec3::new(x, centre.y, along)
        }
        // A transverse hinge: height at the pivot or the surface's middle.
        SurfaceKind::BowPlanes | SurfaceKind::SternPlanes => {
            let y = if pivoted && origin.y >= lo.y - 0.1 && origin.y <= hi.y + 0.1 {
                origin.y
            } else {
                centre.y
            };
            Vec3::new(centre.x, y, along)
        }
    };
    Some((hinge, (hi.z - along).max(0.0)))
}

/// The control surfaces of `model` from the `.sim` lists `names` (or, with none found, from
/// the node names), each with its hinge. A listed node without geometry under it is
/// skipped; a node listed under a node already taken is skipped (it turns with it).
pub fn control_surfaces(model: &Model, names: &SurfaceNames) -> Vec<ControlSurface> {
    let mut picked: Vec<(SurfaceKind, usize)> = Vec::new();
    for kind in [
        SurfaceKind::Rudder,
        SurfaceKind::BowPlanes,
        SurfaceKind::SternPlanes,
    ] {
        let before = picked.len();
        for name in names.of(kind) {
            match find_node(model, name) {
                Some(i) if !picked.iter().any(|&(_, j)| j == i) => picked.push((kind, i)),
                Some(_) => {}
                None => tracing::debug!("control surface {name:?} not in the model"),
            }
        }
        // The mods' AI-only boats list only their rudders: the rest by name.
        if picked.len() == before {
            let by_name: Vec<(SurfaceKind, usize)> = model
                .nodes
                .iter()
                .enumerate()
                .filter(|&(i, n)| {
                    kind_of_name(&n.name) == Some(kind) && !picked.iter().any(|&(_, j)| j == i)
                })
                .map(|(i, _)| (kind, i))
                .collect();
            picked.extend(by_name);
        }
    }
    // A surface under another one turns with it.
    let nested: Vec<bool> = picked
        .iter()
        .map(|&(_, i)| {
            picked
                .iter()
                .any(|&(_, j)| j != i && model.is_descendant(i, j))
        })
        .collect();
    let worlds = node_worlds(model);
    let bounds = model.bounds();
    let mut out = Vec::new();
    for (&(kind, node), nested) in picked.iter().zip(nested) {
        if nested {
            continue;
        }
        let points: Vec<Vec3> = model
            .parts
            .iter()
            .filter(|p| model.is_descendant(p.node, node))
            .flat_map(|p| {
                p.mesh
                    .positions
                    .iter()
                    .map(|&v| p.transform.transform_point3(v))
            })
            .collect();
        let Some(&world) = worlds.get(node) else {
            continue;
        };
        // A plane modelled folded: its hinge from the rigged-out pose.
        let fold = match kind {
            SurfaceKind::Rudder => None,
            SurfaceKind::BowPlanes | SurfaceKind::SternPlanes => {
                PlaneFold::of_node(world, model.nodes[node].local)
            }
        };
        let (world, points) = match fold {
            Some(f) => {
                let out = f.transform(1.0);
                let points = points.iter().map(|&p| out.transform_point3(p)).collect();
                (out * world, points)
            }
            None => (world, points),
        };
        let Some((hinge, chord_aft)) = hinge_of(kind, world, &points) else {
            continue;
        };
        // A node placed far from its own hull (some mod ships) is not turned.
        if bounds.is_some_and(|b| {
            hinge.cmplt(b.min - Vec3::splat(1.0)).any()
                || hinge.cmpgt(b.max + Vec3::splat(1.0)).any()
        }) {
            tracing::debug!(
                "control surface {:?} outside its model",
                model.nodes[node].name
            );
            continue;
        }
        out.push(ControlSurface {
            kind,
            node,
            hinge,
            axis: match kind {
                SurfaceKind::Rudder => Vec3::Y,
                SurfaceKind::BowPlanes | SurfaceKind::SternPlanes => Vec3::X,
            },
            chord_aft,
            fold,
        });
    }
    out
}

#[cfg(test)]
mod tests;
