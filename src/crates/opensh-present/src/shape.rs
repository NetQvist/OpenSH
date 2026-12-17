//! What effects, cameras and clicks need of a unit model ([`HullShape`]), and a pose as a
//! render transform ([`pose_transform`]).

use std::sync::Arc;

use glam::{DVec3, Mat4, Vec3};
use opensh_assets::Model;
use opensh_core::bounds::Aabb;
use opensh_fxdata::hull::HullExtent;
use opensh_render::HullProfile;
use opensh_sim::pose::{UnitPose, pose_rotation};

/// Torpedo placeholder half extents (metres): about 7 m long, 0.53 m across.
pub const TORPEDO_HALF: Vec3 = Vec3::new(0.27, 0.27, 3.6);
/// Object → render transform of a pose for a frame with `origin`.
pub fn pose_transform(pose: &UnitPose, origin: DVec3) -> Mat4 {
    Mat4::from_rotation_translation(
        pose_rotation(pose.heading, pose.pitch, pose.roll),
        (pose.position - origin).as_vec3(),
    )
}

/// What effects and cameras need of a unit model (model space, metres; engine frame: bow
/// towards −Z, waterline at y = 0 for ships).
#[derive(Debug, Clone, PartialEq)]
pub struct HullShape {
    /// Waterplane centre (x, z of the bounds centre, y = 0).
    pub centre: Vec3,
    /// Overall length (z extent).
    pub length: f32,
    /// Beam (x extent).
    pub beam: f32,
    /// Highest point (masts included).
    pub top: f32,
    /// Lowest point (the keel of a ship, below the waterline).
    pub bottom: f32,
    /// Funnel smoke outlets (the `obj_Funnel` nodes of the unit's `.sim`); empty = none.
    pub funnels: Vec<Vec3>,
    /// The UZO mount (`DMY_UZO` node), if the model has one.
    pub uzo: Option<Vec3>,
    /// The bridge watch position (`…Watch…` mount point), if the model has one.
    pub watch: Option<Vec3>,
    /// The surfaced stations' eyes (bridge, deck gun, flak; [`crate::station_eye`]).
    pub stations: crate::station_eye::StationEyes,
    /// Clickable objects that switch to a station (the tower's UZO;
    /// [`crate::clicks`]).
    pub clicks: Vec<crate::clicks::ClickBox>,
    /// The masts that can cut the water, each leaving its own feather
    /// ([`opensh_assets::masts::waterline_masts`]); empty = none in the model.
    pub masts: Vec<opensh_assets::masts::WaterlineMast>,
    /// The hull's profile for its cut against the sea ([`opensh_fxdata::hull::hull_profile`]:
    /// keel, deck and breadth along it, its tower); `None` for placeholders.
    pub profile: Option<Arc<HullProfile>>,
}

impl HullShape {
    /// From a box (placeholders): no funnels, no eye points.
    pub fn from_half_extents(half: Vec3) -> Self {
        Self {
            centre: Vec3::ZERO,
            length: 2.0 * half.z,
            beam: 2.0 * half.x,
            top: half.y,
            bottom: -half.y,
            funnels: Vec::new(),
            uzo: None,
            watch: None,
            stations: Default::default(),
            clicks: Vec::new(),
            masts: Vec::new(),
            profile: None,
        }
    }

    /// From a built model (extent and funnels: [`opensh_fxdata::hull`], shared with the
    /// viewer).
    pub fn of(model: &Model) -> Self {
        let extent = HullExtent::of(model);
        let mount = |pred: &dyn Fn(&str) -> bool| {
            model
                .mount_points
                .iter()
                .find(|m| pred(&m.name.to_ascii_lowercase()))
                .map(|m| m.transform.w_axis.truncate())
        };
        Self {
            centre: extent.centre,
            length: extent.length,
            beam: extent.beam,
            top: extent.top,
            bottom: extent.bottom,
            funnels: opensh_fxdata::hull::funnel_outlets(model),
            uzo: uzo_eye(model).or_else(|| mount(&|n| n == "dmy_uzo")),
            watch: mount(&|n| n.starts_with("dmy") && n.contains("watch")),
            stations: crate::station_eye::StationEyes::of(model),
            clicks: crate::clicks::click_boxes(model),
            masts: opensh_assets::masts::waterline_masts(model),
            profile: opensh_fxdata::hull::hull_profile(model).map(Arc::new),
        }
    }
}

/// Where the eye looks through the UZO: just above the top of the UZO's geometry
/// ([`uzo_bounds`]) and a little aft of it, so the instrument itself stays out of view.
/// *Our placement.*
fn uzo_eye(model: &Model) -> Option<Vec3> {
    uzo_bounds(model).map(|b| Vec3::new(0.5 * (b.min.x + b.max.x), b.max.y + 0.1, b.max.z + 0.3))
}

/// The UZO's geometry bounds (model space): of the drawn node named `…uzo…` (not its
/// shadow or reflection helpers) that reaches highest.
pub fn uzo_bounds(model: &Model) -> Option<Aabb> {
    model
        .nodes
        .iter()
        .enumerate()
        .filter(|(_, n)| {
            let name = n.name.to_ascii_lowercase();
            name.contains("uzo") && !name.starts_with("shd_") && !name.starts_with("reflect_")
        })
        .filter_map(|(i, _)| model.subtree_bounds(i))
        .max_by(|a, b| a.max.y.total_cmp(&b.max.y))
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_sim::UnitId;
    use opensh_sim::pose::pose_point;

    #[test]
    fn transforms_are_origin_relative() {
        let pose = UnitPose {
            id: UnitId(0),
            position: DVec3::new(2.0e7 + 0.25, 0.0, 0.0),
            heading: 0.0,
            pitch: 0.0,
            roll: 0.0,
        };
        let m = pose_transform(&pose, DVec3::new(2.0e7, 0.0, 0.0));
        assert_eq!(m.w_axis.x, 0.25);
        let bow = pose_point(
            &UnitPose {
                heading: 90f64.to_radians(),
                ..pose
            },
            Vec3::new(0.0, 0.0, -10.0),
        );
        assert!((bow - pose.position - DVec3::new(10.0, 0.0, 0.0)).length() < 1e-5);
    }
}
