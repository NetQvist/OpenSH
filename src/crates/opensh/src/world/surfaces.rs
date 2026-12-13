//! Rudders and diving planes that turn with the simulation (`documentation/rendering/moving-parts.md`,
//! "Control surfaces"; data: `notes/formats/dat/unit-assembly.md`, "Control surfaces").
//!
//! The surfaces and their hinges come from the model ([`opensh_assets::surfaces`]: the
//! unit's `.sim` lists, else the node names). Each frame a surface turns about its hinge by
//! the unit's simulated angle (`UnitView::rudder`, `UnitView::planes`; the simulation already
//! limits their rate, so nothing is smoothed here): a rudder at + (starboard) swings its
//! trailing edge to starboard; bow planes at + (rise) put their leading edge up, stern
//! planes at + their trailing edge up. Everything under the node turns with it.
//! A surface the damage model destroyed keeps the angle the simulation holds it at (the
//! rudder stops when its system is gone). [`World::draw_list`] turns the scene instances
//! (the per-node draw path of the propellers, gun mounts and masts).

use std::ops::Range;

use glam::{Mat4, Vec3};
use opensh_assets::{Model, SurfaceKind, SurfaceNames, control_surfaces};
use opensh_render::DrawInstance;
use opensh_sim::snapshot::UnitView;

/// A control surface of a loaded model, ready to turn.
#[derive(Debug, Clone, PartialEq)]
pub struct SurfaceRig {
    /// What it does.
    pub kind: SurfaceKind,
    /// A point on the hinge (model space).
    pub hinge: Vec3,
    /// The hinge axis (model space, unit; [`opensh_assets::ControlSurface::axis`]).
    pub axis: Vec3,
    /// Scene instances that turn with it.
    instances: Vec<usize>,
}

impl SurfaceRig {
    /// The control surfaces of a model from its `.sim` lists `names`; `parts` are the scene
    /// instances of each model part (`SceneImporter::add_model`). A surface without drawn
    /// parts is skipped.
    pub fn of(model: &Model, names: &SurfaceNames, parts: &[Range<usize>]) -> Vec<SurfaceRig> {
        control_surfaces(model, names)
            .into_iter()
            .filter_map(|s| {
                let instances: Vec<usize> = model
                    .parts
                    .iter()
                    .zip(parts)
                    .filter(|(p, _)| model.is_descendant(p.node, s.node))
                    .flat_map(|(_, r)| r.clone())
                    .collect();
                (!instances.is_empty()).then_some(SurfaceRig {
                    kind: s.kind,
                    hinge: s.hinge,
                    axis: s.axis,
                    instances,
                })
            })
            .collect()
    }

    /// The turn about the hinge axis (radians; + swings the trailing edge to starboard or
    /// down, [`opensh_assets::ControlSurface::axis`]) for the unit's angles.
    pub fn angle(&self, unit: &UnitView) -> f32 {
        let a = match self.kind {
            SurfaceKind::Rudder => unit.rudder,
            // Rise: the bow planes' trailing edge down, the stern planes' up.
            SurfaceKind::BowPlanes => unit.planes[0],
            SurfaceKind::SternPlanes => -unit.planes[1],
        };
        if a.is_finite() { a as f32 } else { 0.0 }
    }

    /// The model-space turn of the surface by `angle` about its hinge.
    pub fn transform(&self, angle: f32) -> Mat4 {
        Mat4::from_translation(self.hinge)
            * Mat4::from_axis_angle(self.axis, angle)
            * Mat4::from_translation(-self.hinge)
    }
}

/// Turns the instances of a unit's control surfaces drawn from `first` on (its model's
/// instances in order) by the unit's angles; `transform` is the unit's pose. Surfaces at
/// rest are left as drawn.
pub(super) fn pose_instances(
    out: &mut [DrawInstance],
    first: usize,
    rest: &[DrawInstance],
    rigs: &[SurfaceRig],
    unit: &UnitView,
    transform: Mat4,
) {
    for rig in rigs {
        let angle = rig.angle(unit);
        if angle == 0.0 {
            continue;
        }
        let turn = transform * rig.transform(angle);
        for &i in &rig.instances {
            if let (Some(d), Some(r)) = (out.get_mut(first + i), rest.get(i)) {
                d.transform = turn * r.transform;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rig(kind: SurfaceKind, axis: Vec3) -> SurfaceRig {
        SurfaceRig {
            kind,
            hinge: Vec3::new(0.5, -2.0, 30.0),
            axis,
            instances: vec![0],
        }
    }

    #[test]
    fn surfaces_turn_the_right_way_about_their_hinge() {
        let unit = UnitView {
            rudder: 40f64.to_radians(),
            planes: [30f64.to_radians(), 30f64.to_radians()],
            ..UnitView::default()
        };
        // Trailing edge 1 m aft of the hinge (aft is +Z in the engine frame).
        let tail = |r: &SurfaceRig| {
            let t = r.transform(r.angle(&unit));
            (
                t.transform_point3(r.hinge + Vec3::Z) - r.hinge,
                t.transform_point3(r.hinge),
            )
        };
        let rudder = rig(SurfaceKind::Rudder, Vec3::Y);
        let (d, hinge) = tail(&rudder);
        assert!((hinge - rudder.hinge).length() < 1e-5, "the hinge stays");
        assert!(
            d.x > 0.6,
            "starboard rudder: trailing edge to starboard {d}"
        );
        assert!((d.length() - 1.0).abs() < 1e-5);
        // Rise: bow planes' trailing edge down, stern planes' up.
        let (d, _) = tail(&rig(SurfaceKind::BowPlanes, Vec3::X));
        assert!(d.y < -0.4 && d.x.abs() < 1e-5, "{d}");
        let (d, _) = tail(&rig(SurfaceKind::SternPlanes, Vec3::X));
        assert!(d.y > 0.4, "{d}");
        // At rest nothing moves.
        let still = UnitView::default();
        assert_eq!(rudder.angle(&still), 0.0);
    }
}
