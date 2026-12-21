//! Crew-executed orders (`documentation/simulation/physics.md`, "Physics", order execution).
//!
//! A submarine is commanded, not driven: the player's helm, telegraph, depth and snorkel
//! orders show on the order indicators at once (the ordered telegraph, course, depth and
//! rudder: `PhysicsState::helm`, `PhysicsState::ordered_rudder`) and go to the crew, who
//! repeat them back at once (`SimEventKind::OrderAcknowledged` in the tick the order arrives:
//! the observer's runs on the stock game at 1×, default realism, Type VIIC, 2026-12-12, every
//! order acknowledged at once in the log) but set the machinery going only after a delay
//! (`ACK_*`), slower with a thin or tired crew at the station (`crew::efficiency`); until
//! then the answering telegraph needle and the machinery follow the previous order
//! (`PhysicsState::answered`). Once carried out an order works at the machinery's own
//! rates, which the physics already limits: rudder put over at the steering rate, engines
//! following the telegraph at the throttle rate (the motors' power ramp), planes turning the
//! hull under their forces (`vertical_step`), vents and tanks at their flood and blow times.
//! AI units act at once (their own reaction time is the AI's business).
//!
//! No data key gives these delays (the `.sim` and `.cfg` have no response or delay
//! values; `notes/formats/sim/README.md`); the game's order acknowledgement voice clips
//! (`notes/content/presentation/sound-and-voice.md`) show that orders are repeated back. The
//! delays are tuned: the rudder
//! starts to move 4-5 s after the key, the telegraph needle and the speed about 2.7 s after
//! it; depth orders and the crash dive take the telegraph's delay, and a depth order reaches
//! the planes [`PLANES_DELAY`] later (the depth curves). Where nothing is tuned (the
//! snorkel) the crew acts at once.

use super::*;
use crate::command::{Command, EngineOrder};
use crate::crew::System;
use crate::state::UnitId;

/// Delay of a helm order (course or rudder) before the rudder moves, at a normal crew (s).
/// Tuned on the stock game at 1×, default realism, Type VIIC: nothing on the rudder readout
/// for 4-5 s after the key, then about 10°/s to the full 40° about 8 s after it, surfaced
/// and submerged (was 2.75 s).
pub const ACK_HELM: f64 = 4.0;
/// Delay of a telegraph or speed order: telegraph rung, answered by the engine room (s).
/// Ahead flank: the message and the swinging needle between 2.2 and
/// 3.2 s after the key, the needle at flank at 4.3 s (tuned; was a 3 s *guess*).
pub const ACK_ENGINES: f64 = 2.7;
/// Delay before a depth order is carried out (s): none. The planes then stay where they
/// are for [`PLANES_DELAY`] (the dead time of a depth order is all there), so a boat in a
/// dive does not steer on towards the old depth meanwhile. The order shows in the log at
/// once. Was 2.7 s steering for the old depth, then 6.5 s.
pub const ACK_DEPTH: f64 = 0.0;
/// After a depth order given submerged the planes stay where they are this long before the
/// planesmen steer for the new depth (s); then they turn at their own rates
/// ([`super::dive::STERN_PLANE_RATE`], [`super::dive::BOW_PLANE_RATE`]). On the surface the
/// vents open and the planes swing at once; with the tower still out
/// [`super::dive::TOWER_OUT_DELAY_SHARE`] of it.
/// *Tuning* on the stock game at 1×, default realism, Type VIIC: after "maintain depth"
/// pressed at 42 m in a 1.2 m/s dive the boat goes on down for about 20 s and 17 m (15 m
/// from 23 m, 9 m from 10 m), and after "dive" the depth barely changes for 10-15 s.
/// Was 6.5 s steering for the old depth.
pub const PLANES_DELAY: f64 = 7.2;
/// The planes' delay after an order to surface given submerged (s). *Tuning* on a surfacing
/// from 145 m in a 1.2 m/s dive (15 m further; 7.2 s gave 19 m); the blow waits longer
/// ([`BLOW_DELAY`]).
pub const SURFACE_PLANES_DELAY: f64 = 5.0;
/// An order to surface given submerged blows the main tanks only after this long (s).
/// *Tuning* on a surfacing from periscope depth stopped (12 m at
/// 10 s, 9 m at 20 s), where the blow, not the planes, lifts her: stopped at periscope depth
/// the gauge does not move for about 10 s.
pub const BLOW_DELAY: f64 = 7.2;
/// A depth order given while the planes still wait for the previous one keeps them
/// waiting at least this long (s). *Tuning*: surface
/// ordered 5.1 s after "maintain depth" at 139 m, the boat sinks to 160 m. Was 4.4 s before
/// the planes had their own rates (2026-12-13).
pub const PLANES_REORDER_DELAY: f64 = 4.0;
/// Delay of a crash dive: the alarm, then the vents open and the planes go hard down at
/// once (s). Tuned: the message within 5 s, and the depth curve fits the
/// helm's delay with [`super::vertical::FLOOD_TIME`] (was a 1 s *guess*).
/// Blowing ballast answers as fast (*guess*: the same emergency drill).
pub const ACK_CRASH: f64 = 2.7;
/// Delay of the crew's acknowledgement of a snorkel order (s): at once (not observed); the
/// mast then moves over its `ext_time` (`sensors::periscope::SnorkelMast`).
pub const ACK_SNORKEL: f64 = 0.0;
/// The crew's efficiency is taken no lower than this when scaling a delay (an unmanned
/// station still answers, four times slower) ... *Guess.*
pub const EFFICIENCY_FLOOR: f64 = 0.25;
/// ... and no higher than this (a well-rested, skilled crew answers a fifth quicker).
/// *Guess* (the crew model's best factor).
pub const EFFICIENCY_CEIL: f64 = 1.25;

/// The crew's charge order is carried out only with the battery below this share of its
/// full charge (twoteam/behaviour_spec_two_team.md 1.3 (A), round 4).
pub const CHARGE_ORDER_BELOW: f64 = 0.99;

/// The station that carries out an order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Station {
    /// Telegraph and ordered speed: the engine room.
    Engines,
    /// Course and rudder: the helmsman.
    Helm,
    /// Depth orders and the crash dive: the chief and the planesmen.
    Diving,
    /// The snorkel mast.
    Snorkel,
}

impl Station {
    /// The station of a command, or `None` for commands that are not physics orders.
    pub fn of(command: &Command) -> Option<Station> {
        match command {
            Command::Telegraph(_) | Command::Speed(_) => Some(Station::Engines),
            Command::Course(_) | Command::Rudder(_) => Some(Station::Helm),
            Command::Depth(_) | Command::CrashDive | Command::BlowBallast => Some(Station::Diving),
            Command::Snorkel(_) => Some(Station::Snorkel),
            _ => None,
        }
    }

    /// The crew system whose efficiency sets the delay.
    pub fn system(self) -> System {
        match self {
            Station::Engines => System::Propulsion,
            Station::Helm => System::Steering,
            Station::Diving | Station::Snorkel => System::Diving,
        }
    }
}

/// Delay (s) before `command` is acknowledged and carried out by a crew at `efficiency`
/// (1 = normal): the base delay over the clamped efficiency.
pub fn delay(command: &Command, efficiency: f64) -> f64 {
    let base = match command {
        Command::CrashDive | Command::BlowBallast => ACK_CRASH,
        c => match Station::of(c) {
            Some(Station::Engines) => ACK_ENGINES,
            Some(Station::Helm) => ACK_HELM,
            Some(Station::Diving) => ACK_DEPTH,
            Some(Station::Snorkel) => ACK_SNORKEL,
            None => 0.0,
        },
    };
    let eff = if efficiency.is_finite() {
        efficiency.clamp(EFFICIENCY_FLOOR, EFFICIENCY_CEIL)
    } else {
        EFFICIENCY_FLOOR
    };
    base / eff
}

/// What the order indicators show for a waiting order (`None`: the order leaves it).
#[derive(Debug, Clone, Copy, PartialEq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Shown {
    /// Ordered telegraph (a speed order shows its nearest step; a crash dive flank).
    pub telegraph: Option<EngineOrder>,
    /// Ordered course (radians).
    pub course: Option<f64>,
    /// Ordered depth (metres; a crash dive its crash depth).
    pub depth: Option<f64>,
}

/// An order given to the crew and not yet acknowledged (the indicators show it already).
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct PendingOrder {
    /// The unit.
    pub unit: UnitId,
    /// The order (saved as a physics command, `save.rs`).
    #[serde(with = "super::save::command")]
    pub command: Command,
    /// The station carrying it out.
    pub station: Station,
    /// Seconds until the crew acknowledges and carries it out.
    pub remaining: f64,
    /// What the order indicators show for it meanwhile.
    pub shown: Shown,
    /// The crew's reply (`SimEventKind::OrderAcknowledged`) has been given: at once, in the
    /// tick the order arrives; the machinery waits for [`remaining`](Self::remaining).
    pub logged: bool,
}

/// Takes a helm/engine/depth order (fire orders are the weapons module's). The player's
/// orders show on the order indicators at once ([`PhysicsState::helm`]) and go to the crew,
/// who acknowledge them and set the machinery going after their delay ([`orders`]; a newer
/// order for the same station replaces the waiting one, the crew already on its way); AI
/// units' orders act at once.
pub fn apply_order(state: &mut SimState, order: Order) {
    // The propulsion mode is the engine room's own switch: at once (*ours*).
    if matches!(order.command, Command::Propulsion { .. }) {
        execute_order(state, order);
        return;
    }
    let Some(station) = orders::Station::of(&order.command) else {
        return;
    };
    if !crew_answers(state, order.unit) {
        execute_order(state, order);
        return;
    }
    let eff = crew::efficiency(state, order.unit, station.system());
    let delay = orders::delay(&order.command, eff);
    let shown = shown_order(state, order);
    let pending = &mut state.physics.pending;
    if let Some(p) = pending
        .iter_mut()
        .find(|p| p.unit == order.unit && p.station == station)
    {
        p.command = order.command;
        p.shown = shown;
        p.remaining = p.remaining.min(delay);
        p.logged = false;
    } else {
        pending.push(orders::PendingOrder {
            unit: order.unit,
            command: order.command,
            station,
            remaining: delay,
            shown,
            logged: false,
        });
    }
}

/// Whether `unit`'s orders go to a crew who answer them ([`apply_order`]): the player's
/// boat or ship while crew orders are on; everyone else acts at once, unanswered.
pub fn crew_answers(state: &SimState, unit: UnitId) -> bool {
    state.physics.crew_orders
        && state
            .units
            .get(unit.index())
            .is_some_and(|u| u.player && matches!(u.kind, UnitKind::Submarine | UnitKind::Ship))
}

/// The order indicators' reading for `order` (as [`execute_order`] will set the helm,
/// without changing anything): what [`PhysicsState::helm`] shows while it waits.
pub(super) fn shown_order(state: &SimState, order: Order) -> orders::Shown {
    let body = &state.bodies[order.unit.index()];
    let (telegraph, plant_max, crash) = match &state.class_of(order.unit).params {
        ClassParams::Submarine(p) => {
            let max = if SubmarineParams::surfaced(body) {
                p.ship.max_speed()
            } else {
                p.electric.max_speed
            };
            (
                &p.ship.telegraph,
                max,
                match crash_target(state, order.unit) {
                    Some(CrashTarget::Level(d)) => Some(d),
                    _ => None,
                },
            )
        }
        ClassParams::Ship(p) => (&p.telegraph, p.max_speed(), None),
        ClassParams::Torpedo(_) | ClassParams::Aircraft(_) => return orders::Shown::default(),
    };
    let mut shown = orders::Shown::default();
    match order.command {
        Command::Telegraph(t) => shown.telegraph = Some(t),
        Command::Speed(v) if v.is_finite() => {
            shown.telegraph = Some(nearest_step(
                telegraph,
                speed_fraction(telegraph, v, plant_max),
            ));
        }
        Command::Course(c) => shown.course = Some(opensh_core::angle::wrap_tau(c)),
        Command::Depth(d) => shown.depth = Some(d.max(0.0)),
        Command::BlowBallast => shown.depth = Some(0.0),
        Command::CrashDive => {
            if let Some(depth) = crash {
                shown.depth = Some(depth);
                shown.telegraph = Some(EngineOrder::Flank);
            }
        }
        _ => {}
    }
    shown
}

/// Overlays a waiting order on the helm's indicators.
pub(super) fn indicate(helm: &mut Helm, shown: &orders::Shown, command: &Command) {
    if let Some(t) = shown.telegraph {
        helm.telegraph = t;
    }
    if let Some(d) = shown.depth {
        helm.ordered_depth = d;
    }
    match *command {
        Command::Telegraph(_) | Command::CrashDive => helm.ordered_speed = None,
        Command::Speed(v) if v.is_finite() => helm.ordered_speed = Some(v),
        Command::Course(_) => helm.ordered_course = shown.course,
        Command::Rudder(_) => helm.ordered_course = None,
        _ => {}
    }
}

/// Gives the crew's reply to each new order at once (an
/// [`SimEventKind::OrderAcknowledged`] in the tick it arrives) and carries out the orders
/// whose delay ran out this tick (the machinery starts to follow them); orders of dead
/// units are dropped.
pub(super) fn carry_out_orders(state: &mut SimState, events: &mut Vec<SimEvent>) {
    if state.physics.pending.is_empty() {
        return;
    }
    let mut due = Vec::new();
    let mut warn = Vec::new();
    let units = &state.units;
    let tick = state.tick;
    state.physics.pending.retain_mut(|p| {
        if !units.get(p.unit.index()).is_some_and(|u| u.alive) {
            return false;
        }
        if !p.logged {
            p.logged = true;
            events.push(SimEvent {
                tick,
                kind: SimEventKind::OrderAcknowledged {
                    unit: p.unit,
                    command: p.command,
                },
            });
            if matches!(p.command, Command::Telegraph(EngineOrder::Flank)) {
                warn.push(p.unit);
            }
        }
        p.remaining -= DT;
        if p.remaining <= 1e-9 {
            due.push(*p);
            false
        } else {
            true
        }
    });
    // Flank on the player's boat with the overload rule on and her diesels running surfaced
    // (the boats the rule rolls for, `damage::overload::rolls`): the chief engineer's warning,
    // after the order's acknowledgement (twoteam/behaviour_spec_two_team.md 1.14 (A)).
    if state.tuning.diesel_overload.is_some() {
        for unit in warn {
            if state.units.get(unit.index()).is_some_and(|u| u.player)
                && state.physics.diesels_running(unit)
                && !state.physics.snorkelling(unit)
            {
                events.push(SimEvent {
                    tick,
                    kind: SimEventKind::DieselOverloadWarning { unit },
                });
            }
        }
    }
    for p in due {
        // A depth order reaches the planes only after the planesmen's own delay: until
        // then the planes stay as they are and the ballast works for the depth they had.
        // A newer order while they wait keeps them waiting at least
        // `orders::PLANES_REORDER_DELAY`.
        let depth_order = match p.command {
            Command::Depth(d) => Some(d),
            Command::BlowBallast => Some(0.0),
            _ => None,
        };
        if let Some(d) = depth_order {
            // On the surface the vents open and the planes swing at once; with the tower still out the
            // planesmen, already at work, answer in part of their delay.
            let body = &state.bodies[p.unit.index()];
            let delay = match &state.class_of(p.unit).params {
                ClassParams::Submarine(q) if SubmarineParams::surfaced(body) => 0.0,
                ClassParams::Submarine(q)
                    if q.keel_depth(body) < q.depths.datum() + q.tower_height() =>
                {
                    orders::PLANES_DELAY * dive::TOWER_OUT_DELAY_SHARE
                }
                ClassParams::Submarine(q) if q.depths.surfaces(d) => orders::SURFACE_PLANES_DELAY,
                _ => orders::PLANES_DELAY,
            };
            let surfaces = matches!(&state.class_of(p.unit).params,
                ClassParams::Submarine(q) if q.depths.surfaces(d));
            let row = &mut state.physics.rows[p.unit.index()];
            if surfaces && delay > 0.0 {
                row.blow_wait = orders::BLOW_DELAY;
            }
            row.planes_wait = if delay <= 0.0 {
                0.0
            } else if row.planes_wait <= 0.0 {
                row.planes_target = row.helm.ordered_depth;
                delay
            } else {
                row.planes_wait.max(orders::PLANES_REORDER_DELAY.min(delay))
            };
        }
        execute_order(
            state,
            Order {
                unit: p.unit,
                command: p.command,
            },
        );
    }
}

/// Carries out a helm/engine/depth order at once.
pub(super) fn execute_order(state: &mut SimState, order: Order) {
    let sub = match &state.class_of(order.unit).params {
        ClassParams::Submarine(p) => Some(p.clone()),
        _ => None,
    };
    let body = state.bodies[order.unit.index()];
    let snorkel_fitted = state.snorkel_fitted(order.unit);
    let crash_level = match crash_target(state, order.unit) {
        Some(CrashTarget::Level(d)) => Some(d),
        _ => None,
    };
    let keel = sub.as_ref().map(|p| p.keel_depth(&body));
    // A depth order to the surface or below the snorkel line ends the snorkel order (the
    // mast comes down, `sensors::periscope::snorkel_wanted`, and stays down).
    let ends_snorkel = |depth: f64| {
        sub.as_ref()
            .is_some_and(|p| p.depths.surfaces(depth) || depth > p.snorkel_line())
    };
    let tank_fix = state.tuning.crash_tank_fix;
    // A depth order is "pending" (reported when reached) if it moves the boat.
    let moves = |depth: f64| {
        sub.as_ref().is_some_and(|p| {
            let to = depth.clamp(p.depths.surface, p.depths.max);
            if p.depths.surfaces(to) {
                !SubmarineParams::surfaced(&body)
            } else {
                (to - p.keel_depth(&body)).abs() > model::DEPTH_REACHED
            }
        })
    };
    let row = &mut state.physics.rows[order.unit.index()];
    match order.command {
        Command::Telegraph(t) => {
            row.helm.telegraph = t;
            row.helm.ordered_speed = None;
            row.telegraph_ordered = true;
        }
        Command::Speed(v) => {
            if v.is_finite() {
                row.helm.ordered_speed = Some(v);
                row.telegraph_ordered = true;
            }
        }
        Command::Course(c) => row.helm.ordered_course = Some(opensh_core::angle::wrap_tau(c)),
        Command::Rudder(r) => {
            row.helm.ordered_course = None;
            row.rudder_order = r;
        }
        Command::Depth(d) => {
            row.surface_dive = SubmarineParams::surfaced(&body);
            if let Some(keel) = keel {
                set_dive_tank(row, d.max(0.0), keel, tank_fix);
            }
            row.fast_blow = None;
            row.helm.ordered_depth = d.max(0.0);
            row.crash = false;
            row.blowing = false;
            row.depth_ordered = true;
            row.depth_pending = moves(row.helm.ordered_depth);
            if ends_snorkel(d.max(0.0)) {
                row.snorkel_ordered = false;
            }
        }
        Command::BlowBallast => {
            if sub.is_some() {
                row.snorkel_ordered = false;
                row.surface_dive = false;
                row.helm.ordered_depth = 0.0;
                row.crash = false;
                row.blowing = true;
                row.maintain = false;
                // The emergency's fast blow at the store's full pressure: to 0.9 flooded,
                // or to empty when she is lighter already, so a second emergency order
                // after the first tenth blows on to empty (at exactly 0.9 it stops again at
                // once, A?); the dive tank only lowered (twoteam/diving_spec_two_team.md
                // 2.4, 5.2 (A), round 4).
                row.fast_blow = Some(if row.flood >= vertical::EMERGENCY_FAST_SHARE {
                    vertical::EMERGENCY_FAST_SHARE
                } else {
                    0.0
                });
                row.tank_wanted = row.tank_wanted.min(dive::DIVE_TANK_TRIM);
                row.depth_ordered = true;
                row.depth_pending = moves(0.0);
            }
        }
        Command::CrashDive => {
            row.planes_wait = 0.0;
            // No crash dive from deeper than `CrashDepth` (the observer, 2026-12-13; the data
            // has no line for it, the order is ignored).
            // In shallow water a data set may level it off higher or refuse it
            // (`crash_target`).
            if let Some(depth) = crash_level {
                row.snorkel_ordered = false;
                row.helm.ordered_depth = depth;
                row.helm.telegraph = EngineOrder::Flank;
                row.helm.ordered_speed = None;
                row.depth_pending = moves(depth);
                row.crash = true;
                row.crash_vents = true;
                // The dive tank's fast mode steers the depth (twoteam/diving_spec_two_team.md
                // 4.4 (A)).
                row.fast_tank = true;
                row.maintain = false;
                row.fast_blow = None;
                row.blowing = false;
                row.depth_ordered = true;
                row.telegraph_ordered = true;
            }
        }
        // A boat whose fit has no snorkel cannot raise one (`SimState::fit`).
        Command::Snorkel(up) => row.snorkel_ordered = up && sub.is_some() && snorkel_fitted,
        // The charge order is taken below 99 % of the battery's full charge; the stop order
        // ends a charge (twoteam/behaviour_spec_two_team.md 1.3 (A), round 4).
        Command::Propulsion { recharge } => {
            if !recharge {
                row.standard_propulsion = sub.is_some();
            } else if row.battery < CHARGE_ORDER_BELOW {
                row.standard_propulsion = false;
            }
        }
        Command::Fire { .. }
        | Command::Tdc(_)
        | Command::SilentRunning(_)
        | Command::SonarPing { .. }
        | Command::EchoSounding
        | Command::Crew(_)
        | Command::Guns(_)
        | Command::Weapons(_)
        | Command::Periscope { .. }
        | Command::Radar(_)
        | Command::RadarWarning(_)
        | Command::LaunchDecoy
        | Command::Fitting { .. }
        | Command::Report(_)
        | Command::Debug(_)
        | Command::HoldFatigue(_) => {}
    }
}

/// The dive tank for a depth order to `ordered` (m) with the keel at `keel` (m): "maintain
/// current depth" (an order to the depth she is at) orders it to half, fast when it is
/// more than a fifth of its range away (3.6 (A?)); any other order full when deeper,
/// empty when shallower, for the pumps (2.4 (A)). An ordinary order ends the fast mode at
/// once: in stock the dive tank stays as it is (the crash dive's fault), with the packs'
/// fix (`tank_fix`) it is set to half at once (twoteam/diving_spec_two_team.md 4.4 (A)).
fn set_dive_tank(row: &mut Row, ordered: f64, keel: f64, tank_fix: bool) {
    let trim = dive::DIVE_TANK_TRIM;
    row.maintain = (ordered - keel).abs() <= dive::MAINTAIN_MATCH;
    if row.maintain {
        row.tank_wanted = trim;
        row.fast_tank = (row.negative - trim).abs() > dive::MAINTAIN_FAST_SHARE;
        return;
    }
    if row.fast_tank && tank_fix {
        row.negative = trim;
    }
    row.fast_tank = false;
    row.tank_wanted = if ordered > keel { 1.0 } else { 0.0 };
}

/// Rigged for silent running Ahead Slow is the most (the stock manual, p. 29: rigging sets
/// Ahead Slow, which stays the maximum; ahead, `asw::expand_orders` rings it): rigging
/// rings a faster astern telegraph down to Slow Astern (*ours*), and a faster telegraph
/// order while rigged is taken as Ahead Slow or Slow Astern. A speed order is capped in the step (`step_submarine`). Runs before the orders
/// are applied.
pub fn silent_orders(state: &SimState, orders: &mut Vec<Order>) {
    let slow = |t: EngineOrder| match t {
        EngineOrder::OneThird | EngineOrder::Standard | EngineOrder::Full | EngineOrder::Flank => {
            Some(EngineOrder::Slow)
        }
        EngineOrder::EmergencyAstern | EngineOrder::FullAstern | EngineOrder::HalfAstern => {
            Some(EngineOrder::SlowAstern)
        }
        _ => None,
    };
    let mut rung = Vec::new();
    for o in orders.iter_mut() {
        if o.unit.index() >= state.physics.rows.len() {
            continue;
        }
        match o.command {
            Command::SilentRunning(true) => {
                let now = state.physics.helm(o.unit).telegraph;
                if let Some(t) = slow(now).filter(|t| *t == EngineOrder::SlowAstern) {
                    rung.push(Order {
                        unit: o.unit,
                        command: Command::Telegraph(t),
                    });
                }
            }
            Command::Telegraph(t) if state.sensors.acoustic.silent_running(o.unit) => {
                if let Some(t) = slow(t) {
                    o.command = Command::Telegraph(t);
                }
            }
            _ => {}
        }
    }
    orders.extend(rung);
}

/// Drops the dive orders (a depth below the surface, a crash dive) of surfaced boats whose
/// torpedoes are coming in from a deck container while the data set wants it
/// (`Tuning::dive_waits_for_transfer`, the packs): the boat reports the time left
/// ([`SimEventKind::DiveRefused`]) and stays up until the transfer is done ("We must wait …
/// minutes to dive"; the order does nothing). Runs before the orders are applied.
///
/// Under a data set's deck-reload rule (`Tuning::external_reload`) a crash dive is the
/// alarm, and the only order that breaks the work off: the transfer stops and the boat
/// waits the crew's securing time (`weapons::interrupt_transfer`); any dive waits while
/// the deck is being secured. Work held by the weather (`WeaponsState::deck_work_held`)
/// neither refuses a dive nor is an alarm: the dive drops it. A crash dive with too little
/// water under the keel (`Tuning::crash_dive_keel`) is refused
/// ([`crate::crew::CrewRefusal::ShallowCrashDive`]: the player hears only "We're in
/// shallow waters, sir!", twoteam/diving_spec_two_team.md 4.6 (A)). Then the telegraph of
/// a boat at deck work is held to the rule's cap ([`cap_deck_work_telegraph`]), every tick.
pub fn refuse_dives(state: &mut SimState, orders: &mut Vec<Order>, events: &mut Vec<SimEvent>) {
    if state.tuning.dive_waits_for_transfer || state.tuning.crash_dive_keel.is_some() {
        refuse_dive_orders(state, orders, events);
    }
    cap_deck_work_telegraph(state, orders);
}

/// Speed shares within this of a deck-work cap count as at the cap (rounding).
const CAP_SLACK: f64 = 1e-9;

/// Under a data set's deck-reload rule with a telegraph cap (`ExternalReload::speed_cap`,
/// *reference*: a quarter of flank in both packs) a surfaced boat whose crew brings
/// torpedoes in from the deck containers or secures the deck runs at no more than that
/// share of flank, ahead or astern: a telegraph or speed order for more is cut back to the
/// cap (an exact speed at the cap, the telegraph showing the nearest step), and a boat
/// faster than the cap when the work starts is rung down to it. The cut order stands when
/// the work ends. The deck work itself never pauses for speed.
pub(crate) fn cap_deck_work_telegraph(state: &SimState, orders: &mut Vec<Order>) {
    let Some(cap) = state.tuning.external_reload.and_then(|r| r.speed_cap) else {
        return;
    };
    let cap = cap.clamp(0.0, 1.0);
    // The telegraph and the surface plant's flank speed of a boat at deck work.
    let limit = |unit: UnitId| -> Option<(&Telegraph, f64)> {
        if unit.index() >= state.physics.rows.len()
            || !state.units.get(unit.index()).is_some_and(|u| u.alive)
            || !state.weapons.deck_work_under_way(unit)
        {
            return None;
        }
        let ClassParams::Submarine(p) = &state.class_of(unit).params else {
            return None;
        };
        let max = p.ship.max_speed();
        (SubmarineParams::surfaced(&state.bodies[unit.index()]) && max > 0.0)
            .then_some((&p.ship.telegraph, max))
    };
    let mut ordered = Vec::new();
    for o in orders.iter_mut() {
        let Some((telegraph, max)) = limit(o.unit) else {
            continue;
        };
        let share = match o.command {
            Command::Telegraph(t) => telegraph.fraction(t),
            Command::Speed(v) if v.is_finite() => v / max,
            _ => continue,
        };
        ordered.push(o.unit);
        if share.abs() > cap + CAP_SLACK {
            o.command = Command::Speed(cap.copysign(share) * max);
        }
    }
    for unit in state.weapons.deck_workers() {
        if ordered.contains(&unit) {
            continue;
        }
        let Some((telegraph, max)) = limit(unit) else {
            continue;
        };
        let helm = state.physics.helm(unit);
        let share = match helm.ordered_speed {
            Some(v) if v.is_finite() => v / max,
            _ => telegraph.fraction(helm.telegraph),
        };
        if share.abs() > cap + CAP_SLACK {
            orders.push(Order {
                unit,
                command: Command::Speed(cap.copysign(share) * max),
            });
        }
    }
}

/// The dive refusals of [`refuse_dives`].
fn refuse_dive_orders(state: &mut SimState, orders: &mut Vec<Order>, events: &mut Vec<SimEvent>) {
    let tick = state.tick;
    let mut kept = Vec::with_capacity(orders.len());
    for o in orders.drain(..) {
        let i = o.unit.index();
        let ClassParams::Submarine(p) = &state.class_of(o.unit).params else {
            kept.push(o);
            continue;
        };
        let crash = matches!(o.command, Command::CrashDive);
        let dive = crash || matches!(o.command, Command::Depth(d) if d > p.depths.surface);
        if crash && let Some(CrashTarget::TooShallow(under_keel)) = crash_target(state, o.unit) {
            events.push(SimEvent {
                tick,
                kind: SimEventKind::OrderRefused {
                    unit: o.unit,
                    reason: crate::crew::CrewRefusal::ShallowCrashDive {
                        under_keel: under_keel.max(0.0).round() as u32,
                    },
                },
            });
            continue;
        }
        if !state.tuning.dive_waits_for_transfer
            || !dive
            || !SubmarineParams::surfaced(&state.bodies[i])
        {
            kept.push(o);
            continue;
        }
        let stores = state.weapons.stores(o.unit);
        // Work held by the weather has nobody on deck: the boat dives and drops it.
        let running = stores
            .transfer
            .filter(|_| !state.weapons.deck_work_held(o.unit));
        let wait = if stores.securing > 0.0 {
            Some(stores.securing)
        } else if let Some(transfer) = running {
            let alarm = crash
                .then(|| crate::weapons::interrupt_transfer(state, o.unit))
                .flatten();
            Some(alarm.unwrap_or(transfer.seconds_left))
        } else {
            None
        };
        let Some(seconds) = wait else {
            kept.push(o);
            continue;
        };
        events.push(SimEvent {
            tick,
            kind: SimEventKind::DiveRefused {
                unit: o.unit,
                seconds: seconds.max(0.0),
                crash,
            },
        });
    }
    *orders = kept;
}

/// The keel depth below which a data set's silent-running depth creep acts on `unit`
/// (`Tuning::silent_depth_creep`, at `Tuning::silent_creep_depth`), while it is rigged for
/// silent running; `None` otherwise (stock, GWX, not silent). The creep only moves the
/// ordered depth (`vertical_step`): every depth order is taken as usual, and a blow shows
/// the surface on the gauge.
pub(super) fn creep_depth(state: &SimState, unit: UnitId) -> Option<f64> {
    (state.tuning.silent_depth_creep && state.sensors.acoustic.silent_running(unit))
        .then_some(state.tuning.silent_creep_depth)
}

/// Where a crash dive of a boat would level off.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum CrashTarget {
    /// The keel depth (m).
    Level(f64),
    /// Too little water: the depth under the keel now (m; not told to the player, who
    /// hears only "We're in shallow waters, sir!").
    TooShallow(f64),
}

/// The crash dive of `unit` now: `None` if not a boat or at or deeper than its `CrashDepth`
/// ([`vertical::crash_allowed`] of her keel depth: the one test, which the game's sounds
/// and the crew's echo also use, so an ignored crash dive rings no bell).
/// With a data set's least water under the keel (`Tuning::crash_dive_keel`, OAE's tuning
/// file) and a known floor, the dive levels off at the sea depth less that minimum (never
/// below nothing) when that is shallower than the class's own level: 50 m of sea and a 4 m
/// minimum give 46 m; the periscope depth enters only as the limit: a level shallower than
/// it refuses the dive (twoteam/diving_spec_two_team.md 4.6 (A), re-checked: the file's
/// own comment, which also takes off the periscope depth, is not what the pack does).
pub(super) fn crash_target(state: &SimState, unit: UnitId) -> Option<CrashTarget> {
    let ClassParams::Submarine(p) = &state.class_of(unit).params else {
        return None;
    };
    let body = &state.bodies[unit.index()];
    let keel = p.keel_depth(body);
    if !vertical::crash_allowed(&p.depths, keel) {
        return None;
    }
    let level = vertical::crash_level(&p.depths);
    let Some(min) = state.tuning.crash_dive_keel else {
        return Some(CrashTarget::Level(level));
    };
    let Some(floor) = state.seabed.depth_at(body.position.x, body.position.z) else {
        return Some(CrashTarget::Level(level));
    };
    let corrected = (floor - min).max(0.0);
    if corrected < p.depths.periscope {
        return Some(CrashTarget::TooShallow(floor - keel));
    }
    Some(CrashTarget::Level(level.min(corrected)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delays_by_station_and_crew() {
        let t = Command::Telegraph(EngineOrder::Full);
        assert_eq!(delay(&t, 1.0), ACK_ENGINES);
        assert_eq!(delay(&Command::CrashDive, 1.0), ACK_CRASH);
        assert_eq!(delay(&Command::Course(1.0), 1.0), ACK_HELM);
        // A thin crew is slower, an unmanned station four times slower, a good one quicker.
        assert!(delay(&t, 0.5) > delay(&t, 1.0));
        assert_eq!(delay(&t, 0.0), ACK_ENGINES / EFFICIENCY_FLOOR);
        assert!(delay(&t, 2.0) < ACK_ENGINES);
        assert_eq!(Station::of(&Command::SilentRunning(true)), None);
    }

    /// A boat of crash depth 80 m, her keel `keel` m down, at rest.
    fn boat_at(keel: f64) -> (SimState, UnitId) {
        use crate::state::{Body, Side, UnitClass, UnitKind};
        let mut p = SubmarineParams::default();
        p.depths.crash = 80.0;
        let reference = p.depths.reference_depth(keel);
        let mut s = SimState::new(1);
        let class = s.add_class(UnitClass {
            name: "boat".into(),
            model: String::new(),
            params: ClassParams::Submarine(p),
        });
        let mut body = Body::default();
        body.position.y = -reference;
        let id = s.spawn("boat", UnitKind::Submarine, Side::Axis, class, true, body);
        (s, id)
    }

    #[test]
    fn a_crash_dive_at_or_below_crash_depth_is_ignored() {
        // From 30 m she dives to her crash depth; from 80 or 90 m the order does nothing.
        for (keel, taken) in [(30.0, true), (80.0, false), (90.0, false)] {
            let (mut s, id) = boat_at(keel);
            let depths = match &s.class_of(id).params {
                ClassParams::Submarine(p) => p.depths,
                _ => unreachable!(),
            };
            assert_eq!(vertical::crash_allowed(&depths, keel), taken, "{keel} m");
            let target = crash_target(&s, id);
            assert_eq!(target.is_some(), taken, "{keel} m: {target:?}");
            let mut events = Vec::new();
            // A tick first: the helm takes her depth as its order.
            crate::step(&mut s, &[], &mut events);
            let before = s.physics.helm(id).ordered_depth;
            let order = Order {
                unit: id,
                command: Command::CrashDive,
            };
            crate::step(&mut s, &[order], &mut events);
            for _ in 0..((ACK_CRASH + 1.0) / DT) as usize {
                crate::step(&mut s, &[], &mut events);
            }
            // The crew answers either way; only a dive taken changes the helm.
            assert!(
                events.iter().any(|e| matches!(
                    e.kind,
                    SimEventKind::OrderAcknowledged {
                        command: Command::CrashDive,
                        ..
                    }
                )),
                "{keel} m"
            );
            assert_eq!(s.physics.crash_diving(id), taken, "{keel} m");
            let ordered = s.physics.helm(id).ordered_depth;
            if taken {
                assert_eq!(ordered, 80.0);
            } else {
                assert_eq!(ordered, before, "{keel} m");
            }
        }
    }
}
