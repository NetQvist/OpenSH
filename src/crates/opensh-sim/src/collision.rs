//! Unit–unit collisions (`documentation/simulation/collisions.md`, "Collisions").
//!
//! Each ship and submarine is the set of its model's `.zon` damage boxes (`hull`; the
//! data's zones, placed as the damage system places them), or, for a class without them,
//! one box: length × beam at its heading and a vertical span from the keel to the top of
//! the hull (submarines: keel to the tower top). Every box stands upright at the unit's
//! heading (pitch and roll left out).
//!
//! Broad phase by horizontal distance; then the bound of each hull's boxes (separating
//! axes on the two rectangles plus the vertical overlap); only a pair whose bounds touch
//! tests its boxes. Response: the bodies are pushed apart along the axis of least overlap
//! of the deepest pair of boxes (by inverse mass; ships never heave, so a vertical contact
//! moves the submarine), their velocities exchange an inelastic impulse (restitution
//! [`RESTITUTION`]) and both take damage from the impact energy `½·μ·v_n²` (μ the reduced
//! mass, v_n the closing speed) at the contact point through the damage model, and on the
//! zones whose boxes touch the other hull (`damage::collision_hit`).

pub mod hull;
mod save;

use std::sync::Arc;

use glam::{DVec2, DVec3};

use crate::broad::SweepIndex;
use crate::damage::{self, StruckZone};
use crate::event::{SimEvent, SimEventKind};
use crate::scratch::refill;
use crate::state::{ClassParams, SimState, UnitId, UnitKind};

use hull::{HullBox, HullData, HullShape, Hulls};

/// Coefficient of restitution of a hull collision for a class whose model has no
/// `ColisionableObject` `Rebound` (`hull::HullData::rebound`). *Guess* (ship collisions
/// are almost fully inelastic).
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
/// A hull meets the other bow-on when its heading is within this cosine of the contact
/// normal (45°) and the contact is forward of its midships. *Guess.*
pub const BOW_ON: f64 = 0.7;

/// Pairs of hulls in contact last tick (a collision event and damage come once per
/// contact, the push every tick), and the classes' hulls.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Contacts {
    /// In id order (lower id first in a pair, pairs sorted), as [`update`] finds them.
    pairs: Vec<(UnitId, UnitId)>,
    /// The classes' collision hulls (data; not saved).
    #[serde(skip)]
    pub hulls: Hulls,
}

impl Contacts {
    /// True if `a` and `b` are touching.
    pub fn touching(&self, a: UnitId, b: UnitId) -> bool {
        let p = if a < b { (a, b) } else { (b, a) };
        self.pairs.contains(&p)
    }
}
/// Freeboard of a surface ship as a share of its draught, for a class without boxes.
/// *Guess* (only matters against a boat rising under it).
pub const FREEBOARD_SHARE: f64 = 0.8;

/// An upright box in the mission frame: a rectangle at a heading and a vertical span.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Prism {
    centre: DVec2,
    forward: DVec2,
    right: DVec2,
    /// Half length along `forward`, half width along `right`.
    half: DVec2,
    bottom: f64,
    top: f64,
}

impl Prism {
    /// The nearest point of the rectangle to `p` (horizontal).
    fn clamp(&self, p: DVec2) -> DVec2 {
        let d = p - self.centre;
        let u = d.dot(self.forward).clamp(-self.half.x, self.half.x);
        let v = d.dot(self.right).clamp(-self.half.y, self.half.y);
        self.centre + self.forward * u + self.right * v
    }
}

/// The hull of one unit this tick.
#[derive(Debug, Clone)]
struct Shape {
    id: UnitId,
    /// The unit's reference point (horizontal) and height.
    origin: DVec2,
    height: f64,
    forward: DVec2,
    right: DVec2,
    /// The bound of the hull (the hull itself without boxes).
    bound: Prism,
    /// Half the hull's length (bow-on test).
    half_length: f64,
    mass: f64,
    submarine: bool,
    /// The data's boxes, if the class has them.
    boxes: Option<Arc<HullData>>,
    /// Restitution (the data's `Rebound`, else [`RESTITUTION`]).
    rebound: Option<f64>,
}

impl Shape {
    /// A model-space box of this hull in the mission frame.
    fn place(&self, centre: DVec3, half: DVec3) -> Prism {
        Prism {
            centre: self.origin + self.right * centre.x - self.forward * centre.z,
            forward: self.forward,
            right: self.right,
            half: DVec2::new(half.z, half.x),
            bottom: self.height + centre.y - half.y,
            top: self.height + centre.y + half.y,
        }
    }

    fn place_box(&self, b: &HullBox) -> Prism {
        self.place(b.centre, b.half)
    }

    /// The data's boxes, if the class has them.
    fn hull(&self) -> Option<&HullShape> {
        self.boxes.as_ref()?.shape.as_ref()
    }
}

fn shape(state: &SimState, hulls: &Hulls, id: UnitId) -> Option<Shape> {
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
    let mut s = Shape {
        id,
        origin: DVec2::new(body.position.x, body.position.z),
        height: body.position.y,
        forward,
        right: forward.perp(),
        bound: Prism {
            centre: DVec2::new(body.position.x, body.position.z),
            forward,
            right: forward.perp(),
            half: DVec2::new(length / 2.0, beam / 2.0),
            bottom: body.position.y + bottom,
            top: body.position.y + top,
        },
        half_length: length / 2.0,
        mass,
        submarine,
        boxes: None,
        rebound: None,
    };
    if let Some(d) = hulls.of_class(info.class) {
        s.rebound = d.rebound;
        if d.shape.is_some() {
            s.boxes = Some(d.clone());
        }
    }
    if let Some((lo, hi)) = s.hull().map(|h| (h.lo, h.hi)) {
        s.bound = s.place((lo + hi) / 2.0, (hi - lo) / 2.0);
        s.half_length = s.half_length.max((hi.z - lo.z) / 2.0);
    }
    Some(s)
}

/// The shapes of the tick, in id order: every hull's, or, with at most [`FEW_IN_PLAY`] hulls
/// in play (and not comparing with the brute force), those in play and the hulls out of
/// play close enough to touch one (no two hulls out of play touch). A hull's bound lies
/// within its class's [`extent`] of its origin, so one whose origin is farther from a
/// bound in play than that bound's half-diagonal plus the extent cannot touch it.
fn gather_shapes(state: &SimState, hulls: &Hulls, shapes: &mut Vec<Shape>) {
    let full = |id: UnitId| state.detail.full(id);
    let hull_kind = |id: UnitId| {
        let u = &state.units[id.index()];
        u.alive && matches!(u.kind, UnitKind::Ship | UnitKind::Submarine)
    };
    let in_play = state
        .live_ids()
        .filter(|&id| full(id) && hull_kind(id))
        .count();
    if state.scratch.brute_force || in_play > FEW_IN_PLAY {
        refill(
            shapes,
            state.live_ids().filter_map(|id| shape(state, hulls, id)),
        );
        return;
    }
    shapes.clear();
    let in_play: Vec<Shape> = state
        .live_ids()
        .filter(|&id| full(id))
        .filter_map(|id| shape(state, hulls, id))
        .collect();
    let mut extents: Vec<Option<f64>> = Vec::new();
    let mut k = 0;
    for id in state.live_ids() {
        if k < in_play.len() && in_play[k].id == id {
            shapes.push(in_play[k].clone());
            k += 1;
            continue;
        }
        if full(id) || !hull_kind(id) {
            continue;
        }
        let c = state.units[id.index()].class.0 as usize;
        if extents.len() <= c {
            extents.resize(c + 1, None);
        }
        let e = *extents[c].get_or_insert_with(|| extent(state, hulls, id));
        let p = state.bodies[id.index()].position;
        let origin = DVec2::new(p.x, p.z);
        // Not "beyond": a NaN size or position is tested, as every pair is.
        let near = in_play.iter().any(|s| {
            origin
                .distance(s.bound.centre)
                .partial_cmp(&(s.bound.half.length() + e))
                != Some(std::cmp::Ordering::Greater)
        });
        if near && let Some(s) = shape(state, hulls, id) {
            shapes.push(s);
        }
    }
}

/// How far from a hull's origin its bound reaches (m, horizontal): the bound's centre
/// offset plus its half-diagonal (`shape`), for unit `id`'s class.
fn extent(state: &SimState, hulls: &Hulls, id: UnitId) -> f64 {
    let (length, beam) = match &state.class_of(id).params {
        ClassParams::Ship(p) => (p.hull.length, p.hull.beam),
        ClassParams::Submarine(p) => (p.ship.hull.length, p.ship.hull.beam),
        ClassParams::Torpedo(_) | ClassParams::Aircraft(_) => return f64::NAN,
    };
    let boxes = hulls
        .of_class(state.units[id.index()].class)
        .and_then(|d| d.shape.as_ref().map(|h| (h.lo, h.hi)));
    match boxes {
        Some((lo, hi)) => {
            let (c, h) = ((lo + hi) / 2.0, (hi - lo) / 2.0);
            c.x.hypot(c.z) + h.x.hypot(h.z)
        }
        None => (length / 2.0).hypot(beam / 2.0),
    }
}

/// Overlap of two boxes: the horizontal separating-axis normal (from `a` to `b`) with its
/// depth, and the vertical overlap. `None` if they do not touch.
fn overlap(a: &Prism, b: &Prism) -> Option<(DVec2, f64, f64)> {
    let vertical = a.top.min(b.top) - a.bottom.max(b.bottom);
    if vertical <= 0.0 {
        return None;
    }
    let d = b.centre - a.centre;
    let radius =
        |s: &Prism, n: DVec2| s.half.x * s.forward.dot(n).abs() + s.half.y * s.right.dot(n).abs();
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

/// A contact between two hulls: the deepest pair of touching boxes and the boxes of each
/// hull that touch the other (indices into its `HullShape::boxes`; empty for a hull
/// without boxes).
#[derive(Debug, Clone)]
struct Contact {
    normal: DVec2,
    depth: f64,
    vertical: f64,
    a: Prism,
    b: Prism,
    struck_a: Vec<usize>,
    struck_b: Vec<usize>,
}

impl Contact {
    /// Where the hulls meet (mission frame): halfway between the nearest points of the
    /// deepest pair of boxes, at the middle of their vertical overlap.
    fn point(&self) -> DVec3 {
        let p = (self.a.clamp(self.b.centre) + self.b.clamp(self.a.centre)) / 2.0;
        let y = (self.a.top.min(self.b.top) + self.a.bottom.max(self.b.bottom)) / 2.0;
        DVec3::new(p.x, y, p.y)
    }
}

/// A box of a hull near the other (its index in the hull's boxes, `None` for the bound of a
/// hull without boxes) in the mission frame.
type Candidate = (Option<usize>, Prism);

/// The prisms of a hull's boxes that reach `other` (with their indices), or the bound as
/// the one box of a hull without boxes.
fn candidates(s: &Shape, other: &Prism, out: &mut Vec<Candidate>) {
    out.clear();
    match s.hull() {
        Some(h) => out.extend(
            h.boxes
                .iter()
                .enumerate()
                .map(|(k, b)| (Some(k), s.place_box(b)))
                .filter(|(_, p)| overlap(p, other).is_some()),
        ),
        None => out.push((None, s.bound)),
    }
}

/// The contact of two hulls whose bounds touch, from their boxes; `None` if no box of one
/// touches a box of the other.
fn contact(
    a: &Shape,
    b: &Shape,
    bounds: (DVec2, f64, f64),
    near: &mut (Vec<Candidate>, Vec<Candidate>),
) -> Option<Contact> {
    if a.boxes.is_none() && b.boxes.is_none() {
        let (normal, depth, vertical) = bounds;
        return Some(Contact {
            normal,
            depth,
            vertical,
            a: a.bound,
            b: b.bound,
            struck_a: Vec::new(),
            struck_b: Vec::new(),
        });
    }
    let (na, nb) = near;
    candidates(a, &b.bound, na);
    candidates(b, &a.bound, nb);
    let mut best: Option<(f64, Contact)> = None;
    let (mut struck_a, mut struck_b) = (Vec::new(), Vec::new());
    for (ka, pa) in na.iter() {
        for (kb, pb) in nb.iter() {
            let Some((normal, depth, vertical)) = overlap(pa, pb) else {
                continue;
            };
            if let Some(k) = ka
                && !struck_a.contains(k)
            {
                struck_a.push(*k);
            }
            if let Some(k) = kb
                && !struck_b.contains(k)
            {
                struck_b.push(*k);
            }
            // The deepest pair: the one that needs the largest move to separate.
            let need = depth.min(vertical);
            if best.as_ref().is_none_or(|(n, _)| need > *n) {
                best = Some((
                    need,
                    Contact {
                        normal,
                        depth,
                        vertical,
                        a: *pa,
                        b: *pb,
                        struck_a: Vec::new(),
                        struck_b: Vec::new(),
                    },
                ));
            }
        }
    }
    let (_, mut c) = best?;
    struck_a.sort_unstable();
    struck_b.sort_unstable();
    c.struck_a = struck_a;
    c.struck_b = struck_b;
    Some(c)
}

/// Finds and resolves this tick's collisions (after physics).
/// Up to this many units in play, collision pairs them with every hull by a plain loop
/// rather than an index of every hull (*our choice*, performance only; either finds the same
/// contacts).
const FEW_IN_PLAY: usize = 8;

pub fn update(state: &mut SimState, events: &mut Vec<SimEvent>) {
    let mut scratch = std::mem::take(&mut state.scratch.collision);
    let CollisionScratch {
        shapes,
        before,
        index,
        near,
        boxes,
    } = &mut scratch;
    let hulls = std::mem::take(&mut state.collisions.hulls);
    gather_shapes(state, &hulls, shapes);
    state.collisions.hulls = hulls;
    // Last tick's contacts, in id order (the pairs are found in that order).
    std::mem::swap(before, &mut state.collisions.pairs);
    state.collisions.pairs.clear();
    // The broad phase: the pairs of shapes within the largest two half-diagonals, in the
    // order of a loop over every pair (every pair when comparing with the brute force).
    // With only a few units in play their pairs are found by a plain loop (no index).
    let in_play = shapes.iter().filter(|s| state.detail.full(s.id)).count();
    let indexed = state.scratch.brute_force || in_play > FEW_IN_PLAY;
    if indexed {
        index.rebuild(
            shapes
                .iter()
                .enumerate()
                .map(|(k, s)| (k as u32, s.bound.centre.x, s.bound.centre.y)),
        );
    }
    // A NaN size (odd data) widens the search to every pair, as the full loop tests them.
    let widest = shapes
        .iter()
        .map(|s| s.bound.half.length())
        .fold(0.0, |m: f64, h| {
            if m.is_nan() || h.is_nan() {
                f64::NAN
            } else {
                m.max(h)
            }
        });
    near.clear();
    if state.scratch.brute_force {
        index.pairs(f64::INFINITY, near);
    } else {
        // Only a pair with a unit in play can touch (below): look around those alone, not
        // across a harbour of moored ships out of play.
        let reach = 2.0 * widest;
        for (k, s) in shapes.iter().enumerate() {
            if !state.detail.full(s.id) {
                continue;
            }
            let k = k as u32;
            let mut add = |j: u32| {
                if j != k {
                    near.push((k.min(j), k.max(j)));
                }
            };
            if indexed {
                index.query(s.bound.centre.x, s.bound.centre.y, reach, add);
            } else {
                // Not "beyond": a NaN size or position pairs, as the index does.
                let c = s.bound.centre;
                for (j, o) in shapes.iter().enumerate() {
                    let beyond = c.distance(o.bound.centre).partial_cmp(&reach)
                        == Some(std::cmp::Ordering::Greater);
                    if !beyond {
                        add(j as u32);
                    }
                }
            }
        }
        near.sort_unstable();
        near.dedup();
    }
    for &(i, j) in near.iter() {
        let (a, b) = (&shapes[i as usize], &shapes[j as usize]);
        // Two ships out of play pass through each other (`detail`; neither avoids).
        if !state.detail.full(a.id) && !state.detail.full(b.id) {
            continue;
        }
        let reach = a.bound.half.length() + b.bound.half.length();
        if a.bound.centre.distance_squared(b.bound.centre) > reach * reach {
            continue;
        }
        let Some(bounds) = overlap(&a.bound, &b.bound) else {
            continue;
        };
        // Only a close pair tests its boxes.
        let Some(c) = contact(a, b, bounds, boxes) else {
            continue;
        };
        let new = before.binary_search(&(a.id, b.id)).is_err();
        state.collisions.pairs.push((a.id, b.id));
        resolve(state, a, b, &c, new, events);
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
    /// The boxes of a close pair that reach the other hull.
    boxes: (Vec<Candidate>, Vec<Candidate>),
}

fn velocity(state: &SimState, id: UnitId) -> DVec3 {
    let b = &state.bodies[id.index()];
    b.forward() * b.speed + DVec3::Y * b.vertical_speed
}

/// The zones of `s` whose boxes `struck` lists, with their centres in the mission frame.
fn struck_zones(s: &Shape, struck: &[usize]) -> Vec<StruckZone> {
    let Some(h) = s.hull() else {
        return Vec::new();
    };
    struck
        .iter()
        .filter_map(|&k| h.boxes.get(k))
        .map(|b| {
            let p = s.place_box(b);
            StruckZone {
                zone: b.zone,
                centre: DVec3::new(p.centre.x, (p.bottom + p.top) / 2.0, p.centre.y),
            }
        })
        .collect()
}

fn resolve(
    state: &mut SimState,
    a: &Shape,
    b: &Shape,
    c: &Contact,
    new: bool,
    events: &mut Vec<SimEvent>,
) {
    let (normal, depth, vertical) = (c.normal, c.depth, c.vertical);
    // A submarine under (or over) a hull: separate vertically when that is the smaller move.
    let sub_vertical = (a.submarine || b.submarine) && vertical < depth;
    let n = if sub_vertical {
        // From a to b: up if b's box is above a's.
        let up = (c.b.top + c.b.bottom) > (c.a.top + c.a.bottom);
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
    let mu = 1.0 / (ia + ib);
    // The pair's restitution: the smaller of the hulls' (*ours*).
    let e = match (a.rebound, b.rebound) {
        (Some(x), Some(y)) => x.min(y),
        (Some(x), None) | (None, Some(x)) => x,
        (None, None) => RESTITUTION,
    };
    let j = (1.0 + e) * mu * -closing;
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
    // The energy the impact takes out of the motion (the rest goes into the rebound).
    let energy = 0.5 * mu * closing * closing * (1.0 - e * e);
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
    let point = c.point();
    let charge = energy / ENERGY_PER_CHARGE;
    // A bow takes a share (the hull meets the other end-on, forward of its midships); a
    // side or a stern takes it all.
    let share = |s: &Shape, towards: DVec3| {
        let t = DVec2::new(towards.x, towards.z);
        let along = (DVec2::new(point.x, point.z) - s.origin).dot(s.forward);
        if s.forward.dot(t).abs() > BOW_ON && along > 0.0 {
            BOW_SHARE
        } else {
            1.0
        }
    };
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
        (
            a.id,
            charge * share(a, n) * factor(a, b),
            struck_zones(a, &c.struck_a),
        ),
        (
            b.id,
            charge * share(b, -n) * factor(b, a),
            struck_zones(b, &c.struck_b),
        ),
    ];
    for (k, (id, c, zones)) in hits.into_iter().enumerate() {
        damage::hull_collision_hit(state, id, point, c, &zones, k as u64, events);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prism_at(x: f64, z: f64, heading: DVec2, l: f64, b: f64) -> Prism {
        Prism {
            centre: DVec2::new(x, z),
            forward: heading,
            right: heading.perp(),
            half: DVec2::new(l / 2.0, b / 2.0),
            bottom: -5.0,
            top: 5.0,
        }
    }

    #[test]
    fn separating_axes() {
        let a = prism_at(0.0, 0.0, DVec2::X, 100.0, 10.0);
        // Side by side, 9 m apart (beams 10): overlap 1 m across.
        let b = prism_at(0.0, 9.0, DVec2::X, 100.0, 10.0);
        let (n, d, _) = overlap(&a, &b).unwrap();
        assert!((d - 1.0).abs() < 1e-9 && (n - DVec2::Y).length() < 1e-9);
        assert!(overlap(&a, &prism_at(0.0, 11.0, DVec2::X, 100.0, 10.0)).is_none());
        // Crossing at right angles, bow just touching.
        let c = prism_at(54.0, 0.0, DVec2::Y, 100.0, 10.0);
        assert!(overlap(&a, &c).is_some());
        // Under the keel.
        let mut deep = prism_at(0.0, 0.0, DVec2::X, 60.0, 6.0);
        deep.top = -6.0;
        deep.bottom = -15.0;
        assert!(overlap(&a, &deep).is_none());
    }

    /// A unit at the origin heading north (−z) with two boxes: one at the bow, one at the
    /// stern, of zones 1 and 2.
    fn two_box_shape(id: u32) -> Shape {
        let hull = HullShape::new(vec![
            HullBox {
                zone: Some(1),
                centre: DVec3::new(0.0, 0.0, -20.0),
                half: DVec3::new(3.0, 4.0, 10.0),
            },
            HullBox {
                zone: Some(2),
                centre: DVec3::new(0.0, 0.0, 20.0),
                half: DVec3::new(3.0, 4.0, 10.0),
            },
        ])
        .unwrap();
        let forward = DVec2::new(0.0, -1.0);
        let mut s = Shape {
            id: UnitId(id),
            origin: DVec2::ZERO,
            height: 0.0,
            forward,
            right: forward.perp(),
            bound: prism_at(0.0, 0.0, forward, 60.0, 6.0),
            half_length: 30.0,
            mass: 1.0,
            submarine: false,
            boxes: Some(Arc::new(HullData {
                shape: Some(hull),
                rebound: None,
            })),
            rebound: None,
        };
        let h = s.hull().unwrap().clone();
        s.bound = s.place((h.lo + h.hi) / 2.0, (h.hi - h.lo) / 2.0);
        s
    }

    #[test]
    fn boxes_place_bow_forward_and_find_the_struck_zone() {
        let s = two_box_shape(0);
        // The bow box (model −z) lies north (world −z) of the origin.
        let bow = s.place_box(&s.hull().unwrap().boxes[0]);
        assert!((bow.centre - DVec2::new(0.0, -20.0)).length() < 1e-9);
        // A small hull touching the bow box from the east.
        let mut other = two_box_shape(1);
        other.boxes = None;
        other.bound = prism_at(5.0, -25.0, DVec2::X, 6.0, 6.0);
        other.origin = other.bound.centre;
        let bounds = overlap(&s.bound, &other.bound).unwrap();
        let mut near = Default::default();
        let c = contact(&s, &other, bounds, &mut near).unwrap();
        assert_eq!(c.struck_a, vec![0]);
        let zones = struck_zones(&s, &c.struck_a);
        assert_eq!(zones[0].zone, Some(1));
        // Between the boxes (the gap in the middle): no contact.
        other.bound = prism_at(5.0, 0.0, DVec2::X, 6.0, 1.0);
        other.origin = other.bound.centre;
        let bounds = overlap(&s.bound, &other.bound).unwrap();
        assert!(contact(&s, &other, bounds, &mut near).is_none());
    }
}
