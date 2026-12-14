//! Collision avoidance for AI ships (`documentation/simulation/ai.md`, "Collision avoidance").
//!
//! Runs on the tick's orders after the helmsmen and the escorts: it remembers what each AI
//! unit wants (its last course and speed orders) and, about once a second per unit, checks
//! that velocity against every nearby hull by the closest point of approach (constant
//! velocities, [`LOOK_AHEAD`]). If the wanted velocity passes closer than the safe distance,
//! it picks the nearest safe one from a fan of course offsets (starboard first, as the
//! rule of the road) and reduced speeds, and holds it until the wanted velocity is safe
//! again; then it gives the wanted course and speed back. A simple velocity-obstacle rule:
//! enough for convoy station keeping, escorts weaving through a convoy, and ships keeping
//! clear of a surfaced boat. Escorts hunting (not on patrol) do not avoid hostile
//! submarines, so they can still ram.
//!
//! Hazards ([`barriers`]): the nets and minefields that would hold or mine the unit
//! (`hazards`: a net whose top its keel reaches, a minefield whose shallowest mines it
//! reaches, of an owner that threatens it) are fixed lines widened by the field's band; a
//! velocity whose path over the look-ahead comes within the unit's half length plus
//! [`BARRIER_CLEARANCE`] of one is unsafe, and a unit already that close may only open
//! the range or run along the line. So a ship held at a net turns along it and goes round
//! its end (or through the gap between two nets), then takes its course again.

mod save;

use glam::DVec2;

use crate::broad::{IdSet, SweepIndex};
use crate::command::{Command, Order};
use crate::scratch::refill;
use crate::state::{ClassParams, SimState, UnitId, UnitKind};

/// How far ahead the closest point of approach is checked (s). *Guess* (a merchant needs
/// about 2-4 minutes to turn clear).
pub const LOOK_AHEAD: f64 = 240.0;
/// Extra clearance beyond the hulls' half lengths (m). *Guess.*
pub const CLEARANCE: f64 = 100.0;
/// Units are re-evaluated every this many ticks (staggered by id).
pub const INTERVAL: u64 = 20;
/// Submarines with the keel deeper than this (m) are not obstacles to ships.
pub const SUBMERGED_KEEL: f64 = 15.0;
/// Clearance kept from a net or a minefield's band beyond the half length (m). *Guess*
/// (as [`CLEARANCE`], plus room to turn along the line).
pub const BARRIER_CLEARANCE: f64 = 150.0;
/// Closing on a barrier slower than this (m/s) still counts as running along it (the
/// tolerance of the fan's course steps).
const ALONG_TOLERANCE: f64 = 0.05;

/// Course offsets tried, in order of preference (degrees; + = starboard).
const OFFSETS: [f64; 13] = [
    0.0, 15.0, 30.0, -15.0, 45.0, -30.0, 60.0, -45.0, 90.0, -60.0, 120.0, -90.0, 180.0,
];
/// Speed shares tried.
const SPEEDS: [f64; 4] = [1.0, 0.6, 0.3, 0.0];

/// One unit's avoidance memory.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Row {
    /// The course and speed the unit's helmsman wants.
    want_course: Option<f64>,
    want_speed: Option<f64>,
    /// The avoiding course and speed while active.
    course: Option<f64>,
    speed: Option<f64>,
    active: bool,
}

/// Avoidance memory of every unit (`SimState::avoid`).
#[derive(Debug, Clone, Default)]
pub struct AvoidState {
    rows: Vec<Row>,
}

impl AvoidState {
    /// True while unit `id` is steering clear of another hull.
    pub fn active(&self, id: UnitId) -> bool {
        self.rows.get(id.index()).is_some_and(|r| r.active)
    }

    /// The course and speed unit `id`'s helmsman last ordered (what avoidance and
    /// ramming give back).
    pub fn wanted(&self, id: UnitId) -> (Option<f64>, Option<f64>) {
        self.rows
            .get(id.index())
            .map_or((None, None), |r| (r.want_course, r.want_speed))
    }
}

/// A hull for the check.
#[derive(Debug, Clone, Copy)]
struct Hull {
    id: UnitId,
    position: DVec2,
    velocity: DVec2,
    half_length: f64,
    beam: f64,
    submarine: bool,
    hostile_side: crate::state::Side,
}

fn hull(state: &SimState, id: UnitId) -> Option<Hull> {
    let info = &state.units[id.index()];
    if !info.alive {
        return None;
    }
    let body = &state.bodies[id.index()];
    let (length, beam, submarine) = match &state.class_of(id).params {
        ClassParams::Ship(p) => (p.hull.length, p.hull.beam, false),
        ClassParams::Submarine(p) => {
            if p.keel_depth(body) > SUBMERGED_KEEL {
                return None;
            }
            (p.ship.hull.length, p.ship.hull.beam, true)
        }
        ClassParams::Torpedo(_) | ClassParams::Aircraft(_) => return None,
    };
    let f = body.forward();
    Some(Hull {
        id,
        position: DVec2::new(body.position.x, body.position.z),
        velocity: DVec2::new(f.x, f.z) * body.speed,
        half_length: length / 2.0,
        beam,
        submarine,
        hostile_side: info.side,
    })
}

/// A fixed line the unit must keep clear of: a segment of a net or of a minefield's band.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Barrier {
    a: DVec2,
    b: DVec2,
    /// Half the band's width (0 for a net).
    half_width: f64,
}

/// Distance from `p` to segment `a`–`b`, and the closest point.
fn point_segment(p: DVec2, a: DVec2, b: DVec2) -> (f64, DVec2) {
    let ab = b - a;
    let len2 = ab.length_squared();
    let t = if len2 > 1e-12 {
        ((p - a).dot(ab) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let q = a + ab * t;
    (p.distance(q), q)
}

/// Distance between segments `p0`–`p1` and `q0`–`q1` (0 if they cross).
fn segment_segment(p0: DVec2, p1: DVec2, q0: DVec2, q1: DVec2) -> f64 {
    let cross = |o: DVec2, a: DVec2, b: DVec2| (a - o).perp_dot(b - o);
    let (d1, d2) = (cross(q0, q1, p0), cross(q0, q1, p1));
    let (d3, d4) = (cross(p0, p1, q0), cross(p0, p1, q1));
    if d1 * d2 < 0.0 && d3 * d4 < 0.0 {
        return 0.0;
    }
    point_segment(p0, q0, q1)
        .0
        .min(point_segment(p1, q0, q1).0)
        .min(point_segment(q0, p0, p1).0)
        .min(point_segment(q1, p0, p1).0)
}

/// The clearance margin of velocity `v` for `me` against the fixed `barriers` within the
/// look-ahead (as [`margin`]); a unit already within the safe distance of one may only open
/// the range or run along it.
fn barrier_margin(me: &Hull, v: DVec2, barriers: &[Barrier]) -> f64 {
    let mut worst = f64::INFINITY;
    for b in barriers {
        let safe = me.half_length + b.half_width + BARRIER_CLEARANCE;
        let (now, q) = point_segment(me.position, b.a, b.b);
        let m = if now < safe {
            let away = (me.position - q).normalize_or_zero();
            v.dot(away) + ALONG_TOLERANCE
        } else {
            let end = me.position + v * LOOK_AHEAD;
            segment_segment(me.position, end, b.a, b.b) - safe
        };
        worst = worst.min(m);
    }
    worst
}

/// Fills `out` with the net and minefield segments within `range` of `me` that would
/// hold or mine it: an active field whose owner threatens the unit (a ship only by a field
/// of a known other side, `FieldOwner::threatens_ship`), a net whose top the keel reaches
/// (a surfaced boat passes over), a minefield whose shallowest mines the keel reaches.
fn barriers(state: &SimState, me: &Hull, range: f64, out: &mut Vec<Barrier>) {
    out.clear();
    let fields = state.hazards.fields();
    if fields.is_empty() {
        return;
    }
    let i = me.id.index();
    let info = &state.units[i];
    let body = &state.bodies[i];
    let (keel, ship, surfaced) = match &state.class_of(me.id).params {
        ClassParams::Ship(p) => (p.hull.draught, true, false),
        ClassParams::Submarine(p) => (
            p.keel_depth(body),
            false,
            crate::physics::SubmarineParams::surfaced(body),
        ),
        _ => return,
    };
    let now = state.tick.seconds();
    let net_top = state.hazards.config.net_top;
    for f in fields {
        if !f.active_at(now) || !f.near(me.position, range) {
            continue;
        }
        let threatened = if ship {
            f.owner.threatens_ship(info.side)
        } else {
            f.owner.threatens(info.side)
        };
        if !threatened {
            continue;
        }
        let reaches = match f.kind {
            crate::hazards::FieldKind::Net => !surfaced && keel > -(f.height + net_top).min(0.0),
            crate::hazards::FieldKind::Mines => keel >= f.depth_top,
        };
        if !reaches {
            continue;
        }
        out.extend(f.segments().map(|(_, a, b)| Barrier {
            a: DVec2::new(a.position.x, a.position.z),
            b: DVec2::new(b.position.x, b.position.z),
            half_width: a.half_width.max(b.half_width),
        }));
    }
}

/// Velocity (x, z) for a compass course (0 = north = −z) and speed.
fn velocity(course: f64, speed: f64) -> DVec2 {
    DVec2::new(course.sin(), -course.cos()) * speed
}

/// The smallest clearance margin (CPA distance − safe distance) of velocity `v` for `me`
/// against `others` within the look-ahead; for a pair already too close, whether `v`
/// opens the range (+) or not (−).
fn margin(me: &Hull, v: DVec2, others: &[Hull]) -> f64 {
    let mut worst = f64::INFINITY;
    for o in others {
        let safe = me.half_length + o.half_length + 2.0 * me.beam.max(o.beam) + CLEARANCE;
        let p = o.position - me.position;
        let rel = o.velocity - v;
        let now = p.length();
        let m = if now < safe {
            // Already inside: anything that opens the range is acceptable.
            p.dot(rel) / now.max(1.0) - 0.1
        } else {
            let vv = rel.length_squared();
            let t = if vv > 1e-9 {
                (-p.dot(rel) / vv).clamp(0.0, LOOK_AHEAD)
            } else {
                0.0
            };
            (p + rel * t).length() - safe
        };
        worst = worst.min(m);
    }
    worst
}

/// Distance added to the look-ahead travel when picking the hulls worth checking (m).
/// *Guess.*
const NEIGHBOUR_MARGIN: f64 = 2000.0;
/// Course offset (degrees) that costs one unit when ranking avoiding candidates.
const COST_PER_OFFSET_DEG: f64 = 60.0;
/// Cost of a full stop relative to full speed; the cost grows with the speed given up.
const SLOWDOWN_COST: f64 = 1.5;
/// Extra cost of turning to port (the rule of the road prefers starboard).
const PORT_TURN_COST: f64 = 0.1;
/// A held course closer than this (rad) to the helm's ordered course is not re-ordered.
const COURSE_EPSILON: f64 = 1e-6;

/// Applies avoidance to this tick's orders (after AI and escorts, before the orders are
/// applied).
pub fn update(state: &mut SimState, orders: &mut Vec<Order>) {
    let n = state.units.len();
    if state.avoid.rows.len() < n {
        state.avoid.rows.resize(n, Row::default());
    }
    note_wishes(state, orders);
    let mut scratch = std::mem::take(&mut state.scratch.avoid);
    let AvoidScratch {
        hulls,
        others,
        walls,
        extra,
        near,
    } = &mut scratch;
    refill(hulls, state.ids().filter_map(|id| hull(state, id)));
    extra.clear();
    near.built = false;
    near.brute = state.scratch.brute_force;
    let tick = state.tick.0;
    for me in hulls.iter() {
        let i = me.id.index();
        let info = &state.units[i];
        if info.player || (me.submarine && info.kind != UnitKind::Submarine) {
            continue;
        }
        if state.ai.helmsman(me.id).is_none() && !state.asw.controls(me.id) {
            continue;
        }
        let row = state.avoid.rows[i];
        let helm = state.physics.helm(me.id);
        let want_course = row
            .want_course
            .or(helm.ordered_course)
            .unwrap_or(state.bodies[i].heading);
        let want_speed = row.want_speed.or(helm.ordered_speed);
        if (tick + i as u64).is_multiple_of(INTERVAL) {
            neighbours(state, hulls, me, near, others);
            let speed = want_speed.unwrap_or(state.bodies[i].speed.max(0.0));
            let reach = speed.max(me.velocity.length()) * LOOK_AHEAD + NEIGHBOUR_MARGIN;
            barriers(state, me, reach, walls);
            let next = choose(me, others, walls, want_course, want_speed, speed);
            let row = &mut state.avoid.rows[i];
            match next {
                Some((c, s)) => {
                    row.active = true;
                    row.course = Some(c);
                    row.speed = want_speed.map(|_| s);
                }
                None if row.active => {
                    row.active = false;
                    row.course = None;
                    row.speed = None;
                    extra.push(Order {
                        unit: me.id,
                        command: Command::Course(want_course),
                    });
                    if let Some(s) = want_speed {
                        extra.push(Order {
                            unit: me.id,
                            command: Command::Speed(s),
                        });
                    }
                }
                None => {}
            }
        }
        let row = state.avoid.rows[i];
        if row.active {
            replace_orders(orders, extra, me.id, &row, &helm);
        }
    }
    orders.append(extra);
    state.scratch.avoid = scratch;
}

/// Avoidance's per-tick buffers (`scratch`).
#[derive(Default)]
pub(crate) struct AvoidScratch {
    /// Every hull this tick.
    hulls: Vec<Hull>,
    /// The hulls near the one deciding.
    others: Vec<Hull>,
    /// The nets and minefields near it that would hold or mine it.
    walls: Vec<Barrier>,
    /// Orders added (restored course and speed, avoiding orders).
    extra: Vec<Order>,
    /// The hulls by position (broad phase).
    near: Near,
}

/// The broad phase of [`neighbours`]: the hulls by position, built at the first decision of
/// a tick, and the fastest hull's speed.
#[derive(Default)]
struct Near {
    index: SweepIndex,
    visit: IdSet,
    fastest: f64,
    built: bool,
    /// Every hull is a candidate (`SimState::set_brute_force_pairs`).
    brute: bool,
}

/// Remembers what the helmsmen want this tick.
fn note_wishes(state: &mut SimState, orders: &[Order]) {
    for o in orders {
        let Some(row) = state.avoid.rows.get_mut(o.unit.index()) else {
            continue;
        };
        match o.command {
            Command::Course(c) => row.want_course = Some(c),
            Command::Speed(s) => row.want_speed = Some(s),
            _ => {}
        }
    }
}

/// Fills `out` with the hulls near enough to matter to `me` (escorts hunting ignore
/// hostile submarines).
fn neighbours(state: &SimState, hulls: &[Hull], me: &Hull, near: &mut Near, out: &mut Vec<Hull>) {
    let side = state.units[me.id.index()].side;
    let hunting = state.asw.controls(me.id);
    let range = me.velocity.length() * LOOK_AHEAD + NEIGHBOUR_MARGIN;
    if !near.built {
        near.built = true;
        near.index.rebuild(
            hulls
                .iter()
                .enumerate()
                .map(|(k, h)| (k as u32, h.position.x, h.position.y)),
        );
        // A NaN speed searches everywhere.
        near.fastest = hulls.iter().fold(0.0, |m: f64, h| {
            let v = h.velocity.length();
            if v.is_nan() { f64::INFINITY } else { m.max(v) }
        });
    }
    // Every hull within the widest `r` below, in id order (`hulls` is).
    near.visit.reset(hulls.len());
    let radius = if near.brute {
        f64::INFINITY
    } else {
        range + near.fastest * LOOK_AHEAD
    };
    let visit = &mut near.visit;
    near.index.query(me.position.x, me.position.y, radius, |k| {
        visit.insert(k as usize)
    });
    let near = near
        .visit
        .iter()
        .map(|k| &hulls[k])
        .filter(|o| o.id != me.id)
        .filter(|o| {
            !(hunting && o.submarine && crate::sensors::acoustic::hostile(side, o.hostile_side))
        })
        .filter(|o| {
            let r = range + o.velocity.length() * LOOK_AHEAD;
            o.position.distance_squared(me.position) < r * r
        })
        .copied();
    refill(out, near);
}

/// The avoiding (course, speed) for `me`, or `None` when the wanted velocity is safe.
/// The cheapest safe candidate, else the one with the best margin.
fn choose(
    me: &Hull,
    others: &[Hull],
    walls: &[Barrier],
    want_course: f64,
    want_speed: Option<f64>,
    speed: f64,
) -> Option<(f64, f64)> {
    let margin = |me: &Hull, v: DVec2, others: &[Hull]| {
        margin(me, v, others).min(barrier_margin(me, v, walls))
    };
    let wanted = margin(me, velocity(want_course, speed), others);
    if wanted >= 0.0 {
        return None;
    }
    let speeds: &[f64] = if want_speed.is_some() {
        &SPEEDS
    } else {
        &SPEEDS[..1]
    };
    let mut best: Option<(f64, f64, f64)> = None; // (cost, course, speed)
    let mut fallback = (f64::NEG_INFINITY, want_course, speed);
    for &share in speeds {
        for &deg in &OFFSETS {
            let c = (want_course + deg.to_radians()).rem_euclid(std::f64::consts::TAU);
            let m = margin(me, velocity(c, speed * share), others);
            if m >= 0.0 {
                let cost = deg.abs() / COST_PER_OFFSET_DEG
                    + (1.0 - share) * SLOWDOWN_COST
                    + if deg < 0.0 { PORT_TURN_COST } else { 0.0 };
                if best.is_none_or(|b| cost < b.0) {
                    best = Some((cost, c, speed * share));
                }
            } else if m > fallback.0 {
                fallback = (m, c, speed * share);
            }
        }
    }
    Some(best.map_or((fallback.1, fallback.2), |b| (b.1, b.2)))
}

/// While avoiding, the avoiding course and speed replace the helmsman's orders.
fn replace_orders(
    orders: &mut Vec<Order>,
    extra: &mut Vec<Order>,
    id: UnitId,
    row: &Row,
    helm: &crate::physics::Helm,
) {
    orders.retain(|o| o.unit != id || !matches!(o.command, Command::Course(_) | Command::Speed(_)));
    if let Some(c) = row.course
        && helm
            .ordered_course
            .is_none_or(|h| crate::physics::model::angle_diff(h, c).abs() > COURSE_EPSILON)
    {
        extra.push(Order {
            unit: id,
            command: Command::Course(c),
        });
    }
    if let Some(s) = row.speed
        && helm.ordered_speed != Some(s)
    {
        extra.push(Order {
            unit: id,
            command: Command::Speed(s),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::{FRAC_PI_2, PI};

    fn hull_at(x: f64, z: f64, v: DVec2) -> Hull {
        Hull {
            id: UnitId(1),
            position: DVec2::new(x, z),
            velocity: v,
            half_length: 70.0,
            beam: 19.0,
            submarine: false,
            hostile_side: crate::state::Side::Allies,
        }
    }

    #[test]
    fn head_on_is_unsafe_and_a_turn_clears_it() {
        let me = hull_at(0.0, 0.0, velocity(0.0, 5.0));
        let other = [hull_at(0.0, -2000.0, velocity(std::f64::consts::PI, 5.0))];
        assert!(margin(&me, velocity(0.0, 5.0), &other) < 0.0);
        assert!(margin(&me, velocity(60f64.to_radians(), 5.0), &other) > 0.0);
        // Parallel at the same speed 500 m abeam: safe.
        let beside = [hull_at(500.0, 0.0, velocity(0.0, 5.0))];
        assert!(margin(&me, velocity(0.0, 5.0), &beside) > 0.0);
    }

    #[test]
    fn a_net_ahead_turns_the_ship_along_it() {
        // A net east-west 600 m north of a ship heading north at 5 m/s.
        let me = hull_at(0.0, 0.0, velocity(0.0, 5.0));
        let net = [Barrier {
            a: DVec2::new(-2000.0, -600.0),
            b: DVec2::new(400.0, -600.0),
            half_width: 0.0,
        }];
        assert!(barrier_margin(&me, velocity(0.0, 5.0), &net) < 0.0);
        let (c, s) = choose(&me, &[], &net, 0.0, Some(5.0), 5.0).unwrap();
        // It turns to starboard, towards the near (east) end, and keeps clear.
        assert!(c > 0.0 && c < std::f64::consts::PI, "{c}");
        assert!(barrier_margin(&me, velocity(c, s), &net) >= 0.0);
        // Held at the net: it may run along it or back off, not on into it.
        let held = hull_at(0.0, -580.0, DVec2::ZERO);
        assert!(barrier_margin(&held, velocity(0.0, 3.0), &net) < 0.0);
        assert!(barrier_margin(&held, velocity(FRAC_PI_2, 3.0), &net) >= 0.0);
        assert!(barrier_margin(&held, velocity(PI, 3.0), &net) > 0.0);
        // Past the net's end the course north is free.
        let past = hull_at(800.0, 0.0, velocity(0.0, 5.0));
        assert!(barrier_margin(&past, velocity(0.0, 5.0), &net) >= 0.0);
    }

    #[test]
    fn segments_cross_or_keep_their_distance() {
        let d = segment_segment(
            DVec2::new(0.0, -1.0),
            DVec2::new(0.0, 1.0),
            DVec2::new(-1.0, 0.0),
            DVec2::new(1.0, 0.0),
        );
        assert_eq!(d, 0.0);
        let d = segment_segment(
            DVec2::new(0.0, 0.0),
            DVec2::new(0.0, 10.0),
            DVec2::new(3.0, 5.0),
            DVec2::new(9.0, 5.0),
        );
        assert!((d - 3.0).abs() < 1e-9);
    }
}
