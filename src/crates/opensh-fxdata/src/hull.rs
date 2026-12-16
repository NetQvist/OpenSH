//! What both the game and the model viewer need of a unit model's hull: its extent (centre
//! of the waterplane, length, beam, top, keel) and its funnel smoke outlets, in model space
//! (engine frame: bow towards −Z, waterline at y = 0 for ships,
//! `notes/formats/dat/README.md`).
//!
//! Funnels come from the unit's `obj_Funnel` controllers (`Model::funnels`, the outlet at the
//! top of each funnel; `notes/formats/sim/README.md`). Models without them (loose `.dat` files
//! opened without their `.sim`) fall back to node names: mount points named `…dummy_funnel…`
//! and nodes whose last `_`-separated word is `Cos`, `Cosh` or `cos` + digits.

use glam::Vec3;
use opensh_assets::Model;
use opensh_core::bounds::Aabb;

use crate::sinking::node_transforms;

/// A hull's extent (model space, metres).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HullExtent {
    /// Waterplane centre (x, z of the bounds centre, y = 0).
    pub centre: Vec3,
    /// Overall length (z extent, at least 1 m).
    pub length: f32,
    /// Beam (x extent, at least 0.5 m).
    pub beam: f32,
    /// Highest point (masts included).
    pub top: f32,
    /// Lowest point (the keel of a ship, below the waterline).
    pub bottom: f32,
}

impl HullExtent {
    /// From bounds; a 2 m cube about the origin when there are none.
    pub fn of_bounds(bounds: Option<Aabb>) -> Self {
        let Aabb { min, max } = bounds.unwrap_or(Aabb {
            min: Vec3::splat(-1.0),
            max: Vec3::splat(1.0),
        });
        Self {
            centre: Vec3::new(0.5 * (min.x + max.x), 0.0, 0.5 * (min.z + max.z)),
            length: (max.z - min.z).max(1.0),
            beam: (max.x - min.x).max(0.5),
            top: max.y,
            bottom: min.y,
        }
    }

    /// Of a built model.
    pub fn of(model: &Model) -> Self {
        Self::of_bounds(model.bounds())
    }
}

/// The funnel smoke outlets of a model: the data's funnels, else by node name (see the
/// module notes); empty = none.
pub fn funnel_outlets(model: &Model) -> Vec<Vec3> {
    if !model.funnels().is_empty() {
        return model.funnels().iter().map(|f| f.outlet).collect();
    }
    let dummies: Vec<Vec3> = model
        .mount_points
        .iter()
        .filter(|m| m.name.to_ascii_lowercase().contains("dummy_funnel"))
        .map(|m| m.transform.w_axis.truncate())
        .collect();
    if !dummies.is_empty() {
        return dummies;
    }
    let world = node_transforms(model);
    model
        .nodes
        .iter()
        .zip(&world)
        .filter(|(n, _)| is_funnel_name(&n.name))
        .map(|(_, t)| t.w_axis.truncate())
        .collect()
}

/// True for funnel node names: the last `_` word is `cos`, `cosh` or `cos` + digits
/// (any case); shadow and reflection helpers (`SHD_…`, `reflect_…`) are not funnels.
pub fn is_funnel_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    if lower.starts_with("shd_") || lower.starts_with("reflect_") {
        return false;
    }
    let Some(word) = lower.rsplit('_').next() else {
        return false;
    };
    match word.strip_prefix("cos") {
        Some("h") | Some("") => true,
        Some(rest) => rest.chars().all(|c| c.is_ascii_digit()),
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Mat4;
    use opensh_assets::{ModelNode, MountPoint};

    #[test]
    fn funnel_names() {
        for yes in ["Ship_Cosh", "Ship_Cos", "Ship_Class_cos04", "X_COS1"] {
            assert!(is_funnel_name(yes), "{yes}");
        }
        for no in [
            "SHD_Ship_Cosh",
            "reflect_Ship_Cos",
            "Ship_Cosmetic",
            "Ship_Pipes01",
        ] {
            assert!(!is_funnel_name(no), "{no}");
        }
        // A bare name is its own last word.
        assert!(is_funnel_name("Cosh"));
    }

    fn node(name: &str, parent: Option<usize>, at: Vec3) -> ModelNode {
        ModelNode {
            name: name.into(),
            parent,
            local: Mat4::from_translation(at),
        }
    }

    #[test]
    fn funnels_by_node_name_then_by_dummy() {
        let mut model = Model {
            nodes: vec![
                node("Ship", None, Vec3::new(0.0, 4.0, -1.0)),
                node("Ship_Cosh", Some(0), Vec3::new(0.0, 18.0, 12.0)),
                node("SHD_Ship_Cosh", Some(1), Vec3::ZERO),
            ],
            ..Model::default()
        };
        assert_eq!(funnel_outlets(&model), vec![Vec3::new(0.0, 22.0, 11.0)]);
        model.mount_points.push(MountPoint {
            name: "Ship_dummy_funnel".into(),
            node: 1,
            transform: Mat4::from_translation(Vec3::new(0.0, 25.0, 10.0)),
        });
        assert_eq!(funnel_outlets(&model), vec![Vec3::new(0.0, 25.0, 10.0)]);
    }

    #[test]
    fn extent_of_bounds() {
        let e = HullExtent::of_bounds(Some(Aabb::new(
            Vec3::new(-5.0, -6.0, -40.0),
            Vec3::new(5.0, 10.0, 30.0),
        )));
        assert_eq!(e.centre, Vec3::new(0.0, 0.0, -5.0));
        assert_eq!(
            (e.length, e.beam, e.top, e.bottom),
            (70.0, 10.0, 10.0, -6.0)
        );
        assert_eq!(HullExtent::of_bounds(None).length, 2.0);
    }
}
