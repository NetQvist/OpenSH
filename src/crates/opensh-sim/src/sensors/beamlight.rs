//! Searchlights light what they shine on, for every eye (part of [`super`]): a burning
//! lamp ([`crate::searchlight::beams`]) is a light like a fire's or a star shell's.
//!
//! A lamp lights only the targets inside its forward beam: within the beam's half-angle of
//! its axis ([`BeamView::lit_half_deg`]: the lamp record's `Angle`) and within its reach (the
//! record's `Range`), by its colour's luminance (an unrecorded lamp white) × the distance
//! term [`super::light_by_distance`] of the target's distance from the lamp (*reference*);
//! everything off the beam, behind the lamp or beyond its reach gets nothing. How much of it
//! an eye gets follows the line of sight: ½ (1 + cos of the angle between the beam and the
//! line of sight), all of it looking along the beam (from behind the lamp), half from abeam,
//! none looking straight into it (*reference*).

use glam::DVec3;

use crate::searchlight::BeamView;

/// The searchlights' light on one target, by the direction it is seen from. The weight is
/// linear in the line of sight, so the lamps sum into three terms: half their light, and
/// half their light along the beams' east and north components.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct BeamLight {
    even: f64,
    east: f64,
    north: f64,
}

/// The luminance 0..1 of a lamp's packed `0xRRGGBB` colour (0: no record, white).
pub(crate) fn lamp_luminance(color: u32) -> f64 {
    if color == 0 {
        return 1.0;
    }
    let part = |shift: u32| f64::from((color >> shift) & 0xff) / 255.0;
    0.3 * part(16) + 0.59 * part(8) + 0.11 * part(0)
}

/// Whether `offset` (from the lamp, `d` long) lies inside `beam`'s forward cone.
fn in_beam(beam: &BeamView, offset: DVec3, d: f64) -> bool {
    let half = beam.lit_half_deg.clamp(0.0, 90.0).to_radians();
    offset.dot(beam.direction) / d >= half.cos()
}

impl BeamLight {
    /// The light of the burning `beams` on a target at `at` (mission frame).
    pub(crate) fn on(beams: &[BeamView], at: DVec3) -> Self {
        let mut sum = Self::default();
        for b in beams {
            let offset = at - b.origin;
            let d = offset.length();
            if !(d > 0.0 && d <= b.reach) {
                continue;
            }
            // Only inside the forward beam: off its axis by no more than the half-angle.
            if !in_beam(b, offset, d) {
                continue;
            }
            let s = 0.5 * lamp_luminance(b.color) * super::light_by_distance(d);
            sum.even += s;
            sum.east += s * b.direction.x;
            sum.north -= s * b.direction.z;
        }
        sum
    }

    /// The light an eye gets of it, looking along compass bearing `bearing_deg`.
    pub(crate) fn towards(&self, bearing_deg: f64) -> f64 {
        if self.even <= 0.0 {
            return 0.0;
        }
        let (sin, cos) = bearing_deg.to_radians().sin_cos();
        (self.even + self.east * sin + self.north * cos).max(0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::UnitId;

    /// A white lamp at the origin shining north, level, 2 km reach, 10° half-angle.
    fn north_beam(color: u32) -> BeamView {
        BeamView {
            origin: DVec3::ZERO,
            direction: DVec3::new(0.0, 0.0, -1.0),
            reach: 2000.0,
            cone_deg: 10.0,
            lit_half_deg: 10.0,
            color,
            target: UnitId(1),
            unit: Some(UnitId(0)),
        }
    }

    #[test]
    fn a_target_in_the_beam_is_lit_by_distance_and_line_of_sight() {
        let beams = [north_beam(0)];
        // 100 m ahead of the lamp: 100 / 120 of its light, all of it to an eye looking
        // along the beam (north), half from abeam, none looking back into the lamp.
        let lit = BeamLight::on(&beams, DVec3::new(0.0, 0.0, -100.0));
        let full = 100.0 / 120.0;
        assert!((lit.towards(0.0) - full).abs() < 1e-12);
        assert!((lit.towards(90.0) - 0.5 * full).abs() < 1e-12);
        assert!(lit.towards(180.0).abs() < 1e-12);
        // Inside the half-angle off the axis: lit, by its own distance.
        let edge = DVec3::new(500.0 * 9.5_f64.to_radians().tan(), 0.0, -500.0);
        let lit = BeamLight::on(&beams, edge);
        let d = edge.length();
        assert!((lit.towards(0.0) - d / (d + 20.0)).abs() < 0.01);
        assert_eq!(BeamLight::default().towards(0.0), 0.0);
        // Two lamps add; a red lamp lights by its luminance.
        let two = BeamLight::on(
            &[north_beam(0), north_beam(0)],
            DVec3::new(0.0, 0.0, -100.0),
        );
        assert!((two.towards(0.0) - 2.0 * full).abs() < 1e-12);
        assert!((lamp_luminance(0xff0000) - 0.3).abs() < 1e-12);
        assert!((lamp_luminance(0xffffff) - 1.0).abs() < 1e-12);
    }

    #[test]
    fn nothing_off_the_beam_behind_the_lamp_or_beyond_its_reach_is_lit() {
        let beams = [north_beam(0)];
        let dark = |at: DVec3| BeamLight::on(&beams, at) == BeamLight::default();
        // Behind the lamp, inside the backward cone of its half-angle.
        assert!(dark(DVec3::new(10.0, 0.0, 500.0)));
        // Abeam and just outside the half-angle.
        assert!(dark(DVec3::new(500.0, 0.0, 0.0)));
        assert!(dark(DVec3::new(
            500.0 * 10.5_f64.to_radians().tan(),
            0.0,
            -500.0
        )));
        // Above the beam as far off its axis.
        assert!(dark(DVec3::new(0.0, 200.0, -500.0)));
        // In the beam but beyond the reach.
        assert!(dark(DVec3::new(0.0, 0.0, -2001.0)));
        assert!(!dark(DVec3::new(0.0, 0.0, -2000.0)));
        // A lamp swung onto the target lights it; swung 45° off, it does not.
        let (sin, cos) = 45_f64.to_radians().sin_cos();
        let swung = BeamView {
            direction: DVec3::new(sin, 0.0, -cos),
            ..north_beam(0)
        };
        assert_eq!(
            BeamLight::on(&[swung], DVec3::new(0.0, 0.0, -500.0)),
            BeamLight::default()
        );
        assert!(BeamLight::on(&[swung], DVec3::new(300.0, 0.0, -300.0)).towards(45.0) > 0.9);
    }
}
