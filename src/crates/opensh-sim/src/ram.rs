//! Ramming (`documentation/simulation/ai.md`, "Ramming").
//!
//! No ship turns towards a boat in order to ram it; there is no ramming decision
//! (twoteam/ai_escorts_spec_two_team.md 7.5 (A)). A ship heavier than 800 long tons simply
//! does not steer clear of a hostile submarine (`avoid`), so a heavy hull runs over a boat
//! in its path by keeping on; an escort on an attack run steers through the lead point at
//! full speed (`asw`), which rams a visible boat near the surface. Merchants make no runs:
//! they keep their course and station (an attacked unarmed one runs and zig-zags, `ai`).
//! The collision itself is `collision`'s. This module keeps the helpers others share.

use glam::DVec2;

use crate::state::{SimState, UnitId};

/// Whether a unit carries a surface gun (an armed merchant fights with it, `guns`).
pub fn armed(state: &SimState, id: UnitId) -> bool {
    state
        .guns
        .mounts(id)
        .iter()
        .any(|m| m.gun.role == crate::guns::GunRole::Surface)
}

/// Compass course (0 = north = −z) to intercept a target at relative position `p` (x, z)
/// moving at `v` with own speed `speed`; the bearing to it if it cannot be caught.
pub fn intercept_course(p: DVec2, v: DVec2, speed: f64) -> f64 {
    // |p + v·t| = s·t  →  (v·v − s²)t² + 2(p·v)t + p·p = 0, smallest positive t.
    let a = v.length_squared() - speed * speed;
    let b = 2.0 * p.dot(v);
    let c = p.length_squared();
    let t = if a.abs() < 1e-9 {
        (b < 0.0).then(|| -c / b)
    } else {
        let disc = b * b - 4.0 * a * c;
        if disc < 0.0 {
            None
        } else {
            let r = disc.sqrt();
            [(-b - r) / (2.0 * a), (-b + r) / (2.0 * a)]
                .into_iter()
                .filter(|t| *t > 0.0)
                .min_by(f64::total_cmp)
        }
    };
    let aim = t.map_or(p, |t| p + v * t);
    aim.x.atan2(-aim.y).rem_euclid(std::f64::consts::TAU)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn intercept_leads_a_crossing_target() {
        // Target 1000 m north, crossing eastward at 5 m/s; own speed 10 m/s: lead east.
        let c = intercept_course(DVec2::new(0.0, -1000.0), DVec2::new(5.0, 0.0), 10.0);
        assert!((c.to_degrees() - 30.0).abs() < 0.5, "{}", c.to_degrees());
        // Too fast to catch: straight at it.
        let c = intercept_course(DVec2::new(0.0, -1000.0), DVec2::new(20.0, 0.0), 5.0);
        assert!(c.to_degrees().abs() < 1e-6);
    }
}
