//! Torpedo-tube doors of a submarine model: per tube the outer shutter in the hull plating
//! and the tube's own cap behind it, each with the keyframe track that opens it
//! (`notes/formats/dat/unit-assembly.md`, "Torpedo-tube doors"; `notes/formats/anm.md`, "Tracks on
//! nodes").
//!
//! The boat's same-stem `.sim` lists the tubes in its `wpn_SubTorpedoSys` controller
//! (`notes/formats/sim/README.md`): `Tubes[].ext_door` names the shutter node, `Tubes[].door` the
//! cap node, in tube order (the bow tubes first; the VIIC's `…Door01_FRU` tube I, starboard
//! upper, then `FLU`, `FRD`, `FLD`, `B`: `R` starboard, `L` port). The model's `.dat` drives each of those
//! nodes with a transform track of its own (no `AnimationObject` binds them,
//! [`crate::anim::node_tracks_from_scene`]): in every playable boat of the three sets the
//! shutter turns from 0 to 3 s and the cap, held until 2.67 s, turns from there to 5 s.
//! Time 0 is the closed door, the last key the open one; the clip played backwards closes
//! it.
//!
//! A listed name not in the model is matched by its part from `door` on (one mod `.sim`
//! names its nodes with another boat's prefix). A model whose `.sim` lists no tubes gets its
//! doors from the node names alone ([`door_part_of_name`]).

use glam::{Mat4, Vec3};
use opensh_formats::controllers::{self, Value};
use opensh_vfs::Vfs;

use crate::anim::{NodeTrack, node_tracks_from_scene};
use crate::model::{AssetCache, Model};
use crate::surfaces::{find_node, match_name, node_worlds};

/// Which part of a tube's door a node is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DoorPart {
    /// The outer shutter flush with the hull (`ext_door`; `Door01`, `EDoor`, `DoorD`).
    Shutter,
    /// The tube's own cap behind the shutter (`door`; `Door02`, `IDoor`, `DoorD_B`).
    Cap,
}

/// The door nodes of one tube as the `.sim` names them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TubeDoorNames {
    /// `Tubes[].ext_door`: the shutter (empty if not given).
    pub shutter: String,
    /// `Tubes[].door`: the cap (empty if not given).
    pub cap: String,
}

/// A boat's torpedo system as its `.sim` gives it (`wpn_SubTorpedoSys`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TorpedoSystem {
    /// The tubes in order.
    pub tubes: Vec<TubeDoorNames>,
    /// `auto_open`: firing opens a closed tube (true in every boat of the three sets).
    pub auto_open: Option<bool>,
    /// `eject_time` (s; 1.2 in stock, 1.2 or 1.271 in the mods).
    pub eject_time: Option<f32>,
}

/// Reads the torpedo system from the same-stem `.sim` of `dat_path` (default when there is
/// none or it has no `wpn_SubTorpedoSys`).
pub fn torpedo_system(vfs: &Vfs, cache: &mut AssetCache, dat_path: &str) -> TorpedoSystem {
    let sim = opensh_vfs::sibling(dat_path, "sim");
    let mut out = TorpedoSystem::default();
    if !vfs.exists(&sim) {
        return out;
    }
    let Ok(scene) = cache.scene(vfs, &sim) else {
        return out;
    };
    for c in &scene.controllers {
        if !c.class.eq_ignore_ascii_case("wpn_SubTorpedoSys") {
            continue;
        }
        let Ok(body) = controllers::decode(c) else {
            tracing::debug!("{sim}: undecodable wpn_SubTorpedoSys");
            continue;
        };
        let Some(t) = body.tree() else { continue };
        out.auto_open = t.get("auto_open").and_then(Value::as_bool);
        out.eject_time = t.get("eject_time").and_then(Value::as_f32);
        let name = |v: &Value, key: &str| {
            v.get(key)
                .and_then(Value::as_str)
                .map(|s| s.trim().to_string())
                .unwrap_or_default()
        };
        out.tubes = t
            .get("Tubes")
            .and_then(Value::as_array)
            .unwrap_or_default()
            .iter()
            .map(|v| TubeDoorNames {
                shutter: name(v, "ext_door"),
                cap: name(v, "door"),
            })
            .collect();
        break;
    }
    out
}

/// The door part a node name stands for, from the names of the three sets: `door01` /
/// `edoor` / `doord` (without `_b`) the shutter, `door02` / `idoor` / `doord_b` the cap.
/// Shadow volumes (`SHD_…`) and other `door` nodes (hatches, gun doors) are none.
pub fn door_part_of_name(name: &str) -> Option<DoorPart> {
    let n = match_name(name);
    if n.contains("shd_") || !n.contains("anim") {
        return None;
    }
    let tokens: Vec<&str> = n.split('_').collect();
    let at = tokens.iter().position(|t| t.contains("door"))?;
    match tokens[at] {
        "door01" | "edoor" => Some(DoorPart::Shutter),
        "door02" | "idoor" => Some(DoorPart::Cap),
        "doord" if tokens.get(at + 1) == Some(&"b") => Some(DoorPart::Cap),
        "doord" => Some(DoorPart::Shutter),
        _ => None,
    }
}

/// One moving part of a tube's door.
#[derive(Debug, Clone, PartialEq)]
pub struct DoorLeaf {
    /// Shutter or cap.
    pub part: DoorPart,
    /// The node that moves, its subtree with it (index into [`Model::nodes`]).
    pub node: usize,
    /// Model-space transform of the node's parent.
    pub parent: Mat4,
    /// The node's keyframe track (engine frame; time 0 closed).
    pub track: NodeTrack,
}

impl DoorLeaf {
    /// The model-space motion of the leaf at `t` seconds into the opening, relative to the
    /// closed door (identity at 0): applied on the left of the leaf's rest transforms.
    pub fn transform(&self, t: f64) -> Mat4 {
        let closed = self.track.local_at(0.0);
        self.parent * self.track.local_at(t) * closed.inverse() * self.parent.inverse()
    }
}

/// The door of one tube.
#[derive(Debug, Clone, PartialEq)]
pub struct TubeDoor {
    /// Tube index as the simulation's tubes: the bow doors first, then the stern doors, each
    /// side in the `.sim` order.
    pub tube: usize,
    /// The tube points aft.
    pub stern: bool,
    /// Its moving parts (one or two).
    pub leaves: Vec<DoorLeaf>,
    /// Seconds from closed to open: the last key over the leaves' tracks.
    pub duration: f32,
    /// Where the tube opens: the middle of the cap at rest (else of the shutter; model
    /// space).
    pub mouth: Vec3,
    /// The way a torpedo leaves (model space, unit): forward (−Z) or aft (+Z).
    pub axis: Vec3,
}

impl TubeDoor {
    /// Seconds into the door's clip for an opening share `open` (0 closed ..= 1 open).
    pub fn time_at(&self, open: f32) -> f64 {
        f64::from(open.clamp(0.0, 1.0) * self.duration)
    }
}

/// The model's node for a listed door name: [`find_node`], else the node whose name has
/// the same part from `door` on.
fn door_node(model: &Model, name: &str) -> Option<usize> {
    if name.is_empty() {
        return None;
    }
    find_node(model, name).or_else(|| {
        let tail = |s: &str| {
            let m = match_name(s);
            m.find("door").map(|i| m[i..].to_string())
        };
        let want = tail(name)?;
        model
            .nodes
            .iter()
            .position(|n| tail(&n.name).as_deref() == Some(want.as_str()))
    })
}

/// Farthest a shutter's node lies from its cap's (m; the stock shutters lie 0.2–3.9 m
/// from theirs, *our choice*).
const PAIR_DISTANCE: f32 = 6.0;

/// The middle of the geometry under `node` at rest (model space).
fn centre_of(model: &Model, node: usize) -> Option<Vec3> {
    let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    for p in model
        .parts
        .iter()
        .filter(|p| model.is_descendant(p.node, node))
    {
        for &v in &p.mesh.positions {
            let w = p.transform.transform_point3(v);
            lo = lo.min(w);
            hi = hi.max(w);
        }
    }
    (lo.cmple(hi).all()).then(|| 0.5 * (lo + hi))
}

/// Pairs the door nodes of a model without a `.sim` list by name: each cap with the
/// nearest shutter within [`PAIR_DISTANCE`] (else none), bow tubes first, then upper before
/// lower, starboard (+X) before port: the order of the listed VIIC's `FRU`, `FLU`, `FRD`,
/// `FLD`, `B` (tube I starboard upper; the observer, 2026-12-13,
/// `notes/observed/combat/torpedo-camera.md`).
fn tubes_by_name(model: &Model) -> Vec<TubeDoorNames> {
    let worlds = node_worlds(model);
    let at = |i: usize| worlds.get(i).map_or(Vec3::ZERO, |m| m.w_axis.truncate());
    let of = |part| -> Vec<usize> {
        (0..model.nodes.len())
            .filter(|&i| door_part_of_name(&model.nodes[i].name) == Some(part))
            .collect()
    };
    let (caps, shutters) = (of(DoorPart::Cap), of(DoorPart::Shutter));
    let mut tubes: Vec<(Vec3, TubeDoorNames)> = caps
        .iter()
        .map(|&c| {
            let shutter = shutters
                .iter()
                .filter(|&&s| at(s).distance(at(c)) < PAIR_DISTANCE)
                .min_by(|&&a, &&b| {
                    at(a)
                        .distance_squared(at(c))
                        .total_cmp(&at(b).distance_squared(at(c)))
                })
                .map(|&s| model.nodes[s].name.clone())
                .unwrap_or_default();
            (
                at(c),
                TubeDoorNames {
                    shutter,
                    cap: model.nodes[c].name.clone(),
                },
            )
        })
        .collect();
    tubes.sort_by(|a, b| {
        (a.0.z > 0.0)
            .cmp(&(b.0.z > 0.0))
            .then(b.0.y.total_cmp(&a.0.y))
            .then(b.0.x.total_cmp(&a.0.x))
    });
    tubes.into_iter().map(|(_, t)| t).collect()
}

/// How far from a shutter vertex the hull's skin is looked for (m), and how closely its
/// normal must face the same way (cosine): the opening's side walls face across.
const SKIN_REACH: f32 = 0.5;
const SKIN_FACING: f32 = 0.7;

/// Gives every shutter vertex the normal of the hull's skin where it lies, so a shut door
/// shades like the hull round it instead of as a flat plate. The data's shutter is a flat
/// panel whose normals differ from the curved skin's by up to about 10°, which reads as a
/// raised plate under a low light. Vertices with no skin near keep theirs. Returns how many
/// vertices changed.
pub fn shade_shutters_as_hull(model: &mut Model, doors: &[TubeDoor]) -> usize {
    let shutters: Vec<usize> = doors
        .iter()
        .flat_map(|d| d.leaves.iter())
        .filter(|l| l.part == DoorPart::Shutter)
        .map(|l| l.node)
        .collect();
    let doorish: Vec<usize> = doors
        .iter()
        .flat_map(|d| d.leaves.iter().map(|l| l.node))
        .collect();
    let under = |model: &Model, node: usize, of: &[usize]| {
        of.iter()
            .any(|&n| node == n || model.is_descendant(node, n))
    };
    // The skin: every vertex of the parts that are not doors, in model space.
    let mut skin: Vec<(Vec3, Vec3)> = Vec::new();
    for p in model
        .parts
        .iter()
        .filter(|p| !under(model, p.node, &doorish))
    {
        let m = p.transform;
        for (v, n) in p.mesh.positions.iter().zip(&p.mesh.normals) {
            skin.push((
                m.transform_point3(*v),
                m.transform_vector3(*n).normalize_or_zero(),
            ));
        }
    }
    let mut changed = 0;
    let targets: Vec<usize> = (0..model.parts.len())
        .filter(|&i| under(model, model.parts[i].node, &shutters))
        .collect();
    for i in targets {
        let part = &mut model.parts[i];
        let m = part.transform;
        let inverse = m.inverse();
        let mesh = std::sync::Arc::make_mut(&mut part.mesh);
        for (v, n) in mesh.positions.iter().zip(mesh.normals.iter_mut()) {
            let at = m.transform_point3(*v);
            let own = m.transform_vector3(*n).normalize_or_zero();
            let near = skin
                .iter()
                .filter(|(p, sn)| sn.dot(own) > SKIN_FACING && p.distance(at) < SKIN_REACH)
                .min_by(|a, b| a.0.distance(at).total_cmp(&b.0.distance(at)));
            if let Some((_, sn)) = near {
                *n = inverse.transform_vector3(*sn).normalize_or(*n);
                changed += 1;
            }
        }
    }
    changed
}

/// The tube doors of `model` (built from `dat_path`) with their tracks: from the `.sim`
/// list `system`, else from the node names. A tube whose door nodes are missing or have no
/// track is left out (logged). Numbered by side: the bow doors first, then the stern doors
/// ([`TubeDoor::tube`]).
pub fn tube_doors(
    vfs: &Vfs,
    cache: &mut AssetCache,
    dat_path: &str,
    model: &Model,
    system: &TorpedoSystem,
) -> Vec<TubeDoor> {
    let tracks = match cache.scene(vfs, dat_path) {
        Ok(scene) => node_tracks_from_scene(&scene, dat_path),
        Err(e) => {
            tracing::debug!("{dat_path}: {e}");
            return Vec::new();
        }
    };
    let names = if system.tubes.is_empty() {
        tubes_by_name(model)
    } else {
        system.tubes.clone()
    };
    doors_from(model, &names, &tracks)
}

/// [`tube_doors`] from the tubes' node names and the model file's node tracks.
pub fn doors_from(model: &Model, tubes: &[TubeDoorNames], tracks: &[NodeTrack]) -> Vec<TubeDoor> {
    let worlds = node_worlds(model);
    let centre = model.bounds().map_or(0.0, |b| 0.5 * (b.min.z + b.max.z));
    let mut out = Vec::new();
    for (tube, names) in tubes.iter().enumerate() {
        let mut leaves = Vec::new();
        for (part, name) in [
            (DoorPart::Shutter, &names.shutter),
            (DoorPart::Cap, &names.cap),
        ] {
            let Some(node) = door_node(model, name) else {
                if !name.is_empty() {
                    tracing::debug!("tube {tube}: door node {name:?} not in the model");
                }
                continue;
            };
            let key = match_name(&model.nodes[node].name);
            let Some(track) = tracks.iter().find(|t| match_name(&t.node) == key) else {
                tracing::debug!("tube {tube}: door node {name:?} has no track");
                continue;
            };
            let parent = model.nodes[node]
                .parent
                .and_then(|p| worlds.get(p))
                .copied()
                .unwrap_or(Mat4::IDENTITY);
            leaves.push(DoorLeaf {
                part,
                node,
                parent,
                track: track.clone(),
            });
        }
        let duration = leaves
            .iter()
            .map(|l| l.track.end_time())
            .fold(0.0, f32::max);
        if leaves.is_empty() || duration <= 0.0 {
            continue;
        }
        let mouth = [DoorPart::Cap, DoorPart::Shutter]
            .iter()
            .find_map(|&p| {
                leaves
                    .iter()
                    .find(|l| l.part == p)
                    .and_then(|l| centre_of(model, l.node))
            })
            .unwrap_or_else(|| worlds[leaves[0].node].w_axis.truncate());
        let stern = mouth.z > centre;
        out.push(TubeDoor {
            tube,
            stern,
            leaves,
            duration,
            mouth,
            axis: if stern { Vec3::Z } else { Vec3::NEG_Z },
        });
    }
    // Doors are matched to the simulation's tubes by side, not by list order: the bow
    // tubes (`0..fore`) take the bow doors and the stern tubes the stern doors, each in the
    // list's order. The listed boats of the three sets name their bow doors first, so this
    // changes nothing there; a mod boat's list may not (OAE and GWX VIIF). A door left out
    // above leaves no gap on its side.
    out.sort_by_key(|d| (d.stern, d.tube));
    for (i, d) in out.iter_mut().enumerate() {
        d.tube = i;
    }
    out
}

#[cfg(test)]
mod tests;
