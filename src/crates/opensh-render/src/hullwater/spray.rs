//! Spray thrown where a hull's deck breaks the surface, or where the sea closes over it at
//! speed (`documentation/rendering/hulls-in-water.md`, "From the motion"): no set's data has
//! a generator for either (the packs' stream sets pour the casing as it comes out and splash
//! the stem as it plunges; every class's bow spray throws at the stem), so the stations of a
//! cut throw OpenSH's own, each as hard and as much as it met the water ([`normal_speed`],
//! [`closing_speed`], [`white`]). The packs' boats, whose bow splashes start as the stem
//! goes under, throw none of ours where the sea closes over them.

use super::*;

/// Drops a station throws per second and metre of each deck edge at full white (*our
/// choice*: a dense fringe of white water at the edge, not a cloud).
const SPRAY_RATE: f32 = 30.0;
/// Most drops of one hull's spray alive at once at full particle density (*our cap*).
pub const SPRAY_MAX: f32 = 600.0;
/// Seconds a station throws after its deck broke the surface, and the fall-off of the
/// throw over them.
const BREAK_TIME: f32 = 1.5;
const BREAK_FALL: f32 = 0.5;
/// Seconds a station throws after the sea closed over its deck, and the fall-off.
const CLOSE_TIME: f32 = 4.0;
const CLOSE_FALL: f32 = 1.5;
/// Below this speed through the surface (m/s) the water only runs off (no drops thrown).
const SPRAY_MIN_SPEED: f32 = 0.3;
/// Share of the hull's speed a thrown drop keeps (as the draining water's).
const SPRAY_CARRY: f32 = 0.3;
/// Farthest hull that throws (m).
const SPRAY_RANGE: f32 = 1200.0;

/// One station's throw this frame: where along the hull (m behind the stem), its deck's
/// height, the speed the drops leave at (m/s), its strength (drops per second per metre of
/// edge, at full density), the seconds since the crossing and the throw's fall-off, and
/// whether it is the break (thrown off the deck) or the sea closing (off the water).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Throw {
    pub x: f32,
    pub deck: f32,
    pub speed: f32,
    pub rate: f32,
    pub age: f32,
    pub fall: f32,
    pub breaking: bool,
}

impl Throw {
    /// Seconds a drop flies (up and back to the water, and a little on it).
    pub fn life(&self) -> f32 {
        (2.0 * self.speed / G + 0.4).clamp(0.5, 2.0)
    }
}

/// The throws of hull `h`'s stations (`closing`: also where the sea closes over its deck;
/// a hull without a cut throws none).
pub fn throws(h: &HullWater, closing: bool, out: &mut Vec<Throw>) {
    out.clear();
    let Some(c) = &h.cut else {
        return;
    };
    let step = h.length / (STATIONS - 1) as f32;
    for (k, s) in c.stations.iter().enumerate() {
        let l = Local::station(s);
        let t = l.crossing_age;
        let (speed, window, fall, breaking, edge) = if l.deck >= 0.0 {
            let v = normal_speed(l.crossing_rate.max(0.0), l.crossing_speed, l.crossing_pitch);
            (v, BREAK_TIME, BREAK_FALL, true, 1.0)
        } else if closing {
            let v = closing_speed(l.crossing_rate.min(0.0), l.crossing_speed, l.crossing_pitch);
            // (Only while the deck edge is still at the water.)
            (
                v,
                CLOSE_TIME,
                CLOSE_FALL,
                false,
                smoothstep(-1.5, -0.2, l.deck),
            )
        } else {
            continue;
        };
        if !(0.0..window).contains(&t) || speed < SPRAY_MIN_SPEED {
            continue;
        }
        let rate = SPRAY_RATE * white(speed) * edge;
        if rate <= 0.1 {
            continue;
        }
        out.push(Throw {
            x: k as f32 * step,
            deck: l.deck,
            speed,
            rate,
            age: t,
            fall,
            breaking,
        });
    }
}

/// Drops alive at once of `throws` over stations `step` m apart (both edges; full density).
pub fn spray_count(throws: &[Throw], step: f32) -> f32 {
    throws
        .iter()
        .map(|w| {
            // The share of the life's births still within the throw's fall-off.
            let life = w.life().min(w.age);
            2.0 * step
                * w.rate
                * w.fall
                * (1.0 - (-life / w.fall).exp())
                * (-(w.age - life) / w.fall).exp()
        })
        .sum::<f32>()
        // An empty sum is −0; every term is ≥ 0.
        .abs()
}

/// The drops thrown off the hulls' decks as they break the surface and where the sea closes
/// over them at speed (particle groups added to `out`, one per hull; with `particles` on),
/// at most [`SPRAY_MAX`] a hull at full density.
pub(crate) fn crossing_spray(
    state: &HullWaterState,
    density: f32,
    camera: Vec3,
    surface: &dyn Fn(f32, f32) -> f32,
    scratch: &mut Vec<Throw>,
    out: &mut ParticleGroups,
) {
    for (index, h) in state.hulls.iter().enumerate() {
        if h.cut.is_none()
            || Vec2::new(h.position.x - camera.x, h.position.z - camera.z).length() > SPRAY_RANGE
        {
            continue;
        }
        throws(h, !state.streamed.contains(&h.position), scratch);
        if scratch.is_empty() {
            continue;
        }
        let step = h.length / (STATIONS - 1) as f32;
        let cap = (SPRAY_MAX / spray_count(scratch, step).max(1.0)).min(1.0);
        let fwd = heading_forward(h.heading);
        let side = Vec2::new(-fwd.y, fwd.x);
        let bow = Vec2::new(h.position.x, h.position.z) + fwd * (0.5 * h.length);
        let behind = (1.0 - SPRAY_CARRY) * h.speed.max(0.0);
        let group = out.start();
        for (n, w) in scratch.iter().enumerate() {
            // Both edges' drops on one clock: the seconds since the crossing.
            let rate = 2.0 * step * w.rate * cap * density.max(0.05);
            let interval = 1.0 / rate;
            let life = w.life();
            let count = (life * rate).ceil() as u32 + 1;
            for (k, a) in emitted(f64::from(w.age), interval, life, count) {
                let born = w.age - a;
                let r = |j| {
                    rand3(
                        h.seed ^ 0x7370_7279 ^ ((index as u32) << 8) ^ n as u32,
                        k,
                        j,
                    )
                };
                if born < 0.0 || r(0) >= (-born / w.fall).exp() {
                    continue;
                }
                let x = w.x + (r(1) - 0.5) * step;
                let sign = if r(2) < 0.5 { 1.0 } else { -1.0 };
                let edge = plan_half_breadth(h, x.clamp(0.0, h.length)) * 0.95;
                let up = w.speed * (0.5 + 0.5 * r(3));
                let outward = 0.6 * w.speed * r(4);
                let xz = bow - fwd * (x + behind * a) + side * sign * (edge + outward * a);
                let sea = surface(xz.x, xz.y);
                let start = if w.breaking {
                    h.position.y + w.deck
                } else {
                    sea
                };
                let y = start + up * a - 0.5 * G * a * a;
                if y < sea - 0.2 {
                    continue;
                }
                // Harder impacts mainly throw water farther. Limit the width
                // of each sheet so a plunging deck cannot spawn metre-scale balls.
                let size = (0.18 + 0.12 * w.speed).min(0.72) * (0.8 + 0.4 * r(5));
                let mut p = Particle::new(
                    Vec3::new(xz.x, y.max(sea), xz.y),
                    size,
                    SpriteLayer::Droplets,
                );
                let vy = up - G * a;
                let velocity = side * (sign * outward) - fwd * behind;
                p.streak = Vec3::new(velocity.x, vy, velocity.y) * 0.08;
                p.albedo = Vec3::splat(0.9);
                p.opacity =
                    0.6 * smoothstep(0.0, 0.08, a) * (1.0 - smoothstep(0.6 * life, life, a));
                p.forward = 0.5;
                p.extinction = 0.1;
                p.rotation = TAU * r(6);
                group.push(p);
            }
        }
        out.finish();
    }
}
