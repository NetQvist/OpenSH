//! Hulls against fixed structures (`documentation/simulation/collisions.md`, "Quays and
//! piers"): the quays, piers, moles, breakwaters and pens of the harbours.
//!
//! The simulation knows no harbour of its own. A [`StaticSource`] answers the walls near a
//! mission-frame point: upright faces, each a horizontal segment with the side it faces
//! (the water's side) and a vertical span. The game fills it from the harbours' placed
//! library pieces, as they are drawn (`documentation/game/sea-floor-and-hazards.md`,
//! "Quays and piers"); tests use [`WallList`]. Without a source (the default) there are no
//! walls.
//!
//! Each tick after the hull pairs, every ship and submarine in play (`detail`) tests its
//! hull's boxes (`hull`; the cfg box without them) against the walls near it. A box that a
//! wall crosses, within both vertical spans, lies behind that wall's face by the depth of
//! its deepest corner; the box's contact is its shallowest such wall (the face it least
//! needs to leave), the hull's the deepest box's. The hull is set back out along the wall's
//! normal by that depth and takes the rule of a hull striking land, harbour works included
//! (twoteam/behaviour_spec_two_team.md 6.18 (A), round 9, "The sea bed, land and harbour
//! works"): the bounce with a fixed restitution of 0.4 ([`WALL_RESTITUTION`], not her
//! `Rebound`), the friction along the face, both at the contact point (so a glancing blow
//! turns her), and at every tick she closes on it the energy of motion she loses × the set's
//! `Collision Factor` ÷ her own mass as her figure, damaging above `DAMAGE_FLOOR`
//! (`damage::hull_collision_hit`: off her hit points against her armour bar, which land's
//! blow mostly pierces, and on her zones as a small blast at the contact point). The contact
//! is reported as a `SeabedContact` (a ground contact) and ends [`seabed::CLEAR_MARGIN`]
//! clear of every wall.
//!
//! No unit is exempt: one overlapping a wall when first tested (a ship moored alongside) is
//! set back out of it at once, with no blow unless she is moving into it. A ship (never a
//! boat) that keeps taking blows, with no pause longer than [`GRIND_PAUSE`] ticks, for more
//! than [`GRIND_HOLD`] s is held fast for good.

use std::sync::Arc;

use glam::{DVec2, DVec3};

use super::{
    FRICTION_SHARE, FRICTION_STOP, Prism, Shape, apply_impulse, kinetic, point_velocity, response,
    shape,
};
use crate::damage::{self, StruckZone};
use crate::event::{SimEvent, SimEventKind};
use crate::seabed::CLEAR_MARGIN;
use crate::state::{SimState, UnitId};

/// Where the fixed structures are. Implementations must be deterministic (the same walls
/// for the same place, whenever asked); the simulation thread asks for a hull in play's
/// walls with [`WALL_SLACK`] to spare, and again once she has used it up.
pub trait StaticSource: Send + Sync + std::fmt::Debug {
    /// Appends the walls whose [`Wall::distance`] from mission-frame `(x, z)` is at most
    /// `radius` (m) to `out`, in an order of the walls' own (the answer for a point and
    /// radius whose walls are all in another answer lists them in that answer's order):
    /// the collisions keep a wider answer and take a narrower one out of it.
    fn walls_near(&self, x: f64, z: f64, radius: f64, out: &mut Vec<Wall>);
}

/// An upright face of a structure: a horizontal segment (mission frame) standing from
/// `bottom` to `top` (m, up from sea level), facing `normal` (unit, horizontal: the side a
/// hull should stay on).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Wall {
    /// One end (x, z).
    pub a: DVec2,
    /// The other end.
    pub b: DVec2,
    /// The side the face looks to.
    pub normal: DVec2,
    /// Lower edge.
    pub bottom: f64,
    /// Upper edge.
    pub top: f64,
}

impl Wall {
    /// Shortest horizontal distance from `p` to the segment.
    pub fn distance(&self, p: DVec2) -> f64 {
        let ab = self.b - self.a;
        let len2 = ab.length_squared();
        let t = if len2 > 0.0 {
            ((p - self.a).dot(ab) / len2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        p.distance(self.a + ab * t)
    }
}

/// A plain list of walls (tests, small scenes).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct WallList(pub Vec<Wall>);

impl StaticSource for WallList {
    fn walls_near(&self, x: f64, z: f64, radius: f64, out: &mut Vec<Wall>) {
        let p = DVec2::new(x, z);
        out.extend(self.0.iter().filter(|w| w.distance(p) <= radius));
    }
}

/// Restitution of a hull against land and harbour works: fixed, not either `Rebound`
/// (twoteam/behaviour_spec_two_team.md 6.18 (A), round 9).
pub const WALL_RESTITUTION: f64 = 0.4;
/// A ship grinding against a structure is held fast after taking blows for longer than this
/// (s; 6.18 (A), round 9, "Held fast")...
pub const GRIND_HOLD: f64 = 30.0;
/// ... with no pause between blows longer than this many ticks ("about three updates").
pub const GRIND_PAUSE: u64 = 3;
/// A hull's walls are asked of the source this much farther out than her reach (m), and the
/// answer serves her until she has moved this far from where it was asked (*ours*,
/// performance only: the walls she is tested against are the same).
pub const WALL_SLACK: f64 = 25.0;
/// What a distance may be off by its rounding (m; far above it at mission-frame
/// coordinates of thousands of kilometres): a kept answer serves a hull only while her
/// reach lies this much inside it, and a hull's bound widened by this holds her boxes.
const ROUNDING: f64 = 1e-3;

/// The walls' contacts (saved with `collisions`).
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct WallContacts {
    /// Units touching a wall, or within [`CLEAR_MARGIN`] of one since their contact (id
    /// order).
    touching: Vec<UnitId>,
    /// Ships taking blows from a wall: (unit, tick of the first blow of the run, tick of the
    /// last) (id order).
    grinding: Vec<(UnitId, u64, u64)>,
    /// Ships held fast for good (id order).
    held: Vec<UnitId>,
}

impl WallContacts {
    /// True while `id` is in contact with a wall.
    pub fn touching(&self, id: UnitId) -> bool {
        self.touching.binary_search(&id).is_ok()
    }

    /// True once ship `id` is held fast against a structure for good.
    pub fn held(&self, id: UnitId) -> bool {
        self.held.binary_search(&id).is_ok()
    }
}

/// Where a box crosses a wall: how far its deepest corner lies behind the face (m;
/// `margin` widens the box), or `None` if the wall does not cross it or the spans miss.
fn wall_depth(p: &Prism, w: &Wall, margin: f64) -> Option<f64> {
    if p.top.min(w.top) - p.bottom.max(w.bottom) <= -margin {
        return None;
    }
    let local = |q: DVec2| {
        let d = q - p.centre;
        DVec2::new(d.dot(p.forward), d.dot(p.right))
    };
    let (a, b) = (local(w.a), local(w.b));
    let h = p.half + DVec2::splat(margin);
    if !crosses(a, b, h) {
        return None;
    }
    let corners = [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)];
    let depth = corners
        .iter()
        .map(|&(u, v)| {
            let c = p.centre + p.forward * (u * h.x) + p.right * (v * h.y);
            (w.a - c).dot(w.normal)
        })
        .fold(f64::NEG_INFINITY, f64::max);
    Some(depth)
}

/// True if the segment `a`–`b` passes through the rectangle `|x| ≤ h.x`, `|y| ≤ h.y`
/// (Liang–Barsky).
fn crosses(a: DVec2, b: DVec2, h: DVec2) -> bool {
    let d = b - a;
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    for (p, q) in [
        (-d.x, a.x + h.x),
        (d.x, h.x - a.x),
        (-d.y, a.y + h.y),
        (d.y, h.y - a.y),
    ] {
        if p == 0.0 {
            if q < 0.0 {
                return false;
            }
            continue;
        }
        let r = q / p;
        if p < 0.0 {
            t0 = t0.max(r);
        } else {
            t1 = t1.min(r);
        }
        if t0 > t1 {
            return false;
        }
    }
    true
}

/// A hull's contact with the walls this tick.
#[derive(Debug, Clone)]
struct WallHit {
    /// The face's normal (horizontal, out of the structure).
    normal: DVec2,
    /// How far the hull must move out along it.
    depth: f64,
    /// Where it touches (mission frame).
    point: DVec3,
    /// The hull's boxes behind a face (indices into its boxes).
    struck: Vec<usize>,
}

/// The prisms of a hull: its boxes (with their indices) or its bound.
fn prisms(s: &Shape) -> Vec<(Option<usize>, Prism)> {
    match s.hull() {
        Some(h) => h
            .boxes
            .iter()
            .enumerate()
            .map(|(k, b)| (Some(k), s.place_box(b)))
            .collect(),
        None => vec![(None, s.bound)],
    }
}

/// The hull's contact with `walls`, if a box lies behind a face.
fn hit(s: &Shape, walls: &[Wall]) -> Option<WallHit> {
    let mut best: Option<(f64, WallHit)> = None;
    let mut struck = Vec::new();
    for (k, p) in prisms(s) {
        // The box's contact: the shallowest face it lies behind.
        let mut own: Option<(f64, &Wall)> = None;
        for w in walls {
            let Some(depth) = wall_depth(&p, w, 0.0).filter(|d| *d > 0.0) else {
                continue;
            };
            if own.is_none_or(|(d, _)| depth < d) {
                own = Some((depth, w));
            }
        }
        let Some((depth, w)) = own else { continue };
        if let Some(k) = k {
            struck.push(k);
        }
        if best.as_ref().is_some_and(|(d, _)| *d >= depth) {
            continue;
        }
        // The middle of the corners behind the face, brought onto it (two corners equally
        // deep, a square blow, push through the box's middle and turn nothing).
        let behind: Vec<DVec2> = [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)]
            .iter()
            .map(|&(u, v)| p.centre + p.forward * (u * p.half.x) + p.right * (v * p.half.y))
            .filter(|c| (w.a - *c).dot(w.normal) > 0.0)
            .collect();
        let mid = behind.iter().fold(DVec2::ZERO, |a, c| a + *c) / behind.len().max(1) as f64;
        let on_face = mid + w.normal * (w.a - mid).dot(w.normal);
        let y = (p.top.min(w.top) + p.bottom.max(w.bottom)) / 2.0;
        best = Some((
            depth,
            WallHit {
                normal: w.normal,
                depth,
                point: DVec3::new(on_face.x, y, on_face.y),
                struck: Vec::new(),
            },
        ));
    }
    let (_, mut h) = best?;
    h.struck = struck;
    Some(h)
}

/// True if a box of the hull lies within `margin` of a wall.
fn near(s: &Shape, walls: &[Wall], margin: f64) -> bool {
    prisms(s)
        .iter()
        .any(|(_, p)| walls.iter().any(|w| wall_depth(p, w, margin).is_some()))
}

/// The per-tick lists of [`update`] (collision's `scratch`), and the walls the source gave
/// each hull in play (a cache: the walls taken out of it are those the source gives; a
/// cloned state starts without it).
#[derive(Default)]
pub(super) struct WallScratch {
    /// The hulls touching a wall this tick (becomes [`WallContacts`]' list; last tick's
    /// list comes back to be refilled).
    touching: Vec<UnitId>,
    /// What the source gave each hull in play (id order).
    asked: Vec<Asked>,
    /// The source they came from.
    source: Option<Arc<dyn StaticSource>>,
}

/// What the source gave a hull, and the walls taken out of it for her.
struct Asked {
    id: UnitId,
    /// The source's answer: the walls within `radius` of `at` (NaN `radius`: none kept).
    at: DVec2,
    radius: f64,
    walls: Vec<Wall>,
    /// The exact origin, reach and bound `near` and `crossing` were taken for ([`key`]).
    took: Option<[u64; 13]>,
    /// The walls within her reach of her origin (the source's answer for them) ...
    near: Vec<Wall>,
    /// ... and of those, the walls that reach her bound (those her boxes can meet).
    crossing: Vec<Wall>,
    /// Asked for this tick (else dropped at its end).
    used: bool,
}

/// The bits of a hull's origin, reach and bound: the same bits take the same walls.
fn key(p: DVec2, reach: f64, b: &Prism) -> [u64; 13] {
    [
        p.x,
        p.y,
        reach,
        b.centre.x,
        b.centre.y,
        b.forward.x,
        b.forward.y,
        b.right.x,
        b.right.y,
        b.half.x,
        b.half.y,
        b.bottom,
        b.top,
    ]
    .map(f64::to_bits)
}

/// The walls within `reach` of hull `s`'s origin, and those of them that reach her bound
/// (`Asked::near`, `Asked::crossing`). The near walls come out of the source's last answer
/// for her while `reach` round her origin lies inside it, else out of a new answer with
/// [`WALL_SLACK`] to spare: the walls the source gives for her origin and `reach`, in its
/// order (`StaticSource::walls_near`: the same distances, a subsequence of the wider
/// answer). Only a wall that reaches her bound can lie behind a box of hers (her boxes lie
/// in it; widened by [`ROUNDING`]). Both lists are kept while her origin, reach and bound
/// stay the same to the bit (a hull lying still). A point, reach or bound that is not finite
/// asks the source plainly and keeps every wall.
fn walls_for<'a>(
    source: &dyn StaticSource,
    asked: &'a mut Vec<Asked>,
    s: &Shape,
    reach: f64,
) -> &'a Asked {
    let (p, b) = (s.origin, &s.bound);
    let k = match asked.binary_search_by_key(&s.id, |a| a.id) {
        Ok(k) => k,
        Err(k) => {
            asked.insert(
                k,
                Asked {
                    id: s.id,
                    at: p,
                    radius: f64::NAN,
                    walls: Vec::new(),
                    took: None,
                    near: Vec::new(),
                    crossing: Vec::new(),
                    used: true,
                },
            );
            k
        }
    };
    let a = &mut asked[k];
    a.used = true;
    let finite = p.is_finite()
        && reach.is_finite()
        && [b.centre, b.forward, b.right, b.half]
            .iter()
            .all(|v| v.is_finite())
        && b.bottom.is_finite()
        && b.top.is_finite();
    if !finite {
        a.radius = f64::NAN;
        a.walls.clear();
        a.took = None;
        a.near.clear();
        source.walls_near(p.x, p.y, reach, &mut a.near);
        a.crossing.clear();
        a.crossing.extend_from_slice(&a.near);
        return a;
    }
    let now = key(p, reach, b);
    if a.took == Some(now) {
        return a;
    }
    // Every wall within `reach` of `p` lies within `radius` of `at` (the triangle
    // inequality, with room for the rounding); NaN `radius`: none kept.
    if a.radius.is_nan() || p.distance(a.at) + reach > a.radius - ROUNDING {
        a.at = p;
        a.radius = reach + WALL_SLACK;
        a.walls.clear();
        source.walls_near(p.x, p.y, a.radius, &mut a.walls);
        a.took = None;
    }
    if a.took.is_none_or(|t| t[..3] != now[..3]) {
        a.near.clear();
        a.near
            .extend(a.walls.iter().filter(|w| w.distance(p) <= reach));
    }
    a.crossing.clear();
    a.crossing.extend(
        a.near
            .iter()
            .filter(|w| wall_depth(b, w, ROUNDING).is_some()),
    );
    a.took = Some(now);
    a
}

/// Hulls in play against the walls of the static source (after the hull pairs). `shapes`:
/// the tick's shapes as the hull pairs took them (id order; every hull in play with a
/// shape is among them).
pub(super) fn update(
    state: &mut SimState,
    shapes: &[Shape],
    buf: &mut WallScratch,
    events: &mut Vec<SimEvent>,
) {
    let Some(source) = state.collisions.statics.clone() else {
        return;
    };
    let hulls = std::mem::take(&mut state.collisions.hulls);
    let mut log = std::mem::take(&mut state.collisions.walls);
    let WallScratch {
        touching,
        asked,
        source: asked_of,
    } = buf;
    touching.clear();
    if !asked_of.as_ref().is_some_and(|a| Arc::ptr_eq(a, &source)) {
        asked.clear();
        *asked_of = Some(source.clone());
    }
    for a in asked.iter_mut() {
        a.used = false;
    }
    let tick = state.tick.0;
    // The hulls in play, in id order. A shape reads only its own unit (body, flooding,
    // class), and a push moves only the hulls it pushes: the shape the hull pairs took is
    // this one but for a hull a pair pushed this tick, which is worked out again (it may
    // have sunk). A wall's push moves only its own hull, tested once.
    for taken in shapes {
        let id = taken.id;
        if !state.detail.full(id) {
            continue;
        }
        let pushed = state
            .collisions
            .pairs
            .iter()
            .any(|&(a, b)| a == id || b == id);
        let fresh;
        let s = if pushed {
            let Some(s) = shape(state, &hulls, id) else {
                continue;
            };
            fresh = s;
            &fresh
        } else {
            taken
        };
        let reach = s.bound.half.length() + (s.bound.centre - s.origin).length() + CLEAR_MARGIN;
        let walls = walls_for(&*source, asked, s, reach);
        if walls.near.is_empty() {
            continue;
        }
        let was_touching = log.touching.binary_search(&id).is_ok();
        // No wall reaching her bound: no box behind a face (`hit` gives `None`).
        let found = if walls.crossing.is_empty() {
            None
        } else {
            hit(s, &walls.crossing)
        };
        match found {
            Some(h) => {
                touching.push(id);
                if resolve(state, s, &h, !was_touching, events) && !s.submarine {
                    grind(&mut log, id, tick);
                }
            }
            None => {
                if was_touching && near(s, &walls.near, CLEAR_MARGIN) {
                    touching.push(id);
                }
            }
        }
    }
    // A run of blows ends after a pause; a ship past GRIND_HOLD in one run is held for good.
    let hold = (GRIND_HOLD / crate::time::DT).round() as u64;
    log.grinding
        .retain(|&(_, _, last)| tick.saturating_sub(last) <= GRIND_PAUSE);
    for &(id, first, _) in &log.grinding {
        if tick.saturating_sub(first) > hold && log.held.binary_search(&id).is_err() {
            let at = log.held.partition_point(|&h| h < id);
            log.held.insert(at, id);
        }
    }
    // Held ships stay where they are (A?: what follows for a ship stopped above water was
    // not traced; whether one wholly under water is counted destroyed is left to her
    // flooding: not built).
    for &id in &log.held {
        if let Some(b) = state.bodies.get_mut(id.index())
            && state.units[id.index()].alive
        {
            b.speed = 0.0;
            b.turn_rate = 0.0;
        }
    }
    // The answers of the hulls no longer in play go.
    asked.retain(|a| a.used);
    std::mem::swap(&mut log.touching, touching);
    state.collisions.walls = log;
    state.collisions.hulls = hulls;
}

/// Counts a blow on ship `id` at `tick` into its run of blows.
fn grind(log: &mut WallContacts, id: UnitId, tick: u64) {
    match log.grinding.binary_search_by_key(&id, |g| g.0) {
        Ok(k) => log.grinding[k].2 = tick,
        Err(k) => log.grinding.insert(k, (id, tick, tick)),
    }
}

/// The hull leaves the wall and takes the rule of a hull striking land
/// (twoteam/behaviour_spec_two_team.md 6.18 (A), round 9). True when she took a blow.
fn resolve(
    state: &mut SimState,
    s: &Shape,
    h: &WallHit,
    new: bool,
    events: &mut Vec<SimEvent>,
) -> bool {
    let n = DVec3::new(h.normal.x, 0.0, h.normal.y);
    // Set back out of the structure by the deepest overlap: the structure does not move.
    state.bodies[s.id.index()].position += n * h.depth;
    // Her velocity at the contact point; she answers by the ways she can move (a ship along
    // her heading and by turning, a submarine also sideways and up).
    let v = point_velocity(state, s, h.point);
    let closing = v.dot(n);
    if closing >= 0.0 {
        return false;
    }
    let kn = response(state, s, h.point, n);
    if kn.is_nan() || kn <= 1e-15 {
        return false;
    }
    let e = WALL_RESTITUTION;
    let j = (1.0 + e) * -closing / kn;
    let slide = v - n * closing;
    let slide_speed = slide.length();
    let t = if slide_speed > 1e-9 {
        slide / slide_speed
    } else {
        DVec3::ZERO
    };
    let kt = response(state, s, h.point, t);
    let jt = if kt > 1e-15 {
        (FRICTION_SHARE * j).min(FRICTION_STOP * slide_speed / kt)
    } else {
        0.0
    };
    let before = kinetic(state, s);
    apply_impulse(state, s, h.point, n * j - t * jt);
    // The energy of motion she loses, per kg (the structure's mass is unbounded).
    let lost = (before - kinetic(state, s)) / s.mass;
    // Her figure: the energy lost × the set's factor ÷ her own mass; every tick she closes
    // is a new blow (6.18 (A), round 9), the ground contact reported once per contact.
    let figure = lost.max(0.0) * state.collisions.factor;
    let damaged = figure > super::DAMAGE_FLOOR;
    if new {
        events.push(SimEvent {
            tick: state.tick,
            kind: SimEventKind::SeabedContact {
                unit: s.id,
                speed: -closing,
                damaged,
            },
        });
    }
    if !damaged {
        return false;
    }
    let zones: Vec<StruckZone> = super::struck_zones(s, &h.struck, h.point);
    // Land's blow pierces the hull's armour + 1, drawn (6.18 (A), round 9).
    let blow = damage::CollisionBlow {
        effect: figure,
        scale: 1.0,
        pierces: true,
    };
    damage::hull_collision_hit(state, s.id, h.point, blow, &zones, WALL_SALT, events);
    true
}

/// The damage roll's salt for a wall contact (`damage::hull_collision_hit`).
const WALL_SALT: u64 = 0x5741_4c4c;

/// Gives the simulation its fixed structures (`None`: none).
pub fn set_source(state: &mut SimState, source: Option<Arc<dyn StaticSource>>) {
    state.collisions.statics = source;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f64, z: f64) -> Prism {
        Prism {
            centre: DVec2::new(x, z),
            forward: DVec2::new(0.0, -1.0),
            right: DVec2::new(1.0, 0.0),
            half: DVec2::new(30.0, 3.0),
            bottom: -4.0,
            top: 3.0,
        }
    }

    /// A quay face along x at z = 0 looking south (+z), from 6 m under to 2 m over the sea.
    fn face() -> Wall {
        Wall {
            a: DVec2::new(-100.0, 0.0),
            b: DVec2::new(100.0, 0.0),
            normal: DVec2::new(0.0, 1.0),
            bottom: -6.0,
            top: 2.0,
        }
    }

    #[test]
    fn a_box_behind_a_face_has_its_depth() {
        // Bow north, centre 29.5 m south of the face: the bow 0.5 m behind it.
        let d = wall_depth(&rect(0.0, 29.5), &face(), 0.0).unwrap();
        assert!((d - 0.5).abs() < 1e-9, "{d}");
        assert!(wall_depth(&rect(0.0, 31.0), &face(), 0.0).is_none());
        // Within the margin.
        assert!(wall_depth(&rect(0.0, 30.3), &face(), 0.5).is_some());
        // Passing beyond the wall's end.
        assert!(wall_depth(&rect(110.0, 29.5), &face(), 0.0).is_none());
        // Under a face that stops above the box.
        let mut high = face();
        high.bottom = 3.5;
        assert!(wall_depth(&rect(0.0, 29.5), &high, 0.0).is_none());
    }

    /// A small deterministic generator (xorshift) for the comparisons below.
    struct Draw(u64);

    impl Draw {
        /// Uniform in `lo..hi`.
        fn next(&mut self, lo: f64, hi: f64) -> f64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            lo + (hi - lo) * ((self.0 >> 11) as f64 / (1u64 << 53) as f64)
        }
    }

    /// Short walls of a harbour, scattered over 2 km round (1000, -500).
    fn harbour(d: &mut Draw, n: usize) -> WallList {
        WallList(
            (0..n)
                .map(|_| {
                    let a = DVec2::new(d.next(0.0, 2000.0), d.next(-1500.0, 500.0));
                    let along = DVec2::from_angle(d.next(0.0, std::f64::consts::TAU));
                    Wall {
                        a,
                        b: a + along * d.next(0.5, 40.0),
                        normal: along.perp(),
                        bottom: d.next(-25.0, -2.0),
                        top: d.next(-1.0, 4.0),
                    }
                })
                .collect(),
        )
    }

    /// A source that counts how often it is asked.
    #[derive(Debug)]
    struct Counted(WallList, std::sync::atomic::AtomicUsize);

    impl StaticSource for Counted {
        fn walls_near(&self, x: f64, z: f64, radius: f64, out: &mut Vec<Wall>) {
            self.1.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            self.0.walls_near(x, z, radius, out);
        }
    }

    /// A hull without boxes at `p`, heading along `forward`: a 60 m × 6 m box.
    fn plain_hull(id: u32, p: DVec2, forward: DVec2) -> Shape {
        Shape {
            id: UnitId(id),
            origin: p,
            height: 0.0,
            forward,
            right: forward.perp(),
            bound: Prism {
                centre: p,
                forward,
                right: forward.perp(),
                half: DVec2::new(30.0, 3.0),
                bottom: -4.0,
                top: 3.0,
            },
            half_length: 30.0,
            mass: 1.0e6,
            submarine: false,
            boxes: None,
            rebound: None,
        }
    }

    #[test]
    fn kept_answers_give_the_walls_the_source_gives() {
        let mut d = Draw(0x9e37_79b9_7f4a_7c15);
        let counted = Counted(harbour(&mut d, 4000), Default::default());
        let source = &counted.0;
        let mut asked = Vec::new();
        let mut plain = Vec::new();
        // Two hulls wandering through the harbour, by small steps and by jumps, now and then
        // lying still, with a reach that changes a little (a turning bound) and now and then
        // a lot.
        let mut at = [DVec2::new(900.0, -400.0), DVec2::new(1200.0, -700.0)];
        let mut heading = [DVec2::X, DVec2::Y];
        let (mut nonempty, mut crossing) = (0, 0);
        for step in 0..4000 {
            for k in 0..2 {
                let still = (step / 10) % 3 == 1;
                if !still {
                    at[k] += if step % 97 == 0 {
                        DVec2::new(d.next(-300.0, 300.0), d.next(-300.0, 300.0))
                    } else {
                        DVec2::new(d.next(-2.0, 2.0), d.next(-2.0, 2.0))
                    };
                    heading[k] = heading[k].rotate(DVec2::from_angle(d.next(-0.05, 0.05)));
                }
                let reach = if still {
                    80.0
                } else if step % 50 == 0 {
                    d.next(5.0, 120.0)
                } else {
                    80.0 + d.next(-1e-9, 1e-9)
                };
                let s = plain_hull(k as u32 * 7, at[k], heading[k]);
                let kept = walls_for(&counted, &mut asked, &s, reach);
                plain.clear();
                source.walls_near(at[k].x, at[k].y, reach, &mut plain);
                assert_eq!(kept.near, plain, "step {step}, hull {k}");
                let reaching: Vec<Wall> = plain
                    .iter()
                    .copied()
                    .filter(|w| wall_depth(&s.bound, w, ROUNDING).is_some())
                    .collect();
                assert_eq!(kept.crossing, reaching, "step {step}, hull {k}");
                nonempty += usize::from(!plain.is_empty());
                crossing += usize::from(!reaching.is_empty());
            }
        }
        assert!(nonempty > 1000 && crossing > 100, "{nonempty} {crossing}");
        // Mostly out of the kept answers (8000 asked of the cache).
        let asks = counted.1.load(std::sync::atomic::Ordering::Relaxed);
        assert!(asks < 2000, "{asks}");
        // Not finite: asked plainly.
        let s = plain_hull(3, DVec2::NAN, DVec2::X);
        let kept = walls_for(&counted, &mut asked, &s, 50.0);
        assert!(kept.near.is_empty() && kept.crossing.is_empty());
    }

    #[test]
    fn walls_off_the_bound_change_no_contact() {
        let mut d = Draw(0x2545_f491_4f6c_dd1d);
        let hull = super::super::hull::HullShape::new(
            (0..12)
                .map(|k| super::super::hull::HullBox {
                    zone: Some(k),
                    centre: DVec3::new(
                        d.next(-3.0, 3.0),
                        d.next(-4.0, 2.0),
                        -40.0 + 7.0 * f64::from(k),
                    ),
                    half: DVec3::new(d.next(0.5, 3.0), d.next(0.5, 4.0), d.next(1.0, 4.0)),
                })
                .collect(),
        )
        .unwrap();
        let data = Arc::new(super::super::hull::HullData {
            shape: Some(hull),
            rebound: None,
        });
        let mut contacts = 0;
        for k in 0..400 {
            let source = harbour(&mut d, 300);
            let forward = DVec2::from_angle(d.next(0.0, std::f64::consts::TAU));
            let origin = DVec2::new(d.next(0.0, 2000.0), d.next(-1500.0, 500.0));
            let mut s = Shape {
                id: UnitId(k),
                origin,
                height: d.next(-3.0, 0.0),
                forward,
                right: forward.perp(),
                bound: rect(0.0, 0.0),
                half_length: 0.0,
                mass: 1.0e6,
                submarine: false,
                boxes: Some(data.clone()),
                rebound: None,
            };
            let h = s.hull().unwrap().clone();
            s.bound = s.place((h.lo + h.hi) / 2.0, (h.hi - h.lo) / 2.0);
            let mut near = Vec::new();
            source.walls_near(origin.x, origin.y, 150.0, &mut near);
            let crossing: Vec<Wall> = near
                .iter()
                .copied()
                .filter(|w| wall_depth(&s.bound, w, ROUNDING).is_some())
                .collect();
            let (all, few) = (hit(&s, &near), hit(&s, &crossing));
            assert_eq!(all.is_some(), few.is_some(), "hull {k}");
            if let (Some(a), Some(f)) = (all, few) {
                contacts += 1;
                assert_eq!(a.normal, f.normal);
                assert_eq!(a.depth, f.depth);
                assert_eq!(a.point, f.point);
                assert_eq!(a.struck, f.struck);
            }
        }
        assert!(contacts > 20, "{contacts}");
    }
}
