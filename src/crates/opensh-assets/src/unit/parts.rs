//! The fittings of a unit's model: library turrets, extensibles, camera points, focusable objects
//! and the muzzles of the guns.

use super::*;

/// Adds the gun mount of library node `node` of `path` just mounted (its subtree is the
/// last nodes of the model), if a `wpn_Cannon` controller targets it.
pub(super) fn add_library_turret(b: &mut ModelBuilder<'_>, path: &str, node: ObjectId) {
    let Some(root) = b.node_from(path, node) else {
        return;
    };
    let holder = b
        .vfs()
        .companion(path, "sim")
        .unwrap_or_else(|| path.to_string());
    let Ok(scene) = b.scene(&holder) else {
        return;
    };
    let Some(c) = scene
        .controllers
        .iter()
        .find(|c| c.target == node && c.class == CANNON_CLASS)
    else {
        return;
    };
    let name = b.model().nodes[root].name.clone();
    let end = b.model().nodes.len();
    if let Some(t) = turret_of(b.model(), c, &name, root, root..end) {
        b.push_turret(t);
    }
}

/// Adds the wreck model of the library gun `node` of `path` just mounted on `mount`, if it
/// has a gun mount and a wreck: the library root the gun's `ObjectRemains` controller names,
/// looked up among all library files (the stock guns' `…01` / `…01_DM` copies, GWX's ships'
/// `…_destroyed`; `twoteam/behaviour_spec_two_team.md` 7.4 (A)). A gun without the controller,
/// or whose name no library root carries, keeps its intact model.
pub(super) fn add_library_wreck(
    b: &mut ModelBuilder<'_>,
    path: &str,
    node: ObjectId,
    mount: usize,
) {
    let Some(root) = b.node_from(path, node) else {
        return;
    };
    if b.model().turrets.last().is_none_or(|t| t.root != root) {
        return;
    }
    let gun = b.model().nodes[root].name.clone();
    let named = b.scene(path).ok().and_then(|scene| {
        scene
            .controllers_of(node)
            .filter(|c| c.class == REMAINS_CLASS)
            .find_map(|c| {
                let body = controllers::decode(c).ok()?;
                let name = body.tree()?.get("Object").and_then(Value::as_str)?;
                Some(name.to_string())
            })
    });
    let index = library(b);
    let found = named
        .as_deref()
        .and_then(|n| index.find(n))
        .filter(|linked| linked.1 != node)
        .cloned();
    let Some((wreck_path, wreck_node)) = found else {
        tracing::debug!("{gun}: no wreck model ({named:?})");
        return;
    };
    if let Some(w) = b.mount_wreck(&wreck_path, wreck_node, mount) {
        b.set_last_wreck(w);
    }
}

/// Adds the extensible parts of the `obj_Extensible` / `obj_Snorkel` controllers in the
/// companion `.sim` (`Vfs::companion`) of `path` (else in `path` itself) whose targets are
/// nodes of the model.
pub(super) fn add_extensibles(b: &mut ModelBuilder<'_>, path: &str) {
    let holder = b
        .vfs()
        .companion(path, "sim")
        .unwrap_or_else(|| path.to_string());
    let Ok(scene) = b.scene(&holder) else {
        return;
    };
    for c in &scene.controllers {
        let snorkel = c.class.eq_ignore_ascii_case("obj_Snorkel");
        if !snorkel && !c.class.eq_ignore_ascii_case("obj_Extensible") {
            continue;
        }
        let Some(node) = b.node_from(path, c.target) else {
            continue;
        };
        let Ok(body) = controllers::decode(c) else {
            tracing::debug!("{holder}: undecodable {}", c.class);
            continue;
        };
        let Some(t) = body.tree() else { continue };
        let prefix = if snorkel { "obj_Extensible." } else { "" };
        let get = |k: &str| t.get(&format!("{prefix}{k}"));
        let (Some(kind), Some(max_height), Some(ext_time)) = (
            get("type").and_then(Value::as_i32),
            get("max_height").and_then(Value::as_f32),
            get("ext_time").and_then(Value::as_f32),
        ) else {
            tracing::debug!("{holder}: {} without its values", c.class);
            continue;
        };
        b.push_extensible(Extensible {
            node,
            kind,
            max_height,
            ext_time,
            snorkel,
        });
    }
}

/// Places the camera dummies of the companion `.cam` of `path` (if present) whose
/// `EditObjPos` sets `UseInitialLocalPos`: the node, added from `path` as model node
/// `first` or later, stands at `InitialLocalPos` (original units, in its parent's frame)
/// instead of its modelled place (the gun stations' eyes: the stock 2 cm and 3.7 cm flak
/// cameras sit at their sights; `notes/formats/cam.md`, `EditObjPos`).
pub(super) fn add_camera_positions(b: &mut ModelBuilder<'_>, path: &str, first: usize) {
    let Some(cam) = b
        .vfs()
        .companion(path, "cam")
        .filter(|c| b.vfs().entry(c).is_some_and(|e| e.size > 0))
    else {
        return;
    };
    let Ok(scene) = b.scene(&cam) else {
        return;
    };
    for c in scene.controllers.iter().filter(|c| c.class == "EditObjPos") {
        let Some(node) = b.node_from(path, c.target).filter(|&n| n >= first) else {
            continue;
        };
        let Ok(body) = controllers::decode(c) else {
            tracing::debug!("{cam}: undecodable {}", c.class);
            continue;
        };
        let Some(t) = body.tree() else { continue };
        let used = t.get("UseInitialLocalPos").and_then(Value::as_bool) == Some(true);
        let at = t.get("InitialLocalPos").and_then(Value::as_vec3);
        if let (true, Some(at)) = (used, at) {
            b.set_translation(node, crate::frame::point(at));
        }
    }
}

/// Adds the clickable objects of the companion `.cam` of `path` (if present): its
/// `Focusable3DObj` controllers whose targets are nodes of the model (a conning tower's
/// UZO, `notes/formats/cam.md`).
pub(super) fn add_focusables(b: &mut ModelBuilder<'_>, path: &str) {
    let Some(cam) = b
        .vfs()
        .companion(path, "cam")
        .filter(|c| b.vfs().entry(c).is_some_and(|e| e.size > 0))
    else {
        return;
    };
    let Ok(scene) = b.scene(&cam) else {
        return;
    };
    for c in scene
        .controllers
        .iter()
        .filter(|c| c.class == "Focusable3DObj")
    {
        let Some(node) = b.node_from(path, c.target) else {
            continue;
        };
        let Ok(body) = controllers::decode(c) else {
            tracing::debug!("{cam}: undecodable {}", c.class);
            continue;
        };
        let Some(t) = body.tree() else { continue };
        b.push_focusable(Focusable {
            node,
            command: t
                .get("Command")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string(),
            tooltip: t.get("Tooltip").and_then(Value::as_i32).unwrap_or(0),
            param: t.get("Param").and_then(Value::as_i32).unwrap_or(0),
            cameras: t
                .get("CamerasList")
                .and_then(Value::as_array)
                .map(|v| v.iter().filter_map(Value::as_i32).collect())
                .unwrap_or_default(),
        });
    }
}

/// Adds the gun mounts of the unit's own `.sim` (`wpn_Cannon` controllers targeting nodes
/// of `dat_path`).
pub(super) fn add_own_turrets(b: &mut ModelBuilder<'_>, dat_path: &str, sim_path: &str) {
    if !b.vfs().exists(sim_path) {
        return;
    }
    let Ok(scene) = b.scene(sim_path) else {
        return;
    };
    for c in scene.controllers.iter().filter(|c| c.class == CANNON_CLASS) {
        let Some(root) = b.node_from(dat_path, c.target) else {
            continue;
        };
        let model = b.model();
        let name = model.nodes[root].name.clone();
        let subtree = (root..model.nodes.len()).filter(|&i| model.is_descendant(i, root));
        if let Some(t) = turret_of(model, c, &name, root, subtree) {
            b.push_turret(t);
        }
    }
}

/// The turret of a `wpn_Cannon` controller on the gun rooted at `root`, its nodes looked
/// up by name among `subtree` (exactly, then ignoring case and surrounding spaces).
pub(super) fn turret_of(
    model: &Model,
    c: &opensh_formats::scene::Controller,
    name: &str,
    root: usize,
    subtree: impl Iterator<Item = usize> + Clone,
) -> Option<Turret> {
    let body = controllers::decode(c).ok()?;
    let t = body.tree()?;
    let f = |k: &str| t.get(k).and_then(Value::as_f32);
    let find = |key: &str| -> Option<usize> {
        let want = t.get(key).and_then(Value::as_str)?;
        if want.trim().is_empty() {
            return None;
        }
        let mut nodes = subtree.clone();
        nodes
            .clone()
            .find(|&i| model.nodes[i].name == want)
            .or_else(|| {
                nodes.find(|&i| model.nodes[i].name.trim().eq_ignore_ascii_case(want.trim()))
            })
            .or_else(|| {
                tracing::debug!("{name}: turret node {want:?} not in the model");
                None
            })
    };
    let traverse = (
        f("obj_Turret.Traverse.min").unwrap_or(0.0),
        f("obj_Turret.Traverse.max").unwrap_or(360.0),
    );
    let elevation = (
        f("obj_Turret.Elevation.min").unwrap_or(-10.0),
        f("obj_Turret.Elevation.max").unwrap_or(45.0),
    );
    let train = find("obj_Turret.Train").unwrap_or(root);
    // A `Barrel` naming no node of the gun (a mod's renamed node): the node carrying the
    // `Fire.barrel` node below the training node (its cradle), else that node (our choice).
    let barrel = find("obj_Turret.Barrel").or_else(|| {
        let named = t
            .get("obj_Turret.Barrel")
            .and_then(Value::as_str)
            .is_some_and(|s| !s.trim().is_empty());
        let fire = find("Fire.barrel").filter(|&f| named && f != train)?;
        let cradle = model.nodes[fire]
            .parent
            .filter(|&p| p != train && model.is_descendant(p, train));
        Some(cradle.unwrap_or(fire))
    });
    let aim = barrel.unwrap_or(train);
    let offsets: Vec<Vec3> = t
        .get("Fire.Muzzles")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .map(|m| {
                    m.get("position")
                        .and_then(Value::as_vec3)
                        .map_or(Vec3::ZERO, |[x, y, z]| Vec3::new(x, y, -z))
                })
                .collect()
        })
        .unwrap_or_default();
    let fire = find("Fire.barrel")
        .filter(|&f| model.is_descendant(f, aim))
        .unwrap_or(aim);
    Some(Turret {
        name: name.to_string(),
        root,
        train,
        barrel,
        fire,
        muzzle_offsets: offsets,
        muzzles: Vec::new(),
        // Kept as the data has them: `min > max` is a sector through the bow (a director
        // that may not train aft, 210..150), not a swapped pair.
        traverse,
        traverse_speed: f("obj_Turret.Traverse.speed")
            .filter(|v| *v > 0.0)
            .unwrap_or(10.0),
        elevation: (elevation.0.min(elevation.1), elevation.0.max(elevation.1)),
        elevation_speed: f("obj_Turret.Elevation.speed")
            .filter(|v| *v > 0.0)
            .unwrap_or(10.0),
        wreck: None,
    })
}

/// A `Fire.Muzzles` offset longer than this is not taken (m; our choice: the outer barrels
/// of the widest turrets sit about 4 m off the node, and a few mod entries hold tens of
/// metres).
pub(super) const MAX_MUZZLE_OFFSET: f32 = 5.0;

/// Model-space transform of node `node` at rest.
pub(crate) fn node_world(model: &Model, node: usize) -> Mat4 {
    let mut m = model.nodes[node].local;
    let mut at = model.nodes[node].parent;
    while let Some(p) = at {
        m = model.nodes[p].local * m;
        at = model.nodes[p].parent.filter(|&q| q < p);
    }
    m
}

/// The muzzles of a gun at rest (model space; see [`Turret::muzzles`]): the farthest point
/// of the elevating geometry (under `aim`) along `aim`'s forward (−z) axis, through the
/// barrel node `fire` and each of `offsets` (barrel-node frame; none: one muzzle on the
/// node's axis). Without geometry (an
/// aircraft's gun dummy) the muzzles lie at the node's origin.
pub(super) fn muzzles_of(model: &Model, fire: usize, aim: usize, offsets: &[Vec3]) -> Vec<Vec3> {
    let fire_world = node_world(model, fire);
    let to_fire = fire_world.inverse();
    let forward = to_fire
        .transform_vector3(node_world(model, aim).transform_vector3(Vec3::NEG_Z))
        .normalize_or_zero();
    if forward == Vec3::ZERO {
        return Vec::new();
    }
    let mut tip: Option<f32> = None;
    for p in model
        .parts
        .iter()
        .filter(|p| model.is_descendant(p.node, aim))
    {
        let m = to_fire * p.transform;
        let opensh_core::bounds::Aabb { min: lo, max: hi } = p.mesh.bounds;
        let corners = (0..8).map(|i| {
            Vec3::new(
                if i & 1 == 0 { lo.x } else { hi.x },
                if i & 2 == 0 { lo.y } else { hi.y },
                if i & 4 == 0 { lo.z } else { hi.z },
            )
        });
        let points: Box<dyn Iterator<Item = Vec3>> = if p.mesh.positions.is_empty() {
            Box::new(corners)
        } else {
            Box::new(p.mesh.positions.iter().copied())
        };
        for v in points {
            let d = m.transform_point3(v).dot(forward);
            tip = Some(tip.map_or(d, |t| t.max(d)));
        }
    }
    let tip = tip.unwrap_or(0.0);
    let offsets = if offsets.is_empty() {
        &[Vec3::ZERO][..]
    } else {
        offsets
    };
    offsets
        .iter()
        .map(|&o| {
            let o = if o.length() <= MAX_MUZZLE_OFFSET {
                o
            } else {
                Vec3::ZERO
            };
            fire_world.transform_point3(o + forward * (tip - o.dot(forward)))
        })
        .collect()
}
