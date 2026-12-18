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
//! needs to leave), the hull's the deepest box's. The hull is pushed out along the wall's
//! normal and takes the rule of a hull striking land (twoteam/behaviour_spec_two_team.md
//! 6.18 (A), the sea bed and land): the bounce with its own `Rebound` (the structure does
//! not move and has no `.zon` of its own), the friction along the face, both at the contact
//! point (so a glancing blow turns her), and once per contact the energy of motion she
//! loses × the set's `Collision Factor` ÷ her own mass as her figure, damaging above
//! `DAMAGE_FLOOR` with the sea bed's charge per figure (`seabed::SEABED_CHARGE_PER_FIGURE`)
//! on the zones whose boxes touch (`damage::hull_collision_hit`). The contact is reported
//! as a `SeabedContact` (land) and ends [`seabed::CLEAR_MARGIN`] clear of every wall.
//!
//! A unit already touching a wall when it is first tested (a ship moored alongside, a boat
//! that starts in her pen, one that comes into play there) is exempt until it has once
//! been clear.

use std::sync::Arc;

use glam::{DVec2, DVec3};

use super::{FRICTION_SHARE, FRICTION_STOP, Prism, RESTITUTION, Shape, shape};
use crate::damage::{self, StruckZone};
use crate::event::{SimEvent, SimEventKind};
use crate::seabed::{CLEAR_MARGIN, SEABED_CHARGE_PER_FIGURE};
use crate::state::{SimState, UnitId};

/// Where the fixed structures are. Implementations must be deterministic (the same walls
/// for the same place, whenever asked) and cheap; the simulation thread calls it every
/// tick for each hull in play.
pub trait StaticSource: Send + Sync + std::fmt::Debug {
    /// Appends the walls that come within `radius` (m) of mission-frame `(x, z)` to `out`,
    /// in a fixed order.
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

/// The walls' contacts (saved with `collisions`).
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct WallContacts {
    /// Units touching a wall, or within [`CLEAR_MARGIN`] of one since their contact (id
    /// order).
    touching: Vec<UnitId>,
    /// Units that touched a wall when first tested, until clear (id order).
    exempt: Vec<UnitId>,
    /// Units tested last tick (id order): a unit not among them is tested for the first
    /// time.
    tested: Vec<UnitId>,
}

impl WallContacts {
    /// True while `id` is in contact with a wall.
    pub fn touching(&self, id: UnitId) -> bool {
        self.touching.binary_search(&id).is_ok()
    }

    /// True while `id` is exempt (it touched a wall when first tested).
    pub fn exempt(&self, id: UnitId) -> bool {
        self.exempt.binary_search(&id).is_ok()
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

/// Hulls in play against the walls of the static source (after the hull pairs).
pub(super) fn update(state: &mut SimState, walls: &mut Vec<Wall>, events: &mut Vec<SimEvent>) {
    let Some(source) = state.collisions.statics.clone() else {
        return;
    };
    let hulls = std::mem::take(&mut state.collisions.hulls);
    let mut log = std::mem::take(&mut state.collisions.walls);
    let ids: Vec<UnitId> = state
        .live_ids()
        .filter(|&id| state.detail.full(id))
        .collect();
    let mut touching = Vec::new();
    let mut exempt = Vec::new();
    for &id in &ids {
        let Some(s) = shape(state, &hulls, id) else {
            continue;
        };
        walls.clear();
        let reach = s.bound.half.length() + (s.bound.centre - s.origin).length() + CLEAR_MARGIN;
        source.walls_near(s.origin.x, s.origin.y, reach, walls);
        if walls.is_empty() {
            continue;
        }
        let first = log.tested.binary_search(&id).is_err();
        let was_exempt = log.exempt.binary_search(&id).is_ok();
        let was_touching = log.touching.binary_search(&id).is_ok();
        match hit(&s, walls) {
            Some(h) => {
                if first || was_exempt {
                    exempt.push(id);
                    continue;
                }
                touching.push(id);
                resolve(state, &s, &h, !was_touching, events);
            }
            None => {
                if (was_exempt || was_touching) && near(&s, walls, CLEAR_MARGIN) {
                    if was_exempt {
                        exempt.push(id);
                    } else {
                        touching.push(id);
                    }
                }
            }
        }
    }
    log.touching = touching;
    log.exempt = exempt;
    log.tested = ids;
    state.collisions.walls = log;
    state.collisions.hulls = hulls;
}

/// The hull leaves the wall and takes the rule of a hull striking land
/// (twoteam/behaviour_spec_two_team.md 6.18 (A)).
fn resolve(state: &mut SimState, s: &Shape, h: &WallHit, new: bool, events: &mut Vec<SimEvent>) {
    let n = DVec3::new(h.normal.x, 0.0, h.normal.y);
    // Out of the structure: the structure does not move.
    state.bodies[s.id.index()].position += n * h.depth;
    let b = &state.bodies[s.id.index()];
    let v = b.forward() * b.speed + DVec3::Y * b.vertical_speed;
    let closing = v.dot(n);
    if closing >= 0.0 {
        return;
    }
    let m = s.mass;
    // Her own `Rebound` (the structure has no collision data of its own).
    let e = s.rebound.unwrap_or(RESTITUTION);
    let j = (1.0 + e) * m * -closing;
    let slide = v - n * closing;
    let slide_speed = slide.length();
    let jt = (FRICTION_SHARE * j).min(FRICTION_STOP * m * slide_speed);
    let t = if slide_speed > 1e-9 {
        slide / slide_speed
    } else {
        DVec3::ZERO
    };
    let impulse = n * j - t * jt;
    let body = &mut state.bodies[s.id.index()];
    // No sway state: the part along the heading changes the speed, the rest is lost.
    body.speed += (impulse / m).dot(body.forward());
    let lever = h.point - body.position;
    let inertia = m * ((2.0 * s.half_length).powi(2) + (2.0 * s.bound.half.y).powi(2)) / 12.0;
    if inertia > 0.0 {
        body.turn_rate -= lever.cross(impulse).y / inertia;
    }
    if !new {
        return;
    }
    // The energy of motion she loses (per kg: the structure's mass is unbounded).
    let after_n = -e * closing;
    let after_t = slide_speed - jt / m;
    let lost = 0.5 * (closing * closing + slide_speed * slide_speed)
        - 0.5 * (after_n * after_n + after_t * after_t);
    // Her figure: the energy lost × the set's factor ÷ her own mass.
    let figure = lost.max(0.0) * state.collisions.factor;
    let damaged = figure > super::DAMAGE_FLOOR;
    events.push(SimEvent {
        tick: state.tick,
        kind: SimEventKind::SeabedContact {
            unit: s.id,
            speed: -closing,
            damaged,
        },
    });
    if !damaged {
        return;
    }
    let zones: Vec<StruckZone> = super::struck_zones(s, &h.struck);
    let charge = SEABED_CHARGE_PER_FIGURE * figure;
    // Land pierces: no armour bar stops its blow on her zones (6.18 (A)).
    let blow = damage::CollisionBlow {
        effect: figure,
        pierces: true,
    };
    damage::hull_collision_hit(
        state, s.id, h.point, charge, blow, &zones, WALL_SALT, events,
    );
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
}
