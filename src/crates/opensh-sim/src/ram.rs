//! Merchants ramming a surfaced boat (`documentation/simulation.md`, "Ramming").
//!
//! Historical practice: a merchant master who sighted a surfaced enemy submarine close by
//! turned towards it at full speed to ram (a surfaced boat is slow to dive and its
//! pressure hull is thin). Runs on the tick's orders after collision avoidance: an AI
//! merchant (cfg `UnitType` 100–105) on a helmsman's route that holds a hostile surfaced
//! submarine in sight within [`RAM_RANGE`] steers the intercept course at flank speed until
//! the boat dives, is lost from sight or opens past [`RAM_GIVE_UP`]; then the route's
//! course and speed come back. The collision itself is `collision`'s.

use glam::DVec2;

use crate::command::{Command, Order};
use crate::physics::SubmarineParams;
use crate::state::{ClassParams, SimState, UnitId, UnitKind};

/// A merchant turns to ram a surfaced boat it sees within this range (m). *Guess*
/// (historical practice: "close"; a 10 kt merchant covers it in about 5 minutes).
pub const RAM_RANGE: f64 = 1500.0;
/// It gives up once the boat is this far away (m). *Guess.*
pub const RAM_GIVE_UP: f64 = 3000.0;
/// Rammers are re-evaluated every this many ticks (staggered by id), as `avoid`.
pub const INTERVAL: u64 = crate::avoid::INTERVAL;

/// Ramming memory of every unit (`SimState::ram`).
#[derive(Debug, Clone, Default)]
pub struct RamState {
    /// The boat each unit is ramming.
    targets: Vec<Option<UnitId>>,
}

impl RamState {
    /// The boat unit `id` is trying to ram.
    pub fn target(&self, id: UnitId) -> Option<UnitId> {
        self.targets.get(id.index()).copied().flatten()
    }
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

/// Whether `target` is a boat `me` would ram from `range` (`limit`): hostile, surfaced,
/// alive, held by `me`'s sensors.
fn rammable(state: &SimState, me: UnitId, target: UnitId, limit: f64) -> bool {
    let info = &state.units[target.index()];
    if !info.alive || info.kind != UnitKind::Submarine {
        return false;
    }
    if !crate::sensors::acoustic::hostile(state.units[me.index()].side, info.side) {
        return false;
    }
    if !SubmarineParams::surfaced(&state.bodies[target.index()]) {
        return false;
    }
    if !state.sensors.holds(me, target) {
        return false;
    }
    let d = state.bodies[target.index()].position - state.bodies[me.index()].position;
    d.x * d.x + d.z * d.z <= limit * limit
}

/// Applies ramming to this tick's orders (after `avoid`, before the orders are applied).
pub fn update(state: &mut SimState, orders: &mut Vec<Order>) {
    let n = state.units.len();
    if state.ram.targets.len() < n {
        state.ram.targets.resize(n, None);
    }
    let tick = state.tick.0;
    let mut extra = Vec::new();
    for me in state.ids() {
        let i = me.index();
        let info = &state.units[i];
        let max_speed = match &state.class_of(me).params {
            ClassParams::Ship(p) if p.is_merchant() => p.max_speed(),
            _ => continue,
        };
        if !info.alive || info.player || state.ai.helmsman(me).is_none() {
            state.ram.targets[i] = None;
            continue;
        }
        if (tick + i as u64).is_multiple_of(INTERVAL) {
            let held = state.ram.targets[i].filter(|&t| rammable(state, me, t, RAM_GIVE_UP));
            let next = held.or_else(|| {
                let from = state.bodies[i].position;
                state
                    .ids()
                    .filter(|&t| rammable(state, me, t, RAM_RANGE))
                    .min_by(|a, b| {
                        let da = state.bodies[a.index()].position.distance_squared(from);
                        let db = state.bodies[b.index()].position.distance_squared(from);
                        da.total_cmp(&db)
                    })
            });
            if next.is_none()
                && state.ram.targets[i].is_some()
                && let (want_course, want_speed) = state.avoid.wanted(me)
            {
                // Back to the route (avoidance takes over again if needed).
                if let Some(c) = want_course {
                    extra.push(Order {
                        unit: me,
                        command: Command::Course(c),
                    });
                }
                if let Some(s) = want_speed {
                    extra.push(Order {
                        unit: me,
                        command: Command::Speed(s),
                    });
                }
            }
            state.ram.targets[i] = next;
        }
        let Some(target) = state.ram.targets[i] else {
            continue;
        };
        let own = &state.bodies[i];
        let other = &state.bodies[target.index()];
        let p = DVec2::new(
            other.position.x - own.position.x,
            other.position.z - own.position.z,
        );
        let f = other.forward();
        let v = DVec2::new(f.x, f.z) * other.speed;
        let course = intercept_course(p, v, max_speed.max(0.1));
        orders.retain(|o| {
            o.unit != me || !matches!(o.command, Command::Course(_) | Command::Speed(_))
        });
        let helm = state.physics.helm(me);
        if helm
            .ordered_course
            .is_none_or(|h| crate::physics::model::angle_diff(h, course).abs() > 1e-3)
        {
            extra.push(Order {
                unit: me,
                command: Command::Course(course),
            });
        }
        if helm.ordered_speed != Some(max_speed) {
            extra.push(Order {
                unit: me,
                command: Command::Speed(max_speed),
            });
        }
    }
    orders.extend(extra);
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
