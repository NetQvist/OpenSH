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
//! tests its boxes. Response (twoteam/behaviour_spec_two_team.md 6.18 (A)): the bodies are
//! pushed apart along the axis of least overlap of the deepest pair of boxes (by inverse
//! mass; ships never heave, so a vertical contact moves the submarine); they exchange a
//! bounce along it (the lower `Rebound`) and a friction push along their slide, at the
//! contact point, so each also turns; the energy of motion lost × the set's `Collision
//! Factor` ÷ each hull's own mass (kg, with the water in her) is its damage figure, taken off
//! her hit points against her armour bar and landing on her zones as a small blast at the
//! contact point (`damage::hull_collision_hit`), at every tick the pair touches and closes.
//!
//! Then the hulls in play against the harbours' quays and piers (`statics`).

pub mod hull;
mod save;
pub mod statics;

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
/// The friction push along the slide is at most this share of the bounce
/// (twoteam/behaviour_spec_two_team.md 6.18 (A): 0.4) ...
pub const FRICTION_SHARE: f64 = 0.4;
/// ... and at most this share of the push that would stop the slide at once (6.18 (A): a
/// tenth).
pub const FRICTION_STOP: f64 = 0.1;
/// `Zones.cfg` `[Global Params]` `Collision Factor` where a set has no such line (no set has
/// it: stock, OAE and GWX; twoteam/behaviour_spec_two_team.md 6.18 (D, A): 10).
pub const COLLISION_FACTOR: f64 = 10.0;
/// The older hull of a pair (and land's blow) damages only when its figure (energy lost ×
/// factor ÷ its mass: J/kg × 10) exceeds this (6.18 (A), round 9, "Which pairs are damaged").
pub const DAMAGE_FLOOR: f64 = 0.1;
/// The damage model's charge per unit of a hull's figure: the figure is taken straight off
/// the hull's `.zon` `Hit_Points` (6.18 (A), round 9, "The figure's unit"), and OpenSH's hull
/// hit points are those × [`damage::HULL_POINT_HIT_POINTS`] (a ship's size-rule hull about the
/// same: stock `DDJClass` 1066 against her `.zon` 250). A 15 kt beam-on ram between a 2 367 t
/// destroyer and a surfaced 1 647 t Type XXI (stock): figures 97 and 140; the destroyer's 97
/// is under her bar of 120 (none taken), the boat loses 140 of her 450.
pub const CHARGE_PER_FIGURE: f64 = damage::HULL_POINT_HIT_POINTS;
/// A net's impact below this energy (J) only holds the hull (`hazards`). *Guess.*
pub const MIN_ENERGY: f64 = 50.0e3;
/// A net's impact energy per unit of the damage model's charge (J; `hazards`, with its own
/// share). *Guess*, the earlier hull-on-hull calibration.
pub const ENERGY_PER_CHARGE: f64 = 10.0e3;

/// Pairs of hulls in contact last tick (the collision event comes once per contact; the
/// push, and a blow while they close, every tick), and the classes' hulls.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Contacts {
    /// In id order (lower id first in a pair, pairs sorted), as [`update`] finds them.
    pairs: Vec<(UnitId, UnitId)>,
    /// The classes' collision hulls (data; not saved).
    #[serde(skip)]
    pub hulls: Hulls,
    /// The data set's `Collision Factor` (`Zones.cfg` `[Global Params]`, else
    /// [`COLLISION_FACTOR`]; read with the hulls, not saved).
    #[serde(skip, default = "default_factor")]
    pub factor: f64,
    /// The fixed structures: quays, piers, moles, breakwaters (`statics`; set by the
    /// game, not saved).
    #[serde(skip)]
    pub statics: Option<Arc<dyn statics::StaticSource>>,
    /// The hulls' contacts with the structures.
    pub walls: statics::WallContacts,
}

fn default_factor() -> f64 {
    COLLISION_FACTOR
}

impl Default for Contacts {
    fn default() -> Self {
        Self {
            pairs: Vec::new(),
            hulls: Hulls::default(),
            factor: COLLISION_FACTOR,
            statics: None,
            walls: statics::WallContacts::default(),
        }
    }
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
    // The water in her counts with her mass (6.18 (A), round 9; a dived boat's ballast is in
    // her submerged mass).
    let mass = mass + state.damage.flood_mass(id);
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
fn gather_shapes(state: &SimState, hulls: &Hulls, buf: &mut GatherScratch) {
    let GatherScratch {
        shapes,
        in_play,
        extents,
    } = buf;
    let full = |id: UnitId| state.detail.full(id);
    let hull_kind = |id: UnitId| {
        let u = &state.units[id.index()];
        u.alive && matches!(u.kind, UnitKind::Ship | UnitKind::Submarine)
    };
    let count = state
        .live_ids()
        .filter(|&id| full(id) && hull_kind(id))
        .count();
    if state.scratch.brute_force || count > FEW_IN_PLAY {
        refill(
            shapes,
            state.live_ids().filter_map(|id| shape(state, hulls, id)),
        );
        return;
    }
    shapes.clear();
    refill(
        in_play,
        state
            .live_ids()
            .filter(|&id| full(id))
            .filter_map(|id| shape(state, hulls, id)),
    );
    extents.clear();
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
        gather,
        before,
        index,
        near,
        boxes,
        walls,
    } = &mut scratch;
    let hulls = std::mem::take(&mut state.collisions.hulls);
    gather_shapes(state, &hulls, gather);
    state.collisions.hulls = hulls;
    let shapes = &gather.shapes;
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
    // Then the hulls in play against the quays and piers.
    statics::update(state, shapes, walls, events);
    state.scratch.collision = scratch;
}

/// Collision's per-tick buffers (`scratch`).
#[derive(Default)]
pub(crate) struct CollisionScratch {
    /// Every hull's shape this tick.
    gather: GatherScratch,
    /// Last tick's contacts.
    before: Vec<(UnitId, UnitId)>,
    /// The shapes by centre (broad phase).
    index: SweepIndex,
    /// The pairs of shapes near each other (indices into `shapes`).
    near: Vec<(u32, u32)>,
    /// The boxes of a close pair that reach the other hull.
    boxes: (Vec<Candidate>, Vec<Candidate>),
    /// The walls near a hull and the hulls touching one (`statics`).
    walls: statics::WallScratch,
}

/// The shapes of the tick and [`gather_shapes`]' own lists.
#[derive(Default)]
struct GatherScratch {
    /// Every hull's shape this tick (id order).
    shapes: Vec<Shape>,
    /// The shapes of the hulls in play (few in play).
    in_play: Vec<Shape>,
    /// Per class, how far a hull's bound reaches from its origin (`extent`).
    extents: Vec<Option<f64>>,
}

/// Unit vector to starboard of `heading` (mission frame).
fn starboard(heading: f64) -> DVec3 {
    DVec3::new(heading.cos(), 0.0, heading.sin())
}

/// The hull's moment of inertia about the vertical: a box of its length and beam (*ours*).
fn inertia(s: &Shape) -> f64 {
    s.mass * ((2.0 * s.half_length).powi(2) + (2.0 * s.bound.half.y).powi(2)) / 12.0
}

/// The velocity of hull `s` at the mission-frame point `p`: her way, her turn and, for a
/// submarine, her sway and heave (a ship's are left out: a collision meets her only along
/// her heading and in her turn).
fn point_velocity(state: &SimState, s: &Shape, p: DVec3) -> DVec3 {
    let b = &state.bodies[s.id.index()];
    let r = p - b.position;
    // + turn rate = to starboard, about −Y.
    let w = -b.turn_rate;
    let mut v = b.forward() * b.speed + DVec3::new(w * r.z, 0.0, -w * r.x);
    if s.submarine {
        v += starboard(b.heading) * state.physics.sway(s.id) + DVec3::Y * b.vertical_speed;
    }
    v
}

/// How much hull `s`'s velocity at `p` along the unit direction `d` changes per unit of
/// impulse along `d` there (1/kg): along her heading, across it and up for a submarine, and
/// by her turn.
fn response(state: &SimState, s: &Shape, p: DVec3, d: DVec3) -> f64 {
    let b = &state.bodies[s.id.index()];
    let mut k = b.forward().dot(d).powi(2);
    if s.submarine {
        k += starboard(b.heading).dot(d).powi(2) + d.y * d.y;
    }
    k /= s.mass;
    let i = inertia(s);
    if i > 0.0 {
        k += (p - b.position).cross(d).y.powi(2) / i;
    }
    k
}

/// Gives hull `s` the impulse `j` (N·s, mission frame) at `p`: the part along her heading
/// changes her speed; a submarine keeps the part across it as her sway and the vertical part
/// as heave (6.18 (A): the sideways part is kept); a ship's sway and heave are not pushed
/// by a collision (not built), so those parts are lost; the moment turns her by her own inertia.
fn apply_impulse(state: &mut SimState, s: &Shape, p: DVec3, j: DVec3) {
    let dv = j / s.mass;
    let heading = state.bodies[s.id.index()].heading;
    if s.submarine {
        state
            .physics
            .add_sway(s.id, dv.dot(starboard(heading)), true);
    }
    let i = inertia(s);
    let body = &mut state.bodies[s.id.index()];
    body.speed += dv.dot(body.forward());
    if s.submarine {
        body.vertical_speed += dv.y;
    }
    if i > 0.0 {
        body.turn_rate -= (p - body.position).cross(j).y / i;
    }
}

/// Hull `s`'s energy of motion (J): her way, her turn and, for a submarine, her sway and heave.
fn kinetic(state: &SimState, s: &Shape) -> f64 {
    let b = &state.bodies[s.id.index()];
    let mut v2 = b.speed * b.speed;
    if s.submarine {
        let sway = state.physics.sway(s.id);
        v2 += sway * sway + b.vertical_speed * b.vertical_speed;
    }
    0.5 * s.mass * v2 + 0.5 * inertia(s) * b.turn_rate * b.turn_rate
}

/// The zones of `s` whose boxes `struck` lists, with their centres in the mission frame and
/// their distances from the contact `point`.
fn struck_zones(s: &Shape, struck: &[usize], point: DVec3) -> Vec<StruckZone> {
    let Some(h) = s.hull() else {
        return Vec::new();
    };
    struck
        .iter()
        .filter_map(|&k| h.boxes.get(k))
        .map(|b| {
            let p = s.place_box(b);
            let near = p.clamp(DVec2::new(point.x, point.z));
            let dy = (p.bottom - point.y).max(point.y - p.top).max(0.0);
            StruckZone {
                zone: b.zone,
                centre: DVec3::new(p.centre.x, (p.bottom + p.top) / 2.0, p.centre.y),
                distance: near.distance(DVec2::new(point.x, point.z)).hypot(dy),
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

    // The bounce along the normal, with friction along the slide, at the contact point
    // (twoteam/behaviour_spec_two_team.md 6.18 (A)). Each hull answers by the ways it can
    // move (a ship along her heading and by turning, a submarine also sideways and up), so
    // after the bounce the contact point parts at `e` times its closing speed.
    let point = c.point();
    let rel = point_velocity(state, b, point) - point_velocity(state, a, point);
    let closing = rel.dot(n);
    if closing >= 0.0 {
        return;
    }
    let kn = response(state, a, point, n) + response(state, b, point, n);
    if kn.is_nan() || kn <= 1e-15 {
        return;
    }
    // The pair's restitution: the lower of the hulls' `Rebound`.
    let e = match (a.rebound, b.rebound) {
        (Some(x), Some(y)) => x.min(y),
        (Some(x), None) | (None, Some(x)) => x,
        (None, None) => RESTITUTION,
    };
    let j = (1.0 + e) * -closing / kn;
    let slide = rel - n * closing;
    let slide_speed = slide.length();
    let t = if slide_speed > 1e-9 {
        slide / slide_speed
    } else {
        DVec3::ZERO
    };
    let kt = response(state, a, point, t) + response(state, b, point, t);
    // At most FRICTION_SHARE of the bounce, and at most FRICTION_STOP of what would stop the
    // slide at once.
    let jt = if kt > 1e-15 {
        (FRICTION_SHARE * j).min(FRICTION_STOP * slide_speed / kt)
    } else {
        0.0
    };
    // The push on b (a takes the opposite): the bounce away from a, the friction against
    // b's slide.
    let push = n * j - t * jt;
    let before = kinetic(state, a) + kinetic(state, b);
    apply_impulse(state, a, point, -push);
    apply_impulse(state, b, point, push);
    // Every tick the pair touches and closes is a new bounce and a new blow with its own
    // figure (6.18 (A), round 9, "More than one touch"); the event comes once per contact.
    let speed = -closing;
    // The energy of motion the pair loses in the bounce and the slide (J, the turning
    // included: 6.18 (A), round 9).
    let energy = before - kinetic(state, a) - kinetic(state, b);
    if new {
        events.push(SimEvent {
            tick: state.tick,
            kind: SimEventKind::Collision {
                a: a.id,
                b: b.id,
                speed,
            },
        });
    }
    // Each hull's damage figure: the energy × the collision factor ÷ its own mass, the
    // lighter taking the larger share (6.18 (A)).
    let factor_of_set = state.collisions.factor;
    let figure = |me: &Shape| energy.max(0.0) * factor_of_set / me.mass;
    // Both hulls are damaged or neither, by the older hull's figure (6.18 (A), round 9: the
    // one that joined the world later counts first, the older second; ids are never reused,
    // so the lower id is the older; A? among units placed at a mission's start).
    let older = if a.id < b.id { a } else { b };
    if figure(older) <= DAMAGE_FLOOR {
        return;
    }
    // A boat in a collision with a ship takes the data set's factor on its hull damage
    // (`Tuning::boat_collision_factor`; the packs' patch settings file (data)).
    let boat_factor = |me: &Shape, other: &Shape| {
        if me.submarine && !other.submarine {
            state.tuning.boat_collision_factor.max(0.0)
        } else {
            1.0
        }
    };
    let hits = [
        (
            a.id,
            figure(a),
            boat_factor(a, b),
            struck_zones(a, &c.struck_a, point),
        ),
        (
            b.id,
            figure(b),
            boat_factor(b, a),
            struck_zones(b, &c.struck_b, point),
        ),
    ];
    for (k, (id, figure, scale, zones)) in hits.into_iter().enumerate() {
        // The figure meets the hull's own armour bar and lands on its zones as a small blast
        // at the contact point, against their bars (no armour piercing; 6.18 (A), round 9).
        let blow = damage::CollisionBlow {
            effect: figure,
            scale,
            pierces: false,
        };
        damage::hull_collision_hit(state, id, point, blow, &zones, k as u64, events);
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
        let zones = struck_zones(&s, &c.struck_a, c.point());
        assert_eq!(zones[0].zone, Some(1));
        // Between the boxes (the gap in the middle): no contact.
        other.bound = prism_at(5.0, 0.0, DVec2::X, 6.0, 1.0);
        other.origin = other.bound.centre;
        let bounds = overlap(&s.bound, &other.bound).unwrap();
        assert!(contact(&s, &other, bounds, &mut near).is_none());
    }
}
