//! Interpolation between the last two published snapshots (ADR 0010: the renderer
//! interpolates, the simulation only publishes).
//!
//! The newest snapshot is shown one publish interval late: when a snapshot arrives, the
//! view starts at the previous one and reaches the new one after the measured interval
//! between arrivals. That keeps motion smooth at any time compression without
//! extrapolating.

use std::sync::Arc;
use std::time::Instant;

use glam::DVec3;
use opensh_sim::snapshot::UnitView;
use opensh_sim::{Snapshot, UnitId};

/// A unit's interpolated pose (mission frame).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UnitPose {
    /// The unit.
    pub id: UnitId,
    /// Position (metres).
    pub position: DVec3,
    /// Compass heading (radians).
    pub heading: f64,
    /// Pitch (radians, bow up positive).
    pub pitch: f64,
    /// Roll (radians, starboard down positive).
    pub roll: f64,
}

impl UnitPose {
    /// The pose of a snapshot unit.
    pub fn of(u: &UnitView) -> Self {
        Self {
            id: u.id,
            position: u.position,
            heading: u.heading,
            pitch: u.pitch,
            roll: u.roll,
        }
    }
}

/// `a + (b − a)·t` along the shorter way round the circle.
pub fn lerp_angle(a: f64, b: f64, t: f64) -> f64 {
    let d = (b - a + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI;
    a + d * t
}

/// Poses of every unit of `curr`, interpolated from `prev` by `t` (0 = `prev`, 1 = `curr`).
/// Units new in `curr` take their `curr` pose.
pub fn interpolate(prev: &Snapshot, curr: &Snapshot, t: f64) -> Vec<UnitPose> {
    let t = t.clamp(0.0, 1.0);
    curr.units
        .iter()
        .map(
            |c| match prev.units.get(c.id.index()).filter(|p| p.id == c.id) {
                Some(p) => UnitPose {
                    id: c.id,
                    position: p.position.lerp(c.position, t),
                    heading: lerp_angle(p.heading, c.heading, t),
                    pitch: lerp_angle(p.pitch, c.pitch, t),
                    roll: lerp_angle(p.roll, c.roll, t),
                },
                None => UnitPose::of(c),
            },
        )
        .collect()
}

/// Shortest and longest assumed interval between snapshots (seconds).
const INTERVAL_RANGE: (f64, f64) = (0.001, 0.25);

/// Keeps the last two snapshots and when they arrived.
#[derive(Debug, Default)]
pub struct Interpolator {
    prev: Option<Arc<Snapshot>>,
    curr: Option<Arc<Snapshot>>,
    arrived: Option<Instant>,
    /// Smoothed time between arrivals (seconds).
    interval: f64,
}

impl Interpolator {
    /// Adds a newly published snapshot.
    pub fn push(&mut self, snapshot: Arc<Snapshot>, now: Instant) {
        if let Some(last) = self.arrived {
            let dt = (now - last)
                .as_secs_f64()
                .clamp(INTERVAL_RANGE.0, INTERVAL_RANGE.1);
            self.interval = if self.interval > 0.0 {
                0.8 * self.interval + 0.2 * dt
            } else {
                dt
            };
        }
        self.prev = self.curr.take();
        self.curr = Some(snapshot);
        self.arrived = Some(now);
    }

    /// The newest snapshot.
    pub fn latest(&self) -> Option<&Arc<Snapshot>> {
        self.curr.as_ref()
    }

    /// Interpolation factor at `now` (1 = the newest snapshot).
    pub fn alpha(&self, now: Instant) -> f64 {
        match (self.arrived, self.interval > 0.0) {
            (Some(at), true) => ((now - at).as_secs_f64() / self.interval).clamp(0.0, 1.0),
            _ => 1.0,
        }
    }

    /// Unit poses at `now`.
    pub fn poses(&self, now: Instant) -> Vec<UnitPose> {
        match (&self.prev, &self.curr) {
            (Some(p), Some(c)) => interpolate(p, c, self.alpha(now)),
            (None, Some(c)) => c.units.iter().map(UnitPose::of).collect(),
            _ => Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_sim::{Side, Tick, UnitKind};

    fn snap(tick: u64, x: f64, heading: f64) -> Snapshot {
        Snapshot {
            tick: Tick(tick),
            units: vec![UnitView {
                id: UnitId(0),
                kind: UnitKind::Ship,
                side: Side::Allies,
                name: "a".into(),
                class: "c".into(),
                model: String::new(),
                position: DVec3::new(x, 0.0, 0.0),
                heading,
                pitch: 0.0,
                roll: 0.0,
                speed: 0.0,
                alive: true,
                integrity: 1.0,
                ..UnitView::default()
            }],
            player: None,
            contacts: Vec::new(),
            depth_charges: Vec::new(),
        }
    }

    #[test]
    fn angles_take_the_short_way() {
        let tau = std::f64::consts::TAU;
        let mid = lerp_angle(350f64.to_radians(), 10f64.to_radians(), 0.5);
        assert!(
            (mid.rem_euclid(tau) - 0.0).abs() < 1e-9 || (mid.rem_euclid(tau) - tau).abs() < 1e-9
        );
    }

    #[test]
    fn interpolates_and_adds_new_units() {
        let a = snap(0, 0.0, 0.0);
        let mut b = snap(1, 10.0, 1.0);
        let mut extra = b.units[0].clone();
        extra.id = UnitId(1);
        extra.position.x = 99.0;
        b.units.push(extra);
        let p = interpolate(&a, &b, 0.25);
        assert_eq!(p.len(), 2);
        assert!((p[0].position.x - 2.5).abs() < 1e-12);
        assert!((p[0].heading - 0.25).abs() < 1e-12);
        assert_eq!(p[1].position.x, 99.0);
    }
}
