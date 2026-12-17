//! Forests: trees drawn as instances of a few uploaded tree models
//! (`documentation/rendering/forests.md`).
//!
//! The tree models (a kit) are uploaded once as a scene; [`ForestBatch`] keeps each model's
//! draw instances relative to the tree's origin. Each frame [`ForestBatch::draw`] turns the
//! trees near the eye into draw instances for the forward pass, which batches equal meshes
//! into instanced draws and culls them like every other instance (`culling.md`).
//!
//! Distance culling and level of detail: trees nearer than [`ForestSettings::fade_start`]
//! are all drawn; between it and [`ForestSettings::range`] they thin out by their fixed
//! rank, so the forest fades by density, not by blending (no shader change, no sorting);
//! beyond the range none are drawn. [`ForestSettings::max_trees`] caps a frame's trees
//! (callers pass the trees nearest first). Trees are lowered by the curvature drop as the
//! terrain is, so they stay on the ground far away.

use glam::{DVec3, Mat4, Quat};
use opensh_core::coords::curvature_drop;

use crate::DrawInstance;

/// Forest drawing settings (our choices; the data has no draw distance for trees).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ForestSettings {
    /// Draw trees at all (the cheap path: off).
    pub enabled: bool,
    /// Every tree nearer than this is drawn (metres).
    pub fade_start: f32,
    /// No tree beyond this is drawn (metres).
    pub range: f32,
    /// Most trees per frame (each tree is one draw instance per model part).
    pub max_trees: usize,
    /// Lower each tree by the curvature drop `d² / 2R` of its horizontal distance, as the
    /// terrain pass lowers the ground (`TerrainSettings::curvature`).
    pub curvature: bool,
}

impl Default for ForestSettings {
    fn default() -> Self {
        ForestSettings {
            enabled: true,
            fade_start: 4_000.0,
            range: 10_000.0,
            max_trees: 12_000,
            curvature: true,
        }
    }
}

impl ForestSettings {
    /// True if a tree of `rank` (`[0, 1)`) at `distance` metres is drawn.
    pub fn keep(&self, rank: f32, distance: f32) -> bool {
        if distance >= self.range {
            return false;
        }
        if distance <= self.fade_start {
            return true;
        }
        rank < (self.range - distance) / (self.range - self.fade_start).max(1e-3)
    }
}

/// A tree to draw.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ForestTree {
    /// World position of its origin (f64, ADR 0013).
    pub position: DVec3,
    /// Its rotation.
    pub rotation: Quat,
    /// The tree model ([`ForestBatch`] kind).
    pub kind: u16,
    /// Fixed random number in `[0, 1)`: the thinning order.
    pub rank: f32,
}

/// The uploaded tree models: per kind, its draw instances relative to the tree's origin.
#[derive(Debug, Clone, Default)]
pub struct ForestBatch {
    kinds: Vec<Vec<DrawInstance>>,
}

impl ForestBatch {
    /// A batch of tree models (each a list of instances relative to the tree's origin).
    pub fn new(kinds: Vec<Vec<DrawInstance>>) -> Self {
        Self { kinds }
    }

    /// Number of tree models.
    pub fn kinds(&self) -> usize {
        self.kinds.len()
    }

    /// Appends the drawn trees of `trees` to `out` in the frame whose origin is
    /// `frame_origin` (world), seen from `eye` (world), using up to `budget` trees (reduced
    /// by those drawn). Returns the trees drawn. Allocates nothing beyond `out`'s growth.
    pub fn draw(
        &self,
        trees: &[ForestTree],
        frame_origin: DVec3,
        eye: DVec3,
        settings: &ForestSettings,
        budget: &mut usize,
        out: &mut Vec<DrawInstance>,
    ) -> usize {
        if !settings.enabled {
            return 0;
        }
        let mut drawn = 0;
        for t in trees {
            if *budget == 0 {
                break;
            }
            let d = t.position.distance(eye) as f32;
            if !settings.keep(t.rank, d) {
                continue;
            }
            let Some(parts) = self.kinds.get(usize::from(t.kind)) else {
                continue;
            };
            let mut at = t.position - frame_origin;
            if settings.curvature {
                let (dx, dz) = (t.position.x - eye.x, t.position.z - eye.z);
                at.y -= curvature_drop(dx.hypot(dz));
            }
            let place = Mat4::from_rotation_translation(t.rotation, at.as_vec3());
            out.extend(parts.iter().map(|p| DrawInstance {
                transform: place * p.transform,
                ..*p
            }));
            *budget -= 1;
            drawn += 1;
        }
        drawn
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::handle::Slots;

    #[test]
    fn trees_thin_out_with_distance_and_stop_at_the_budget() {
        let s = ForestSettings {
            enabled: true,
            fade_start: 100.0,
            range: 200.0,
            max_trees: 10,
            curvature: false,
        };
        assert!(s.keep(0.99, 50.0));
        assert!(s.keep(0.4, 150.0) && !s.keep(0.6, 150.0));
        assert!(!s.keep(0.0, 200.0));

        let mut meshes: Slots<crate::MeshKind, ()> = Slots::default();
        let mut mats: Slots<crate::MaterialKind, ()> = Slots::default();
        let part = DrawInstance {
            mesh: meshes.insert(()),
            material: mats.insert(()),
            transform: Mat4::from_translation(glam::Vec3::Y),
        };
        let batch = ForestBatch::new(vec![vec![part, part]]);
        let tree = |x: f64, rank: f32| ForestTree {
            position: DVec3::new(x, 0.0, 0.0),
            rotation: Quat::IDENTITY,
            kind: 0,
            rank,
        };
        let trees = [
            tree(10.0, 0.9),
            tree(150.0, 0.9),
            tree(150.0, 0.1),
            tree(20.0, 0.5),
        ];
        let origin = DVec3::new(5.0, 0.0, 0.0);
        let mut out = Vec::new();
        let mut budget = 10;
        let n = batch.draw(&trees, origin, DVec3::ZERO, &s, &mut budget, &mut out);
        assert_eq!((n, budget, out.len()), (3, 7, 6));
        // Placed relative to the frame's origin, the part's offset kept.
        assert_eq!(
            out[0].transform.w_axis.truncate(),
            glam::Vec3::new(5.0, 1.0, 0.0)
        );
        // With the curvature on, a tree 150 m away is lower by d² / 2R.
        let curved = ForestSettings {
            curvature: true,
            ..s
        };
        let mut budget = 10;
        out.clear();
        batch.draw(
            &trees[2..3],
            DVec3::ZERO,
            DVec3::ZERO,
            &curved,
            &mut budget,
            &mut out,
        );
        let y = out[0].transform.w_axis.y;
        assert!(
            (y - (1.0 - curvature_drop(150.0) as f32)).abs() < 1e-6,
            "{y}"
        );
        let mut budget = 1;
        out.clear();
        assert_eq!(
            batch.draw(&trees, origin, DVec3::ZERO, &s, &mut budget, &mut out),
            1
        );
        assert_eq!(budget, 0);
    }
}
