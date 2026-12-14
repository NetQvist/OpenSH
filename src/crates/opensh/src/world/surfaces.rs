//! Rudders and diving planes that turn with the simulation (`documentation/rendering/moving-parts.md`,
//! "Control surfaces"; data: `notes/formats/dat/unit-assembly.md`, "Control surfaces").
//!
//! The surfaces and their hinges come from the model ([`opensh_assets::surfaces`]: the
//! unit's `.sim` lists, else the node names). Each frame a surface turns about its hinge by
//! the unit's simulated angle (`UnitView::rudder`, `UnitView::planes`; the simulation already
//! limits their rate, so nothing is smoothed here): a rudder at + (starboard) swings its
//! trailing edge to starboard; bow planes at + (rise) put their leading edge up, stern
//! planes at + their trailing edge up. Everything under the node turns with it.
//! A plane the model holds folded along the casing (the XXI's bow planes,
//! [`opensh_assets::PlaneFold`]) swings out with `UnitView::bow_planes_out` (the simulation
//! rigs them out for a dive and folds them surfaced) before it turns.
//! A surface the damage model destroyed keeps the angle the simulation holds it at (the
//! rudder stops when its system is gone). [`World::draw_list`] turns the scene instances
//! (the per-node draw path of the propellers, gun mounts and masts).

use std::ops::Range;

use glam::{Mat4, Vec3};
use opensh_assets::{Model, PlaneFold, SurfaceKind, SurfaceNames, control_surfaces};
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
    /// How a plane modelled folded rigs out (`None`: modelled out).
    pub fold: Option<PlaneFold>,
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
                    fold: s.fold,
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

    /// How far a folding plane is rigged out for the unit, 0 folded ..= 1 out: the bow
    /// planes' `UnitView::bow_planes_out`; the simulation rigs no other plane, so a folding
    /// stern plane (none in the data) shows out.
    pub fn out(&self, unit: &UnitView) -> f32 {
        let out = match self.kind {
            SurfaceKind::BowPlanes => unit.bow_planes_out,
            SurfaceKind::Rudder | SurfaceKind::SternPlanes => 1.0,
        };
        if out.is_finite() {
            out.clamp(0.0, 1.0) as f32
        } else {
            0.0
        }
    }

    /// The model-space turn of the surface by `angle` about its hinge (the hinge of the
    /// rigged-out pose for a folding plane).
    pub fn transform(&self, angle: f32) -> Mat4 {
        Mat4::from_translation(self.hinge)
            * Mat4::from_axis_angle(self.axis, angle)
            * Mat4::from_translation(-self.hinge)
    }

    /// The model-space pose of the surface turned by `angle`, a folding plane rigged `out`
    /// (0 folded ..= 1 out) first; `None` when it stays as modelled.
    pub fn pose(&self, angle: f32, out: f32) -> Option<Mat4> {
        match self.fold {
            Some(f) if out > 0.0 => Some(self.transform(angle) * f.transform(out)),
            _ => (angle != 0.0).then(|| self.transform(angle)),
        }
    }
}

/// Turns the instances of a unit's control surfaces drawn from `first` on (its model's
/// instances in order) by the unit's angles, folding planes rigged out as far as the unit's;
/// `transform` is the unit's pose. Surfaces at rest as modelled are left as drawn.
pub(super) fn pose_instances(
    out: &mut [DrawInstance],
    first: usize,
    rest: &[DrawInstance],
    rigs: &[SurfaceRig],
    unit: &UnitView,
    transform: Mat4,
) {
    for rig in rigs {
        let Some(pose) = rig.pose(rig.angle(unit), rig.out(unit)) else {
            continue;
        };
        let turn = transform * pose;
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
            fold: None,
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

    #[test]
    fn a_folded_plane_swings_out_with_the_rig_then_turns() {
        // A port bow plane modelled folded along the casing (tip aft), swinging 80° about
        // the vertical through its root to lie across the hull, tip to port.
        let pivot = Vec3::new(-0.8, 2.0, -26.0);
        let fold = PlaneFold {
            pivot,
            axis: Vec3::Y,
            angle: -80f32.to_radians(),
        };
        let r = SurfaceRig {
            fold: Some(fold),
            ..rig(SurfaceKind::BowPlanes, Vec3::X)
        };
        let tip = pivot
            + Mat4::from_axis_angle(Vec3::Y, 80f32.to_radians())
                .transform_vector3(Vec3::new(-2.5, 0.0, 0.0));
        let folded = UnitView::default();
        assert_eq!(r.out(&folded), 0.0);
        assert!(
            r.pose(r.angle(&folded), r.out(&folded)).is_none(),
            "folded stays as modelled"
        );
        let out = UnitView {
            bow_planes_out: 1.0,
            ..UnitView::default()
        };
        let p = r
            .pose(r.angle(&out), r.out(&out))
            .unwrap()
            .transform_point3(tip)
            - pivot;
        assert!(p.x < -2.4 && p.z.abs() < 0.05, "out: tip to port {p}");
        let half = UnitView {
            bow_planes_out: 0.5,
            ..UnitView::default()
        };
        let p = r.pose(0.0, r.out(&half)).unwrap().transform_point3(tip) - pivot;
        assert!(p.x < -1.0 && p.z > 1.0, "half out: {p}");
        // Out and set to rise: the hinge's turn after the swing.
        let rising = UnitView {
            bow_planes_out: 1.0,
            planes: [0.3, 0.0],
            ..UnitView::default()
        };
        assert!(r.pose(r.angle(&rising), 1.0) != r.pose(0.0, 1.0));
    }
}
