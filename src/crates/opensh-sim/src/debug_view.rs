//! A read-only view of every unit's state for the game's debug overlays and the map reveal
//! (`documentation/game/debug.md`): what each unit is doing, what it knows of its target and
//! of the player's boat, its alert, damage and weapons.
//!
//! [`DebugView::capture`] reads `&SimState` only: it gives no order, makes no contact and
//! changes no random stream, so a run with the overlays on is the same run as without. It
//! is taken only when the game asks for it (the simulation thread's debug flag), is never
//! saved, recorded in a replay or sent to multiplayer peers, and nothing in the simulation
//! reads it back. The career's traffic not yet in play ([`OffstageGroup`]) is filled in by
//! the game from the campaign's own placements, equally read only. The classifications it adds ([`Activity`], [`Detection`]) are *ours*, a
//! reading of the systems' own states for the observer; they decide nothing.

use glam::DVec3;

use crate::ai::boats::BoatMode;
use crate::ai::kinds::AiKind;
use crate::air::{AirMode, AttackPhase};
use crate::asw::EscortMode;
use crate::convoy::{ConvoyId, ConvoyView, MemberState, Reaction};
use crate::state::{Side, SimState, UnitId, UnitKind};
use crate::time::{DT, Tick};

/// Below this speed (m/s) a unit with nothing to steer for counts as stopped. *Ours.*
const STOPPED: f64 = 0.2;

/// What a unit is doing, as its systems hold it now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Activity {
    /// The player's boat (the player steers it).
    Player,
    /// Lying in port (`UnitInfo::docked`).
    Docked,
    /// Under way on its route; `zigzag` when the route zig-zags.
    Route {
        /// The route has a zig-zag plan.
        zigzag: bool,
    },
    /// At the end of its route, or with none, lying stopped.
    Stopped,
    /// At the end of its route, or with none, under way.
    Holding,
    /// Keeping its convoy station (the convoy steers it).
    ConvoyStation,
    /// Its convoy turned together away from an attack.
    EmergencyTurn,
    /// Fell behind its convoy and goes on alone on the route.
    Straggling,
    /// Its convoy scattered: on its own scatter course.
    Scattered,
    /// An alerted ship running from where it knew its threat to be.
    Fleeing,
    /// An escort running to a remembered datum (a last known position, a report).
    Investigating,
    /// An escort making attack runs on a contact.
    Attacking,
    /// An escort's search spiral at the datum.
    Searching,
    /// An escort's night sweep ahead of the convoy.
    Sweeping,
    /// An AI boat dived and turning away from a threat.
    Evading,
    /// An AI boat shadowing a convoy.
    Shadowing,
    /// An AI boat closing a merchant.
    BoatAttack,
    /// An aircraft on its patrol.
    AirPatrol,
    /// An aircraft attacking, in this phase.
    AirAttack(AttackPhase),
    /// An aircraft flying home.
    AirReturn,
    /// An aircraft landed.
    AirLanded,
    /// An aircraft shot down.
    AirDown,
    /// A running torpedo.
    Torpedo,
    /// Lost and going down.
    Sinking,
    /// Sunk or spent.
    Gone,
}

impl Activity {
    /// A short English word for the debug text (debug text is ours, not the data's).
    pub fn label(self) -> &'static str {
        match self {
            Self::Player => "player",
            Self::Docked => "docked",
            Self::Route { zigzag: false } => "route",
            Self::Route { zigzag: true } => "zig-zag",
            Self::Stopped => "stopped",
            Self::Holding => "holding",
            Self::ConvoyStation => "convoy station",
            Self::EmergencyTurn => "emergency turn",
            Self::Straggling => "straggling",
            Self::Scattered => "scattered",
            Self::Fleeing => "fleeing",
            Self::Investigating => "investigating",
            Self::Attacking => "attacking",
            Self::Searching => "searching",
            Self::Sweeping => "sweeping",
            Self::Evading => "evading",
            Self::Shadowing => "shadowing",
            Self::BoatAttack => "boat attack",
            Self::AirPatrol => "air patrol",
            Self::AirAttack(AttackPhase::Approach) => "air attack: approach",
            Self::AirAttack(AttackPhase::Run) => "air attack: run",
            Self::AirAttack(AttackPhase::Breakaway) => "air attack: breakaway",
            Self::AirReturn => "returning",
            Self::AirLanded => "landed",
            Self::AirDown => "shot down",
            Self::Torpedo => "running",
            Self::Sinking => "sinking",
            Self::Gone => "sunk",
        }
    }
}

/// How far a unit has the player's boat (*ours*, from its systems' states).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Detection {
    /// Not in reach of any of its sensors, nothing remembered.
    Unaware,
    /// In reach: its sensors are building up to a detection (a mean time to detect).
    Suspicious,
    /// Alerted, or hunting the boat from a remembered position, without holding it now.
    Aware,
    /// Holding the boat now on a sensor.
    Tracking,
}

impl Detection {
    /// A short English word for the debug text.
    pub fn label(self) -> &'static str {
        match self {
            Self::Unaware => "unaware",
            Self::Suspicious => "suspicious",
            Self::Aware => "aware",
            Self::Tracking => "tracking",
        }
    }
}

/// What an observer holds of a target now, sensor by sensor.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Senses {
    /// In sight (the lookouts' track).
    pub visual: bool,
    /// Heard on the hydrophone.
    pub hydrophone: bool,
    /// Held on the active sonar.
    pub sonar: bool,
    /// Held on a radar (an escort's, an aircraft's or a boat's set).
    pub radar: bool,
    /// Not held, but hunted from a remembered position (an escort's datum, a threat).
    pub last_known: Option<DVec3>,
}

impl Senses {
    /// Held now by any sensor.
    pub fn held(&self) -> bool {
        self.visual || self.hydrophone || self.sonar || self.radar
    }

    /// The sensors as short words (`vis+hyd`), `last known` or `-`.
    pub fn label(&self) -> String {
        let words: Vec<&str> = [
            (self.visual, "vis"),
            (self.hydrophone, "hyd"),
            (self.sonar, "sonar"),
            (self.radar, "radar"),
        ]
        .into_iter()
        .filter_map(|(on, w)| on.then_some(w))
        .collect();
        if !words.is_empty() {
            words.join("+")
        } else if self.last_known.is_some() {
            "last known".into()
        } else {
            "-".into()
        }
    }
}

/// The phase of an escort's attack run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunPhase {
    /// Steering for the lead point.
    Approach,
    /// Over the boat: charges may roll.
    OverBoat,
    /// Running out past the lead point before the next run.
    Opening,
}

impl RunPhase {
    /// A short English word for the debug text.
    pub fn label(self) -> &'static str {
        match self {
            Self::Approach => "approach",
            Self::OverBoat => "over boat",
            Self::Opening => "opening",
        }
    }
}

/// A unit's damage.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct DamageDebug {
    /// Hull integrity 0..1.
    pub integrity: f64,
    /// Share of the hull flooded 0..1.
    pub flooding: f64,
    /// Fires burning aboard.
    pub fires: usize,
}

/// A unit's weapons: depth-charge launchers and guns.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct WeaponsDebug {
    /// Depth-charge launchers (racks, throwers, hedgehog).
    pub launchers: usize,
    /// Of them, reloading now.
    pub launchers_reloading: usize,
    /// Charges (hedgehog salvos) left.
    pub charges: u32,
    /// Gun mounts.
    pub guns: usize,
    /// Of them, a round ready now.
    pub guns_ready: usize,
    /// Rounds left over all mounts.
    pub gun_rounds: u32,
    /// The first mount's target.
    pub gun_target: Option<UnitId>,
}

/// One unit's state.
#[derive(Debug, Clone, PartialEq)]
pub struct UnitDebug {
    /// The unit.
    pub id: UnitId,
    /// Its kind to the AI (its class's `UnitType`, data).
    pub kind: AiKind,
    /// What it does.
    pub activity: Activity,
    /// The unit it hunts, shadows, attacks or fires at.
    pub target: Option<UnitId>,
    /// Where it steers for now: its target's estimated position, its datum, its station,
    /// the next waypoint.
    pub goal: Option<DVec3>,
    /// The waypoints still ahead (its own route, its convoy's or its aircraft route).
    pub waypoints: Vec<DVec3>,
    /// What it holds of [`Self::target`].
    pub target_senses: Senses,
    /// How far it has the player's boat (`None`: the player's own side, the player
    /// itself, or no player).
    pub player: Option<Detection>,
    /// What it holds of the player's boat.
    pub player_senses: Senses,
    /// Mean seconds until it detects the player's boat (0: held; `None`: out of reach).
    pub detect_in: Option<f64>,
    /// Seconds since it was alerted (`None`: not alerted).
    pub alerted_for: Option<f64>,
    /// An escort with an alarm (a datum) waiting.
    pub alarm: bool,
    /// Damage.
    pub damage: DamageDebug,
    /// Weapons.
    pub weapons: WeaponsDebug,
    /// An escort's attack run phase while it attacks.
    pub run: Option<RunPhase>,
    /// Runs over the boat started (escorts).
    pub attacks: u32,
    /// The convoy it belongs to.
    pub convoy: Option<ConvoyId>,
    /// An aircraft's stores left and fuel share.
    pub air: Option<(usize, f64)>,
}

/// One convoy: its view, the units keeping station and its route ahead.
#[derive(Debug, Clone, PartialEq)]
pub struct ConvoyDebug {
    /// The convoy.
    pub view: ConvoyView,
    /// Members keeping station.
    pub members: Vec<UnitId>,
    /// Waypoints ahead.
    pub route: Vec<DVec3>,
}

/// A group of the career's traffic that exists in the campaign but is not in play (beyond
/// the streaming radius): where the campaign's dead reckoning has it. Filled in by the game.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct OffstageGroup {
    /// Template or unit name.
    pub name: String,
    /// Sea, air or land.
    pub category: &'static str,
    /// Reference point in the simulation's frame.
    pub position: DVec3,
    /// Course (compass degrees) and speed (knots).
    pub course_deg: f64,
    /// Knots.
    pub speed_kn: f64,
    /// Its units: name and class.
    pub units: Vec<(String, String)>,
    /// The rest of its route, in the simulation's frame.
    pub route: Vec<DVec3>,
    /// The units' side (the command unit's).
    pub side: Option<Side>,
}

/// Every unit in play's state at one tick.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DebugView {
    /// When.
    pub tick: Tick,
    /// The player's boat.
    pub player: Option<UnitId>,
    /// The units in play (not removed), in id order.
    pub units: Vec<UnitDebug>,
    /// The convoys with members.
    pub convoys: Vec<ConvoyDebug>,
    /// The career's traffic beyond the streaming radius (empty outside a career; filled in
    /// by the game, not by [`DebugView::capture`]).
    pub offstage: std::sync::Arc<Vec<OffstageGroup>>,
}

impl DebugView {
    /// Reads the view of `state` (read only: see the module docs).
    pub fn capture(state: &SimState) -> Self {
        let player = state.player();
        let units = state
            .live_ids()
            .filter(|id| !state.units[id.index()].removed)
            .map(|id| unit_debug(state, id, player))
            .collect();
        let convoys = (0..state.convoy.count() as u32)
            .map(ConvoyId)
            .filter_map(|c| {
                let members = state.convoy.members(c);
                if members.is_empty() {
                    return None;
                }
                Some(ConvoyDebug {
                    view: state.convoy.view(c)?,
                    members,
                    route: state.convoy.route_ahead(c),
                })
            })
            .collect();
        Self {
            tick: state.tick,
            player,
            units,
            convoys,
            offstage: Default::default(),
        }
    }

    /// Unit `id`'s state, if in play (a binary search: the units are in id order).
    pub fn unit(&self, id: UnitId) -> Option<&UnitDebug> {
        self.units
            .binary_search_by_key(&id, |u| u.id)
            .ok()
            .map(|k| &self.units[k])
    }
}

/// What `observer` holds of `target` now.
pub fn senses(state: &SimState, observer: UnitId, target: UnitId) -> Senses {
    let a = &state.sensors.acoustic;
    Senses {
        visual: state.sensors.holds(observer, target),
        hydrophone: a.hydrophone_fix(observer, target).is_some(),
        sonar: a.sonar_fix(observer, target).is_some(),
        radar: crate::asw::radar::fix(state, observer, target).is_some()
            || state.air.radar_holds(observer, target)
            || state.sensors.radar.holds(observer, target),
        last_known: None,
    }
}

fn seconds(from: Tick, to: Tick) -> f64 {
    to.0.saturating_sub(from.0) as f64 * DT
}

fn unit_debug(state: &SimState, id: UnitId, player: Option<UnitId>) -> UnitDebug {
    let info = &state.units[id.index()];
    let escort = state.asw.escort(id);
    let (activity, target, goal) = activity_of(state, id, player);
    let mut target_senses = target.map_or_else(Senses::default, |t| senses(state, id, t));
    if !target_senses.held()
        && let Some(e) = escort
        && e.target.is_some()
        && e.target == target
        && e.mode != EscortMode::Patrol
    {
        target_senses.last_known = Some(e.datum);
    }
    let (detection, player_senses, detect_in) = match player {
        Some(p) if p != id && info.side != state.units[p.index()].side => {
            let (d, s) = detection_of(state, id, p);
            (Some(d), s, state.sensors.time_to_detect(id, p))
        }
        _ => (None, Senses::default(), None),
    };
    let run = escort.filter(|e| e.mode == EscortMode::Attack).map(|e| {
        let opening = state
            .asw
            .rows
            .get(id.index())
            .is_some_and(|r| r.debug_run(state.tick).0);
        if e.laying {
            RunPhase::OverBoat
        } else if opening {
            RunPhase::Opening
        } else {
            RunPhase::Approach
        }
    });
    UnitDebug {
        id,
        kind: AiKind::of(state, id),
        activity,
        target,
        goal,
        waypoints: waypoints_of(state, id),
        target_senses,
        player: detection,
        player_senses,
        detect_in,
        alerted_for: state.ai.alerted_since(id).map(|t| seconds(t, state.tick)),
        alarm: state.asw.alarmed(id),
        damage: DamageDebug {
            integrity: state.damage.integrity(id),
            flooding: state.damage.flooding(id),
            fires: state.fire.spots(id).len(),
        },
        weapons: weapons_of(state, id),
        run,
        attacks: escort.map_or(0, |e| e.attacks),
        convoy: state.convoy.convoy_of(id),
        air: state.air.view(id).map(|a| (a.stores, a.fuel)),
    }
}

/// How far `observer` has the player's boat `player`, and what it holds of it.
fn detection_of(state: &SimState, observer: UnitId, player: UnitId) -> (Detection, Senses) {
    let mut s = senses(state, observer, player);
    if s.held() {
        return (Detection::Tracking, s);
    }
    let escort = state
        .asw
        .escort(observer)
        .filter(|e| e.target == Some(player) && e.mode != EscortMode::Patrol);
    if let Some(e) = escort {
        s.last_known = Some(e.datum);
        return (Detection::Aware, s);
    }
    if state
        .air
        .view(observer)
        .is_some_and(|a| a.target == Some(player) && a.mode == AirMode::Attack)
    {
        return (Detection::Aware, s);
    }
    if state.ai.alerted(observer) || state.asw.alarmed(observer) {
        s.last_known = state.ai.threat(observer);
        return (Detection::Aware, s);
    }
    if state.sensors.time_to_detect(observer, player).is_some() {
        return (Detection::Suspicious, s);
    }
    (Detection::Unaware, s)
}

/// What unit `id` does, the unit it is after and where it steers for.
fn activity_of(
    state: &SimState,
    id: UnitId,
    player: Option<UnitId>,
) -> (Activity, Option<UnitId>, Option<DVec3>) {
    let info = &state.units[id.index()];
    let body = &state.bodies[id.index()];
    if !info.alive {
        let a = if state.damage.loss_mode(id).is_some() {
            Activity::Sinking
        } else {
            Activity::Gone
        };
        return (a, None, None);
    }
    if Some(id) == player || info.player {
        return (Activity::Player, None, None);
    }
    if info.kind == UnitKind::Torpedo {
        return (Activity::Torpedo, None, None);
    }
    if let Some(a) = state.air.view(id) {
        let act = match a.mode {
            AirMode::Patrol => Activity::AirPatrol,
            AirMode::Attack => Activity::AirAttack(a.phase),
            AirMode::Return => Activity::AirReturn,
            AirMode::Landed => Activity::AirLanded,
            AirMode::Down => Activity::AirDown,
        };
        let goal = a
            .target
            .map(|t| state.bodies[t.index()].position)
            .or_else(|| {
                state
                    .air
                    .route(id)
                    .and_then(|r| r.waypoints.first())
                    .map(|w| w.position)
            });
        return (act, a.target, goal);
    }
    if state.damage.loss_mode(id).is_some() {
        return (Activity::Sinking, None, None);
    }
    if let Some(e) = state.asw.escort(id)
        && e.mode != EscortMode::Patrol
    {
        let act = match e.mode {
            EscortMode::Investigate => Activity::Investigating,
            EscortMode::Attack => Activity::Attacking,
            EscortMode::Search => Activity::Searching,
            EscortMode::Sweep => Activity::Sweeping,
            EscortMode::Patrol => unreachable!("filtered above"),
        };
        return (act, e.target, Some(e.datum));
    }
    if info.kind == UnitKind::Submarine {
        let mode = state.ai.boats.mode(id);
        if mode != BoatMode::Patrol {
            let target = state.ai.boats.target(id);
            let act = match mode {
                BoatMode::Evade => Activity::Evading,
                BoatMode::Shadow => Activity::Shadowing,
                _ => Activity::BoatAttack,
            };
            let goal = target.map(|t| state.bodies[t.index()].position);
            return (act, target, goal);
        }
    }
    let gun_target = state.guns.mounts(id).iter().find_map(|m| m.target());
    if let Some(c) = state.convoy.convoy_of(id) {
        let reaction = state.convoy.view(c).map(|v| v.reaction);
        match state.convoy.member_state(id) {
            Some(MemberState::OnStation) => {
                let act = match reaction {
                    Some(Reaction::EmergencyTurn { .. }) => Activity::EmergencyTurn,
                    Some(Reaction::Scattered) => Activity::Scattered,
                    _ => Activity::ConvoyStation,
                };
                return (act, gun_target, state.convoy.station_position(id));
            }
            Some(MemberState::Straggling) => {
                return (Activity::Straggling, gun_target, next_waypoint(state, id));
            }
            Some(MemberState::Scattered) => {
                return (Activity::Scattered, gun_target, next_waypoint(state, id));
            }
            _ => {}
        }
    }
    if state.ai.alerted(id)
        && let Some(threat) = state.ai.threat(id)
        && AiKind::of(state, id) == AiKind::Merchant
    {
        return (Activity::Fleeing, gun_target, Some(threat));
    }
    if info.docked {
        return (Activity::Docked, gun_target, None);
    }
    if let Some(h) = state.ai.helmsman(id)
        && !h.finished
        && h.next < h.route.waypoints.len()
    {
        let act = Activity::Route {
            zigzag: h.route.zigzag.is_some(),
        };
        return (act, gun_target, next_waypoint(state, id));
    }
    let act = if body.speed.abs() < STOPPED {
        Activity::Stopped
    } else {
        Activity::Holding
    };
    (act, gun_target, None)
}

/// The next waypoint of unit `id`'s helmsman.
fn next_waypoint(state: &SimState, id: UnitId) -> Option<DVec3> {
    let h = state.ai.helmsman(id).filter(|h| !h.finished)?;
    h.route.waypoints.get(h.next).map(|w| w.position)
}

/// The waypoints ahead of unit `id`: its convoy's while it keeps station, its aircraft
/// route, else its helmsman's.
fn waypoints_of(state: &SimState, id: UnitId) -> Vec<DVec3> {
    if state.convoy.steers(id)
        && let Some(c) = state.convoy.convoy_of(id)
    {
        return state.convoy.route_ahead(c);
    }
    if let Some(r) = state.air.route(id) {
        return r.waypoints.iter().map(|w| w.position).collect();
    }
    state
        .ai
        .helmsman(id)
        .filter(|h| !h.finished)
        .map_or(Vec::new(), |h| {
            h.route
                .waypoints
                .iter()
                .skip(h.next)
                .map(|w| w.position)
                .collect()
        })
}

fn weapons_of(state: &SimState, id: UnitId) -> WeaponsDebug {
    let launchers = state.asw.launchers(id);
    let reloading = state
        .asw
        .rows
        .get(id.index())
        .map_or(0, |r| r.debug_run(state.tick).1);
    let mounts = state.guns.mounts(id);
    WeaponsDebug {
        launchers: launchers.len(),
        launchers_reloading: reloading,
        charges: state.asw.ammo(id),
        guns: mounts.len(),
        guns_ready: mounts
            .iter()
            .filter(|m| m.cooldown_s() <= 0.0 && m.rounds() > 0)
            .count(),
        gun_rounds: mounts.iter().map(|m| m.rounds()).sum(),
        gun_target: mounts.iter().find_map(|m| m.target()),
    }
}

/// A side as a short English word for the debug text.
pub fn side_label(side: Side) -> &'static str {
    match side {
        Side::Axis => "axis",
        Side::Allies => "allied",
        Side::Neutral => "neutral",
    }
}

/// An AI kind as a short English word for the debug text.
pub fn kind_label(kind: AiKind) -> &'static str {
    match kind {
        AiKind::Escort => "escort",
        AiKind::HeavyWarship => "warship",
        AiKind::Merchant => "merchant",
        AiKind::Submarine => "submarine",
        AiKind::Aircraft => "aircraft",
        AiKind::Shore => "shore",
        AiKind::None => "other",
    }
}

#[cfg(test)]
mod tests;
