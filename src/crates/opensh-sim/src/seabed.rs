//! The sea floor (`documentation/simulation/sea-floor.md`, "Sea floor"): where it is, and what a hull
//! touching it does.
//!
//! The simulation knows no terrain of its own. A [`SeabedSource`] answers the floor's depth
//! at a mission-frame point; the game fills it from the world relief, tests use
//! [`FlatSeabed`] or [`SlopedSeabed`]. Without a source (the default) there is no floor:
//! the deep ocean, everything as before.
//!
//! Each tick after physics ([`update`]), every live ship and submarine samples the floor
//! under three stations along its keel (stern, midship, bow at −0.4 L, 0, +0.4 L). The
//! samples are reused until the unit has moved or turned more than a step that grows with
//! the water under the keel (2 m in shallows, up to 200 m over the deep ocean), so the cost
//! is a few queries per unit and second. A keel below the floor is a contact:
//! - a **submarine** is lifted onto the floor (at most to the surface), stops sinking, eases
//!   its pitch onto the floor's slope and loses way by friction: it can rest on the bottom
//!   ("bottoming"). A floor rising steeply ahead (a wall) or one that would lift her above
//!   the surface stops her way towards it (aground);
//! - a **surface ship** cannot rise: her keel on the floor runs her aground; her way
//!   towards the shallower end is stopped (she can still back off).
//!
//! A new contact (after being clear of the floor by [`CLEAR_MARGIN`]) sends
//! `SeabedContact` and, when its damage figure (the energy it loses × the collision factor ÷
//! its mass, [`impact_figure`]) exceeds `collision::DAMAGE_FLOOR`, damages: a boat's hull and
//! the compartments that touch, each holed as much as it is damaged (a small blast at the
//! contact point below the waterline: it leaks by the ordinary rule and the crew mends it), then
//! (harder) the planes, rudder and screws at the touching end (`damage::seabed_hit`); a ship takes
//! a contact hit at the keel (`damage::collision_hit`: hull hit points and a hole). The thresholds
//! are guesses (`documentation/open-values.md`).
//!
//! A unit whose keel is already below the floor when it is first sampled (a ship in a
//! harbour the 1 km relief makes too shallow, a unit placed on a source set late, or one
//! that comes into play where it sailed out of play: `enter_play`) is exempt until it has
//! once been clear of the floor.

mod save;

use std::sync::Arc;

use glam::DVec2;

use crate::damage::{self, BoatSystem, SeabedBlow};
use crate::event::{SimEvent, SimEventKind};
use crate::state::{Body, ClassParams, SimState, UnitId, UnitKind};
use crate::time::DT;

/// Where the sea floor is. Implementations must be deterministic (the same answer for the
/// same point, whenever asked) and cheap; the simulation thread calls it.
pub trait SeabedSource: Send + Sync + std::fmt::Debug {
    /// Depth of the floor below sea level at mission-frame `(x, z)` in metres (positive
    /// down; negative is land above the sea). `None`: unknown (no floor there).
    fn depth_at(&self, x: f64, z: f64) -> Option<f64>;

    /// True if a port or settlement stands in the land around mission-frame `(x, z)`: the
    /// wind is held there (`weather::PORT_WIND`). `false` for a source that knows none.
    fn port_near(&self, _x: f64, _z: f64) -> bool {
        false
    }
}

/// A level floor at one depth (metres).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FlatSeabed(pub f64);

impl SeabedSource for FlatSeabed {
    fn depth_at(&self, _x: f64, _z: f64) -> Option<f64> {
        Some(self.0)
    }
}

/// A plane floor: `depth` at the frame's origin, deeper by `gradient` metres per metre
/// along +x (east) and +z (south).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SlopedSeabed {
    /// Depth at (0, 0), metres.
    pub depth: f64,
    /// Depth change per metre along x and z.
    pub gradient: DVec2,
}

impl SeabedSource for SlopedSeabed {
    fn depth_at(&self, x: f64, z: f64) -> Option<f64> {
        Some(self.depth + self.gradient.x * x + self.gradient.y * z)
    }
}

/// The damage figure of a hull striking the sea bed at `impact` m/s (stopped along the
/// floor's normal): the energy it loses (½·m·v²) × the set's collision factor ÷ its own
/// mass (`documentation/simulation/sea-floor.md`; the sea bed and land), so ½·v² ×
/// factor whatever the hull; it damages above `collision::DAMAGE_FLOOR` only.
pub fn impact_figure(impact: f64, factor: f64) -> f64 {
    0.5 * impact * impact * factor.max(0.0)
}
/// Impact speed above which a boat's planes, rudder and screws at the touching end are hit
/// (m/s). *Guess.*
pub const HARD_SPEED: f64 = 1.0;
/// Share of a submarine's sliding speed along a gentle floor that counts as impact speed.
/// *Guess* (a keel sliding on sand or mud at 7 kt scrapes about as hard as settling at
/// 1.1 m/s).
pub const SLIDE_SHARE: f64 = 0.3;
/// Share of a submarine's way that counts as impact speed when the floor stops her (aground
/// on the surface, or against a wall): the bow's free-flooding casing and the keel take
/// it along the slope. *Guess*: a surfaced Type VIIC grounding at 15 kt loses most of
/// her hit points and is breached, at 5 kt about 10 %.
pub const GROUNDING_SHARE: f64 = 0.4;
/// Floor slope (rise per metre) along the course above which the floor is a wall to a
/// submarine: her way into it stops and counts as impact speed (× [`GROUNDING_SHARE`];
/// about 14°). *Guess.*
pub const STEEP_SLOPE: f64 = 0.25;
/// Charge units per (m/s above [`HARD_SPEED`])² per (1000 t)^(2/3) of a submarine's mass
/// against the outside gear at the touching end (planes, rudder, screws). *Tuning* to two
/// bottom contacts.
pub const SUB_CHARGE: f64 = 67.0;
/// Charge units per unit of a hull's damage figure ([`impact_figure`]) against the hull (a
/// boat's touching compartments, a ship's keel). *Ours*, calibrated by damage: fitted so
/// that a VIIC settling at about 1.2 m/s keeps about 96 % hull integrity and one at about
/// 1.6 m/s 93 %.
pub const SEABED_CHARGE_PER_FIGURE: f64 = 5.0;
/// Time constant in which a hull on the floor loses its way by friction (s); the engines
/// still push against it. *Tuning* to boats creeping along the bottom:
/// 4 kn at ahead standard (5 kn diving), 5 kn at flank after a crash dive (6 kn); was a 5 s
/// *guess*.
pub const FRICTION_TIME: f64 = 20.0;
/// Rate at which a boat on the floor turns onto the floor's slope (°/s; faster than her
/// planes can pitch her, so the floor wins). *Guess.*
pub const PITCH_RATE: f64 = 5.0;
/// A submarine aground (her way stopped by the floor) pounds on it while her screws drive
/// her on ([`driven_on`]): every this many seconds (s) a hit on the touching compartments
/// ([`POUND_SHARE`]). Lying still, or backing off, she takes none. *Tuning*: a VIIC run
/// onto a beach at 10 kn reports new damage every few seconds, reads 27 % hull integrity
/// about 110 s after the impact and is lost ("destroyed by collision") 130-140 s after it.
pub const POUND_INTERVAL: f64 = 5.0;
/// Share of the hull's hit points each pounding hit takes, spread over the touching
/// compartments. *Tuning* to the same run: the hull breaks about 125 s after the impact and
/// she founders soon after (lost about 140 s after it; the 27 % at 110 s reads about 10 %
/// here, the loss time ranked first).
pub const POUND_SHARE: f64 = 0.037;
/// The speed (m/s) her screws drive at in the run the pounding is fitted to: 10 kn. A slower
/// drive pounds with the square of its speed, as the blow's energy goes; a faster one no
/// harder (*ours*).
pub const POUND_SPEED: f64 = 10.0 * crate::physics::KNOT;
/// Height above the floor that ends a contact (m): the next touch is a new contact.
pub const CLEAR_MARGIN: f64 = 0.5;
/// A keel within this of the floor is touching it (friction, held up; m).
const TOUCH: f64 = 0.05;
/// Stations along the keel, as shares of the length (stern, midship, bow).
pub const STATIONS: [f64; 3] = [-0.4, 0.0, 0.4];
/// Resampling step bounds (m) and the share of the water under the keel used as the step.
const STEP_MIN: f64 = 2.0;
const STEP_MAX: f64 = 200.0;
const STEP_SHARE: f64 = 0.25;

/// One unit's floor samples and contact state.
#[derive(Debug, Clone, Copy, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Row {
    /// Where (x, z) and on which heading the floor was last sampled.
    sampled: Option<(DVec2, f64)>,
    /// Floor depth under the stations (stern, midship, bow).
    floor: [Option<f64>; 3],
    /// Touching or within [`CLEAR_MARGIN`] of the floor since the last contact.
    contact: bool,
    /// Its way is stopped (a ship aground, a boat against a wall or in water too shallow
    /// to float her over).
    aground: bool,
    /// `None` until first sampled; `Some(true)` while exempt (below the floor at the
    /// first sample and never clear since).
    exempt: Option<bool>,
    /// Seconds a boat aground has been driven on ([`POUND_INTERVAL`]).
    aground_for: f64,
}

/// The sea floor source and the units' contact state.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct SeabedState {
    #[serde(skip)]
    source: Option<Arc<dyn SeabedSource>>,
    rows: Vec<Row>,
}

impl SeabedState {
    /// The number of per-unit rows (`crate::save` checks a load kept it).
    pub(crate) fn row_count(&self) -> usize {
        self.rows.len()
    }

    /// Adds the row of a new unit.
    pub fn on_spawn(&mut self, _id: UnitId) {
        self.rows.push(Row::default());
    }

    /// Sets (or clears) the floor source. Replacing a source: every unit samples again (and
    /// is exempt again if it is below the new floor). Giving the first one keeps the rows: a
    /// state restored from a save gets its floor back this way and goes on with its saved
    /// samples and contacts (a fresh scenario's rows are unsampled anyway).
    pub fn set_source(&mut self, source: Option<Arc<dyn SeabedSource>>) {
        let replacing = self.source.is_some();
        self.source = source;
        if replacing {
            for r in &mut self.rows {
                *r = Row::default();
            }
        }
    }

    /// True when a floor source is set.
    pub fn has_source(&self) -> bool {
        self.source.is_some()
    }

    /// True if a port or settlement stands near mission-frame `(x, z)`
    /// ([`SeabedSource::port_near`]); `false` without a source.
    pub fn port_near(&self, x: f64, z: f64) -> bool {
        self.source.as_ref().is_some_and(|s| s.port_near(x, z))
    }

    /// The floor depth at mission-frame `(x, z)` (metres, positive down), if a source knows
    /// it.
    pub fn depth_at(&self, x: f64, z: f64) -> Option<f64> {
        self.source
            .as_ref()?
            .depth_at(x, z)
            .filter(|d| d.is_finite())
    }

    /// The floor depth under the unit's midship as last sampled (metres).
    pub fn floor_under(&self, id: UnitId) -> Option<f64> {
        self.rows.get(id.index())?.floor[1]
    }

    /// True while the unit touches the floor (or has not been clear of it since).
    pub fn in_contact(&self, id: UnitId) -> bool {
        self.rows.get(id.index()).is_some_and(|r| r.contact)
    }

    /// The unit comes into play (`detail`): out of play no floor was looked at, so its
    /// next sample decides afresh whether it is exempt (below the floor there: exempt until
    /// clear once), as for a unit first seen.
    pub(crate) fn enter_play(&mut self, id: UnitId) {
        if let Some(r) = self.rows.get_mut(id.index()) {
            r.exempt = None;
        }
    }

    /// True while the unit is exempt from the floor (below it at its first sample and
    /// never clear of it since: a harbour the 1 km relief makes too shallow).
    pub fn exempt(&self, id: UnitId) -> bool {
        self.rows
            .get(id.index())
            .is_some_and(|r| r.exempt == Some(true))
    }

    /// True while the unit's way is stopped by the floor (aground).
    pub fn aground(&self, id: UnitId) -> bool {
        self.rows.get(id.index()).is_some_and(|r| r.aground)
    }
}

/// What the floor contact needs of a hull.
#[derive(Debug, Clone, Copy)]
struct Hull {
    length: f64,
    /// Keel below the reference point at zero pitch (m).
    keel: f64,
    /// Mass in tonnes.
    tonnes: f64,
    submarine: bool,
}

fn hull(state: &SimState, id: UnitId) -> Option<Hull> {
    let info = &state.units[id.index()];
    if !info.alive || !matches!(info.kind, UnitKind::Ship | UnitKind::Submarine) {
        return None;
    }
    let body = &state.bodies[id.index()];
    let h = match &state.class_of(id).params {
        ClassParams::Ship(p) => Hull {
            length: p.hull.length,
            keel: p.hull.draught,
            tonnes: p.mass / 1000.0,
            submarine: false,
        },
        ClassParams::Submarine(p) => Hull {
            length: p.ship.hull.length,
            keel: p.depths.datum(),
            tonnes: if crate::physics::SubmarineParams::surfaced(body) {
                p.ship.mass
            } else {
                p.submerged_mass.max(p.ship.mass)
            } / 1000.0,
            submarine: true,
        },
        ClassParams::Torpedo(_) | ClassParams::Aircraft(_) => return None,
    };
    (h.length > 0.0).then_some(h)
}

/// Horizontal position of station `k`.
fn station(body: &Body, length: f64, k: usize) -> DVec2 {
    let f = body.forward();
    DVec2::new(body.position.x, body.position.z) + DVec2::new(f.x, f.z) * STATIONS[k] * length
}

/// Keel depth at station `k` (pitch positive = bow up, so the bow is shallower).
fn keel_at(body: &Body, h: &Hull, k: usize) -> f64 {
    body.depth() + h.keel - STATIONS[k] * h.length * body.pitch.sin()
}

/// How far each station's keel is below the floor (m; negative = clear).
fn penetration(row: &Row, body: &Body, h: &Hull) -> [Option<f64>; 3] {
    std::array::from_fn(|k| row.floor[k].map(|f| keel_at(body, h, k) - f))
}

fn deepest(pen: &[Option<f64>; 3]) -> Option<f64> {
    pen.iter().flatten().copied().reduce(f64::max)
}

/// Water under the keel of a unit (metres; the least over its stations), from the last
/// floor samples and its current pose. `None` without a known floor under it.
pub fn depth_under_keel(state: &SimState, id: UnitId) -> Option<f64> {
    let row = state.seabed.rows.get(id.index())?;
    let h = hull(state, id)?;
    deepest(&penetration(row, &state.bodies[id.index()], &h)).map(|p| -p)
}

/// Samples the floor under the stations again when the unit has moved or turned more
/// than the step its water under the keel allows.
fn resample(state: &mut SimState, id: UnitId, h: &Hull) {
    let body = state.bodies[id.index()];
    let row = state.seabed.rows[id.index()];
    let here = DVec2::new(body.position.x, body.position.z);
    if let Some((at, heading)) = row.sampled {
        let clear = deepest(&penetration(&row, &body, h)).map_or(STEP_MAX, |p| -p);
        let step = (clear * STEP_SHARE).clamp(STEP_MIN, STEP_MAX);
        let turn = ((body.heading - heading + std::f64::consts::PI)
            .rem_euclid(std::f64::consts::TAU)
            - std::f64::consts::PI)
            .abs();
        if at.distance(here) <= step && turn * STATIONS[2] * h.length <= step {
            return;
        }
    }
    let floor = std::array::from_fn(|k| {
        let p = station(&body, h.length, k);
        state.seabed.depth_at(p.x, p.y)
    });
    let row = &mut state.seabed.rows[id.index()];
    row.floor = floor;
    row.sampled = Some((here, body.heading));
}

/// Keeps every live ship's and submarine's keel at or above the floor, and damages hulls
/// that hit it (after physics; see the module docs).
pub fn update(state: &mut SimState, events: &mut Vec<SimEvent>) {
    if state.seabed.source.is_none() {
        return;
    }
    for id in state.ids() {
        // Out of play (`detail`): no floor checks (a ship under way over shallow water is
        // in play).
        if !state.detail.full(id) {
            continue;
        }
        let Some(h) = hull(state, id).filter(|_| !state.damage.is_sinking(id)) else {
            if let Some(r) = state.seabed.rows.get_mut(id.index()) {
                r.contact = false;
                r.aground = false;
            }
            continue;
        };
        resample(state, id, &h);
        contact(state, id, &h, events);
    }
}

fn contact(state: &mut SimState, id: UnitId, h: &Hull, events: &mut Vec<SimEvent>) {
    let i = id.index();
    let mut row = state.seabed.rows[i];
    let mut body = state.bodies[i];
    let pen = penetration(&row, &body, h);
    let Some(worst) = deepest(&pen) else {
        row.contact = false;
        row.aground = false;
        state.seabed.rows[i] = row;
        return;
    };
    // Exempt from the first sample until clear once.
    let exempt = *row.exempt.get_or_insert(worst > 0.0);
    if exempt {
        if worst < 0.0 {
            row.exempt = Some(false);
        }
        state.seabed.rows[i] = row;
        return;
    }
    if worst < -TOUCH {
        if worst < -CLEAR_MARGIN {
            row.contact = false;
        }
        row.aground = false;
        row.aground_for = 0.0;
        state.seabed.rows[i] = row;
        return;
    }
    // Floor slope along the course: rise per metre ahead (shallower at the bow > 0).
    let slope = match (row.floor[0], row.floor[2]) {
        (Some(s), Some(b)) => (s - b) / ((STATIONS[2] - STATIONS[0]) * h.length),
        _ => 0.0,
    };
    let (u, w) = (body.speed, body.vertical_speed);
    let ahead = pen[2].unwrap_or(f64::MIN) >= pen[0].unwrap_or(f64::MIN);
    // Ships and surfaced boats cannot rise off the floor: aground (they keep their trim).
    let surfaced = h.submarine && crate::physics::SubmarineParams::surfaced(&body);
    let rate = state.physics.pitch_rate(id);
    let (aground, wall) = settle(&row, &mut body, h, &pen, (slope, u, rate), surfaced);
    let stopped = aground || wall;
    if stopped {
        // No way towards the shallower end; she can back off.
        body.speed = if ahead {
            body.speed.min(0.0)
        } else {
            body.speed.max(0.0)
        };
        body.turn_rate *= (-DT / FRICTION_TIME).exp();
    }
    body.speed *= (-DT / FRICTION_TIME).exp();
    let impact = if !h.submarine {
        u.abs()
    } else if stopped {
        (-w).max(0.0).hypot(GROUNDING_SHARE * u.abs())
    } else {
        ((-w).max(0.0) + (u * slope).max(0.0)).hypot(SLIDE_SHARE * u.abs())
    };
    let new = !row.contact;
    row.contact = true;
    row.aground = stopped;
    let touching: Vec<usize> = (0..3)
        .filter(|&k| pen[k].is_some_and(|p| p >= worst - 0.3))
        .collect();
    let driven = if h.submarine && stopped && !new {
        driven_on(state, id, ahead)
    } else {
        0.0
    };
    let pound = if driven > 0.0 {
        row.aground_for += DT;
        row.aground_for >= POUND_INTERVAL
    } else {
        row.aground_for = 0.0;
        false
    };
    if pound {
        row.aground_for -= POUND_INTERVAL;
    }
    state.bodies[i] = body;
    state.seabed.rows[i] = row;
    if pound && !touching.is_empty() {
        pound_hit(state, id, &touching, driven, events);
    }
    if !new {
        return;
    }
    let figure = impact_figure(impact, state.collisions.factor);
    let damaged = figure > crate::collision::DAMAGE_FLOOR && !touching.is_empty();
    events.push(SimEvent {
        tick: state.tick,
        kind: SimEventKind::SeabedContact {
            unit: id,
            speed: impact,
            damaged,
        },
    });
    if damaged {
        strike(state, id, h, impact, &touching, events);
    }
}

/// [`contact`] for a hull touching the floor: a submerged boat settling pivots onto the
/// floor's `slope` (rise per metre ahead; `u` her speed at the start of the tick) and is
/// lifted onto it, unless her own moments lift the bow from it (`rate`, the physics' pitch
/// rate, rad/s, + = bow up); a surfaced boat does not sink into it. Whether she is aground
/// and whether she runs into a wall of the floor.
fn settle(
    row: &Row,
    body: &mut Body,
    h: &Hull,
    pen: &[Option<f64>; 3],
    (slope, u, rate): (f64, f64, f64),
    surfaced: bool,
) -> (bool, bool) {
    let mut aground = !h.submarine || surfaced;
    let mut wall = false;
    if h.submarine && !surfaced {
        // Settling (not rising): pivot on the touching station onto the floor's slope (its
        // keel stays where it is), no steeper than her crash-dive angle. Rising off the
        // bottom (the planes or the tanks lifting her) she keeps the angle physics gives
        // her: pivoting her back onto the floor every tick would hold her down there
        // (bow-up her stern is the end that touches). Nor does the floor hold her bow down
        // while her own moments lift it (the floor only pushes up: a bow the planes raise
        // pivots on the stern, and she can climb off a heavy start; *ours*). Then lift the
        // keel onto the floor (not above the surface).
        let steepest = crate::physics::vertical::ORDERED_PITCH;
        let target = slope.atan().clamp(-steepest, steepest);
        let bow_lifting = rate > 0.0 && body.pitch >= target;
        if body.vertical_speed <= 0.0 && !bow_lifting {
            let pivot = (0..3)
                .filter(|&k| pen[k].is_some())
                .max_by(|&a, &b| {
                    pen[a]
                        .unwrap_or(f64::MIN)
                        .total_cmp(&pen[b].unwrap_or(f64::MIN))
                })
                .unwrap_or(1);
            let before = keel_at(body, h, pivot);
            let turn = PITCH_RATE.to_radians() * DT;
            body.pitch += (target - body.pitch).clamp(-turn, turn);
            body.position.y += keel_at(body, h, pivot) - before;
        }
        let lift = deepest(&penetration(row, body, h)).unwrap_or(0.0).max(0.0);
        let top = body.position.y.max(0.0);
        let y = body.position.y + lift;
        if y > top {
            aground = true;
        }
        body.position.y = y.min(top);
        body.vertical_speed = body.vertical_speed.max(0.0);
        wall = slope.abs() > STEEP_SLOPE && u * slope > 0.0;
    } else if surfaced {
        body.vertical_speed = body.vertical_speed.max(0.0);
    }
    (aground, wall)
}

/// How hard boat `id`'s screws drive her onto the floor at her bow (`ahead`) or her stern,
/// as a share (0..1) of the pounding at [`POUND_SPEED`]: their revolutions' speed squared;
/// 0 with the shafts standing or turning her off.
fn driven_on(state: &SimState, id: UnitId, ahead: bool) -> f64 {
    let ClassParams::Submarine(p) = &state.class_of(id).params else {
        return 0.0;
    };
    let diesels = state.physics.diesels_running(id);
    let top = if diesels {
        p.ship.max_speed()
    } else {
        p.electric.max_speed
    };
    let rated = p.rated_rpm(diesels);
    if rated <= 0.0 {
        return 0.0;
    }
    let speed = top * state.physics.shaft_rpm(id) / rated;
    let onto = if ahead { speed } else { -speed };
    (onto.max(0.0) / POUND_SPEED).powi(2).min(1.0)
}

/// One pounding hit of a boat aground ([`POUND_INTERVAL`]) on the `touching` stations, her
/// screws driving her on with the share `driven` ([`driven_on`]).
fn pound_hit(
    state: &mut SimState,
    id: UnitId,
    touching: &[usize],
    driven: f64,
    events: &mut Vec<SimEvent>,
) {
    let charge = POUND_SHARE * driven * state.damage.hull_hit_points(id);
    let n = touching.len() as f64;
    let compartments = damage::BOAT_COMPARTMENTS.len();
    for &k in touching {
        let blow = SeabedBlow {
            compartment: station_compartment(state, id, k, compartments),
            structure: charge / n,
            ..SeabedBlow::default()
        };
        damage::seabed_hit(state, id, &blow, events);
    }
    events.push(SimEvent {
        tick: state.tick,
        kind: SimEventKind::Damaged {
            unit: id,
            integrity: state.damage.integrity(id),
        },
    });
}

/// The boat compartment under keel station `k`: the one the boat's layout puts there
/// (`damage::DamageState::compartment_spans`), else of `compartments` equal ones, stern
/// first.
fn station_compartment(state: &SimState, id: UnitId, k: usize, compartments: usize) -> usize {
    state
        .damage
        .compartment_at_share(id, STATIONS[k])
        .unwrap_or_else(|| {
            (((STATIONS[k] + 0.5) * compartments as f64).floor() as usize).min(compartments - 1)
        })
}

/// Damage of a new contact at `impact` m/s (its figure above `collision::DAMAGE_FLOOR`) on
/// the `touching` stations: [`SEABED_CHARGE_PER_FIGURE`] × its figure, piercing (the hull's
/// armour never stops it), shared by the stations.
fn strike(
    state: &mut SimState,
    id: UnitId,
    h: &Hull,
    impact: f64,
    touching: &[usize],
    events: &mut Vec<SimEvent>,
) {
    let scale = (h.tonnes / 1000.0).max(0.0).powf(2.0 / 3.0);
    let n = touching.len() as f64;
    let body = state.bodies[id.index()];
    let charge = SEABED_CHARGE_PER_FIGURE * impact_figure(impact, state.collisions.factor);
    if h.submarine {
        let hard = (impact - HARD_SPEED).max(0.0);
        let compartments = damage::BOAT_COMPARTMENTS.len();
        for &k in touching {
            let c = station_compartment(state, id, k, compartments);
            let systems: &[BoatSystem] = match k {
                0 => &[
                    BoatSystem::SternPlanes,
                    BoatSystem::Rudder,
                    BoatSystem::Propellers,
                ],
                2 => &[BoatSystem::BowPlanes],
                _ => &[],
            };
            let blow = SeabedBlow {
                compartment: c,
                structure: charge / n,
                systems,
                external: SUB_CHARGE * hard * hard * scale,
            };
            damage::seabed_hit(state, id, &blow, events);
        }
        events.push(SimEvent {
            tick: state.tick,
            kind: SimEventKind::Damaged {
                unit: id,
                integrity: state.damage.integrity(id),
            },
        });
    } else {
        for (j, &k) in touching.iter().enumerate() {
            let p = station(&body, h.length, k);
            let point = glam::DVec3::new(p.x, -keel_at(&body, h, k), p.y);
            damage::collision_hit(
                state,
                id,
                point,
                charge / n,
                crate::rng::Stream::GroundingHit.salt() + j as u64,
                events,
            );
        }
    }
}
