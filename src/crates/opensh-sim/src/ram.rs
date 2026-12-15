//! Ramming a surfaced boat (`documentation/simulation/ai.md`, "Ramming").
//!
//! Escorts are the ones that come at a surfaced boat (the escort AI, `asw`, calls
//! [`steer`]); an unarmed merchant rams only opportunistically. The observer's rule of thumb
//! (the observer, 2026-12-12, from play): unarmed merchants almost always turn away, run and
//! zig-zag (`ai`); a merchant rams rarely, mostly when the boat sits a few hundred metres
//! off her bow. So an AI merchant (cfg `UnitType` 100–105, no surface gun) on a helmsman's
//! route that holds a hostile surfaced submarine within [`OPPORTUNITY_RANGE`] and within
//! [`BOW_ARC`] of her bow runs at it at flank speed until the boat dives, is lost from sight,
//! opens past [`MERCHANT_GIVE_UP`] or falls out of [`GIVE_UP_ARC`]; then the route's course
//! and speed come back. Armed merchants fight with their guns instead.
//!
//! A heavy hull that pursues a target overshoots it, and circles a target inside its
//! turning circle: [`steer`] turns onto the tangent from the turning circle that ends with
//! the target dead ahead ([`turn_in_course`]), and opens out to [`OPEN_OUT`] turning
//! diameters from a target inside the circle before it comes back in on a straight run.
//! The collision itself is `collision`'s.

mod save;

use glam::DVec2;

use crate::command::{Command, Order};
use crate::physics::SubmarineParams;
use crate::state::{ClassParams, SimState, UnitId, UnitKind};

/// An unarmed merchant rams a surfaced boat within this range (m). The observer's rule of
/// thumb (2026-12-12, from play): "a few hundred metres off her bow".
pub const OPPORTUNITY_RANGE: f64 = 400.0;
/// … within this angle of her bow (rad, 25°: on her course; at 400 m the boat is at most
/// about 170 m off her track). *Guess* within the observer's rule of thumb.
pub const BOW_ARC: f64 = 25.0 * std::f64::consts::PI / 180.0;
/// A ramming merchant gives up once the boat is this far away (m). *Guess.*
pub const MERCHANT_GIVE_UP: f64 = 800.0;
/// … or this far off her bow (rad, 60°: she would have to come round). *Guess.*
pub const GIVE_UP_ARC: f64 = 60.0 * std::f64::consts::PI / 180.0;
/// A rammer whose target lies inside its turning circle opens out to this many turning
/// diameters before it turns back in. *Guess* (seamanship: room for a 180° turn and a
/// straight final run).
pub const OPEN_OUT: f64 = 1.75;
/// Cosine of the angle off the bow (150°) beyond which a rammer turns to starboard
/// whichever side the boat is on.
const ASTERN_COS: f64 = 0.866;
/// A boat within this angle of the bow (rad, 15°) is run at directly. *Guess.*
pub const RUN_IN_ANGLE: f64 = 15.0 * std::f64::consts::PI / 180.0;
/// Share of the yaw time (`Handling::yaw_time`) the hull runs on before its turn bites:
/// the turning circle's centre lies this × speed × yaw time ahead. *Guess.*
pub const ADVANCE_SHARE: f64 = 0.5;
/// On a merchant's short run the course leads the bearing by this times the bearing
/// error (a heavy hull lags its rudder). *Tuning* (synthetic: a 140 m cargo ship at 8 kt hits a
/// stopped boat 300–400 m off her bow up to about 40 m off her track; one farther off
/// she cannot turn onto in time and passes close).
pub const LEAD_GAIN: f64 = 1.0;
/// Merchants are re-evaluated every this many ticks (staggered by id), as `avoid`.
pub const INTERVAL: u64 = crate::avoid::INTERVAL;

/// Ramming memory of every unit (`SimState::ram`).
#[derive(Debug, Clone, Default)]
pub struct RamState {
    /// The boat each unit is ramming.
    targets: Vec<Option<UnitId>>,
    /// Opening out from a target inside the turning circle.
    opening: Vec<bool>,
}

impl RamState {
    /// The boat unit `id` is trying to ram.
    pub fn target(&self, id: UnitId) -> Option<UnitId> {
        self.targets.get(id.index()).copied().flatten()
    }

    /// Unit `id` is opening out from a target inside its turning circle.
    pub fn opening(&self, id: UnitId) -> bool {
        self.opening.get(id.index()).copied().unwrap_or(false)
    }

    /// Records what unit `id` rams (the escort AI's rams, `asw`).
    pub(crate) fn set(&mut self, id: UnitId, target: Option<UnitId>, opening: bool) {
        let i = id.index();
        if self.targets.len() <= i {
            self.targets.resize(i + 1, None);
            self.opening.resize(i + 1, false);
        }
        self.targets[i] = target;
        self.opening[i] = opening && target.is_some();
    }
}

/// Whether a unit carries a surface gun (an armed merchant fights with it, `guns`).
pub fn armed(state: &SimState, id: UnitId) -> bool {
    state
        .guns
        .mounts(id)
        .iter()
        .any(|m| m.gun.role == crate::guns::GunRole::Surface)
}

/// Steady turning diameter at hard over of a hull (m): `2L/(K′·δ_max)`, or larger where
/// the turn-rate cap binds at `speed` (`physics::Handling`).
pub fn turning_diameter(h: &crate::physics::Handling, length: f64, speed: f64) -> f64 {
    let d = 2.0 * length / (h.nomoto_k * h.max_rudder).max(1e-6);
    match h.rate_cap {
        Some(cap) if cap > 0.0 => d.max(2.0 * speed.abs() / cap),
        _ => d,
    }
}

/// The course on which a ship heading `heading` (compass) that turns towards a target at
/// relative position `p` (x, z) on a circle of `diameter`, whose centre lies `advance`
/// metres ahead (the hull's yaw lag before the turn bites), ends with the target dead
/// ahead: the tangent from the turning circle to the target (`φ = θ_c ± asin(R/d_c)`, θ_c
/// and d_c the bearing and distance of the target from the circle's centre). `None` when
/// the target lies inside that circle (the ship cannot turn onto it). A target more than
/// 150° off the bow is turned to on the starboard side.
pub fn turn_in_course(p: DVec2, heading: f64, diameter: f64, advance: f64) -> Option<f64> {
    let r = diameter / 2.0;
    let ahead = DVec2::new(heading.sin(), -heading.cos());
    let starboard = DVec2::new(heading.cos(), heading.sin());
    // Nearly astern either side would do: always starboard, so the choice does not flip
    // from tick to tick.
    let astern = p.dot(ahead) < -p.length() * ASTERN_COS;
    let side = if astern || p.dot(starboard) >= 0.0 {
        1.0
    } else {
        -1.0
    };
    let q = p - starboard * (side * r) - ahead * advance;
    let dc = q.length();
    if dc <= r {
        return None;
    }
    let theta = q.x.atan2(-q.y);
    Some((theta + side * (r / dc).asin()).rem_euclid(std::f64::consts::TAU))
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

/// Whether `target` is a boat `me` would ram: hostile, surfaced, alive, held by `me`'s
/// sensors, within `limit` metres and within `arc` of `me`'s bow.
fn rammable(state: &SimState, me: UnitId, target: UnitId, limit: f64, arc: f64) -> bool {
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
    let own = &state.bodies[me.index()];
    let d = state.bodies[target.index()].position - own.position;
    if d.x * d.x + d.z * d.z > limit * limit {
        return false;
    }
    let bearing = opensh_core::angle::bearing_of(d);
    crate::physics::model::angle_diff(bearing, own.heading).abs() <= arc
}

/// How a ship rams ([`steer`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rammer {
    /// Top speed (m/s).
    pub max_speed: f64,
    /// Turning diameter at hard over (m, [`turning_diameter`]).
    pub diameter: f64,
    /// Yaw lag (s, `Handling::yaw_time`).
    pub yaw_lag: f64,
    /// Opens out from a point inside its turning circle (escorts); else holds the bearing.
    pub open_out: bool,
}

impl Rammer {
    /// The rammer of a ship class at its present speed `speed`.
    pub fn of(p: &crate::physics::ShipParams, speed: f64, open_out: bool) -> Self {
        let h = crate::physics::Handling::for_ship(p);
        Self {
            max_speed: p.max_speed(),
            diameter: turning_diameter(&h, p.hull.length, p.max_speed()),
            yaw_lag: h.yaw_time(speed, p.hull.length),
            open_out,
        }
    }
}

/// The course for ship `me` (`r`) to ram `target`, and whether it is opening out
/// (`opening`: it was opening out last time). Aims at the intercept point (the boat's place when the ship
/// gets there); turns onto the tangent that ends with it dead ahead (a point more than two
/// diameters off within [`RUN_IN_ANGLE`] of the bow it runs straight at), and, if
/// `open_out`, opens out from a point inside the turning circle to [`OPEN_OUT`] diameters
/// (else it holds the bearing: a merchant's opportunistic run).
pub fn steer(
    state: &SimState,
    me: UnitId,
    target: UnitId,
    r: &Rammer,
    opening: bool,
) -> (f64, bool) {
    let Rammer {
        max_speed,
        diameter,
        yaw_lag,
        open_out,
    } = *r;
    let own = &state.bodies[me.index()];
    let other = &state.bodies[target.index()];
    let p = DVec2::new(
        other.position.x - own.position.x,
        other.position.z - own.position.z,
    );
    let f = other.forward();
    let v = DVec2::new(f.x, f.z) * other.speed;
    let aim = {
        let c = intercept_course(p, v, max_speed.max(0.1));
        DVec2::new(c.sin(), -c.cos()) * p.length()
    };
    let advance = own.speed * yaw_lag * ADVANCE_SHARE;
    let bearing = aim.x.atan2(-aim.y).rem_euclid(std::f64::consts::TAU);
    if !open_out {
        // A short run at a point close off the bow: lead the turn by the bearing error
        // (the hull lags its rudder, a plain pursuit passes astern of the point).
        let error = crate::physics::model::angle_diff(bearing, own.heading);
        let course = bearing + LEAD_GAIN * error;
        return (course.rem_euclid(std::f64::consts::TAU), false);
    }
    let on_the_bow = crate::physics::model::angle_diff(bearing, own.heading).abs() <= RUN_IN_ANGLE
        && p.length() > 2.0 * diameter;
    let turn_in = if on_the_bow {
        Some(bearing)
    } else {
        turn_in_course(aim, own.heading, diameter, advance)
    };
    let opening = if !open_out {
        false
    } else if opening {
        p.length() < OPEN_OUT * diameter
    } else {
        turn_in.is_none()
    };
    let course = match turn_in {
        Some(c) if !opening => c,
        _ if !open_out => bearing,
        _ => (bearing + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU),
    };
    (course, opening)
}

/// Applies merchants' opportunistic ramming to this tick's orders (after `avoid`, before
/// the orders are applied).
pub fn update(state: &mut SimState, orders: &mut Vec<Order>) {
    let n = state.units.len();
    if state.ram.targets.len() < n {
        state.ram.targets.resize(n, None);
    }
    if state.ram.opening.len() < n {
        state.ram.opening.resize(n, false);
    }
    let tick = state.tick.0;
    let mut extra = Vec::new();
    for me in state.live_ids() {
        let i = me.index();
        let info = &state.units[i];
        // A merchant with a deck gun fights with it instead (observed by an agent playing
        // the original stock game (2026-12-12): an armed merchant 900 m from a stopped,
        // surfaced boat shelled it for ten minutes and never turned to ram).
        let rammer = match &state.class_of(me).params {
            ClassParams::Ship(p) if p.is_merchant() && !armed(state, me) => {
                Rammer::of(p, state.bodies[i].speed, false)
            }
            _ => continue,
        };
        let max_speed = rammer.max_speed;
        if !info.alive
            || info.player
            || info.docked
            || state.ai.helmsman(me).is_none()
            || !state.detail.full(me)
        {
            state.ram.targets[i] = None;
            state.ram.opening[i] = false;
            continue;
        }
        if (tick + i as u64).is_multiple_of(INTERVAL) {
            let held = state.ram.targets[i]
                .filter(|&t| rammable(state, me, t, MERCHANT_GIVE_UP, GIVE_UP_ARC));
            let next = held.or_else(|| {
                let from = state.bodies[i].position;
                state
                    .ids()
                    .filter(|&t| rammable(state, me, t, OPPORTUNITY_RANGE, BOW_ARC))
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
            state.ram.opening[i] = false;
            continue;
        };
        let (course, opening) = steer(state, me, target, &rammer, state.ram.opening[i]);
        state.ram.opening[i] = opening;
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
    fn turn_in_takes_the_tangent_or_refuses_inside_the_circle() {
        // Heading north, diameter 500 m, no advance: a far target ahead is steered at,
        // one 100 m abeam is inside the circle, one east at 1000 m needs a course past
        // east (the circle ends south of the start's north).
        let c = turn_in_course(DVec2::new(0.0, -5000.0), 0.0, 500.0, 0.0).unwrap();
        assert!(c.to_degrees().rem_euclid(360.0) < 3.0 || c.to_degrees() > 357.0);
        assert!(turn_in_course(DVec2::new(100.0, 0.0), 0.0, 500.0, 0.0).is_none());
        assert!(turn_in_course(DVec2::new(-200.0, -100.0), 0.0, 500.0, 0.0).is_none());
        let c = turn_in_course(DVec2::new(1000.0, 0.0), 0.0, 500.0, 0.0).unwrap();
        // θ_c = 90°, asin(250/750) = 19.5°.
        assert!((c.to_degrees() - 109.5).abs() < 0.5, "{}", c.to_degrees());
        let port = turn_in_course(DVec2::new(-1000.0, 0.0), 0.0, 500.0, 0.0).unwrap();
        assert!(
            (port.to_degrees() - 250.5).abs() < 0.5,
            "{}",
            port.to_degrees()
        );
    }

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
