//! `--screws`: the propeller wash of the shown ship or submarine (`documentation/rendering/propeller-wash.md`,
//! "Propeller wash"). The viewer has no simulation: the screws sit at the stern at fixed
//! fractions of the hull (two, `±0.16` beam off the centre line, a third of a beam under the
//! waterline, blade length `0.13` beam: *guesses* near a submarine's proportions; the game
//! takes the model's propeller nodes), turn at a speed-dependent rpm and push the ship along
//! `−Z`. `--screws-depth` lowers the hull to show a submerged boat.

use glam::{Mat4, Vec3};
use opensh_render::ScrewVisual;

use crate::hull::HullInfo;

/// The wash demo's settings.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrewsDemo {
    /// The hull is this deep (m) below where it floats (0: surfaced).
    pub depth: f32,
    /// Revolutions per minute (negative: backing); `None` follows the speed.
    pub rpm: Option<f32>,
    /// How hard the screws work (0 … 1).
    pub load: f32,
}

impl ScrewsDemo {
    /// Revolutions per minute at `speed` m/s (a boat's screws: about 60 at 4 kn, 200 at 17,
    /// *guess*).
    pub fn rpm_at(&self, speed: f64) -> f32 {
        self.rpm.unwrap_or_else(|| {
            let knots = (speed / 0.514_444) as f32;
            15.0 + 11.0 * knots
        })
    }

    /// The hull's offset down (model → render frame), applied before the wave motion.
    pub fn dive(&self) -> Mat4 {
        Mat4::from_translation(Vec3::NEG_Y * self.depth.max(0.0))
    }

    /// The screws for a hull posed by `motion` (model → render frame), the ship going at
    /// `speed` m/s along `−Z`.
    pub fn visuals(&self, hull: &HullInfo, motion: Mat4, speed: f64) -> Vec<ScrewVisual> {
        let radius = 0.13 * hull.beam;
        let rpm = self.rpm_at(speed);
        let axis = motion
            .transform_vector3(Vec3::NEG_Z)
            .normalize_or(Vec3::NEG_Z);
        let velocity = Vec3::new(0.0, 0.0, -(speed as f32));
        [-1.0f32, 1.0]
            .iter()
            .enumerate()
            .map(|(i, side)| ScrewVisual {
                hub: motion.transform_point3(Vec3::new(
                    hull.centre.x + side * 0.16 * hull.beam,
                    -0.33 * hull.beam,
                    hull.centre.z + 0.46 * hull.length,
                )),
                axis,
                radius,
                velocity,
                rpm,
                load: self.load,
                // The viewer's screws have no plant: flank taken as 18 kn.
                throttle: (rpm.abs() / (15.0 + 11.0 * 18.0)).min(1.0),
                seed: 101 + i as u32,
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hull() -> HullInfo {
        HullInfo::from_bounds(opensh_render::bounds::Aabb {
            min: Vec3::new(-3.0, -2.0, -38.0),
            max: Vec3::new(3.0, 6.0, 38.0),
        })
    }

    #[test]
    fn screws_sit_aft_pair_and_follow_the_dive() {
        let demo = ScrewsDemo {
            depth: 10.0,
            rpm: None,
            load: 0.3,
        };
        let v = demo.visuals(&hull(), demo.dive(), 5.0);
        assert_eq!(v.len(), 2);
        assert!(v[0].hub.z > 25.0 && v[0].hub.x < 0.0 && v[1].hub.x > 0.0);
        assert!(v[0].hub.y < -10.0);
        assert!(v[0].rpm > 50.0 && (v[0].axis - Vec3::NEG_Z).length() < 1e-5);
        assert_eq!(demo.rpm_at(0.0), 15.0);
    }
}
