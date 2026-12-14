//! Unit–unit collisions (`documentation/simulation/collisions.md`, "Collisions").
//!
//! Each ship and submarine is an oriented box: length × beam in the horizontal plane at its
//! heading, and a vertical span from the keel to the top of the hull (submarines: keel to
//! the tower top, so a deep boat passes under a keel and a boat at periscope depth can be
//! hit by a deep-draught ship). The original's `.zon` damage boxes are not used yet.
//!
//! Broad phase by horizontal distance; narrow phase separating axes on the two rectangles
//! plus the vertical overlap. Response: the bodies are pushed apart along the axis of least
//! overlap (by inverse mass; ships never heave, so a vertical contact moves the submarine),
//! their velocities exchange an inelastic impulse (restitution [`RESTITUTION`]) and both take
//! damage from the impact energy `½·μ·v_n²` (μ the reduced mass, v_n the closing speed) at
//! the contact point through the damage model's breach and hit points.

mod save;

use glam::{DVec2, DVec3};

use crate::broad::SweepIndex;
use crate::damage;
use crate::event::{SimEvent, SimEventKind};
use crate::scratch::refill;
use crate::state::{ClassParams, SimState, UnitId, UnitKind};

/// Coefficient of restitution of a hull collision. *Guess* (ship collisions are almost
/// fully inelastic).
pub const RESTITUTION: f64 = 0.1;
/// Impacts below this energy (J) only push (fenders, a touch). *Guess.*
pub const MIN_ENERGY: f64 = 50.0e3;
/// Impact energy per unit of the damage model's charge (J): a 6000-15 000 t merchant
/// ramming a surfaced Type VIIC beam-on at 12 kt (about 14 MJ) breaks its hull (about
/// 1000 hit points, `damage`), at 4 kt (1.5 MJ) it holes it. *Guess* calibrated to
/// history (rammed boats were mostly lost; `notes/manual/enemy-threats.md`: the mass
/// difference decides).
pub const ENERGY_PER_CHARGE: f64 = 10.0e3;
/// Share of the impact damage a bow takes (crumple zone ahead of the collision bulkhead);
/// a side takes all of it. *Guess*: escorts that rammed came home with crumpled bows, and a
/// 2100 t destroyer ramming a dived-down Type VIIC at 25 kt (about 50 MJ) survives.
pub const BOW_SHARE: f64 = 0.1;

/// Pairs of hulls in contact last tick: a collision event and damage come once per
/// contact, the push every tick.
#[derive(Debug, Clone, Default)]
pub struct Contacts {
    /// In id order (lower id first in a pair, pairs sorted), as [`update`] finds them.
    pairs: Vec<(UnitId, UnitId)>,
}

impl Contacts {
    /// True if `a` and `b` are touching.
    pub fn touching(&self, a: UnitId, b: UnitId) -> bool {
        let p = if a < b { (a, b) } else { (b, a) };
        self.pairs.contains(&p)
    }
}
/// Freeboard of a surface ship as a share of its draught. *Guess* (only matters against a
/// boat rising under it).
pub const FREEBOARD_SHARE: f64 = 0.8;

/// The box of one unit.
#[derive(Debug, Clone, Copy)]
struct Shape {
    id: UnitId,
    centre: DVec2,
    forward: DVec2,
    right: DVec2,
    half: DVec2,
    bottom: f64,
    top: f64,
    mass: f64,
    submarine: bool,
}

fn shape(state: &SimState, id: UnitId) -> Option<Shape> {
    let info = &state.units[id.index()];
    if !info.alive || !matches!(info.kind, UnitKind::Ship | UnitKind::Submarine) {
        return None;
    }
    let body = &state.bodies[id.index()];
    let (length, beam, mass, bottom, top, submarine) = match &state.class_of(id).params {
        ClassParams::Ship(p) => (
            p.hull.length,
            p.hull.beam,
            p.mass,
            -p.hull.draught,
            FREEBOARD_SHARE * p.hull.draught,
            false,
        ),
        ClassParams::Submarine(p) => {
            let surfaced = crate::physics::SubmarineParams::surfaced(body);
            let mass = if surfaced {
                p.ship.mass
            } else {
                p.submerged_mass.max(p.ship.mass)
            };
            (
                p.ship.hull.length,
                p.ship.hull.beam,
                mass,
                -p.depths.datum(),
                p.tower_height(),
                true,
            )
        }
        ClassParams::Torpedo(_) | ClassParams::Aircraft(_) => return None,
    };
    if length <= 0.0 || beam <= 0.0 || mass <= 0.0 {
        return None;
    }
    let f = body.forward();
    let forward = DVec2::new(f.x, f.z).normalize_or_zero();
    Some(Shape {
        id,
        centre: DVec2::new(body.position.x, body.position.z),
        forward,
        right: forward.perp(),
        half: DVec2::new(length / 2.0, beam / 2.0),
        bottom: body.position.y + bottom,
        top: body.position.y + top,
        mass,
        submarine,
    })
}

/// Overlap of two boxes: the horizontal separating-axis normal (from `a` to `b`) with its
/// depth, and the vertical overlap. `None` if they do not touch.
fn overlap(a: &Shape, b: &Shape) -> Option<(DVec2, f64, f64)> {
    let vertical = a.top.min(b.top) - a.bottom.max(b.bottom);
    if vertical <= 0.0 {
        return None;
    }
    let d = b.centre - a.centre;
    let radius =
        |s: &Shape, n: DVec2| s.half.x * s.forward.dot(n).abs() + s.half.y * s.right.dot(n).abs();
    let mut best = (DVec2::ZERO, f64::INFINITY);
    for n in [a.forward, a.right, b.forward, b.right] {
        let depth = radius(a, n) + radius(b, n) - d.dot(n).abs();
        if depth <= 0.0 {
            return None;
        }
        if depth < best.1 {
            let n = if d.dot(n) < 0.0 { -n } else { n };
            best = (n, depth);
        }
    }
    Some((best.0, best.1, vertical))
}

/// Finds and resolves this tick's collisions (after physics).
pub fn update(state: &mut SimState, events: &mut Vec<SimEvent>) {
    let mut scratch = std::mem::take(&mut state.scratch.collision);
    let CollisionScratch {
        shapes,
        before,
        index,
        near,
    } = &mut scratch;
    refill(shapes, state.ids().filter_map(|id| shape(state, id)));
    // Last tick's contacts, in id order (the pairs are found in that order).
    std::mem::swap(before, &mut state.collisions.pairs);
    state.collisions.pairs.clear();
    // The broad phase: the pairs of shapes within the largest two half-diagonals, in the
    // order of a loop over every pair (every pair when comparing with the brute force).
    index.rebuild(
        shapes
            .iter()
            .enumerate()
            .map(|(k, s)| (k as u32, s.centre.x, s.centre.y)),
    );
    // A NaN size (odd data) widens the search to every pair, as the full loop tests them.
    let widest = shapes
        .iter()
        .map(|s| s.half.length())
        .fold(0.0, |m: f64, h| {
            if m.is_nan() || h.is_nan() {
                f64::NAN
            } else {
                m.max(h)
            }
        });
    near.clear();
    let reach = if state.scratch.brute_force {
        f64::INFINITY
    } else {
        2.0 * widest
    };
    index.pairs(reach, near);
    for &(i, j) in near.iter() {
        let (a, b) = (&shapes[i as usize], &shapes[j as usize]);
        // Two ships out of play pass through each other (`detail`; neither avoids).
        if !state.detail.full(a.id) && !state.detail.full(b.id) {
            continue;
        }
        let reach = a.half.length() + b.half.length();
        if a.centre.distance_squared(b.centre) > reach * reach {
            continue;
        }
        if let Some((normal, depth, vertical)) = overlap(a, b) {
            let new = before.binary_search(&(a.id, b.id)).is_err();
            state.collisions.pairs.push((a.id, b.id));
            resolve(state, a, b, (normal, depth, vertical), new, events);
        }
    }
    state.scratch.collision = scratch;
}

/// Collision's per-tick buffers (`scratch`).
#[derive(Default)]
pub(crate) struct CollisionScratch {
    /// Every hull's shape this tick.
    shapes: Vec<Shape>,
    /// Last tick's contacts.
    before: Vec<(UnitId, UnitId)>,
    /// The shapes by centre (broad phase).
    index: SweepIndex,
    /// The pairs of shapes near each other (indices into `shapes`).
    near: Vec<(u32, u32)>,
}

fn velocity(state: &SimState, id: UnitId) -> DVec3 {
    let b = &state.bodies[id.index()];
    b.forward() * b.speed + DVec3::Y * b.vertical_speed
}

fn resolve(
    state: &mut SimState,
    a: &Shape,
    b: &Shape,
    (normal, depth, vertical): (DVec2, f64, f64),
    new: bool,
    events: &mut Vec<SimEvent>,
) {
    // A submarine under (or over) a hull: separate vertically when that is the smaller move.
    let sub_vertical = (a.submarine || b.submarine) && vertical < depth;
    let n = if sub_vertical {
        // From a to b: up if b is above.
        let up = (b.top + b.bottom) > (a.top + a.bottom);
        if up { DVec3::Y } else { -DVec3::Y }
    } else {
        DVec3::new(normal.x, 0.0, normal.y)
    };
    let push = if sub_vertical { vertical } else { depth };
    let (ia, ib) = (1.0 / a.mass, 1.0 / b.mass);
    // Separate. Ships never heave: a vertical push moves only the submarine(s).
    let (sa, sb) = if sub_vertical {
        match (a.submarine, b.submarine) {
            (true, false) => (push, 0.0),
            (false, true) => (0.0, push),
            _ => (push * ia / (ia + ib), push * ib / (ia + ib)),
        }
    } else {
        (push * ia / (ia + ib), push * ib / (ia + ib))
    };
    state.bodies[a.id.index()].position -= n * sa;
    state.bodies[b.id.index()].position += n * sb;

    // Inelastic impulse on the closing speed.
    let (va, vb) = (velocity(state, a.id), velocity(state, b.id));
    let closing = (vb - va).dot(n);
    if closing >= 0.0 {
        return;
    }
    // The striker: the hull whose bow points along the contact normal.
    let bow = |s: &Shape, towards: DVec3| s.forward.dot(DVec2::new(towards.x, towards.z)).abs();
    let (bow_a, bow_b) = (bow(a, n), bow(b, -n));
    let mu = 1.0 / (ia + ib);
    let j = (1.0 + RESTITUTION) * mu * -closing;
    for (id, dv) in [(a.id, -n * j * ia), (b.id, n * j * ib)] {
        let body = &mut state.bodies[id.index()];
        body.speed += dv.dot(body.forward());
        if sub_vertical && state.units[id.index()].kind == UnitKind::Submarine {
            body.vertical_speed += dv.y;
        }
    }
    if !new {
        return;
    }
    let speed = -closing;
    let energy = 0.5 * mu * closing * closing;
    events.push(SimEvent {
        tick: state.tick,
        kind: SimEventKind::Collision {
            a: a.id,
            b: b.id,
            speed,
        },
    });
    if energy < MIN_ENERGY {
        return;
    }
    // Contact point: between the boxes along the normal, at the middle of the vertical
    // overlap.
    let ca = DVec3::new(a.centre.x, 0.0, a.centre.y);
    let cb = DVec3::new(b.centre.x, 0.0, b.centre.y);
    let mut point = (ca + cb) / 2.0;
    point.y = (a.top.min(b.top) + a.bottom.max(b.bottom)) / 2.0;
    let charge = energy / ENERGY_PER_CHARGE;
    // A bow takes a share; a side takes it all.
    let share = |bow: f64| if bow > 0.7 { BOW_SHARE } else { 1.0 };
    // A boat in a collision with a ship takes the data set's factor on its hull damage
    // (`Tuning::boat_collision_factor`; the packs' patch settings file (data)).
    let factor = |me: &Shape, other: &Shape| {
        if me.submarine && !other.submarine {
            state.tuning.boat_collision_factor.max(0.0)
        } else {
            1.0
        }
    };
    let hits = [
        (a.id, charge * share(bow_a) * factor(a, b)),
        (b.id, charge * share(bow_b) * factor(b, a)),
    ];
    for (k, (id, c)) in hits.into_iter().enumerate() {
        damage::collision_hit(state, id, point, c, k as u64, events);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shape_at(x: f64, z: f64, heading: DVec2, l: f64, b: f64) -> Shape {
        Shape {
            id: UnitId(0),
            centre: DVec2::new(x, z),
            forward: heading,
            right: heading.perp(),
            half: DVec2::new(l / 2.0, b / 2.0),
            bottom: -5.0,
            top: 5.0,
            mass: 1.0,
            submarine: false,
        }
    }

    #[test]
    fn separating_axes() {
        let a = shape_at(0.0, 0.0, DVec2::X, 100.0, 10.0);
        // Side by side, 9 m apart (beams 10): overlap 1 m across.
        let b = shape_at(0.0, 9.0, DVec2::X, 100.0, 10.0);
        let (n, d, _) = overlap(&a, &b).unwrap();
        assert!((d - 1.0).abs() < 1e-9 && (n - DVec2::Y).length() < 1e-9);
        assert!(overlap(&a, &shape_at(0.0, 11.0, DVec2::X, 100.0, 10.0)).is_none());
        // Crossing at right angles, bow just touching.
        let c = shape_at(54.0, 0.0, DVec2::Y, 100.0, 10.0);
        assert!(overlap(&a, &c).is_some());
        // Under the keel.
        let mut deep = shape_at(0.0, 0.0, DVec2::X, 60.0, 6.0);
        deep.top = -6.0;
        deep.bottom = -15.0;
        assert!(overlap(&a, &deep).is_none());
    }
}
