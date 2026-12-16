//! Where a model's effects attach: hull size, funnel tops and a point on deck, in model
//! space (engine frame: bow towards −Z, waterline at y = 0 for ships, `notes/formats/dat/README.md`).
//!
//! The extent and the funnels are the game's ([`opensh_fxdata::hull`]: the data's funnels, else
//! by node name). Without a funnel, smoke rises above the hull centre.

use glam::Vec3;
use opensh_assets::Model;
use opensh_fxdata::hull::{HullExtent, funnel_outlets};
pub(crate) use opensh_fxdata::sinking::node_transforms;
use opensh_render::bounds::Aabb;

/// Effect anchors of the shown model (model space, metres).
#[derive(Debug, Clone, PartialEq)]
pub struct HullInfo {
    /// Centre of the waterplane (x, z of the bounds centre, y = 0).
    pub centre: Vec3,
    /// Overall length (z extent).
    pub length: f32,
    /// Beam (x extent).
    pub beam: f32,
    /// Funnel smoke outlets; empty = none found.
    pub funnels: Vec<Vec3>,
    /// Where a fire burns (on deck forward of midships).
    pub fire: Vec3,
}

impl HullInfo {
    /// From a box only (the demo scene, models without nodes): smoke and fire on top.
    pub fn from_bounds(bounds: Aabb) -> Self {
        let (min, max) = if bounds.is_empty() {
            (Vec3::splat(-1.0), Vec3::splat(1.0))
        } else {
            (bounds.min, bounds.max)
        };
        let e = HullExtent::of_bounds(Some(Aabb { min, max }));
        Self {
            centre: e.centre,
            length: e.length,
            beam: e.beam,
            funnels: Vec::new(),
            fire: Vec3::new(e.centre.x, max.y.max(0.0), e.centre.z - 0.25 * e.length),
        }
    }

    /// From a built model: the data's funnels (else by node name), the fire at the deck height found under
    /// a point a quarter length forward of the centre.
    pub fn from_model(model: &Model) -> Self {
        let Some(bounds) = model.bounds() else {
            return Self::from_bounds(Aabb::EMPTY);
        };
        let mut hull = Self::from_bounds(bounds);
        hull.funnels = funnel_outlets(model);
        if let Some(deck) = top_surface(model, hull.fire.x, hull.fire.z) {
            hull.fire.y = deck.max(0.0);
        }
        hull
    }

    /// Smoke outlets: the funnels, or a point above the hull centre.
    pub fn smoke_sources(&self, top: f32) -> Vec<Vec3> {
        if self.funnels.is_empty() {
            vec![Vec3::new(self.centre.x, top, self.centre.z)]
        } else {
            self.funnels.clone()
        }
    }
}

/// Height of the highest triangle of the model straight above or below `(x, z)` (a
/// vertical ray cast; the deck where nothing stands on it).
fn top_surface(model: &Model, x: f32, z: f32) -> Option<f32> {
    let mut best: Option<f32> = None;
    for part in &model.parts {
        let m = &part.mesh;
        for tri in m.indices.chunks_exact(3) {
            let [a, b, c] = [tri[0], tri[1], tri[2]].map(|i| {
                m.positions
                    .get(i as usize)
                    .map(|&p| part.transform.transform_point3(p))
            });
            let (Some(a), Some(b), Some(c)) = (a, b, c) else {
                continue;
            };
            if let Some(y) = vertical_hit(a, b, c, x, z) {
                best = Some(best.map_or(y, |h: f32| h.max(y)));
            }
        }
    }
    best
}

/// Where the vertical line through `(x, z)` meets triangle `abc`, if it does.
fn vertical_hit(a: Vec3, b: Vec3, c: Vec3, x: f32, z: f32) -> Option<f32> {
    let (e1x, e1z, e2x, e2z) = (b.x - a.x, b.z - a.z, c.x - a.x, c.z - a.z);
    let det = e1x * e2z - e2x * e1z;
    if det.abs() < 1e-8 {
        return None; // vertical wall seen edge-on
    }
    let (px, pz) = (x - a.x, z - a.z);
    let u = (px * e2z - e2x * pz) / det;
    let v = (e1x * pz - px * e1z) / det;
    (u >= 0.0 && v >= 0.0 && u + v <= 1.0).then_some(a.y + u * (b.y - a.y) + v * (c.y - a.y))
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Mat4;
    use opensh_assets::{ModelNode, MountPoint};

    fn node(name: &str, parent: Option<usize>, at: Vec3) -> ModelNode {
        ModelNode {
            name: name.into(),
            parent,
            local: Mat4::from_translation(at),
        }
    }

    #[test]
    fn funnels_from_nodes_and_dummies() {
        let mut model = Model {
            nodes: vec![
                node("Ship", None, Vec3::new(0.0, 4.0, -1.0)),
                node("Ship_Cosh", Some(0), Vec3::new(0.0, 18.0, 12.0)),
                node("SHD_Ship_Cosh", Some(1), Vec3::ZERO),
            ],
            ..Model::default()
        };
        // No geometry: the model has no bounds, so only the box fallback applies.
        assert!(HullInfo::from_model(&model).funnels.is_empty());
        let mesh = std::sync::Arc::new(opensh_assets::MeshAsset {
            positions: vec![Vec3::new(-5.0, -6.0, -40.0), Vec3::new(5.0, 10.0, 40.0)],
            bounds: Aabb::new(Vec3::new(-5.0, -6.0, -40.0), Vec3::new(5.0, 10.0, 40.0)),
            ..Default::default()
        });
        model.parts.push(opensh_assets::Part {
            name: "Ship".into(),
            node: 0,
            transform: Mat4::IDENTITY,
            mesh,
        });
        let hull = HullInfo::from_model(&model);
        assert_eq!(hull.funnels, vec![Vec3::new(0.0, 22.0, 11.0)]);
        assert_eq!((hull.length, hull.beam), (80.0, 10.0));
        model.mount_points.push(MountPoint {
            name: "Ship_dummy_funnel".into(),
            node: 1,
            transform: Mat4::from_translation(Vec3::new(0.0, 25.0, 10.0)),
        });
        assert_eq!(
            HullInfo::from_model(&model).funnels,
            vec![Vec3::new(0.0, 25.0, 10.0)]
        );
    }

    #[test]
    fn vertical_ray_hits_the_triangle() {
        let (a, b, c) = (
            Vec3::new(0.0, 1.0, 0.0),
            Vec3::new(4.0, 3.0, 0.0),
            Vec3::new(0.0, 5.0, 4.0),
        );
        let y = vertical_hit(a, b, c, 1.0, 1.0).unwrap();
        assert!((y - (1.0 + 0.25 * 2.0 + 0.25 * 4.0)).abs() < 1e-5, "{y}");
        assert!(vertical_hit(a, b, c, 3.0, 3.0).is_none());
        assert!(vertical_hit(a, a, c, 0.0, 1.0).is_none());
    }

    #[test]
    fn box_fallback() {
        let hull = HullInfo::from_bounds(Aabb {
            min: Vec3::new(-2.0, 0.0, -10.0),
            max: Vec3::new(2.0, 3.0, 10.0),
        });
        assert_eq!(hull.centre, Vec3::ZERO);
        assert_eq!(hull.fire, Vec3::new(0.0, 3.0, -5.0));
        assert_eq!(hull.smoke_sources(4.0), vec![Vec3::new(0.0, 4.0, 0.0)]);
    }
}
