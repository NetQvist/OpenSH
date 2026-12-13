//! Weapon models from the data: running torpedoes, depth-charge drums, hedgehog bombs and
//! aircraft bombs and depth charges (`notes/content/units/weapon-models.md`).
//!
//! - A torpedo unit's model is its class's root node in the torpedo library (the unit's
//!   `model` path; the root whose designation, the text after `_Torpedo_`, is the class).
//! - A charge or store is the library root node of its name (the simulation's
//!   `DepthChargeParams::name` / `StoreParams::name`, searched over every library `.dat`).
//! - A charge whose root has no geometry (the depth charges of every data set) is drawn with
//!   the drum the stern rack rolls off: the rack's `…_BarrelFall` node.
//!
//! Each is cut out of its library file as a model of its own with its origin at the root
//! (the drum: at the drum's centre).

use anyhow::{Context, Result, bail};
use glam::{DVec3, Mat4, Quat, Vec3};
use opensh_app::sinking::node_transforms;
use opensh_assets::{AssetCache, Model, ModelBuilder, ModelNode, MountPoint, Part};
use opensh_formats::container::ObjectId;
use opensh_sim::asw::DepthChargeView;
use opensh_sim::weapons::load::torpedo_designation;
use opensh_vfs::Vfs;

use crate::combat::StoreView;

/// The node whose mesh is the depth-charge drum (rolled off the stern rack): present in
/// the rack library of all three data sets.
pub const DRUM_NODE: &str = "DCRack_BarrelFall";

/// The library folder.
const LIBRARY: &str = "data/Library";

/// What a weapon outside the unit table is (decides the pose and the fallback).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WeaponKind {
    /// A depth charge sinking (a drum; the fallback is the drum placeholder).
    Drum,
    /// A contact-fused bomb sinking (hedgehog); fallback: the combat pass's streak.
    ContactBomb,
    /// A bomb or depth charge falling from an aircraft; fallback: the combat streak.
    Store,
}

/// A weapon outside the unit table to draw.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WeaponPose<'a> {
    /// What it is.
    pub kind: WeaponKind,
    /// Library node name of the charge or store (`""`: unknown).
    pub name: &'a str,
    /// Position (mission frame).
    pub position: DVec3,
    /// Velocity (m/s): bombs point their nose along it.
    pub velocity: DVec3,
}

impl WeaponPose<'_> {
    /// Model → mission-frame rotation: a drum keeps its rack attitude; a bomb's nose
    /// (model −Z) points along the velocity (straight down without one).
    pub fn rotation(&self) -> Quat {
        match self.kind {
            WeaponKind::Drum => Quat::IDENTITY,
            _ => {
                let fwd = self
                    .velocity
                    .as_vec3()
                    .try_normalize()
                    .unwrap_or(Vec3::NEG_Y);
                Quat::from_rotation_arc(Vec3::NEG_Z, fwd)
            }
        }
    }
}

/// The weapons outside the unit table of a frame: the snapshot's charges in the water and
/// the stores falling from aircraft.
pub fn weapon_poses<'a>(
    charges: &'a [DepthChargeView],
    stores: &'a [StoreView],
) -> Vec<WeaponPose<'a>> {
    let charges = charges.iter().map(|c| WeaponPose {
        kind: if c.contact {
            WeaponKind::ContactBomb
        } else {
            WeaponKind::Drum
        },
        name: &c.name,
        position: c.position,
        velocity: DVec3::new(0.0, -c.fall_speed, 0.0),
    });
    let stores = stores.iter().map(|s| WeaponPose {
        kind: WeaponKind::Store,
        name: &s.name,
        position: s.position,
        velocity: s.velocity,
    });
    charges.chain(stores).collect()
}

/// The subtree of `root` as a model of its own: its nodes, parts and mount points with
/// model-space transforms relative to `base` (`base` maps to the origin).
pub fn subtree(model: &Model, root: usize, base: Mat4) -> Model {
    let world = node_transforms(model);
    let inv = base.inverse();
    let mut map: Vec<Option<usize>> = vec![None; model.nodes.len()];
    let mut nodes = Vec::new();
    for (i, n) in model.nodes.iter().enumerate() {
        if !model.is_descendant(i, root) {
            continue;
        }
        map[i] = Some(nodes.len());
        let (parent, local) = if i == root {
            (None, inv * world[i])
        } else {
            (n.parent.and_then(|p| map[p]), n.local)
        };
        nodes.push(ModelNode {
            name: n.name.clone(),
            parent,
            local,
        });
    }
    let parts = model
        .parts
        .iter()
        .filter_map(|p| {
            Some(Part {
                node: map.get(p.node).copied().flatten()?,
                transform: inv * p.transform,
                ..p.clone()
            })
        })
        .collect();
    let mount_points = model
        .mount_points
        .iter()
        .filter_map(|m| {
            Some(MountPoint {
                node: map.get(m.node).copied().flatten()?,
                transform: inv * m.transform,
                ..m.clone()
            })
        })
        .collect();
    Model {
        parts,
        materials: model.materials.clone(),
        mount_points,
        nodes,
        ..Model::default()
    }
}

/// Builds every root of library file `path` and returns the model with the model node of
/// each of `ids` (in order; `None` where a node was not built).
fn build_file(
    vfs: &Vfs,
    cache: &mut AssetCache,
    path: &str,
    ids: &[ObjectId],
) -> Result<(Model, Vec<Option<usize>>)> {
    let mut b = ModelBuilder::new(vfs, cache);
    b.add_file(path, Mat4::IDENTITY)
        .with_context(|| format!("loading {path}"))?;
    let nodes = ids.iter().map(|&id| b.node_from(path, id)).collect();
    Ok((b.finish(), nodes))
}

/// The model of the torpedo class `class` from library file `path` (the root whose
/// designation is `class`), its origin at the root.
pub fn torpedo_model(vfs: &Vfs, cache: &mut AssetCache, path: &str, class: &str) -> Result<Model> {
    let scene = cache
        .scene(vfs, path)
        .with_context(|| format!("loading {path}"))?;
    let Some(root) = scene.roots().find(|n| {
        scene
            .name(n.id)
            .is_some_and(|name| torpedo_designation(name).eq_ignore_ascii_case(class))
    }) else {
        bail!("{path}: no torpedo root for class {class}");
    };
    let id = root.id;
    let (model, nodes) = build_file(vfs, cache, path, &[id])?;
    let Some(node) = nodes[0] else {
        bail!("{path}: torpedo {class} not built");
    };
    let world = node_transforms(&model);
    let out = subtree(&model, node, world[node]);
    if out.parts.is_empty() {
        bail!("{path}: torpedo {class} has no geometry");
    }
    Ok(out)
}

/// Library `.dat` files and node ids of every node named `name` (case-insensitive), roots
/// first; with `roots_only` only root nodes.
fn library_nodes(
    vfs: &Vfs,
    cache: &mut AssetCache,
    name: &str,
    roots_only: bool,
) -> Vec<(String, ObjectId)> {
    let files: Vec<String> = vfs
        .files_in(LIBRARY)
        .into_iter()
        .filter(|e| e.extension() == "dat")
        .map(|e| e.path.clone())
        .collect();
    let mut found: Vec<(bool, String, ObjectId)> = Vec::new();
    for path in files {
        let Ok(scene) = cache.scene(vfs, &path) else {
            continue;
        };
        for n in &scene.nodes {
            if scene
                .name(n.id)
                .is_some_and(|s| s.eq_ignore_ascii_case(name))
            {
                let root = n.parent.is_none() || scene.node(n.parent).is_none();
                if root || !roots_only {
                    found.push((!root, path.clone(), n.id));
                }
            }
        }
    }
    found.sort_by_key(|f| f.0);
    found.into_iter().map(|(_, p, id)| (p, id)).collect()
}

/// The model of the first library node named `name` that has geometry: a root node (the
/// identity of a library object, `notes/content/units/library.md`), or with `centre` any node,
/// its origin then at the centre of its bounds.
fn named_model(vfs: &Vfs, cache: &mut AssetCache, name: &str, centre: bool) -> Result<Model> {
    for (path, id) in library_nodes(vfs, cache, name, !centre) {
        let (model, nodes) = build_file(vfs, cache, &path, &[id])?;
        let Some(node) = nodes[0] else { continue };
        let base = if centre {
            match model.subtree_bounds(node) {
                Some((lo, hi)) => Mat4::from_translation(0.5 * (lo + hi)),
                None => continue,
            }
        } else {
            node_transforms(&model)[node]
        };
        let out = subtree(&model, node, base);
        if !out.parts.is_empty() {
            return Ok(out);
        }
    }
    bail!("no library node {name} with geometry")
}

/// The model of the first library root named `name` that has geometry, its origin at the
/// root (mines, net panels, lifeboats: `crate::hazards`).
pub fn library_model(vfs: &Vfs, cache: &mut AssetCache, name: &str) -> Result<Model> {
    named_model(vfs, cache, name, false)
}

/// The model of a charge or store named `name`; a drum ([`DRUM_NODE`]) for a depth charge
/// whose own node has no geometry.
pub fn weapon_model(
    vfs: &Vfs,
    cache: &mut AssetCache,
    kind: WeaponKind,
    name: &str,
) -> Result<Model> {
    let own = if name.is_empty() {
        Err(anyhow::anyhow!("no name"))
    } else {
        named_model(vfs, cache, name, false)
    };
    match own {
        Ok(m) => Ok(m),
        Err(_) if kind == WeaponKind::Drum => {
            named_model(vfs, cache, DRUM_NODE, true).with_context(|| format!("depth charge {name}"))
        }
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    use opensh_assets::MeshAsset;

    fn node(name: &str, parent: Option<usize>, x: f32) -> ModelNode {
        ModelNode {
            name: name.into(),
            parent,
            local: Mat4::from_translation(Vec3::X * x),
        }
    }

    #[test]
    fn subtree_rebases_on_the_root() {
        let mesh = Arc::new(MeshAsset::default());
        let model = Model {
            nodes: vec![
                node("a", None, 10.0),
                node("b", Some(0), 1.0),
                node("c", None, 5.0),
                node("d", Some(2), 2.0),
            ],
            parts: vec![
                Part {
                    name: "b".into(),
                    node: 1,
                    transform: Mat4::from_translation(Vec3::X * 11.0),
                    mesh: mesh.clone(),
                },
                Part {
                    name: "d".into(),
                    node: 3,
                    transform: Mat4::from_translation(Vec3::X * 7.0),
                    mesh,
                },
            ],
            ..Model::default()
        };
        let world = node_transforms(&model);
        let s = subtree(&model, 2, world[2]);
        assert_eq!(s.nodes.len(), 2);
        assert_eq!(s.nodes[0].parent, None);
        assert_eq!(s.nodes[1].parent, Some(0));
        assert_eq!(s.parts.len(), 1);
        assert_eq!(s.parts[0].node, 1);
        assert!(
            s.parts[0]
                .transform
                .w_axis
                .truncate()
                .abs_diff_eq(Vec3::X * 2.0, 1e-6)
        );
        assert!(s.nodes[0].local.abs_diff_eq(Mat4::IDENTITY, 1e-6));
    }

    #[test]
    fn bombs_point_along_their_velocity_and_drums_stay_level() {
        let mut w = WeaponPose {
            kind: WeaponKind::Store,
            name: "",
            position: DVec3::ZERO,
            velocity: DVec3::new(0.0, -10.0, 10.0),
        };
        let nose = w.rotation() * Vec3::NEG_Z;
        assert!(nose.abs_diff_eq(Vec3::new(0.0, -1.0, 1.0).normalize(), 1e-5));
        w.velocity = DVec3::ZERO;
        assert!((w.rotation() * Vec3::NEG_Z).abs_diff_eq(Vec3::NEG_Y, 1e-5));
        w.kind = WeaponKind::Drum;
        assert_eq!(w.rotation(), Quat::IDENTITY);
    }

    #[test]
    fn charges_and_stores_become_weapon_poses() {
        let charges = [
            DepthChargeView {
                position: DVec3::new(1.0, -5.0, 2.0),
                fall_speed: 3.0,
                contact: false,
                name: "Depth_charge".into(),
            },
            DepthChargeView {
                position: DVec3::ZERO,
                fall_speed: 7.3,
                contact: true,
                name: "DC_X_H".into(),
            },
        ];
        let stores = [StoreView {
            position: DVec3::Y * 100.0,
            velocity: DVec3::new(50.0, -20.0, 0.0),
            bomb: true,
            name: "Bomb250Kg".into(),
        }];
        let w = weapon_poses(&charges, &stores);
        assert_eq!(w.len(), 3);
        assert_eq!(w[0].kind, WeaponKind::Drum);
        assert_eq!(w[0].velocity, DVec3::new(0.0, -3.0, 0.0));
        assert_eq!(w[1].kind, WeaponKind::ContactBomb);
        assert_eq!(w[2].kind, WeaponKind::Store);
        assert_eq!(w[2].name, "Bomb250Kg");
    }
}
