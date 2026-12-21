//! The collision spheres of a library gun: the `Spheres` of the `…ZonesCtrl` controllers in
//! the library file's same-stem `.zon` whose `Collision` flag is set, in the space of the
//! node each controller targets (`notes/formats/zon.md`, "Gun collision spheres").

use glam::Vec3;
use opensh_formats::container::ObjectId;
use opensh_formats::controllers::{self, Value};
use opensh_vfs::Vfs;

use crate::frame;

/// A sphere of a `.zon` that takes part in collisions.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CollisionSphere {
    /// The node the controller targets (the sphere's space).
    pub node: ObjectId,
    /// Centre, engine frame, metres in the node's space.
    pub centre: Vec3,
    /// Radius in metres.
    pub radius: f32,
}

/// Every collision sphere (`Collision` true) of the `.zon` beside the model file `path`,
/// in file order; empty without a `.zon`.
pub fn collision_spheres(vfs: &Vfs, path: &str) -> Vec<CollisionSphere> {
    let Some(zon) =
        opensh_vfs::sibling_of(path, "dat", "zon").and_then(|_| vfs.companion(path, "zon"))
    else {
        return Vec::new();
    };
    let Ok(scene) = crate::shared::unit_scene(vfs, &zon) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for c in scene
        .controllers
        .iter()
        .filter(|c| c.class.ends_with("ZonesCtrl"))
    {
        let Ok(body) = controllers::decode(c) else {
            continue;
        };
        let Some(spheres) = body
            .tree()
            .and_then(|t| t.get("Spheres"))
            .and_then(Value::as_array)
        else {
            continue;
        };
        for s in spheres {
            let (Some(centre), Some(radius)) = (
                s.get("Center").and_then(Value::as_vec3),
                s.get("Radius").and_then(Value::as_f32),
            ) else {
                continue;
            };
            if s.get("Collision").and_then(Value::as_bool) != Some(true) {
                continue;
            }
            out.push(CollisionSphere {
                node: c.target,
                centre: frame::point(centre),
                radius: radius * frame::UNIT_METRES,
            });
        }
    }
    out
}
