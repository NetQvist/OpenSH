//! Hull integrity, flooding and sinking (owner: damage). Model, numbers and what is a guess:
//! `documentation/simulation.md`, section "Damage".
//!
//! Slice model: one hull per unit, split lengthwise into equal watertight compartments.
//! Explosions (this tick's `TorpedoHit`/`Explosion` events) do structural damage against the
//! hull's hit points and breach the compartments they reach below the waterline; breached
//! compartments flood at a constant rate up to their capacity; when the flooded volume
//! exceeds the hull's reserve buoyancy the unit is lost (`Sunk`) and this module drives the
//! wreck's motion (founder, then plunge) through `bodies`. Damage zones from `Zones.cfg` and
//! the `.zon` boxes replace the uniform compartments later (see the doc).

use glam::DVec3;

use crate::event::{SimEvent, SimEventKind};
use crate::state::{Body, ClassParams, SimState, UnitClass, UnitId};
use crate::time::{DT, Tick};

/// Charge of the stock torpedo warhead (`amun_Torpedo.Detonating.impulse`, `.sim`); the
/// reference for all damage constants below.
pub const REFERENCE_CHARGE: f64 = 2000.0;
/// Charge for a `TorpedoHit` with neither a matching `Explosion` event in the same tick nor
/// a torpedo class impulse.
pub const DEFAULT_TORPEDO_CHARGE: f64 = REFERENCE_CHARGE;
/// Within this distance of the hull an explosion acts with full strength (metres).
pub const CONTACT_RADIUS: f64 = 5.0;
/// Effective charges below this do nothing (absorbed by plating and frames).
pub const MIN_EFFECT: f64 = 20.0;
/// Structural hit points of surface ships per (displacement in tonnes)^(2/3), i.e. per
/// hull surface. Guess calibrated to history (`notes/history/sinking.md`: about half of
/// the ships hit once sank, nearly all hit twice did): one reference charge breaks ships
/// up to about 6100 t, two up to about 17 000 t (a loaded 6000–8000 GRT freighter), three
/// up to about 32 000 t.
const HIT_POINTS_PER_SURFACE: f64 = 6.0;
/// The same for submarines (guess; one torpedo breaks a Type VIIC, depth charges need
/// many near hits).
const HIT_POINTS_PER_SURFACE_SUBMARINE: f64 = 30.0;
/// Inflow through the breach of one reference charge (m³/s), summed over its compartments.
const REFERENCE_INFLOW: f64 = 6.0;
/// Length of hull a contact explosion opens, per cube root of the charge (m).
const BREACH_LENGTH_PER_CBRT: f64 = 1.6;
/// Breaches only from explosions below this height above the sea (m).
const BREACH_MAX_HEIGHT: f64 = 1.0;
/// Typical spacing of watertight bulkheads (m).
const COMPARTMENT_LENGTH: f64 = 15.0;
/// Share of a compartment's volume that water can fill (cargo, machinery, structure).
const PERMEABILITY: f64 = 0.85;
/// Reserve buoyancy as a share of displacement: surface ships and surfaced submarines.
const RESERVE_SHIP: f64 = 0.35;
const RESERVE_SUBMARINE: f64 = 0.12;
/// Chance that a contact hit sets off a magazine, boiler or cargo and breaks the hull
/// (`Zones.cfg` `Critical Chance` of keels, engine rooms, fuel and ammunition bunkers).
pub const CRITICAL_CHANCE: f64 = 0.05;
/// A broken hull fills each compartment in this time (s; guess: a broken ship loses its
/// buoyancy in about a minute, then founders; history: about 70 % of the merchant ships
/// sunk went down within 15 minutes, `notes/history/sinking.md`).
const BROKEN_FILL_TIME: f64 = 180.0;
/// Sea water density (t/m³).
const SEA_WATER: f64 = 1.025;
/// Waterplane area coefficient (waterplane area / (length × beam)).
const WATERPLANE: f64 = 0.8;
/// Largest list of a flooding ship that is still afloat (radians).
const MAX_LIST_AFLOAT: f64 = 12.0 * std::f64::consts::PI / 180.0;
/// Share of flooding acting off the centre line (breaches are on one side first).
const ASYMMETRY: f64 = 0.15;
/// Founder phase: base and per-tonne duration (s), clamped to [60, 600] s.
const FOUNDER_BASE: f64 = 60.0;
const FOUNDER_PER_TONNE: f64 = 0.02;
/// Plunge: vertical acceleration (m/s²) and terminal sinking speed (m/s).
const PLUNGE_ACCELERATION: f64 = 0.15;
const PLUNGE_SPEED: f64 = 3.0;
/// Depth where a wreck comes to rest until the sea floor is known (m).
pub const WRECK_REST_DEPTH: f64 = 150.0;
/// Time constant of a wreck losing its way (s).
const WRECK_SPEED_DECAY: f64 = 30.0;

/// Height of a submarine's conning tower above the waterline when surfaced (m; not in the
/// data). Historical: Type VIIC tower top 9.40 m above the keel at a 4.74 m draught
/// (`notes/history/uboat-performance.md`).
const SUBMARINE_TOWER_HEIGHT: f64 = 4.7;

/// What damage and sensors need of a hull (metres, tonnes): built from the class's
/// `physics::ShipParams` (length, beam, draught, mass, mast; the mast is estimated from
/// the length where the cfg has none).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HullProfile {
    /// Length overall.
    pub length: f64,
    /// Beam.
    pub beam: f64,
    /// Draft (waterline to keel).
    pub draft: f64,
    /// Height of the highest point above the waterline (mast; tower for submarines).
    pub height: f64,
    /// Displacement in tonnes.
    pub displacement: f64,
}

impl HullProfile {
    /// The profile of a class; `None` for torpedoes (not damageable, not visible).
    pub fn for_class(class: &UnitClass) -> Option<HullProfile> {
        let (ship, submarine) = match &class.params {
            ClassParams::Ship(p) => (p, false),
            ClassParams::Submarine(p) => (&p.ship, true),
            ClassParams::Torpedo(_) => return None,
        };
        let h = ship.hull;
        Some(HullProfile {
            length: h.length,
            beam: h.beam,
            draft: h.draught,
            height: if submarine {
                SUBMARINE_TOWER_HEIGHT
            } else {
                ship.mast
                    .filter(|m| m.is_finite() && *m > 0.0)
                    .unwrap_or_else(|| Self::mast_estimate(h.length))
            },
            displacement: ship.mass / 1000.0,
        })
    }

    /// Mast height estimate from the length for classes without a cfg `Mast` (stock
    /// merchants: 78 m → 20 m, 150 m → 26-29 m; a guess).
    pub fn mast_estimate(length: f64) -> f64 {
        (0.15 * length + 8.0).clamp(8.0, 45.0)
    }

    /// Freeboard estimate: deck height above the waterline (m).
    pub fn freeboard(&self) -> f64 {
        (0.45 * self.draft).max(1.5)
    }
}

/// Hull values derived once from the dimensions.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Hull {
    dims: HullProfile,
    submarine: bool,
    /// Displaced volume (m³).
    volume: f64,
    /// Floodable volume that sinks the unit (m³).
    reserve: f64,
    /// Number of compartments.
    compartments: usize,
    /// Floodable volume of one compartment (m³).
    capacity: f64,
    /// Structural hit points (charge units).
    hit_points: f64,
}

impl Hull {
    fn new(dims: HullProfile, submarine: bool) -> Self {
        let volume = dims.displacement.max(1.0) / SEA_WATER;
        let reserve_share = if submarine {
            RESERVE_SUBMARINE
        } else {
            RESERVE_SHIP
        };
        let compartments = (dims.length / COMPARTMENT_LENGTH).round().clamp(3.0, 16.0) as usize;
        Self {
            dims,
            submarine,
            volume,
            reserve: volume * reserve_share,
            compartments,
            capacity: volume * (1.0 + reserve_share) * PERMEABILITY / compartments as f64,
            hit_points: if submarine {
                HIT_POINTS_PER_SURFACE_SUBMARINE
            } else {
                HIT_POINTS_PER_SURFACE
            } * dims.displacement.max(1.0).powf(2.0 / 3.0),
        }
    }

    /// Centre of compartment `i` along the hull, from midships, positive forward (m).
    fn compartment_centre(&self, i: usize) -> f64 {
        let len = self.dims.length / self.compartments as f64;
        -self.dims.length / 2.0 + (i as f64 + 0.5) * len
    }
}

/// Phase of a lost unit's motion.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Phase {
    /// Settling until the deck is awash.
    Founder,
    /// Going down.
    Plunge,
    /// At rest on (for now) a fixed depth.
    Rest,
}

/// Motion of a lost unit; deterministic from its state at the moment of loss.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Sinking {
    phase: Phase,
    since: Tick,
    y0: f64,
    pitch0: f64,
    roll0: f64,
    trim: f64,
    list: f64,
    founder_seconds: f64,
    awash_y: f64,
    rest_y: f64,
}

#[derive(Debug, Clone, Default)]
struct Row {
    hull: Option<Hull>,
    damage: f64,
    flooded: Vec<f64>,
    inflow: Vec<f64>,
    /// Signed breach weight, positive = starboard.
    side: f64,
    broken: bool,
    sinking: Option<Sinking>,
}

impl Row {
    fn new(hull: Option<Hull>) -> Self {
        let n = hull.map_or(0, |h| h.compartments);
        Self {
            hull,
            flooded: vec![0.0; n],
            inflow: vec![0.0; n],
            ..Self::default()
        }
    }

    fn flooded_total(&self) -> f64 {
        self.flooded.iter().sum()
    }

    fn integrity(&self) -> f64 {
        let Some(h) = &self.hull else { return 1.0 };
        let structure = 1.0 - self.damage / h.hit_points;
        let buoyancy = 1.0 - self.flooded_total() / h.reserve;
        structure.min(buoyancy).clamp(0.0, 1.0)
    }
}

/// Damage table: one row per unit.
#[derive(Debug, Clone, Default)]
pub struct DamageState {
    rows: Vec<Row>,
}

impl DamageState {
    /// Adds the row of a new unit.
    pub fn on_spawn(&mut self, _id: UnitId, class: &UnitClass) {
        let submarine = matches!(class.params, ClassParams::Submarine(_));
        self.rows.push(Row::new(
            HullProfile::for_class(class).map(|d| Hull::new(d, submarine)),
        ));
    }

    /// Hull integrity 0..1: the lower of structural strength left and reserve buoyancy left.
    pub fn integrity(&self, id: UnitId) -> f64 {
        self.rows[id.index()].integrity()
    }

    /// The hull dimensions of a unit (`None` for torpedoes).
    pub fn hull(&self, id: UnitId) -> Option<HullProfile> {
        self.rows.get(id.index())?.hull.map(|h| h.dims)
    }

    /// Replaces a unit's hull dimensions (until the class data carries them; call right
    /// after spawning). Resets its damage.
    pub fn set_hull(&mut self, id: UnitId, dims: HullProfile) {
        let row = &mut self.rows[id.index()];
        let submarine = row.hull.is_some_and(|h| h.submarine);
        *row = Row::new(Some(Hull::new(dims, submarine)));
    }

    /// Flooded share of the reserve buoyancy, 0..1 (1 = lost).
    pub fn flooding(&self, id: UnitId) -> f64 {
        let row = &self.rows[id.index()];
        row.hull
            .map_or(0.0, |h| (row.flooded_total() / h.reserve).min(1.0))
    }

    /// Number of compartments and how full each is (0..1), stern first.
    pub fn compartments(&self, id: UnitId) -> Vec<f64> {
        let row = &self.rows[id.index()];
        match row.hull {
            Some(h) => row.flooded.iter().map(|f| f / h.capacity).collect(),
            None => Vec::new(),
        }
    }

    /// True once the unit is lost and its wreck is moving or resting.
    pub fn is_sinking(&self, id: UnitId) -> bool {
        self.rows[id.index()].sinking.is_some()
    }

    /// Share of the engines' speed a flooding unit can still make, 0..1 (for physics).
    pub fn speed_factor(&self, id: UnitId) -> f64 {
        1.0 - 0.7 * self.flooding(id)
    }
}

/// Effective charge of an explosion of `strength` at `distance` metres from a hull:
/// full within [`CONTACT_RADIUS`], falling with the square of the distance, zero below
/// [`MIN_EFFECT`].
pub fn explosion_effect(strength: f64, distance: f64) -> f64 {
    let d = distance.max(CONTACT_RADIUS);
    let e = strength * (CONTACT_RADIUS / d).powi(2);
    if e < MIN_EFFECT { 0.0 } else { e }
}

/// Where a point lies relative to a hull: distance to the hull box, and the nearest box
/// point's coordinates along (forward +) and across (starboard +) the hull.
fn hull_relation(body: &Body, dims: &HullProfile, point: DVec3) -> (f64, f64, f64) {
    let fwd = body.forward();
    let right = DVec3::new(body.heading.cos(), 0.0, body.heading.sin());
    let rel = point - body.position;
    let local = DVec3::new(rel.dot(fwd), rel.y, rel.dot(right));
    let clamped = DVec3::new(
        local.x.clamp(-dims.length / 2.0, dims.length / 2.0),
        local.y.clamp(-dims.draft, dims.freeboard()),
        local.z.clamp(-dims.beam / 2.0, dims.beam / 2.0),
    );
    ((local - clamped).length(), clamped.x, clamped.z)
}

/// A deterministic 64-bit hash of the seed, tick, unit and a salt (SplitMix64 finaliser).
pub(crate) fn mix(seed: u64, tick: Tick, unit: UnitId, salt: u64) -> u64 {
    fn split(mut z: u64) -> u64 {
        z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    split(seed ^ split(tick.0 ^ split(u64::from(unit.0) ^ split(salt))))
}

/// A deterministic number in [0, 1) from [`mix`].
pub(crate) fn unit_random(seed: u64, tick: Tick, unit: UnitId, salt: u64) -> f64 {
    (mix(seed, tick, unit, salt) >> 11) as f64 / (1u64 << 53) as f64
}

/// One hit to apply: target, where, effective charge, contact or not.
struct Hit {
    unit: UnitId,
    position: DVec3,
    charge: f64,
    contact: bool,
}

/// Applies this tick's hits (from the event list), flooding and sinking.
pub fn update(state: &mut SimState, events: &mut Vec<SimEvent>) {
    let tick = state.tick;
    let hits = collect_hits(state, events);
    let mut damaged: Vec<UnitId> = Vec::new();
    for (k, hit) in hits.iter().enumerate() {
        apply_hit(state, hit, k as u64);
        if !damaged.contains(&hit.unit) {
            damaged.push(hit.unit);
        }
    }
    damaged.sort();
    for unit in damaged {
        events.push(SimEvent {
            tick,
            kind: SimEventKind::Damaged {
                unit,
                integrity: state.damage.integrity(unit),
            },
        });
    }
    for id in state.ids() {
        if state.units[id.index()].alive {
            flood(state, id, events);
        } else if state.damage.rows[id.index()].sinking.is_some() {
            sink_motion(state, id);
        }
    }
}

/// Turns this tick's `TorpedoHit` and `Explosion` events into hits. A torpedo hit takes the
/// charge of the explosion at its position (within 2 m) and that explosion then spares the
/// hit unit; other units get the explosion with distance falloff.
fn collect_hits(state: &SimState, events: &[SimEvent]) -> Vec<Hit> {
    let now: Vec<&SimEventKind> = events
        .iter()
        .filter(|e| e.tick == state.tick)
        .map(|e| &e.kind)
        .collect();
    let explosions: Vec<(DVec3, f64)> = now
        .iter()
        .filter_map(|k| match k {
            SimEventKind::Explosion { position, strength } => Some((*position, *strength)),
            _ => None,
        })
        .collect();
    let mut spared: Vec<(usize, UnitId)> = Vec::new();
    let mut hits = Vec::new();
    for kind in &now {
        if let SimEventKind::TorpedoHit {
            torpedo,
            target,
            position,
        } = kind
        {
            let matched = explosions
                .iter()
                .position(|(p, _)| p.distance(*position) <= 2.0);
            let warhead = match state
                .units
                .get(torpedo.index())
                .map(|_| state.class_of(*torpedo))
            {
                Some(UnitClass {
                    params: ClassParams::Torpedo(t),
                    ..
                }) if t.impulse > 0.0 => t.impulse,
                _ => DEFAULT_TORPEDO_CHARGE,
            };
            let charge = matched.map_or(warhead, |i| explosions[i].1);
            if let Some(i) = matched {
                spared.push((i, *target));
            }
            hits.push(Hit {
                unit: *target,
                position: *position,
                charge,
                contact: true,
            });
        }
    }
    for (i, (position, strength)) in explosions.iter().enumerate() {
        for id in state.ids() {
            if !state.units[id.index()].alive || spared.contains(&(i, id)) {
                continue;
            }
            let Some(hull) = state.damage.rows[id.index()].hull else {
                continue;
            };
            let (distance, ..) = hull_relation(&state.bodies[id.index()], &hull.dims, *position);
            let charge = explosion_effect(*strength, distance);
            if charge > 0.0 {
                hits.push(Hit {
                    unit: id,
                    position: *position,
                    charge,
                    contact: distance <= CONTACT_RADIUS,
                });
            }
        }
    }
    hits
}

fn apply_hit(state: &mut SimState, hit: &Hit, salt: u64) {
    let i = hit.unit.index();
    if !state.units.get(i).is_some_and(|u| u.alive) {
        return;
    }
    let Some(hull) = state.damage.rows[i].hull else {
        return;
    };
    let body = state.bodies[i];
    let roll = unit_random(state.seed, state.tick, hit.unit, 0xDA_0000 + salt);
    let row = &mut state.damage.rows[i];
    row.damage += hit.charge;
    let (_, along, across) = hull_relation(&body, &hull.dims, hit.position);
    if hit.position.y <= BREACH_MAX_HEIGHT {
        let half = BREACH_LENGTH_PER_CBRT * hit.charge.cbrt() / 2.0;
        let inflow = REFERENCE_INFLOW * hit.charge / REFERENCE_CHARGE;
        let seg = hull.dims.length / hull.compartments as f64;
        for c in 0..hull.compartments {
            let lo = -hull.dims.length / 2.0 + c as f64 * seg;
            let overlap = ((along + half).min(lo + seg) - (along - half).max(lo)).max(0.0);
            row.inflow[c] += inflow * overlap / (2.0 * half);
        }
        row.side += across.signum() * hit.charge;
    }
    let critical = hit.contact && roll < CRITICAL_CHANCE;
    if (critical || row.damage >= hull.hit_points) && !row.broken {
        row.broken = true;
        row.damage = row.damage.max(hull.hit_points);
        for c in 0..hull.compartments {
            row.inflow[c] += hull.capacity / BROKEN_FILL_TIME;
        }
    }
}

/// Integrates flooding of a live unit, settles a flooding surface ship, and declares the
/// unit lost when its reserve buoyancy is gone.
fn flood(state: &mut SimState, id: UnitId, events: &mut Vec<SimEvent>) {
    let i = id.index();
    let row = &mut state.damage.rows[i];
    let Some(hull) = row.hull else { return };
    for c in 0..hull.compartments {
        row.flooded[c] = (row.flooded[c] + row.inflow[c] * DT).min(hull.capacity);
    }
    let total = row.flooded_total();
    if total <= 0.0 {
        return;
    }
    let d = hull.dims;
    let moment: f64 = (0..hull.compartments)
        .map(|c| row.flooded[c] * hull.compartment_centre(c))
        .sum();
    let gml = d.length * d.length / (12.0 * d.draft.max(0.5));
    let gmt = 0.08 * d.beam;
    let pitch = -(moment / (hull.volume * gml)).atan();
    let side = if row.side == 0.0 {
        0.0
    } else {
        row.side.signum()
    };
    let roll = (ASYMMETRY * total * d.beam / 2.0 * side / (hull.volume * gmt))
        .atan()
        .clamp(-MAX_LIST_AFLOAT, MAX_LIST_AFLOAT);
    let lost = total >= hull.reserve;
    let body = &mut state.bodies[i];
    if !hull.submarine {
        body.position.y = -total / (d.length * d.beam * WATERPLANE);
        body.pitch = pitch;
        body.roll = roll;
    }
    if lost {
        let r1 = unit_random(state.seed, state.tick, id, 0x51_0001);
        let r2 = unit_random(state.seed, state.tick, id, 0x51_0002);
        let trim_sign = if pitch.abs() > 1e-4 {
            pitch.signum()
        } else if r1 < 0.5 {
            -1.0
        } else {
            1.0
        };
        let list_sign = if side != 0.0 {
            side
        } else if r2 < 0.5 {
            -1.0
        } else {
            1.0
        };
        let y0 = body.position.y;
        row.sinking = Some(Sinking {
            phase: Phase::Founder,
            since: state.tick,
            y0,
            pitch0: body.pitch,
            roll0: body.roll,
            trim: trim_sign * (8.0 + 12.0 * r1).to_radians(),
            list: list_sign * (5.0 + 15.0 * r2).to_radians(),
            founder_seconds: (FOUNDER_BASE + FOUNDER_PER_TONNE * d.displacement).clamp(60.0, 600.0),
            awash_y: -(d.freeboard() + 1.0),
            rest_y: -(WRECK_REST_DEPTH.max(-y0 + 50.0)),
        });
        state.units[i].alive = false;
        events.push(SimEvent {
            tick: state.tick,
            kind: SimEventKind::Sunk { unit: id },
        });
    }
}

fn smoothstep(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Drives a lost unit's body: founder (settles to deck awash, trims and lists), plunge
/// (accelerates down to a terminal speed, trim steepens), rest.
fn sink_motion(state: &mut SimState, id: UnitId) {
    let i = id.index();
    let Some(mut s) = state.damage.rows[i].sinking else {
        return;
    };
    let body = &mut state.bodies[i];
    let t = state.tick.0.saturating_sub(s.since.0) as f64 * DT;
    body.speed *= (-DT / WRECK_SPEED_DECAY).exp();
    body.turn_rate = 0.0;
    body.position += body.forward() * body.speed * DT;
    match s.phase {
        Phase::Founder => {
            if s.y0 <= s.awash_y {
                s.phase = Phase::Plunge;
            } else {
                let k = smoothstep(t / s.founder_seconds);
                body.position.y = s.y0 + (s.awash_y - s.y0) * k;
                body.pitch = s.pitch0 + (s.trim - s.pitch0) * k;
                body.roll = s.roll0 + (s.list - s.roll0) * k;
                body.vertical_speed = 0.0;
                if t >= s.founder_seconds {
                    s.phase = Phase::Plunge;
                }
            }
        }
        Phase::Plunge => {
            body.vertical_speed =
                (body.vertical_speed - PLUNGE_ACCELERATION * DT).max(-PLUNGE_SPEED);
            body.position.y += body.vertical_speed * DT;
            let steep = (s.trim * 1.8).clamp(-40f64.to_radians(), 40f64.to_radians());
            body.pitch += (steep - body.pitch) * (DT / 20.0);
            body.roll += (s.list - body.roll) * (DT / 20.0);
            if body.position.y <= s.rest_y {
                body.position.y = s.rest_y;
                body.vertical_speed = 0.0;
                s.phase = Phase::Rest;
            }
        }
        Phase::Rest => {
            body.vertical_speed = 0.0;
            body.speed = 0.0;
        }
    }
    state.damage.rows[i].sinking = Some(s);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn falloff() {
        assert_eq!(explosion_effect(2000.0, 0.0), 2000.0);
        assert_eq!(explosion_effect(2000.0, 5.0), 2000.0);
        assert!((explosion_effect(2000.0, 10.0) - 500.0).abs() < 1e-9);
        assert_eq!(explosion_effect(100.0, 100.0), 0.0);
    }

    #[test]
    fn small_merchant_hull() {
        let h = Hull::new(
            HullProfile {
                length: 78.3,
                beam: 10.6,
                draft: 6.8,
                height: 20.1,
                displacement: 2325.0,
            },
            false,
        );
        assert_eq!(h.compartments, 5);
        // Two flooded compartments exceed the reserve buoyancy; one does not.
        assert!(h.capacity < h.reserve && 2.0 * h.capacity > h.reserve);
    }

    #[test]
    fn random_is_deterministic() {
        let a = unit_random(7, Tick(10), UnitId(3), 1);
        assert_eq!(a, unit_random(7, Tick(10), UnitId(3), 1));
        assert_ne!(a, unit_random(7, Tick(11), UnitId(3), 1));
        assert!((0.0..1.0).contains(&a));
    }
}
