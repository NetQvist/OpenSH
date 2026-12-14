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
    let stem = dat_path.rsplit_once('.').map_or(dat_path, |(s, _)| s);
    let sim = format!("{stem}.sim");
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
    /// Tube index (the `.sim` order, as the simulation's tubes).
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
/// track is left out (logged).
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
    let centre = model.bounds().map_or(0.0, |(lo, hi)| 0.5 * (lo.z + hi.z));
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
    out
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use glam::Quat;

    use super::*;
    use crate::anim::Key;
    use crate::model::{MeshAsset, ModelNode, Part};

    #[test]
    fn door_names_pick_shutters_and_caps() {
        use DoorPart::*;
        for (name, part) in [
            ("NSS_Uboat7c_Door01_FRU_anim", Some(Shutter)),
            ("NSS_Uboat7c_Door02_FLD_anim", Some(Cap)),
            ("NSS_Uboat7c_Door02_B_anim", Some(Cap)),
            ("NSS_Uboat21_Door01_FLM_anim01", Some(Shutter)),
            ("NSS_Uboat2A_EDoor_anim 03", Some(Shutter)),
            ("NSS_Uboat2A_IDoor_anim02", Some(Cap)),
            ("NSS_Uboat2D_DoorD_anim01", Some(Shutter)),
            ("NSS_Uboat2D_DoorD_B_anim02", Some(Cap)),
            ("SHD_NSS_Uboat7c_Door01_FRU_anim", None),
            ("NSS_Uboat7c_hatch_door", None),
            ("GunDoor_L", None),
            ("NSS_Uboat7c_plane_F", None),
        ] {
            assert_eq!(door_part_of_name(name), part, "{name}");
        }
    }

    fn slab(lo: Vec3, hi: Vec3) -> Arc<MeshAsset> {
        Arc::new(MeshAsset {
            positions: vec![lo, hi],
            bounds: (lo, hi),
            ..MeshAsset::default()
        })
    }

    /// A 60 m hull (bow at −Z) with one bow tube (shutter and cap) and one stern cap.
    fn boat() -> (Model, Vec<NodeTrack>) {
        let node = |name: &str, parent, at: Vec3| ModelNode {
            name: name.into(),
            parent,
            local: Mat4::from_translation(at),
        };
        let nodes = vec![
            node("hull", None, Vec3::new(0.0, 1.0, 0.0)),
            node("X_Door01_FRU_anim", Some(0), Vec3::new(0.0, -1.0, -28.0)),
            node("X_Door02_FRU_anim", Some(0), Vec3::new(0.3, -1.0, -27.0)),
            node("X_Door02_B_anim", Some(0), Vec3::new(0.0, -1.0, 29.0)),
        ];
        let part = |n: usize, mesh| Part {
            name: nodes[n].name.clone(),
            node: n,
            transform: Mat4::from_translation(Vec3::new(0.0, 1.0, 0.0)) * nodes[n].local,
            mesh,
        };
        let parts = vec![
            part(
                0,
                slab(Vec3::new(-3.0, -4.0, -30.0), Vec3::new(3.0, 4.0, 30.0)),
            ),
            part(1, slab(Vec3::new(0.5, -0.5, 0.0), Vec3::new(0.6, 0.5, 2.0))),
            part(
                2,
                slab(Vec3::new(0.0, -0.3, -0.3), Vec3::new(0.2, 0.3, 0.3)),
            ),
            part(
                3,
                slab(Vec3::new(-0.3, -0.3, 0.0), Vec3::new(0.3, 0.3, 0.2)),
            ),
        ];
        let track = |name: &str, at: Vec3, keys: &[(f32, Quat)]| {
            let mut t = NodeTrack::new(name);
            t.rest_translation = at;
            t.rotations = keys
                .iter()
                .map(|&(time, value)| Key { time, value })
                .collect();
            t
        };
        let tracks = vec![
            track(
                "X_Door01_FRU_anim",
                nodes[1].local.w_axis.truncate(),
                &[(0.0, Quat::IDENTITY), (3.0, Quat::from_rotation_y(-0.35))],
            ),
            track(
                "X_Door02_FRU_anim",
                nodes[2].local.w_axis.truncate(),
                &[
                    (0.0, Quat::IDENTITY),
                    (2.667, Quat::IDENTITY),
                    (5.0, Quat::from_rotation_y(1.6)),
                ],
            ),
            track(
                "X_Door02_B_anim",
                nodes[3].local.w_axis.truncate(),
                &[(0.0, Quat::IDENTITY), (5.0, Quat::from_rotation_x(-1.5))],
            ),
        ];
        (
            Model {
                nodes,
                parts,
                ..Model::default()
            },
            tracks,
        )
    }

    #[test]
    fn listed_tubes_get_their_leaves_and_mouths() {
        let (model, tracks) = boat();
        let names = vec![
            TubeDoorNames {
                shutter: "X_Door01_FRU_anim".into(),
                cap: "x_door02_fru_anim".into(),
            },
            // Another boat's prefix: matched from `door` on.
            TubeDoorNames {
                shutter: String::new(),
                cap: "Y_Door02_B_anim".into(),
            },
            // Not in the model: left out.
            TubeDoorNames {
                shutter: "X_Door01_FLU_anim".into(),
                cap: "X_Door02_FLU_anim".into(),
            },
        ];
        let doors = doors_from(&model, &names, &tracks);
        assert_eq!(doors.len(), 2);
        let bow = &doors[0];
        assert_eq!(bow.tube, 0);
        assert!(!bow.stern);
        assert_eq!(bow.axis, Vec3::NEG_Z);
        assert_eq!(bow.leaves.len(), 2);
        assert_eq!(bow.duration, 5.0);
        // The cap's middle, lifted with the hull.
        assert!(
            (bow.mouth - Vec3::new(0.4, 0.0, -27.0)).length() < 1e-5,
            "{}",
            bow.mouth
        );
        let stern = &doors[1];
        assert_eq!((stern.tube, stern.stern, stern.axis), (1, true, Vec3::Z));
        assert_eq!(bow.time_at(0.5), 2.5);
        assert_eq!(bow.time_at(2.0), 5.0);
    }

    #[test]
    fn leaves_move_about_their_node_and_rest_when_closed() {
        let (model, tracks) = boat();
        let names = vec![TubeDoorNames {
            shutter: "X_Door01_FRU_anim".into(),
            cap: "X_Door02_FRU_anim".into(),
        }];
        let door = &doors_from(&model, &names, &tracks)[0];
        let (shutter, cap) = (&door.leaves[0], &door.leaves[1]);
        assert_eq!(shutter.part, DoorPart::Shutter);
        assert!(shutter.transform(0.0).abs_diff_eq(Mat4::IDENTITY, 1e-5));
        // The shutter turns about the node's vertical axis: its pivot (model space) stays,
        // its aft end swings.
        let pivot = Vec3::new(0.0, 0.0, -28.0);
        let m = shutter.transform(3.0);
        assert!((m.transform_point3(pivot) - pivot).length() < 1e-4);
        let aft = pivot + Vec3::new(0.5, 0.0, 2.0);
        assert!((m.transform_point3(aft) - aft).length() > 0.5);
        // The cap holds until 2.67 s, then opens.
        assert!(cap.transform(2.0).abs_diff_eq(Mat4::IDENTITY, 1e-5));
        assert!(!cap.transform(4.0).abs_diff_eq(Mat4::IDENTITY, 1e-3));
    }

    #[test]
    fn without_a_list_the_names_pair_caps_with_shutters() {
        let (model, tracks) = boat();
        let names = tubes_by_name(&model);
        assert_eq!(
            names,
            vec![
                TubeDoorNames {
                    shutter: "X_Door01_FRU_anim".into(),
                    cap: "X_Door02_FRU_anim".into(),
                },
                TubeDoorNames {
                    shutter: String::new(),
                    cap: "X_Door02_B_anim".into(),
                },
            ]
        );
        assert_eq!(doors_from(&model, &names, &tracks).len(), 2);
    }
}
