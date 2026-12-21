//! The shove a torpedo hit gives the struck hull (part of [`super`]; rule in
//! `documentation/simulation/weapons/firing-and-runs.md`, "Hits", and
//! `documentation/simulation/damage-ships.md`, "Buoyant body").
//!
//! A hit pushes the hull with the torpedo's impulse (*data*: the torpedo's
//! `Detonating.impulse`; read, *ours*, as the speed change it gives a hull of one long ton, as a
//! charge's `explosion_impulse`, `asw::jolt_speed`) at the hit point, horizontally along the
//! torpedo's path; again [`SECOND_SHOVE_DELAY`] later; and a vertical kick upward at the hit
//! point [`KICK_DELAY`] after it (*reference*: the three pushes and their times). The second
//! shove's and the kick's sizes are shares of the first ([`SECOND_SHOVE_SHARE`],
//! [`KICK_SHARE`], *guess*, tunables `physics.hit_second_shove`, `physics.hit_kick`).
//!
//! A push changes the hull's rates as her mass and inertia give: her sway and turn rate
//! (her steering's mass, the `.sim`'s, and yaw inertia, `step::yaw_inertia`), her heave,
//! pitch and roll rates (a ship's buoyant body: its mass with the water in her, roll inertia
//! `M·(0.4B)²` about her centre of gravity, pitch inertia as the body's). The way along her
//! heading stays the engines' (*ours*). A boat's roll and a ship's without a body are a
//! cosmetic lag: the push moves the angle by the rate it gives × the roll lag, within
//! `model::MAX_ROLL` (*ours*). The pushes still to come are kept in the physics table and
//! saved with it; each acts at the start of the physics step of its tick. Game time, plain
//! `f64` in queue order: deterministic.

use glam::DVec3;

use super::params::LONG_TON;
use super::waves::ROLL_GYRADIUS;
use super::{PhysicsState, SubmarineParams, model, step, vertical};
use crate::state::{ClassParams, SimState, UnitId};
use crate::time::{TICKS_PER_SECOND, Tick};
use crate::tunables::Tunable;

/// The second shove comes this long after the first (s; *reference*).
pub const SECOND_SHOVE_DELAY: f64 = 1.0;
/// The vertical kick comes this long after the first shove (s; *reference*).
pub const KICK_DELAY: f64 = 0.3;
/// The second shove as a share of the first (*guess*; tunable `physics.hit_second_shove`).
pub const SECOND_SHOVE_SHARE: f64 = 1.0;
/// The vertical kick as a share of the first shove, upward (*guess*; tunable
/// `physics.hit_kick`).
pub const KICK_SHARE: f64 = 0.5;

/// One push of a hit still to come.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(crate) struct Shove {
    /// The tick at whose physics step it acts.
    pub(crate) at: Tick,
    /// The struck hull.
    pub(crate) unit: UnitId,
    /// The hit point in her own frame at the hit: metres forward of her reference point, to
    /// starboard of it and above it. It moves with her.
    pub(crate) point: [f64; 3],
    /// The push (N·s) in the mission frame (x east, y up, z south).
    pub(crate) impulse: [f64; 3],
}

/// The impulse (N·s) of a torpedo whose data impulse is `impulse`: the speed change (m/s)
/// it gives a hull of one long ton, so a hull of `t` long tons takes `impulse / t` m/s.
pub fn torpedo_impulse(impulse: f64) -> f64 {
    impulse.max(0.0) * LONG_TON
}

/// A torpedo of data impulse `impulse` going off against `target` at the mission-frame
/// `point`, running on compass heading `heading`: the first shove now, along the path; the
/// kick and the second shove queued ([`KICK_DELAY`], [`SECOND_SHOVE_DELAY`], counted from
/// the step the first shove first moves her). Nothing for a torpedo without an impulse.
pub fn torpedo_hit(state: &mut SimState, target: UnitId, point: DVec3, heading: f64, impulse: f64) {
    let j = torpedo_impulse(impulse);
    if j <= 0.0 || !j.is_finite() || state.bodies.get(target.index()).is_none() {
        return;
    }
    let path = opensh_core::angle::heading_vector(heading);
    let first = path * j;
    let second = path * j * state.tunables.get(Tunable::HitSecondShove);
    let kick = DVec3::Y * j * state.tunables.get(Tunable::HitKick);
    let local = to_local(&state.bodies[target.index()], point);
    push(state, target, point, first);
    let start = state.tick.0 + 1;
    for (delay, impulse) in [(KICK_DELAY, kick), (SECOND_SHOVE_DELAY, second)] {
        if impulse == DVec3::ZERO {
            continue;
        }
        state.physics.shoves.push(Shove {
            at: Tick(start + ticks(delay)),
            unit: target,
            point: local.to_array(),
            impulse: impulse.to_array(),
        });
    }
}

/// Whole ticks in `seconds`, rounded.
fn ticks(seconds: f64) -> u64 {
    (seconds * f64::from(TICKS_PER_SECOND)).round().max(0.0) as u64
}

/// Applies the pushes that are due (`at` ≤ the tick) in the order queued; the others wait.
pub(super) fn update(state: &mut SimState) {
    if state.physics.shoves.is_empty() {
        return;
    }
    let tick = state.tick;
    let mut shoves = std::mem::take(&mut state.physics.shoves);
    shoves.retain(|s| {
        if s.at > tick {
            return true;
        }
        if let Some(body) = state.bodies.get(s.unit.index()) {
            let point = to_world(body, DVec3::from_array(s.point));
            push(state, s.unit, point, DVec3::from_array(s.impulse));
        }
        false
    });
    // A push never queues another, so nothing was added meanwhile.
    state.physics.shoves = shoves;
}

/// `point` (mission frame) in the frame of a hull at `body`: forward, starboard, up.
fn to_local(body: &crate::state::Body, point: DVec3) -> DVec3 {
    let r = point - body.position;
    DVec3::new(r.dot(body.forward()), r.dot(starboard(body.heading)), r.y)
}

/// The mission-frame point of `local` (forward, starboard, up) on a hull at `body`.
fn to_world(body: &crate::state::Body, local: DVec3) -> DVec3 {
    body.position
        + body.forward() * local.x
        + starboard(body.heading) * local.y
        + DVec3::Y * local.z
}

/// The horizontal unit vector to starboard of compass heading `heading`.
fn starboard(heading: f64) -> DVec3 {
    DVec3::new(heading.cos(), 0.0, heading.sin())
}

/// Gives hull `unit` the impulse `j` (N·s, mission frame) at the mission-frame `point`: a
/// ship or boat in play, or a lost ship still on her buoyant body; nothing for anything
/// else (a lost boat's pose is the damage's).
fn push(state: &mut SimState, unit: UnitId, point: DVec3, j: DVec3) {
    let i = unit.index();
    let Some(info) = state.units.get(i) else {
        return;
    };
    if info.removed || info.released {
        return;
    }
    let class = &state.classes[info.class.0 as usize];
    match &class.params {
        ClassParams::Ship(p) => {
            if !info.alive && !state.damage.rides_body(unit) {
                return;
            }
            let load = state.damage.ship_load(unit);
            let hull = Hull {
                mass: p.mass.max(1.0),
                length: p.hull.length.max(1.0),
                beam: p.hull.beam.max(0.0),
            };
            let body = &mut state.bodies[i];
            let row = &mut state.physics.rows[i];
            let at = Lever::of(body, point, j);
            sway_and_yaw(&hull, &at, row, body);
            match load {
                Some(load) => {
                    // Her buoyant body: its own mass (the hull's and her water's).
                    let m = &load.model;
                    let mass = (m.displacement * 1000.0).max(1.0) + load.loads.mass().max(0.0);
                    let g = body.position.y - m.draft + m.kg;
                    let up = point.y - g;
                    body.vertical_speed += at.jv / mass;
                    row.roll_rate += roll_moment(&at, up) / roll_inertia(mass, m.beam);
                    let pitch = vertical::pitch_inertia(mass, m.length, m.draft + m.freeboard);
                    row.pitch_rate += (at.jv * at.along - at.jf * up) / pitch;
                }
                None => {
                    let up = point.y - body.position.y;
                    lag_roll(
                        body,
                        roll_moment(&at, up) / roll_inertia(hull.mass, hull.beam),
                    );
                }
            }
        }
        ClassParams::Submarine(p) => {
            if !info.alive {
                return;
            }
            let body = &mut state.bodies[i];
            let row = &mut state.physics.rows[i];
            // Her mass as a charge's jolt counts it: dived with her ballast in.
            let mass = if SubmarineParams::surfaced(body) {
                p.ship.mass
            } else {
                p.submerged_mass.max(p.ship.mass)
            }
            .max(1.0)
                + state.damage.flood_mass(unit);
            let hull = Hull {
                mass,
                length: p.ship.hull.length.max(1.0),
                beam: p.ship.hull.beam.max(0.0),
            };
            let at = Lever::of(body, point, j);
            sway_and_yaw(&hull, &at, row, body);
            body.vertical_speed += at.jv / mass;
            let up = point.y - body.position.y;
            let pitch = vertical::pitch_inertia(mass, hull.length, p.ship.hull.draught);
            row.pitch_rate += (at.jv * at.along - at.jf * up) / pitch;
            lag_roll(body, roll_moment(&at, up) / roll_inertia(mass, hull.beam));
        }
        ClassParams::Torpedo(_) | ClassParams::Aircraft(_) => {}
    }
}

/// What a push meets of a hull: her steering's mass and her length and beam.
struct Hull {
    mass: f64,
    length: f64,
    beam: f64,
}

/// A push in a hull's frame: where it acts from her reference point and its parts.
struct Lever {
    /// Metres forward of her reference point.
    along: f64,
    /// Metres to starboard of it.
    across: f64,
    /// The push along her heading, to starboard and up (N·s).
    jf: f64,
    js: f64,
    jv: f64,
    /// Its turning moment about the vertical (N·m·s, + to starboard).
    yaw: f64,
}

impl Lever {
    fn of(body: &crate::state::Body, point: DVec3, j: DVec3) -> Self {
        let (fwd, right) = (body.forward(), starboard(body.heading));
        let r = point - body.position;
        Self {
            along: r.dot(fwd),
            across: r.dot(right),
            jf: j.dot(fwd),
            js: j.dot(right),
            jv: j.y,
            // + turn rate is to starboard, about −Y.
            yaw: -r.cross(j).y,
        }
    }
}

/// The push's sideways part on her sway and its moment on her turn rate.
fn sway_and_yaw(hull: &Hull, at: &Lever, row: &mut super::Row, body: &mut crate::state::Body) {
    row.sway += at.js / hull.mass;
    body.turn_rate += at.yaw / step::yaw_inertia(hull.mass, hull.length, hull.beam);
}

/// The roll moment (N·m·s, + starboard down) of a push acting `up` m above the roll axis:
/// its sideways part above the axis rolls her toward it, its upward part on one side lifts
/// that side.
fn roll_moment(at: &Lever, up: f64) -> f64 {
    at.js * up - at.jv * at.across
}

/// Roll inertia `M·(0.4B)²` ([`ROLL_GYRADIUS`]), as the buoyant body's.
fn roll_inertia(mass: f64, beam: f64) -> f64 {
    (mass * (ROLL_GYRADIUS * beam).powi(2)).max(1.0)
}

/// A cosmetic roll's kick: the rate `rate` (rad/s) held for the roll lag, at most
/// [`model::MAX_ROLL`] (*ours*); the lag then takes it back.
fn lag_roll(body: &mut crate::state::Body, rate: f64) {
    body.roll += (rate * model::ROLL_TAU).clamp(-model::MAX_ROLL, model::MAX_ROLL);
}

impl PhysicsState {
    /// The pushes of torpedo hits still to come on `id`.
    pub fn pending_shoves(&self, id: UnitId) -> usize {
        self.shoves.iter().filter(|s| s.unit == id).count()
    }
}

#[cfg(test)]
mod tests;
