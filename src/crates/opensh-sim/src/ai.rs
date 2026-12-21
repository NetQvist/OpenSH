//! AI helmsmen (owner: mission; design in `documentation/simulation/README.md`, "AI").
//!
//! A helmsman steers one AI unit along a [`Route`]: it gives course and speed orders
//! through the normal [`Order`] path (exactly like the player), so physics treats AI and
//! player units alike. Orders are only emitted when they change. Everything is a pure
//! function of the state, the tick and [`SimState::seed`], so runs are deterministic.
//!
//! Torpedo dodges ([`update`], [`dodge_orders`]): every AI ship whose lookouts see a torpedo
//! heading for her (`weapons::wake`) puts the rudder hard over away from it at full speed
//! until it has passed or stopped, convoy members and hunting escorts included: while the
//! dodge lasts their helm is hers, and the course and speed the convoy or the escort AI
//! wants are given back when it ends (*reference*).
//!
//! Alarm ([`alarm`]): a ship that is attacked (shells fired at it, a hit, an explosion
//! close by; not a torpedo launch alone) stays alerted, and so does an armed merchant
//! that sees a surfaced hostile boat within its guns' reach; an alerted merchant runs at
//! flank speed and opens fire with any guns it has (`guns`). Damage also takes a ship out
//! of her formation (`convoy::leave_damaged`). With the `merchant_flight` switch (OpenSH's own,
//! off in Faithful) an alerted unarmed merchant (not in a convoy) also turns away: it
//! steers straight away from the threat it knows (the boat in sight, the gun that fired at
//! it, an explosion) to [`FLEE_RANGE`] and zig-zags ([`ZigZag::evasive`]); the observer's
//! rule of thumb (the observer, 2026-12-12, from play): unarmed merchants almost always
//! turn away, run and zig-zag rather than come at the boat (no ship turns in to ram,
//! `ram`). Without it she keeps her route. Observed by an
//! agent playing the original stock game (2026-12-12): a stopped armed merchant went from
//! 0 to 7 kn within 60 s and its deck gun opened fire; in later runs a stopped armed merchant 900 m from the surfaced boat reported "Enemy
//! ship engaging us" at the mission start, before any shot, got under way at once (6–7 kn,
//! 1099 m after about 85 s) and fired within seconds.

pub mod boats;
pub mod kinds;
pub mod manual;
mod save;

use glam::DVec3;
use opensh_core::angle::angle_diff;

use crate::command::{Command, EngineOrder, Order};
use crate::event::{SimEvent, SimEventKind};
use crate::fidelity::Switch;
use crate::physics::Telegraph;
use crate::scratch::{fill_live, refill};
use crate::sensors::acoustic::hostile;
use crate::state::{Body, ClassParams, SimState, UnitClass, UnitId, UnitKind};
use crate::time::{TICKS_PER_SECOND, Tick};

/// Default distance in metres at which a waypoint counts as reached.
pub const DEFAULT_ARRIVAL_RADIUS: f64 = 250.0;
/// A waypoint abaft the beam and closer than this many arrival radii also counts as
/// reached, so a unit whose turning circle is larger than the radius does not circle it.
const OVERSHOOT_FACTOR: f64 = 4.0;
/// Course changes smaller than this (radians, about 0.1 degree) are not re-ordered.
const COURSE_EPSILON: f64 = 0.1_f64 * std::f64::consts::PI / 180.0;
/// Speeds below this (m/s) mean "stop".
const STOP_SPEED: f64 = 0.05;
/// An explosion within this distance of a ship alerts it (m). *Guess* (as `attention`).
pub const ALARM_EXPLOSION_RANGE: f64 = 2000.0;
/// With the `merchant_flight` switch, an alerted unarmed merchant runs straight away from
/// the threat it knows (the boat in sight, the gun that fired at it, an explosion) until it
/// is this far from it (m), then goes back to its route. *Guess* (the observer, 2026-12-12,
/// from play: unarmed merchants almost always turn away, run and zig-zag).
pub const FLEE_RANGE: f64 = 10_000.0;
/// An explosion closer than this many hull lengths is the ship's own hit: it gives no
/// direction to run from. *Guess.*
const OWN_HIT_LENGTHS: f64 = 0.75;
/// A ship listing more than this share of her deck edge's angle does not dodge torpedoes
/// ([`may_dodge`]; *ours*: the hard-over turn heels her outward, half the time onto her list).
pub const DODGE_LIST_SHARE: f64 = 0.5;
/// The zig-zag legs of a running merchant are offset by this much per unit index (s), so
/// two ships do not turn together. *Guess.*
const ZIG_PHASE: f64 = 37.0;
/// A running merchant's zig-zag leg lasts at least this many times the swing from one leg
/// to the other at her own hard-over turn rate at top speed (*ours*: hard over she loses
/// about half her way, and with it half her rate, so the swing takes about twice that; the
/// rest of the leg she runs straight and gathers way again, rather than spend every leg
/// turning).
const ZIG_SWING_SHARE: f64 = 4.0;
/// A helmsman whose ship the collision avoidance has had follow a coast (`avoid`, coast
/// routing) and who has come no nearer her waypoint (by the route's arrival radius) for this
/// long takes the next waypoint (s; tunable `ai.coast_progress_time`). *Guess* (long enough
/// to round a headland some kilometres out, short enough that a closed bay is given up).
pub const COAST_PROGRESS_TIME: f64 = 1200.0;

/// Ahead telegraph positions an AI helmsman chooses from.
const AHEAD: [EngineOrder; 5] = [
    EngineOrder::Slow,
    EngineOrder::OneThird,
    EngineOrder::Standard,
    EngineOrder::Full,
    EngineOrder::Flank,
];

/// One waypoint of a route.
#[derive(Debug, Clone, Copy, PartialEq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Waypoint {
    /// Position in the mission frame (metres; `y` is ignored).
    pub position: DVec3,
    /// Speed from this waypoint on, m/s (`None` = keep the current speed).
    pub speed: Option<f64>,
    /// On arrival, jump back to this waypoint index (0-based) with a probability.
    pub jump: Option<Jump>,
}

impl Waypoint {
    /// A waypoint with a speed and no jump.
    pub fn new(position: DVec3, speed: f64) -> Self {
        Self {
            position,
            speed: Some(speed),
            jump: None,
        }
    }
}

/// A conditional jump back along the route (the mission files' `Loop`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Jump {
    /// Target waypoint index (0-based).
    pub to: usize,
    /// Chance in percent (0..=100).
    pub probability: u8,
}

/// What a helmsman does after the last waypoint.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum PathEnd {
    /// Keep the last course and speed.
    #[default]
    Hold,
    /// Stop the engines.
    Stop,
    /// Start again at the first waypoint.
    Loop,
}

/// One leg of a zig-zag pattern.
#[derive(Debug, Clone, Copy, PartialEq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct ZigLeg {
    /// Offset from the base course, radians (positive = to starboard).
    pub offset: f64,
    /// Duration in seconds.
    pub seconds: f64,
}

/// A zig-zag pattern: legs repeated in order around the course to the next waypoint.
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct ZigZag {
    /// The legs (an empty list or a zero total duration means no zig-zag).
    pub legs: Vec<ZigLeg>,
}

impl ZigZag {
    /// An alerted merchant's evasive zig-zag: 30 degrees to either side, 2 minutes per
    /// leg, longer for a hull that turns slowly ([`evasive_legs`]). *Guess*: the data has
    /// no evasion parameters (no zig-zag, evasion or crew values for merchants in the
    /// `.cfg` files of stock, OAE or GWX); the observer's rule of thumb (2026-12-12, from
    /// play): unarmed merchants run and zig-zag.
    pub fn evasive(hull: Option<&crate::physics::ShipParams>) -> Self {
        Self {
            legs: evasive_legs(hull).to_vec(),
        }
    }

    /// A simple symmetric pattern: 30 degrees to either side, 4 minutes per leg.
    pub fn standard() -> Self {
        let offset = 30.0_f64.to_radians();
        Self {
            legs: vec![
                ZigLeg {
                    offset,
                    seconds: 240.0,
                },
                ZigLeg {
                    offset: -offset,
                    seconds: 240.0,
                },
            ],
        }
    }

    /// The course offset `elapsed` seconds into the pattern.
    pub fn offset_at(&self, elapsed: f64) -> f64 {
        legs_offset_at(&self.legs, elapsed)
    }
}

/// The legs of [`ZigZag::evasive`] for `hull` (none: the base legs): each 2 minutes, or
/// [`ZIG_SWING_SHARE`] × the time her own hard-over turn at top speed takes to swing from
/// one leg to the other (`physics::handling::HullSteer`), whichever is longer.
fn evasive_legs(hull: Option<&crate::physics::ShipParams>) -> [ZigLeg; 2] {
    use crate::physics::handling::{HullSteer, SHIP_MAX_RUDDER};
    let offset = 30.0_f64.to_radians();
    let rate = hull.map_or(0.0, |p| {
        HullSteer::of_ship(p)
            .steady_rate(SHIP_MAX_RUDDER, p.max_speed())
            .abs()
    });
    let swing = if rate > 0.0 {
        ZIG_SWING_SHARE * 2.0 * offset / rate
    } else {
        0.0
    };
    let seconds = swing.max(120.0);
    [
        ZigLeg { offset, seconds },
        ZigLeg {
            offset: -offset,
            seconds,
        },
    ]
}

/// [`ZigZag::offset_at`] of a list of legs.
fn legs_offset_at(legs: &[ZigLeg], elapsed: f64) -> f64 {
    let period: f64 = legs.iter().map(|l| l.seconds.max(0.0)).sum();
    if period.is_nan() || period <= 0.0 {
        return 0.0;
    }
    let mut t = elapsed.max(0.0).rem_euclid(period);
    for leg in legs {
        let len = leg.seconds.max(0.0);
        if t < len {
            return leg.offset;
        }
        t -= len;
    }
    legs.last().map_or(0.0, |l| l.offset)
}

/// What a helmsman follows.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Route {
    /// Waypoints in order (may be empty: then the unit holds its course).
    pub waypoints: Vec<Waypoint>,
    /// Speed towards the first waypoint, m/s.
    pub initial_speed: f64,
    /// Behaviour after the last waypoint.
    pub end: PathEnd,
    /// Arrival radius in metres.
    pub arrival_radius: f64,
    /// Optional zig-zag around the course to the next waypoint.
    pub zigzag: Option<ZigZag>,
    /// Depth to keep (metres, submarines), if any.
    pub depth: Option<f64>,
}

impl Route {
    /// A route with defaults: hold at the end, default arrival radius, no zig-zag.
    pub fn new(waypoints: Vec<Waypoint>, initial_speed: f64) -> Self {
        Self {
            waypoints,
            initial_speed,
            end: PathEnd::Hold,
            arrival_radius: DEFAULT_ARRIVAL_RADIUS,
            zigzag: None,
            depth: None,
        }
    }
}

/// A helmsman's progress along its route.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Helmsman {
    /// The route.
    pub route: Route,
    /// Index of the waypoint steered for.
    pub next: usize,
    /// True once the route has ended (`Hold` or `Stop`).
    pub finished: bool,
    /// Speed of the current leg, m/s.
    pub leg_speed: f64,
    /// Waypoints reached so far.
    pub reached: u32,
    started: Option<Tick>,
    hold_course: Option<f64>,
    last_course: Option<f64>,
    last_speed: Option<f64>,
    depth_ordered: bool,
    /// The escort AI steers the unit for now (`asw`); orders resume afterwards.
    suspended: bool,
    /// The rudder side held hard over while dodging a torpedo (not saved: a resumed game
    /// orders it again).
    #[serde(skip)]
    dodging: Option<f64>,
    /// The nearest she has come to the waypoint steered for (m) and when ([`coast_rule`]).
    #[serde(default)]
    best: Option<f64>,
    #[serde(default)]
    best_at: Option<Tick>,
    /// She has followed a coast since then.
    #[serde(default)]
    coasted: bool,
}

impl Helmsman {
    fn new(route: Route) -> Self {
        Self {
            leg_speed: route.initial_speed,
            route,
            next: 0,
            finished: false,
            reached: 0,
            started: None,
            hold_course: None,
            last_course: None,
            last_speed: None,
            depth_ordered: false,
            suspended: false,
            dodging: None,
            best: None,
            best_at: None,
            coasted: false,
        }
    }

    /// The waypoint this helmsman steers for now (`None`: the route has ended, or another AI
    /// steers the unit).
    pub fn target(&self) -> Option<DVec3> {
        if self.finished || self.suspended {
            return None;
        }
        self.route.waypoints.get(self.next).map(|w| w.position)
    }

    /// Takes the next waypoint after the one steered for (at index `self.next`): its speed
    /// holds from here on, its jump is rolled, and past the last the route ends as it says.
    fn pass(&mut self, seed: u64, tick: Tick, id: UnitId, heading: f64) {
        let count = self.route.waypoints.len();
        let wp = self.route.waypoints[self.next];
        if let Some(speed) = wp.speed {
            self.leg_speed = speed;
        }
        let jump = wp
            .jump
            .filter(|j| j.to < count && roll_percent(seed, tick, id, self.next) < j.probability);
        self.next = match jump {
            Some(j) => j.to,
            None => self.next + 1,
        };
        self.best = None;
        self.coasted = false;
        if self.next >= count {
            match self.route.end {
                PathEnd::Loop if count > 0 => self.next = 0,
                PathEnd::Stop => {
                    self.finished = true;
                    self.leg_speed = 0.0;
                }
                _ => {
                    self.finished = true;
                    self.hold_course = Some(self.last_course.unwrap_or(heading));
                }
            }
        }
    }
}

/// One ship's torpedo dodge under way ([`update`] keeps the table, the helmsman or
/// [`dodge_orders`] steers it).
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(crate) struct Dodge {
    /// The ship.
    unit: UnitId,
    /// The torpedo she dodges.
    torpedo: UnitId,
    /// The rudder side held hard over (±1), fixed for the whole dodge.
    side: f64,
    /// Her full speed (m/s, negative astern); `None`: she keeps her speed.
    full: Option<f64>,
    /// The torpedo has passed or stopped: [`dodge_orders`] gives back what was wanted and
    /// the next tick drops the row.
    ended: bool,
    /// The convoy or the escort AI steers her: [`dodge_orders`] holds her helm.
    held: bool,
    /// What they want meanwhile (a course, or a rudder while spiralling) and their speed,
    /// given back when the dodge ends.
    wish_course: Option<f64>,
    wish_rudder: Option<f64>,
    wish_speed: Option<f64>,
    /// The rudder and the speed [`dodge_orders`] has ordered.
    rudder_given: bool,
    speed_given: Option<f64>,
}

impl Default for Dodge {
    fn default() -> Self {
        Self {
            unit: UnitId(0),
            torpedo: UnitId(0),
            side: 1.0,
            full: None,
            ended: false,
            held: false,
            wish_course: None,
            wish_rudder: None,
            wish_speed: None,
            rudder_given: false,
            speed_given: None,
        }
    }
}

/// AI table: one row per unit (`None` = not AI-controlled).
#[derive(Debug, Clone, Default)]
pub struct AiState {
    rows: Vec<Option<Helmsman>>,
    /// The torpedo dodges under way, in unit order (few at a time).
    pub(crate) dodges: Vec<Dodge>,
    /// When each unit was alerted ([`alarm`]); `None` = not yet.
    alerted: Vec<Option<Tick>>,
    /// Where an alerted unit last knew its threat to be (the boat in sight, the gun that
    /// fired, an explosion); an unarmed merchant runs from it.
    threat: Vec<Option<DVec3>>,
    /// The AI U-boats' tactics: evading, shadowing, attacking ([`boats`]).
    pub boats: boats::BoatsState,
    /// Helm overrides (`manual`; the headless script's `order`), one row per unit.
    manual: Vec<Option<manual::Manual>>,
}

impl AiState {
    /// Adds the row of a new unit.
    pub fn on_spawn(&mut self, _id: UnitId, _class: &UnitClass) {
        self.rows.push(None);
        self.alerted.push(None);
        self.threat.push(None);
        self.manual.push(None);
    }

    /// A unit taken out of the scenario for good (`SimState::release_unit`): its helmsman
    /// and route are freed (only live units are steered); its alert stays.
    pub(crate) fn release(&mut self, id: UnitId) {
        if let Some(r) = self.rows.get_mut(id.index()) {
            *r = None;
        }
        self.set_manual(id, None);
        self.dodges.retain(|d| d.unit != id);
    }

    /// The rudder side (±1) a ship holds hard over dodging a torpedo, while she does.
    pub fn dodging(&self, id: UnitId) -> Option<f64> {
        self.dodges
            .iter()
            .find(|d| d.unit == id && !d.ended)
            .map(|d| d.side)
    }

    /// Where an alerted unit last knew its threat to be.
    pub fn threat(&self, id: UnitId) -> Option<DVec3> {
        self.threat.get(id.index()).copied().flatten()
    }

    /// Whether a unit has been attacked ([`alarm`]): merchants then run and use their
    /// guns.
    pub fn alerted(&self, id: UnitId) -> bool {
        self.alerted.get(id.index()).is_some_and(Option::is_some)
    }

    /// Since when a unit is alerted.
    pub fn alerted_since(&self, id: UnitId) -> Option<Tick> {
        self.alerted.get(id.index()).copied().flatten()
    }

    /// Alerts a unit (scripts and tests; [`alarm`] does it from the tick's events).
    pub fn alert(&mut self, id: UnitId, tick: Tick) {
        if let Some(a) = self.alerted.get_mut(id.index())
            && a.is_none()
        {
            *a = Some(tick);
        }
    }

    /// Alerts a unit and tells it where its threat is (the headless script's `alarm` for
    /// ships that are no escorts: an unarmed merchant runs from it).
    pub fn alert_at(&mut self, id: UnitId, tick: Tick, threat: DVec3) {
        self.alert(id, tick);
        if let Some(t) = self.threat.get_mut(id.index()) {
            *t = Some(threat);
        }
    }

    /// Puts a unit under AI control with a route (replaces any previous one).
    pub fn set_route(&mut self, id: UnitId, route: Route) {
        self.set_route_at(id, route, 0);
    }

    /// [`Self::set_route`] steering for waypoint `next` first (a unit already under way
    /// along its route; past the end: the route has ended and holds its course).
    pub fn set_route_at(&mut self, id: UnitId, route: Route, next: usize) {
        if let Some(row) = self.rows.get_mut(id.index()) {
            let mut h = Helmsman::new(route);
            h.next = next.min(h.route.waypoints.len());
            *row = Some(h);
        }
    }

    /// Releases a unit from AI control.
    pub fn clear(&mut self, id: UnitId) {
        if let Some(row) = self.rows.get_mut(id.index()) {
            *row = None;
        }
    }

    /// Makes a unit's helmsman give its course and speed again (after the escort AI
    /// steered the unit; `asw`).
    pub fn resume(&mut self, id: UnitId) {
        if let Some(Some(h)) = self.rows.get_mut(id.index())
            && (h.last_course.is_some() || h.last_speed.is_some())
            && h.suspended
        {
            h.last_course = None;
            h.last_speed = None;
            h.suspended = false;
        }
    }

    /// The helmsman of a unit, if AI-controlled.
    pub fn helmsman(&self, id: UnitId) -> Option<&Helmsman> {
        self.rows.get(id.index()).and_then(Option::as_ref)
    }
}

pub use opensh_core::angle::bearing_of;

/// The ahead telegraph order whose nominal speed (`fraction × max_speed` from the class's
/// table) is nearest `speed`; `Stop` for (near) zero or an unknown maximum.
pub fn telegraph_for_speed(speed: f64, max_speed: f64, table: &Telegraph) -> EngineOrder {
    if speed.is_nan() || speed <= STOP_SPEED || max_speed.is_nan() || max_speed <= 0.0 {
        return EngineOrder::Stop;
    }
    let fraction = speed / max_speed;
    let error = |o: EngineOrder| (table.fraction(o) - fraction).abs();
    AHEAD.into_iter().fold(
        AHEAD[0],
        |best, o| if error(o) < error(best) { o } else { best },
    )
}

/// True for classes a helmsman can steer (ships and submarines).
fn steerable(class: &UnitClass) -> bool {
    matches!(
        class.params,
        ClassParams::Ship(_) | ClassParams::Submarine(_)
    )
}

/// A deterministic roll in `0..100` from the seed, tick, unit and waypoint (SplitMix64).
fn roll_percent(seed: u64, tick: Tick, unit: UnitId, waypoint: usize) -> u8 {
    let z = opensh_core::rng::finalize(
        seed ^ tick.0.wrapping_mul(opensh_core::rng::GOLDEN)
            ^ u64::from(unit.0).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)
            ^ (waypoint as u64).wrapping_mul(0x1656_67B1_9E37_79F9),
    );
    (z % 100) as u8
}

/// How a unit's lookouts dodge the nearest torpedo they see heading for the hull
/// (`weapons::wake`), if any: the rudder hard over away from it (the side, ±1) and full
/// speed, ahead or astern as the ship was going (twoteam/ai_escorts_spec_two_team.md 6.3
/// (A)). Full is the class telegraph's Ahead Full (*data*); a ship without one keeps its
/// speed.
/// `running`: the running torpedoes lookouts can see (`weapons::wake::fill_running`).
fn start_dodge(state: &SimState, id: UnitId, running: &[UnitId]) -> Option<Dodge> {
    let body = state.bodies.get(id.index())?;
    let w = crate::weapons::wake::nearest_threat_among(state, id, running)?;
    let side =
        crate::weapons::wake::dodge_side(body.heading, bearing_of(w.position - body.position));
    let full = match &state.class_of(id).params {
        ClassParams::Ship(p) => {
            let f = p.telegraph.fraction(crate::command::EngineOrder::Full) * p.max_speed();
            Some(if body.speed < 0.0 { -f } else { f })
        }
        _ => None,
    };
    Some(Dodge {
        unit: id,
        torpedo: w.torpedo,
        side,
        full,
        ..Dodge::default()
    })
}

/// Whether unit `id` dodges torpedoes this tick: a live AI ship (or a boat on a helmsman's
/// route) that a helmsman, the convoy or the escort AI steers, not docked, not out of the
/// fight (`dropped`), not under the AI U-boats' tactics, and not listing more than
/// [`DODGE_LIST_SHARE`] of her deck edge's angle (a hard-over turn's outward heel on top
/// could capsize her; the AI never capsizes its own ship), and not while collision
/// avoidance steers her (`avoid::AvoidState::active`: the next tick ends her dodge, and
/// [`dodge_orders`] gives back its wishes before the row goes).
fn may_dodge(state: &SimState, id: UnitId, dropped: &[bool]) -> bool {
    let i = id.index();
    state
        .units
        .get(i)
        .is_some_and(|u| u.alive && !u.player && !u.docked)
        && !dropped.get(i).copied().unwrap_or(false)
        && state
            .damage
            .list_share(id)
            .is_none_or(|share| share <= DODGE_LIST_SHARE)
        && !state.avoid.active(id)
        && !state.ai.boats.controls(id)
        && (state.ai.rows.get(i).is_some_and(Option::is_some)
            || state.convoy.steers(id)
            || state.asw.controls(id))
}

/// Keeps the dodge table (`AiState::dodges`): the rows that ended last tick go; a dodge ends
/// once its torpedo has passed or stopped (`wake::still_closing`) or the ship may no longer
/// dodge ([`may_dodge`]); a ship not dodging starts on the nearest torpedo she sees heading
/// for her ([`start_dodge`]; only while one a lookout can see runs, `running`). One
/// torpedo at a time: the next is taken once the dodge ends.
fn update_dodges(state: &mut SimState, running: &[UnitId], dropped: &[bool]) {
    if running.is_empty() && state.ai.dodges.is_empty() {
        return;
    }
    let mut dodges = std::mem::take(&mut state.ai.dodges);
    dodges.retain(|d| !d.ended);
    for d in &mut dodges {
        if !may_dodge(state, d.unit, dropped)
            || !crate::weapons::wake::still_closing(state, d.unit, d.torpedo)
        {
            d.ended = true;
        }
    }
    if !running.is_empty() {
        let n = dodges.len();
        for id in state.live_ids() {
            if dodges[..n].iter().any(|d| d.unit == id) || !may_dodge(state, id, dropped) {
                continue;
            }
            if let Some(d) = start_dodge(state, id, running) {
                dodges.push(d);
            }
        }
        dodges.sort_by_key(|d| d.unit);
    }
    state.ai.dodges = dodges;
}

/// Appends the orders AI-controlled units give this tick.
pub fn update(state: &mut SimState, orders: &mut Vec<Order>, _events: &mut Vec<SimEvent>) {
    // The AI U-boats' tactics take their boats from the helmsmen first.
    boats::update(state, orders);
    let mut scratch = std::mem::take(&mut state.scratch.ai);
    let AiScratch {
        evasions,
        runners,
        dropped,
        fixed,
        running,
        subs,
        coasts,
        ..
    } = &mut scratch;
    fixed.clear();
    // Every value below is the "nothing" for a unit not alive, and a unit alive is never
    // removed: only the live rows are worked out.
    let n = state.ai.rows.len();
    // Ships out of the fight (twoteam/ai_escorts_spec_two_team.md 8.2 (A)) stop and steer
    // no more.
    fill_live(
        dropped,
        n,
        false,
        state.live_ids().filter(|id| id.index() < n),
        |id| crate::asw::dropped_out(state, id),
    );
    // Torpedo wakes seen heading for a hull: that ship turns hard away at full speed until
    // the torpedo has passed or stopped (only while a torpedo a lookout can see runs or a
    // dodge lasts, so the check costs nothing otherwise). The helmsman steers its own
    // ships' dodges; `dodge_orders` those of the convoy and the escort AI.
    crate::weapons::wake::fill_running(state, running);
    update_dodges(state, running, dropped);
    let live = || state.live_ids().filter(move |id| id.index() < n);
    evasions.clear();
    if !state.ai.dodges.is_empty() {
        let dodges = &state.ai.dodges;
        fill_live(evasions, n, None, live(), |id| {
            dodges
                .iter()
                .find(|d| d.unit == id && !d.ended)
                .map(|d| (d.side, d.full))
        });
    }
    // With the `merchant_flight` switch, alerted unarmed merchants run: from the nearest
    // hostile boat they hold in sight, else from the last threat they knew (`alarm`).
    fill_live(runners, n, false, live(), |id| runs_when_alerted(state, id));
    subs.clear();
    if runners.contains(&true) {
        subs.extend(live().filter(|&t| {
            let u = &state.units[t.index()];
            u.alive && u.kind == UnitKind::Submarine
        }));
    }
    for (i, &runs) in runners.iter().enumerate() {
        if !runs {
            continue;
        }
        let id = UnitId(i as u32);
        let from = state.bodies[i].position;
        let seen = subs
            .iter()
            .filter(|&&t| {
                hostile(state.units[i].side, state.units[t.index()].side)
                    && state.sensors.holds(id, t)
            })
            .map(|&t| state.bodies[t.index()].position)
            .min_by(|a, b| {
                a.distance_squared(from)
                    .total_cmp(&b.distance_squared(from))
            });
        if let Some(p) = seen {
            state.ai.threat[i] = Some(p);
        }
    }
    // Following a coast (`avoid`, the last tick's): is the waypoint steered for on land?
    fill_live(
        coasts,
        n,
        CoastCheck::default(),
        state.live_ids().filter(|id| id.index() < n),
        |id| coast_check(state, id),
    );
    let coast_limit = (state
        .tunables
        .get(crate::tunables::Tunable::CoastProgressTime)
        .max(0.0)
        * f64::from(TICKS_PER_SECOND))
    .round() as u64;
    // The body below skips a unit not alive before it changes anything.
    let live = state.live_ids();
    let SimState {
        tick,
        seed,
        classes,
        units,
        bodies,
        ai,
        asw,
        convoy,
        detail,
        ..
    } = state;
    for index in live.map(|id| id.index()) {
        let Some(Some(h)) = ai.rows.get_mut(index) else {
            continue;
        };
        let (Some(info), Some(body)) = (units.get(index), bodies.get(index)) else {
            continue;
        };
        if !info.alive || info.player {
            continue;
        }
        let id = UnitId(index as u32);
        if !classes.get(info.class.0 as usize).is_some_and(steerable) {
            continue;
        }
        if asw.controls(id) || convoy.steers(id) || ai.boats.controls(id) {
            h.suspended = true;
            h.best = None;
            continue;
        }
        if dropped.get(index).copied().unwrap_or(false) {
            if h.last_speed != Some(0.0) {
                h.last_speed = Some(0.0);
                orders.push(Order {
                    unit: id,
                    command: Command::Speed(0.0),
                });
            }
            continue;
        }
        // Out of play (`detail`) a ship moves once a second (`physics::kinematic`): its
        // helmsman steers on that tick only.
        if !detail.full(id) && !(tick.0 + index as u64).is_multiple_of(crate::physics::FAR_TICKS) {
            continue;
        }
        let evade = evasions.get(index).copied().flatten();
        // An alerted merchant runs at flank speed (its course stays the route's).
        let flank = match classes.get(info.class.0 as usize).map(|c| &c.params) {
            Some(ClassParams::Ship(p))
                if p.is_merchant()
                    && !info.docked
                    && ai.alerted.get(index).is_some_and(Option::is_some) =>
            {
                Some(p.max_speed())
            }
            _ => None,
        };
        // An alerted unarmed merchant runs from its threat and zig-zags.
        let run = runners.get(index).copied().unwrap_or(false).then(|| {
            let flee = ai.threat.get(index).copied().flatten().and_then(|t| {
                let d = body.position - t;
                (d.x.hypot(d.z) < FLEE_RANGE).then(|| bearing_of(d))
            });
            let since = ai.alerted[index].map_or(0, |t| tick.0.saturating_sub(t.0));
            let elapsed = since as f64 / f64::from(TICKS_PER_SECOND) + ZIG_PHASE * index as f64;
            let hull = match classes.get(info.class.0 as usize).map(|c| &c.params) {
                Some(ClassParams::Ship(p)) => Some(p),
                _ => None,
            };
            (flee, legs_offset_at(&evasive_legs(hull), elapsed))
        });
        let coast = CoastCheck {
            limit: coast_limit,
            ..coasts.get(index).copied().unwrap_or_default()
        };
        let situation = Situation {
            evade,
            flank,
            run,
            coast,
        };
        steer(h, id, *tick, *seed, body, situation, orders);
        // Sailing her waypoints at the route's speed she holds a fixed throttle for it; a
        // dodge, a flight or an alerted merchant's flank speed are orders she carries out
        // (twoteam/behaviour_spec_two_team.md 1.13 (A), round 9).
        if evade.is_none() && flank.is_none() && run.is_none() {
            fixed.push(id);
        }
    }
    for id in fixed.drain(..) {
        state
            .physics
            .set_speed_law(id, crate::physics::SpeedLaw::Fixed);
    }
    state.scratch.ai = scratch;
}

/// What the coast rule knows of unit `id` ([`CoastCheck`], without the limit).
fn coast_check(state: &SimState, id: UnitId) -> CoastCheck {
    let coasting = state.avoid.coasting(id);
    let on_land = coasting
        && state
            .ai
            .helmsman(id)
            .and_then(Helmsman::target)
            .is_some_and(|p| crate::avoid::too_shallow(state, id, p.x, p.z));
    CoastCheck {
        coasting,
        on_land,
        limit: 0,
    }
}

/// True for the orders that turn or drive a ship.
fn is_helm(command: &Command) -> bool {
    matches!(
        command,
        Command::Course(_) | Command::Rudder(_) | Command::Speed(_) | Command::Telegraph(_)
    )
}

/// The dodges of the ships the convoy or the escort AI steers (after every AI system has
/// given its orders, before the helm overrides and the collision avoidance): while a dodge
/// lasts their helm orders are held back (the latest course, rudder and speed they want
/// are kept), the rudder goes hard over to the dodge's side once and full speed is ordered
/// (the class telegraph's Ahead Full, never below the speed they want; astern if she was
/// going astern) on the order's throttle law. When the dodge ends, the course (or the
/// spiral's rudder) and the speed they want are given back unless they order anew this
/// tick, and the convoy orders its member again. The helmsman steers its own ships' dodges
/// ([`update`]). Collision avoidance (`avoid`) still overrides a dodge and ends it the
/// next tick ([`may_dodge`]), and a helm override (`manual`) replaces it.
pub fn dodge_orders(state: &mut SimState, orders: &mut Vec<Order>) {
    if state.ai.dodges.is_empty() {
        return;
    }
    let mut dodges = std::mem::take(&mut state.ai.dodges);
    for d in &mut dodges {
        let id = d.unit;
        if !state.units.get(id.index()).is_some_and(|u| u.alive) {
            continue;
        }
        let others = state.convoy.steers(id) || state.asw.controls(id);
        if d.ended {
            if d.held {
                give_back(state, d, orders);
            }
            continue;
        }
        if !others {
            // The helmsman has her again (an escort back from her hunt, a ship that left
            // her formation): it orders the dodge itself.
            d.held = false;
            d.rudder_given = false;
            d.speed_given = None;
            continue;
        }
        if !d.held {
            d.held = true;
            let helm = state.physics.helm(id);
            d.wish_course = helm.ordered_course;
            d.wish_rudder = helm.ordered_course.is_none().then_some(helm.rudder);
            d.wish_speed = helm.ordered_speed;
        }
        orders.retain(|o| {
            if o.unit != id || !is_helm(&o.command) {
                return true;
            }
            match o.command {
                Command::Course(c) => {
                    d.wish_course = Some(c);
                    d.wish_rudder = None;
                }
                Command::Rudder(r) => {
                    d.wish_rudder = Some(r);
                    d.wish_course = None;
                }
                Command::Speed(s) => d.wish_speed = Some(s),
                _ => {}
            }
            false
        });
        if !d.rudder_given {
            d.rudder_given = true;
            orders.push(Order {
                unit: id,
                command: Command::Rudder(d.side * crate::physics::model::MAX_RUDDER),
            });
        }
        let speed = match d.full {
            Some(f) if f < 0.0 => Some(f),
            Some(f) => Some(f.max(d.wish_speed.unwrap_or(0.0))),
            None => d.wish_speed,
        };
        if let Some(s) = speed
            && d.speed_given != Some(s)
        {
            d.speed_given = Some(s);
            orders.push(Order {
                unit: id,
                command: Command::Speed(s),
            });
        }
        state
            .physics
            .set_speed_law(id, crate::physics::SpeedLaw::Order);
    }
    state.ai.dodges = dodges;
}

/// Gives back what the convoy or the escort AI wanted when a dodge it held ends
/// ([`dodge_orders`]): the course (else the spiral's rudder, else the heading she has) and
/// the speed, each unless they order one anew this tick (no speed to a ship out of the
/// fight).
fn give_back(state: &mut SimState, d: &Dodge, orders: &mut Vec<Order>) {
    let id = d.unit;
    let ordered = |f: fn(&Command) -> bool| orders.iter().any(|o| o.unit == id && f(&o.command));
    let turn = ordered(|c| matches!(c, Command::Course(_) | Command::Rudder(_)));
    let drive = ordered(|c| matches!(c, Command::Speed(_) | Command::Telegraph(_)));
    if !turn {
        let command = match (d.wish_course, d.wish_rudder) {
            (Some(c), _) => Command::Course(c),
            (None, Some(r)) => Command::Rudder(r),
            (None, None) => Command::Course(state.bodies[id.index()].heading),
        };
        orders.push(Order { unit: id, command });
    }
    // A ship out of the fight stays stopped (`update` stops her once, on change only).
    if !drive
        && !crate::asw::dropped_out(state, id)
        && let Some(s) = d.wish_speed
    {
        orders.push(Order {
            unit: id,
            command: Command::Speed(s),
        });
    }
    state.convoy.reorder(id);
}

/// Whether a unit is an alerted, unarmed AI merchant on a helmsman's route and the
/// `merchant_flight` switch is on (it runs from the threat and zig-zags; convoy members
/// follow the convoy, armed ones fight; without the switch she keeps her route).
fn runs_when_alerted(state: &SimState, id: UnitId) -> bool {
    let i = id.index();
    state.fidelity.on(Switch::MerchantFlight)
        && state.ai.alerted(id)
        && state.ai.rows.get(i).is_some_and(Option::is_some)
        && state
            .units
            .get(i)
            .is_some_and(|u| u.alive && !u.player && !u.docked)
        && matches!(&state.class_of(id).params, ClassParams::Ship(p) if p.is_merchant())
        && !state.convoy.steers(id)
        && !state.asw.controls(id)
        && !crate::ram::armed(state, id)
}

/// Alerts ships from this tick's events `events[first..]` (after damage): a hostile round
/// fired at the ship, a hit on it, an explosion within [`ALARM_EXPLOSION_RANGE`]; and an armed merchant
/// (a surface gun) that holds a surfaced hostile boat in sight within its guns' reach
/// (`guns::surface_reach`; observed, see the module doc). Unarmed merchants are alerted
/// only by attacks. A torpedo launch alone alerts nobody (observed by an agent playing the
/// original stock game, 2026-12-12: a C2 steaming at 6-7 kn still made 7 kn 32 s after a
/// torpedo was fired at it from 500 m and was hit amidships). The player's boat is never
/// alerted (it has no helmsman). Each attack also records where its threat was
/// ([`AiState::threat`]: the firing unit, the explosion unless it is the ship's own hit).
pub fn alarm(state: &mut SimState, first: usize, events: &[SimEvent]) {
    let mut scratch = std::mem::take(&mut state.scratch.ai);
    alarm_with(state, first, events, &mut scratch);
    state.scratch.ai = scratch;
}

/// [`alarm`] with the tick's buffers.
fn alarm_with(state: &mut SimState, first: usize, events: &[SimEvent], scratch: &mut AiScratch) {
    let tick = state.tick;
    let AiScratch {
        ships,
        is_ship,
        alert,
        threats,
        boats,
        ..
    } = scratch;
    // Alerted ships too: a new attack tells them where the threat is now. (A unit alive
    // is never removed: the other rows are no ships to alert.)
    fill_live(is_ship, state.units.len(), false, state.live_ids(), |id| {
        let u = &state.units[id.index()];
        u.alive && !u.player && u.kind == UnitKind::Ship
    });
    refill(ships, state.live_ids().filter(|id| is_ship[id.index()]));
    if ships.is_empty() {
        return;
    }
    let is_ship = |id: UnitId| is_ship.get(id.index()).copied().unwrap_or(false);
    let near = |id: UnitId, p: DVec3, range: f64| {
        let q = state.bodies[id.index()].position;
        (p.x - q.x).hypot(p.z - q.z) <= range
    };
    let side = |id: UnitId| state.units[id.index()].side;
    alert.clear();
    threats.clear();
    let length = |id: UnitId| match &state.class_of(id).params {
        ClassParams::Ship(p) => p.hull.length,
        _ => 0.0,
    };
    for e in events.get(first..).unwrap_or(&[]) {
        match e.kind {
            SimEventKind::GunFired {
                unit,
                target: Some(t),
                ..
            } if is_ship(t) && hostile(side(t), side(unit)) => {
                alert.push(t);
                threats.push((t, state.bodies[unit.index()].position));
            }
            SimEventKind::ShellHit {
                shooter, target, ..
            } if is_ship(target) => {
                alert.push(target);
                if let Some(b) = state.bodies.get(shooter.index()) {
                    threats.push((target, b.position));
                }
            }
            SimEventKind::Damaged { unit, .. } if is_ship(unit) => alert.push(unit),
            SimEventKind::Explosion { position, .. } => {
                for &s in ships.iter() {
                    if near(s, position, ALARM_EXPLOSION_RANGE) {
                        alert.push(s);
                        if !near(s, position, OWN_HIT_LENGTHS * length(s)) {
                            threats.push((s, position));
                        }
                    }
                }
            }
            _ => {}
        }
    }
    // The surfaced boats alive, taken at the first armed merchant (all pure reads).
    let mut boats_taken = false;
    for &s in ships.iter().filter(|&&s| !state.ai.alerted(s)) {
        let armed_merchant =
            matches!(&state.class_of(s).params, ClassParams::Ship(p) if p.is_merchant());
        if !armed_merchant {
            continue;
        }
        let Some(reach) = crate::guns::surface_reach(state, s) else {
            continue;
        };
        if !boats_taken {
            boats_taken = true;
            boats.clear();
            boats.extend(
                state.live_ids().filter(|&t| {
                    state.units[t.index()].alive && crate::guns::surfaced_boat(state, t)
                }),
            );
        }
        let sighted = boats.iter().any(|&t| {
            hostile(side(s), state.units[t.index()].side)
                && state.sensors.holds(s, t)
                && near(s, state.bodies[t.index()].position, reach)
        });
        if sighted {
            alert.push(s);
        }
    }
    alert.sort();
    alert.dedup();
    for &id in alert.iter() {
        state.ai.alert(id, tick);
    }
    for &(id, p) in threats.iter() {
        if let Some(t) = state.ai.threat.get_mut(id.index()) {
            *t = Some(p);
        }
    }
}

/// The helmsmen's and the alarm's per-tick buffers (`scratch`).
#[derive(Default)]
pub(crate) struct AiScratch {
    /// Each unit's dodge while a torpedo runs: rudder side and full speed ([`update`]).
    evasions: Vec<Option<(f64, Option<f64>)>>,
    /// Which units run from their threat ([`update`]).
    runners: Vec<bool>,
    /// Which units are out of the fight ([`update`], `asw::dropped_out`).
    dropped: Vec<bool>,
    /// The helmsmen's ships sailing their waypoints this tick ([`update`]: the fixed
    /// throttle law).
    fixed: Vec<UnitId>,
    /// The running torpedoes lookouts can see and the live submarines ([`update`]).
    running: Vec<UnitId>,
    subs: Vec<UnitId>,
    /// The ships the alarm may alert, in id order, and the same as a mask ([`alarm`]).
    ships: Vec<UnitId>,
    is_ship: Vec<bool>,
    /// The surfaced boats alive, in id order ([`alarm`]).
    boats: Vec<UnitId>,
    /// The ships alerted this tick and the threats they learnt of ([`alarm`]).
    alert: Vec<UnitId>,
    threats: Vec<(UnitId, DVec3)>,
    /// Where the coast leaves each helmsman's ship ([`update`], [`coast_rule`]).
    coasts: Vec<CoastCheck>,
}

/// What the alarms change in a helmsman's steering ([`steer`]): a dodge (the rudder side
/// and full speed), a flank speed for an alerted merchant, and for an unarmed runner the
/// course away from its threat (if near) with the zig-zag's offset; and where the coast
/// leaves her ([`coast_rule`]).
#[derive(Debug, Clone, Copy)]
struct Situation {
    evade: Option<(f64, Option<f64>)>,
    flank: Option<f64>,
    run: Option<(Option<f64>, f64)>,
    coast: CoastCheck,
}

/// What the coast rule ([`coast_rule`]) knows of a helmsman's ship this tick.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct CoastCheck {
    /// The collision avoidance has her follow a coast (`AvoidState::coasting`).
    coasting: bool,
    /// The waypoint steered for lies in water too shallow for her (`avoid::too_shallow`).
    on_land: bool,
    /// Ticks without progress after which the waypoint is given up.
    limit: u64,
}

/// The coast rule: tracks the nearest the ship has come to the waypoint steered for (progress
/// counts in steps of the route's arrival radius); true when the waypoint is to be given up:
/// she follows a coast and the waypoint lies on land, or she has followed a coast since she
/// last made progress and `coast.limit` ticks or more have gone by since that progress or
/// since she began to follow the coast, whichever is later. A stopped leg (the route
/// orders no way) and a route that has ended keep no record.
fn coast_rule(h: &mut Helmsman, position: DVec3, tick: Tick, coast: CoastCheck) -> bool {
    let count = h.route.waypoints.len();
    if h.finished || h.next >= count || h.leg_speed.is_nan() || h.leg_speed <= STOP_SPEED {
        h.best = None;
        h.coasted = false;
        return false;
    }
    let d = h.route.waypoints[h.next].position - position;
    let dist = d.x.hypot(d.z);
    let step = h.route.arrival_radius.max(1.0);
    match (h.best, h.best_at) {
        // The time runs from her last progress or from when she began to follow the
        // coast, whichever is later.
        (Some(b), Some(_)) if dist > b - step => {
            if coast.coasting && !h.coasted {
                h.coasted = true;
                h.best_at = Some(tick);
            }
        }
        _ => {
            h.best = Some(dist);
            h.best_at = Some(tick);
            h.coasted = coast.coasting;
        }
    }
    if coast.coasting && coast.on_land {
        return true;
    }
    h.coasted
        && h.best_at
            .is_some_and(|t| tick.0.saturating_sub(t.0) >= coast.limit)
}

fn steer(
    h: &mut Helmsman,
    id: UnitId,
    tick: Tick,
    seed: u64,
    body: &Body,
    situation: Situation,
    orders: &mut Vec<Order>,
) {
    let Situation {
        evade,
        flank,
        run,
        coast,
    } = situation;
    let (position, heading) = (body.position, body.heading);
    let started = *h.started.get_or_insert(tick);
    let mut emit = |command| orders.push(Order { unit: id, command });

    if !h.depth_ordered {
        h.depth_ordered = true;
        if let Some(depth) = h.route.depth {
            emit(Command::Depth(depth));
        }
    }

    // Advance past every waypoint reached (bounded, so a degenerate loop cannot spin).
    let count = h.route.waypoints.len();
    let radius = h.route.arrival_radius.max(1.0);
    for _ in 0..=count {
        if h.finished || h.next >= count {
            break;
        }
        let d = h.route.waypoints[h.next].position - position;
        let dist = d.x.hypot(d.z);
        let abaft = angle_diff(bearing_of(d), heading).abs() > std::f64::consts::FRAC_PI_2;
        if dist > radius && !(abaft && dist < radius * OVERSHOOT_FACTOR) {
            break;
        }
        h.reached += 1;
        h.pass(seed, tick, id, heading);
    }
    // Following a coast: a waypoint on land, or one she comes no nearer, is given up. A
    // dodge or a run keeps no record (the time starts again after it).
    if evade.is_some() || run.is_some() {
        h.best = None;
        h.coasted = false;
    } else if coast_rule(h, position, tick, coast) {
        h.pass(seed, tick, id, heading);
    }

    let course = if !h.finished && h.next < count {
        let d = h.route.waypoints[h.next].position - position;
        let base = bearing_of(d);
        let offset = h.route.zigzag.as_ref().map_or(0.0, |z| {
            z.offset_at((tick.0.saturating_sub(started.0)) as f64 / f64::from(TICKS_PER_SECOND))
        });
        (base + offset).rem_euclid(std::f64::consts::TAU)
    } else {
        *h.hold_course.get_or_insert(heading)
    };
    // A running merchant steers away from its threat (else its route) and zig-zags.
    let course = match run {
        Some((flee, zig)) => (flee.unwrap_or(course) + zig).rem_euclid(std::f64::consts::TAU),
        None => course,
    };
    // Dodging a torpedo (hard over away) overrides the route until the wake has passed;
    // the route's course is ordered again afterwards.
    if let Some((side, _)) = evade {
        if h.dodging != Some(side) {
            h.dodging = Some(side);
            h.last_course = None;
            emit(Command::Rudder(side * crate::physics::model::MAX_RUDDER));
        }
    } else {
        h.dodging = None;
        if h.last_course
            .is_none_or(|c| angle_diff(course, c).abs() > COURSE_EPSILON)
        {
            h.last_course = Some(course);
            emit(Command::Course(course));
        }
    }

    // Exact leg speed (physics shows the nearest telegraph step); below the stop
    // threshold, all stop.
    let speed = if h.leg_speed.is_nan() || h.leg_speed <= STOP_SPEED {
        0.0
    } else {
        h.leg_speed
    };
    let speed = flank.map_or(speed, |f| f.max(speed));
    let speed = match evade {
        Some((_, Some(full))) if full < 0.0 => full,
        Some((_, Some(full))) => full.max(speed),
        _ => speed,
    };
    if h.last_speed != Some(speed) {
        h.last_speed = Some(speed);
        emit(Command::Speed(speed));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bearings_follow_the_compass() {
        assert!((bearing_of(DVec3::new(0.0, 0.0, -1.0)) - 0.0).abs() < 1e-12);
        assert!(
            (bearing_of(DVec3::new(1.0, 0.0, 0.0)) - std::f64::consts::FRAC_PI_2).abs() < 1e-12
        );
        assert!((bearing_of(DVec3::new(0.0, 0.0, 1.0)) - std::f64::consts::PI).abs() < 1e-12);
        assert!((angle_diff(0.1, std::f64::consts::TAU - 0.1) - 0.2).abs() < 1e-12);
    }

    #[test]
    fn telegraph_picks_nearest_fraction() {
        let t = &Telegraph::STOCK;
        assert_eq!(telegraph_for_speed(0.0, 10.0, t), EngineOrder::Stop);
        assert_eq!(telegraph_for_speed(4.0, 10.0, t), EngineOrder::Slow);
        assert_eq!(telegraph_for_speed(5.5, 10.0, t), EngineOrder::OneThird);
        assert_eq!(telegraph_for_speed(20.0, 10.0, t), EngineOrder::Flank);
        assert_eq!(telegraph_for_speed(5.0, 0.0, t), EngineOrder::Stop);
        assert_eq!(telegraph_for_speed(f64::NAN, 10.0, t), EngineOrder::Stop);
    }

    #[test]
    fn zigzag_cycles_through_legs() {
        let z = ZigZag::standard();
        assert!(z.offset_at(0.0) > 0.0);
        assert!(z.offset_at(300.0) < 0.0);
        assert!(z.offset_at(500.0) > 0.0);
        assert_eq!(ZigZag { legs: Vec::new() }.offset_at(10.0), 0.0);
    }

    /// A helmsman bound for (0, −8000) then (5000, −8000) at 5 m/s.
    fn coast_helmsman() -> Helmsman {
        Helmsman::new(Route::new(
            vec![
                Waypoint::new(DVec3::new(0.0, 0.0, -8000.0), 5.0),
                Waypoint::new(DVec3::new(5000.0, 0.0, -8000.0), 5.0),
            ],
            5.0,
        ))
    }

    fn coast_check(coasting: bool, on_land: bool) -> CoastCheck {
        CoastCheck {
            coasting,
            on_land,
            limit: 1200 * u64::from(TICKS_PER_SECOND),
        }
    }

    #[test]
    fn coast_rule_gives_up_a_waypoint_she_comes_no_nearer() {
        let mut h = coast_helmsman();
        let at = DVec3::new(2000.0, 0.0, -1000.0);
        let limit = coast_check(true, false).limit;
        // Following a coast she comes no nearer: given up at the limit, not before.
        assert!(!coast_rule(&mut h, at, Tick(0), coast_check(true, false)));
        assert!(!coast_rule(
            &mut h,
            at,
            Tick(limit - 1),
            coast_check(true, false)
        ));
        assert!(coast_rule(
            &mut h,
            at,
            Tick(limit),
            coast_check(true, false)
        ));
        // Progress (an arrival radius nearer) starts the time again.
        let mut h = coast_helmsman();
        assert!(!coast_rule(&mut h, at, Tick(0), coast_check(true, false)));
        let nearer = at + DVec3::new(0.0, 0.0, -300.0);
        assert!(!coast_rule(
            &mut h,
            nearer,
            Tick(limit - 10),
            coast_check(true, false)
        ));
        assert!(!coast_rule(
            &mut h,
            nearer,
            Tick(limit + 10),
            coast_check(true, false)
        ));
        assert!(coast_rule(
            &mut h,
            nearer,
            Tick(2 * limit),
            coast_check(true, false)
        ));
        // Never following a coast, she keeps her waypoint however long.
        let mut h = coast_helmsman();
        assert!(!coast_rule(&mut h, at, Tick(0), coast_check(false, false)));
        assert!(!coast_rule(
            &mut h,
            at,
            Tick(10 * limit),
            coast_check(false, false)
        ));
        // The time runs from when she began to follow a coast; once since is enough.
        let began = 10 * limit + 1;
        assert!(!coast_rule(
            &mut h,
            at,
            Tick(began),
            coast_check(true, false)
        ));
        assert!(!coast_rule(
            &mut h,
            at,
            Tick(began + 1),
            coast_check(false, false)
        ));
        assert!(coast_rule(
            &mut h,
            at,
            Tick(began + limit),
            coast_check(false, false)
        ));
    }

    #[test]
    fn coast_rule_gives_up_a_waypoint_on_land_at_once() {
        let mut h = coast_helmsman();
        let at = DVec3::new(0.0, 0.0, -1000.0);
        assert!(!coast_rule(&mut h, at, Tick(0), coast_check(false, true)));
        assert!(coast_rule(&mut h, at, Tick(1), coast_check(true, true)));
        // A leg that orders no way keeps its waypoint.
        h.leg_speed = 0.0;
        assert!(!coast_rule(&mut h, at, Tick(2), coast_check(true, true)));
    }

    #[test]
    fn passing_takes_the_next_waypoint_and_ends_the_route() {
        let mut h = coast_helmsman();
        h.best = Some(100.0);
        h.pass(1, Tick(0), UnitId(0), 0.5);
        assert_eq!((h.next, h.finished, h.best), (1, false, None));
        assert_eq!(h.target(), Some(DVec3::new(5000.0, 0.0, -8000.0)));
        h.pass(1, Tick(0), UnitId(0), 0.5);
        assert!(h.finished && h.target().is_none());
        assert_eq!(h.hold_course, Some(0.5));
        assert_eq!(h.reached, 0, "passing is no arrival");
    }

    #[test]
    fn rolls_are_deterministic_and_spread() {
        let a = roll_percent(7, Tick(10), UnitId(1), 2);
        assert_eq!(a, roll_percent(7, Tick(10), UnitId(1), 2));
        let distinct: std::collections::BTreeSet<u8> = (0..200)
            .map(|t| roll_percent(7, Tick(t), UnitId(1), 2))
            .collect();
        assert!(distinct.len() > 50);
    }
}
